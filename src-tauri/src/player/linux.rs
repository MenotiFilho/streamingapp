//! The Linux half of putting the picture in the Host's window.
//!
//! On Wayland mpv's window is made a layer below the Host's by the proxy in
//! [`host_wayland`] (ADR-0046). What that needs of the shell is here: GTK's
//! connection opened through the proxy before Tauri opens one itself, mpv's
//! door left in the environment for mpv to find, and the webview's rectangle
//! told each time GTK lays the window out.
//!
//! Where any of it is not to be had — X11, a compositor without layers, a person
//! who said no — mpv opens a window of its own, and the Host says so.
//!
//! `unsafe` is allowed here for one call with no safe wrapper, `setlocale`.

#![allow(unsafe_code)]

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use gtk::prelude::*;
use host_wayland::{choosing, Embedding, Rect};
use tauri::WebviewWindow;

const DISPLAY: &str = "WAYLAND_DISPLAY";

/// Open GTK's connection, through the proxy where there can be one.
///
/// Called once, first thing in `main`: it changes the environment, which is only
/// sound while nothing else is reading it, and GTK connects once per process.
pub fn prepare() -> Option<Embedding> {
    let embedding = embed();
    if let Some(embedding) = &embedding {
        std::env::set_var(DISPLAY, embedding.host_display());
    }

    let opened = gtk::init();

    // mpv reads this each time it makes a window, so it stays. What the Host
    // starts inherits it too, and the proxy lets a stranger pass as it is.
    if let Some(embedding) = &embedding {
        std::env::set_var(DISPLAY, embedding.player_display());
    }
    if let Err(error) = opened {
        // Tauri asks again and reports it in its own words.
        eprintln!("GTK could not open a display: {error}");
        return None;
    }
    numbers_with_a_point();
    embedding
}

fn embed() -> Option<Embedding> {
    let upstream = choosing::upstream(|name| std::env::var(name).ok())?;
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);

    let original = upstream.clone();
    let started = host_wayland::start(&upstream, &runtime, move |reason| {
        start_again(&original, &reason)
    });
    match started {
        Ok(embedding) => Some(embedding),
        Err(error) => {
            // The log is not open yet, and opening it needs the app.
            eprintln!("the picture cannot go inside the window: {error}");
            None
        }
    }
}

/// libmpv answers nothing at all — a null handle, "mpv could not be started" —
/// where the C library writes numbers with a comma, and `gtk_init` has just
/// given it the person's locale. Only numbers go back: the language stays.
fn numbers_with_a_point() {
    // SAFETY: a valid NUL-terminated name, and no other thread of the Host's
    // reads the locale yet: the proxy's, if it runs, formats nothing with it.
    unsafe {
        libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
    }
}

/// Become a Host whose picture is in mpv's own window.
///
/// The proxy's end is the end of GTK's connection too, and GTK ends a process
/// whose connection is gone. Starting again costs the person their screen and
/// keeps them the app; the place in the Stream is in the store. Once only: the
/// Host that starts has no proxy to fail.
fn start_again(upstream: &str, reason: &str) {
    tracing::error!(
        reason,
        "the Wayland proxy stopped; starting again with the picture in mpv's own window"
    );
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let error = Command::new(executable)
        .args(std::env::args_os().skip(1))
        .env(DISPLAY, upstream)
        .env(choosing::OWN_WINDOW, "1")
        .exec();
    tracing::error!(%error, "and could not be started again");
}

/// Tell the proxy where the webview is, now and each time it is laid out.
pub fn follow(window: &WebviewWindow, embedding: &Embedding) -> tauri::Result<()> {
    let toplevel = window.gtk_window()?;
    let webview = window.default_vbox()?;
    let layout = embedding.layout();

    let tell = move |webview: &gtk::Box| {
        // Where the window draws its own title bar, the webview starts below it.
        if let Some((x, y)) = webview.translate_coordinates(&toplevel, 0, 0) {
            let size = webview.allocation();
            layout(Rect {
                x,
                y,
                width: size.width(),
                height: size.height(),
            });
        }
    };
    tell(&webview);
    webview.connect_size_allocate(move |webview, _| tell(webview));
    Ok(())
}
