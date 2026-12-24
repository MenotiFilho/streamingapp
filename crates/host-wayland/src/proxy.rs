//! The proxy: a thread, two sockets, and one connection to the compositor.
//!
//! Everything a client says goes through as it was said, except for mpv's
//! `xdg_*` objects, which end here: the compositor never hears that mpv has a
//! window, and is told of a layer below the Host's instead. What is asked and
//! when is [`Arrangement`]'s to decide.

use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags};
use wl_proxy::baseline::Baseline;
use wl_proxy::global_mapper::GlobalMapper;
use wl_proxy::object::{ConcreteObject, Object, ObjectCoreApi, ObjectRcUtils};
use wl_proxy::protocols::wayland::wl_buffer::WlBuffer;
use wl_proxy::protocols::wayland::wl_callback::{WlCallback, WlCallbackHandler};
use wl_proxy::protocols::wayland::wl_compositor::{WlCompositor, WlCompositorHandler};
use wl_proxy::protocols::wayland::wl_display::{WlDisplay, WlDisplayHandler};
use wl_proxy::protocols::wayland::wl_output::WlOutput;
use wl_proxy::protocols::wayland::wl_region::WlRegion;
use wl_proxy::protocols::wayland::wl_registry::{WlRegistry, WlRegistryHandler};
use wl_proxy::protocols::wayland::wl_subcompositor::WlSubcompositor;
use wl_proxy::protocols::wayland::wl_subsurface::WlSubsurface;
use wl_proxy::protocols::wayland::wl_surface::{WlSurface, WlSurfaceHandler};
use wl_proxy::protocols::xdg_shell::xdg_surface::{XdgSurface, XdgSurfaceHandler};
use wl_proxy::protocols::xdg_shell::xdg_toplevel::{
    XdgToplevel, XdgToplevelHandler, XdgToplevelState,
};
use wl_proxy::protocols::xdg_shell::xdg_wm_base::{XdgWmBase, XdgWmBaseHandler};
use wl_proxy::protocols::ObjectInterface;
use wl_proxy::state::State;

use crate::arranging::{Arrangement, Rect, Step};
use crate::sockets::Sockets;

/// How long the compositor has to say what it offers. It is on this machine and
/// answers in a millisecond; a Host must not wait for one that hangs.
const PATIENCE: Duration = Duration::from_secs(3);

/// Why the picture cannot go inside the Host's window.
#[derive(Debug, thiserror::Error)]
pub enum EmbedError {
    #[error("the proxy's sockets could not be opened: {0}")]
    Sockets(#[from] io::Error),
    #[error("the compositor could not be reached: {0}")]
    Compositor(String),
    #[error("the compositor offers no layers (wl_subcompositor)")]
    NoLayers,
}

/// A proxy that is running, for as long as the process does.
pub struct Embedding {
    host_display: PathBuf,
    player_display: PathBuf,
    rects: Sender<Rect>,
    wake: Arc<Mutex<UnixStream>>,
}

impl Embedding {
    /// What `WAYLAND_DISPLAY` must be while GTK connects.
    pub fn host_display(&self) -> &Path {
        &self.host_display
    }

    /// What it must be whenever mpv does, which is each time it makes a window.
    pub fn player_display(&self) -> &Path {
        &self.player_display
    }

    /// A way to say where the picture goes, whenever the Host's window is laid
    /// out again.
    pub fn layout(&self) -> impl Fn(Rect) + 'static {
        let rects = self.rects.clone();
        let wake = self.wake.clone();
        move |rect| {
            if rects.send(rect).is_ok() {
                // A full pipe is a proxy already awake.
                let _ = wake
                    .lock()
                    .expect("nothing panics while holding the pipe")
                    .write(&[0]);
            }
        }
    }
}

/// Start the proxy in front of `upstream`, with its sockets under `runtime`.
///
/// Answers once the compositor has said it can do what is needed, so that an
/// error here is still in time to leave the Host as it would be without this.
/// `failed` is called on the proxy's thread if it stops later. The Host cannot
/// go on as it is, but it is still there to act: GTK ends the process the moment
/// its connection closes, so that one is held open until `failed` returns.
pub fn start(
    upstream: &str,
    runtime: &Path,
    failed: impl FnOnce(String) + Send + 'static,
) -> Result<Embedding, EmbedError> {
    let sockets = Sockets::open(runtime)?;
    let (host_display, player_display) = (sockets.host_display(), sockets.player_display());
    let (rects, laid_out) = mpsc::channel();
    let (wake, woken) = UnixStream::pair()?;
    wake.set_nonblocking(true)?;
    woken.set_nonblocking(true)?;

    let upstream = upstream.to_owned();
    let (ready, answered) = mpsc::channel();
    thread::Builder::new()
        .name("wayland-proxy".to_owned())
        .spawn(move || {
            let mut proxy = match Proxy::connect(&upstream, sockets, laid_out, woken) {
                Ok(proxy) => proxy,
                Err(error) => {
                    let _ = ready.send(Err(error));
                    return;
                }
            };
            let _ = ready.send(Ok(()));
            let reason = proxy.run();
            let Proxy { sockets, hosts, .. } = proxy;
            // Gone before `failed`, which may never return: it may have become
            // another program.
            drop(sockets);
            failed(reason);
            drop(hosts);
        })?;

    answered
        .recv()
        .unwrap_or_else(|_| Err(EmbedError::Compositor("the proxy stopped".to_owned())))?;

    Ok(Embedding {
        host_display,
        player_display,
        rects,
        wake: Arc::new(Mutex::new(wake)),
    })
}

struct Proxy {
    state: Rc<State>,
    scene: Rc<Scene>,
    sockets: Sockets,
    laid_out: Receiver<Rect>,
    woken: UnixStream,
    /// This end of GTK's connection, a second time: `state` closes its own when
    /// it fails.
    hosts: Vec<OwnedFd>,
}

impl Proxy {
    fn connect(
        upstream: &str,
        sockets: Sockets,
        laid_out: Receiver<Rect>,
        woken: UnixStream,
    ) -> Result<Self, EmbedError> {
        let unreachable = |error: &dyn std::fmt::Display| EmbedError::Compositor(error.to_string());

        let state = State::builder(Baseline::V6)
            .with_server_display_name(upstream)
            .build()
            .map_err(|error| unreachable(&error))?;
        let scene = Rc::new(Scene::default());

        let registry = state.display().new_send_get_registry();
        registry.set_forward_to_client(false);
        registry.set_handler(OwnRegistry(scene.clone()));
        let answered = Rc::new(RefCell::new(false));
        let sync = state.display().new_send_sync();
        sync.set_forward_to_client(false);
        sync.set_handler(Answered(answered.clone()));

        let deadline = Instant::now() + PATIENCE;
        while !*answered.borrow() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(unreachable(&"it did not answer"));
            }
            state
                .dispatch(Some(left))
                .map_err(|error| unreachable(&error))?;
        }
        if scene.subcompositor.borrow().is_none() {
            return Err(EmbedError::NoLayers);
        }

        Ok(Self {
            state,
            scene,
            sockets,
            laid_out,
            woken,
            hosts: Vec::new(),
        })
    }

    /// Carry messages until that is no longer possible, and say why.
    fn run(&mut self) -> String {
        loop {
            match self.turn() {
                Ok(()) => {}
                Err(reason) => return reason,
            }
        }
    }

    fn turn(&mut self) -> Result<(), String> {
        while self.state.dispatch_available().map_err(words)? {}
        self.state.before_poll().map_err(words)?;

        {
            let mut waiting = [
                PollFd::new(self.state.poll_fd(), PollFlags::IN),
                PollFd::new(&self.sockets.host, PollFlags::IN),
                PollFd::new(&self.sockets.player, PollFlags::IN),
                PollFd::new(&self.woken, PollFlags::IN),
            ];
            match poll(&mut waiting, None) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(words(error)),
            }
        }

        self.admit(Door::Host)?;
        self.admit(Door::Player)?;

        let mut sink = [0; 64];
        while matches!(self.woken.read(&mut sink), Ok(read) if read > 0) {}
        // Only the last matters: a drag lays the window out many times a frame.
        if let Some(rect) = self.laid_out.try_iter().last() {
            self.scene.with(|arrangement| arrangement.laid_out(rect));
        }
        Ok(())
    }

    fn admit(&mut self, door: Door) -> Result<(), String> {
        let listener = match door {
            Door::Host => &self.sockets.host,
            Door::Player => &self.sockets.player,
        };
        while let Ok((stream, _)) = listener.accept() {
            stream.set_nonblocking(true).map_err(words)?;
            if matches!(door, Door::Host) {
                self.hosts.push(stream.try_clone().map_err(words)?.into());
            }
            let who = match door {
                Door::Host => Who::Host,
                // A child the Host started inherits mpv's door: a browser opened
                // for a link, say, whose window is its own.
                Door::Player if !is_this_process(&stream) => Who::Stranger,
                Door::Player => Who::Player,
            };
            let client = self
                .state
                .add_client(&Rc::new(OwnedFd::from(stream)))
                .map_err(words)?;
            client.display().set_handler(Display {
                scene: self.scene.clone(),
                who,
            });
            tracing::debug!(?who, "a Wayland client reached the proxy");
        }
        Ok(())
    }
}

fn words(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn is_this_process(stream: &UnixStream) -> bool {
    rustix::net::sockopt::socket_peercred(stream.as_fd())
        .is_ok_and(|peer| peer.pid == rustix::process::getpid())
}

#[derive(Debug, Clone, Copy)]
enum Door {
    Host,
    Player,
}

/// Who is on the other end of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Host,
    Player,
    Stranger,
}

/// mpv's window, as mpv sees it.
struct PlayerWindow {
    surface: Rc<WlSurface>,
    xdg_surface: Rc<XdgSurface>,
    toplevel: Rc<XdgToplevel>,
}

/// The Wayland objects the arrangement's steps are carried out on.
#[derive(Default)]
struct Scene {
    arrangement: RefCell<Arrangement>,
    subcompositor: RefCell<Option<Rc<WlSubcompositor>>>,
    host: RefCell<Option<Rc<WlSurface>>>,
    window: RefCell<Option<PlayerWindow>>,
    layer: RefCell<Option<Rc<WlSubsurface>>>,
    serial: RefCell<u32>,
}

impl Scene {
    /// Tell the arrangement something happened, and do what follows from it.
    fn with(&self, happened: impl FnOnce(&mut Arrangement) -> Vec<Step>) {
        let steps = happened(&mut self.arrangement.borrow_mut());
        for step in steps {
            self.carry_out(step);
        }
    }

    fn carry_out(&self, step: Step) {
        let host = self.host.borrow();
        let window = self.window.borrow();
        let mut layer = self.layer.borrow_mut();

        match step {
            Step::Embed => {
                let subcompositor = self.subcompositor.borrow();
                let (Some(host), Some(window), Some(subcompositor)) =
                    (&*host, &*window, &*subcompositor)
                else {
                    return;
                };
                let made = subcompositor.new_send_get_subsurface(&window.surface, host);
                made.set_forward_to_client(false);
                made.send_place_below(host);
                // mpv presents when it has a frame, not when the interface does.
                made.send_set_desync();
                *layer = Some(made);
                tracing::info!("mpv's picture is a layer of the Host's window");
            }
            Step::Place { x, y } => {
                if let Some(layer) = &*layer {
                    layer.send_set_position(x, y);
                }
            }
            Step::Configure { width, height } => {
                if let Some(window) = &*window {
                    let serial = self.serial.replace_with(|serial| serial.wrapping_add(1));
                    // Maximized, so that mpv takes the size it is given rather
                    // than the nearest one with the video's shape.
                    let states = XdgToplevelState::MAXIMIZED.0.to_ne_bytes();
                    window.toplevel.send_configure(width, height, &states);
                    window.xdg_surface.send_configure(serial);
                }
            }
            Step::CommitHost => {
                if let Some(host) = &*host {
                    host.send_commit();
                }
            }
            Step::Release => {
                if let Some(layer) = layer.take() {
                    layer.send_destroy();
                }
            }
        }
    }

    fn is_host(&self, surface: &Rc<WlSurface>) -> bool {
        self.host
            .borrow()
            .as_ref()
            .is_some_and(|host| Rc::ptr_eq(host, surface))
    }

    fn is_window(&self, toplevel: &Rc<XdgToplevel>) -> bool {
        self.window
            .borrow()
            .as_ref()
            .is_some_and(|window| Rc::ptr_eq(&window.toplevel, toplevel))
    }

    fn window_gone(&self) {
        self.with(Arrangement::picture_gone);
        *self.window.borrow_mut() = None;
    }
}

// --- the proxy's own side of the connection ------------------------------------

/// The proxy's own registry, for the one global it uses itself.
struct OwnRegistry(Rc<Scene>);

impl WlRegistryHandler for OwnRegistry {
    fn handle_global(
        &mut self,
        slf: &Rc<WlRegistry>,
        name: u32,
        interface: ObjectInterface,
        _version: u32,
    ) {
        if interface == WlSubcompositor::INTERFACE {
            let subcompositor = slf.state().create_object::<WlSubcompositor>(1);
            subcompositor.set_forward_to_client(false);
            slf.send_bind(name, subcompositor.clone());
            *self.0.subcompositor.borrow_mut() = Some(subcompositor);
        }
    }

    fn handle_global_remove(&mut self, _slf: &Rc<WlRegistry>, _name: u32) {}
}

struct Answered(Rc<RefCell<bool>>);

impl WlCallbackHandler for Answered {
    fn handle_done(&mut self, _slf: &Rc<WlCallback>, _data: u32) {
        *self.0.borrow_mut() = true;
    }
}

// --- every client ---------------------------------------------------------------

struct Display {
    scene: Rc<Scene>,
    who: Who,
}

impl WlDisplayHandler for Display {
    fn handle_get_registry(&mut self, slf: &Rc<WlDisplay>, registry: &Rc<WlRegistry>) {
        slf.send_get_registry(registry);
        registry.set_handler(Registry {
            scene: self.scene.clone(),
            who: self.who,
            globals: GlobalMapper::default(),
        });
    }
}

struct Registry {
    scene: Rc<Scene>,
    who: Who,
    globals: GlobalMapper,
}

/// What takes an `xdg_toplevel` as an argument. mpv's is not one the compositor
/// knows, so naming it there would end the connection; mpv does without each.
fn takes_a_toplevel(interface: ObjectInterface) -> bool {
    matches!(
        interface,
        ObjectInterface::ZxdgDecorationManagerV1
            | ObjectInterface::XdgToplevelIconManagerV1
            | ObjectInterface::XdgSessionManagerV1
            | ObjectInterface::XdgToplevelDragManagerV1
            | ObjectInterface::XdgToplevelTagManagerV1
            | ObjectInterface::XdgWmDialogV1
    )
}

impl WlRegistryHandler for Registry {
    fn handle_global(
        &mut self,
        slf: &Rc<WlRegistry>,
        name: u32,
        interface: ObjectInterface,
        version: u32,
    ) {
        if self.who == Who::Player && takes_a_toplevel(interface) {
            self.globals.ignore_global(name);
        } else {
            self.globals.forward_global(slf, name, interface, version);
        }
    }

    fn handle_global_remove(&mut self, slf: &Rc<WlRegistry>, name: u32) {
        self.globals.forward_global_remove(slf, name);
    }

    fn handle_bind(&mut self, slf: &Rc<WlRegistry>, name: u32, id: Rc<dyn Object>) {
        match self.who {
            Who::Player => {
                if let Some(base) = id.try_downcast::<XdgWmBase>() {
                    // Answered here, and the compositor never hears of it.
                    base.set_forward_to_server(false);
                    base.set_handler(PlayerBase(self.scene.clone()));
                    return;
                }
            }
            Who::Host => {
                if let Some(base) = id.try_downcast::<XdgWmBase>() {
                    base.set_handler(HostBase(self.scene.clone()));
                } else if let Some(compositor) = id.try_downcast::<WlCompositor>() {
                    compositor.set_handler(HostCompositor(self.scene.clone()));
                }
            }
            Who::Stranger => {}
        }
        self.globals.forward_bind(slf, name, &id);
    }
}

// --- the Host's side: passed through, and watched -------------------------------

struct HostCompositor(Rc<Scene>);

impl WlCompositorHandler for HostCompositor {
    fn handle_create_surface(&mut self, slf: &Rc<WlCompositor>, id: &Rc<WlSurface>) {
        slf.send_create_surface(id);
        id.set_handler(HostSurface(self.0.clone()));
    }
}

struct HostSurface(Rc<Scene>);

impl WlSurfaceHandler for HostSurface {
    fn handle_destroy(&mut self, slf: &Rc<WlSurface>) {
        if self.0.is_host(slf) {
            self.0.with(Arrangement::host_gone);
            *self.0.host.borrow_mut() = None;
        }
        slf.send_destroy();
    }

    fn handle_attach(
        &mut self,
        slf: &Rc<WlSurface>,
        buffer: Option<&Rc<WlBuffer>>,
        x: i32,
        y: i32,
    ) {
        if self.0.is_host(slf) {
            self.0.arrangement.borrow_mut().host_attached();
        }
        slf.send_attach(buffer, x, y);
    }

    fn handle_commit(&mut self, slf: &Rc<WlSurface>) {
        slf.send_commit();
        if self.0.is_host(slf) {
            self.0.arrangement.borrow_mut().host_committed();
        }
    }

    fn handle_set_opaque_region(&mut self, slf: &Rc<WlSurface>, region: Option<&Rc<WlRegion>>) {
        // A part called opaque is one a compositor need not draw the picture
        // under, and the window is see-through wherever the picture shows.
        let region = if self.0.is_host(slf) { None } else { region };
        slf.send_set_opaque_region(region);
    }
}

struct HostBase(Rc<Scene>);

impl XdgWmBaseHandler for HostBase {
    fn handle_get_xdg_surface(
        &mut self,
        slf: &Rc<XdgWmBase>,
        id: &Rc<XdgSurface>,
        surface: &Rc<WlSurface>,
    ) {
        slf.send_get_xdg_surface(id, surface);
        id.set_handler(HostXdgSurface {
            scene: self.0.clone(),
            surface: surface.clone(),
        });
    }
}

struct HostXdgSurface {
    scene: Rc<Scene>,
    surface: Rc<WlSurface>,
}

impl XdgSurfaceHandler for HostXdgSurface {
    fn handle_ack_configure(&mut self, slf: &Rc<XdgSurface>, serial: u32) {
        if self.scene.is_host(&self.surface) {
            self.scene.arrangement.borrow_mut().host_took_a_size();
        }
        slf.send_ack_configure(serial);
    }

    fn handle_get_toplevel(&mut self, slf: &Rc<XdgSurface>, id: &Rc<XdgToplevel>) {
        slf.send_get_toplevel(id);
        // The first window is the Host's one; a dialog after it is only a window.
        if self.scene.host.borrow().is_none() {
            *self.scene.host.borrow_mut() = Some(self.surface.clone());
            self.scene.with(Arrangement::host_appeared);
        }
    }
}

// --- mpv's side: its window ends here -------------------------------------------

struct PlayerBase(Rc<Scene>);

impl XdgWmBaseHandler for PlayerBase {
    fn handle_destroy(&mut self, slf: &Rc<XdgWmBase>) {
        slf.delete_id();
    }

    fn handle_get_xdg_surface(
        &mut self,
        _slf: &Rc<XdgWmBase>,
        id: &Rc<XdgSurface>,
        surface: &Rc<WlSurface>,
    ) {
        id.set_forward_to_server(false);
        id.set_handler(PlayerXdgSurface {
            scene: self.0.clone(),
            surface: surface.clone(),
        });
    }
}

struct PlayerXdgSurface {
    scene: Rc<Scene>,
    surface: Rc<WlSurface>,
}

impl XdgSurfaceHandler for PlayerXdgSurface {
    fn handle_destroy(&mut self, slf: &Rc<XdgSurface>) {
        slf.delete_id();
    }

    fn handle_get_toplevel(&mut self, slf: &Rc<XdgSurface>, id: &Rc<XdgToplevel>) {
        id.set_forward_to_server(false);
        id.set_handler(PlayerToplevel(self.scene.clone()));
        self.surface.set_handler(PlayerSurface {
            scene: self.scene.clone(),
            toplevel: id.clone(),
        });

        self.scene.window_gone();
        *self.scene.window.borrow_mut() = Some(PlayerWindow {
            surface: self.surface.clone(),
            xdg_surface: slf.clone(),
            toplevel: id.clone(),
        });
        self.scene.with(Arrangement::picture_appeared);
    }
}

struct PlayerSurface {
    scene: Rc<Scene>,
    toplevel: Rc<XdgToplevel>,
}

impl WlSurfaceHandler for PlayerSurface {
    fn handle_attach(
        &mut self,
        slf: &Rc<WlSurface>,
        buffer: Option<&Rc<WlBuffer>>,
        x: i32,
        y: i32,
    ) {
        if buffer.is_some() && self.scene.is_window(&self.toplevel) {
            self.scene.arrangement.borrow_mut().picture_attached();
        }
        slf.send_attach(buffer, x, y);
    }

    fn handle_commit(&mut self, slf: &Rc<WlSurface>) {
        slf.send_commit();
        if self.scene.is_window(&self.toplevel) {
            self.scene.with(Arrangement::picture_committed);
        }
    }
}

struct PlayerToplevel(Rc<Scene>);

impl PlayerToplevel {
    fn asked(&self, slf: &Rc<XdgToplevel>) {
        if self.0.is_window(slf) {
            self.0.with(Arrangement::picture_asked);
        }
    }
}

impl XdgToplevelHandler for PlayerToplevel {
    fn handle_destroy(&mut self, slf: &Rc<XdgToplevel>) {
        if self.0.is_window(slf) {
            self.0.window_gone();
        }
        slf.delete_id();
    }

    fn handle_set_maximized(&mut self, slf: &Rc<XdgToplevel>) {
        self.asked(slf);
    }

    fn handle_unset_maximized(&mut self, slf: &Rc<XdgToplevel>) {
        self.asked(slf);
    }

    fn handle_set_fullscreen(&mut self, slf: &Rc<XdgToplevel>, _output: Option<&Rc<WlOutput>>) {
        self.asked(slf);
    }

    fn handle_unset_fullscreen(&mut self, slf: &Rc<XdgToplevel>) {
        self.asked(slf);
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;

    use super::*;

    #[test]
    fn a_compositor_that_is_not_there_is_an_answer_and_leaves_nothing_behind() {
        let runtime = tempfile::tempdir().unwrap();
        let nowhere = runtime.path().join("no-compositor");

        let started = start(nowhere.to_str().unwrap(), runtime.path(), |_| {});

        assert!(matches!(started, Err(EmbedError::Compositor(_))));
        assert_eq!(std::fs::read_dir(runtime.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_compositor_that_never_answers_does_not_hold_the_host_up() {
        let runtime = tempfile::tempdir().unwrap();
        let silent = runtime.path().join("silent");
        let _listening = UnixListener::bind(&silent).unwrap();

        let started = start(silent.to_str().unwrap(), runtime.path(), |_| {});

        assert!(matches!(started, Err(EmbedError::Compositor(_))));
    }

    #[test]
    fn gtks_connection_is_still_open_when_the_host_is_told_the_proxy_stopped() {
        let runtime = tempfile::tempdir().unwrap();
        let upstream = runtime.path().join("compositor");
        let listener = UnixListener::bind(&upstream).unwrap();
        let compositor = thread::spawn(move || compositor_that_leaves(listener));

        let (tell, told) = mpsc::channel();
        let (lend, lent) = mpsc::channel::<UnixStream>();
        let started = start(upstream.to_str().unwrap(), runtime.path(), move |_| {
            let mut gtk = lent.recv().unwrap();
            gtk.set_nonblocking(true).unwrap();
            let mut heard = [0; 256];
            let closed = loop {
                match gtk.read(&mut heard) {
                    Ok(0) => break true,
                    Ok(_) => {}
                    Err(error) => break error.kind() != io::ErrorKind::WouldBlock,
                }
            };
            tell.send(closed).unwrap();
        })
        .unwrap_or_else(|error| panic!("{error}"));

        let directory = started.host_display().parent().unwrap().to_owned();
        let mut gtk = UnixStream::connect(started.host_display()).unwrap();
        gtk.write_all(&message(1, 0, &[2])).unwrap();
        lend.send(gtk.try_clone().unwrap()).unwrap();

        let closed = told.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!closed, "GTK would have ended the process by now");
        assert!(!directory.exists(), "nobody answers those doors any more");
        compositor.join().unwrap();
    }

    /// Says it has layers, answers the proxy's own `sync`, and goes away at the
    /// next one, which is GTK's.
    fn compositor_that_leaves(listener: UnixListener) {
        const LAYERS: &[u8] = b"wl_subcompositor\0\0\0\0";
        const DISPLAY: u32 = 1;
        let (mut proxy, _) = listener.accept().unwrap();
        let mut answered = false;
        loop {
            let mut header = [0; 8];
            proxy.read_exact(&mut header).unwrap();
            let [object, rest] =
                [0, 4].map(|at| u32::from_ne_bytes(header[at..at + 4].try_into().unwrap()));
            let mut body = vec![0; (rest >> 16) as usize - header.len()];
            proxy.read_exact(&mut body).unwrap();
            if object != DISPLAY {
                continue;
            }
            let id = u32::from_ne_bytes(body[..4].try_into().unwrap());
            match rest & 0xffff {
                0 if answered => return,
                0 => {
                    proxy.write_all(&message(id, 0, &[0])).unwrap();
                    answered = true;
                }
                _ => {
                    let mut global = vec![1, 17];
                    global.extend(
                        LAYERS
                            .chunks(4)
                            .map(|word| u32::from_ne_bytes(word.try_into().unwrap())),
                    );
                    global.push(1);
                    proxy.write_all(&message(id, 0, &global)).unwrap();
                }
            }
        }
    }

    /// A message as the wire has it: whose, which, how long, and its words.
    fn message(object: u32, opcode: u16, words: &[u32]) -> Vec<u8> {
        let length = 8 + 4 * u32::try_from(words.len()).unwrap();
        let mut bytes = object.to_ne_bytes().to_vec();
        bytes.extend((length << 16 | u32::from(opcode)).to_ne_bytes());
        bytes.extend(words.iter().flat_map(|word| word.to_ne_bytes()));
        bytes
    }
}
