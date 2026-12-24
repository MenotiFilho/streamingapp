//! What to ask of the compositor, and when.
//!
//! Three things happen in no fixed order — the Host's window appears, mpv's
//! appears, the interface says what rectangle the picture has — and the
//! protocol punishes an answer given too early by closing the connection, the
//! Host's window with it. So the order is decided here, where it is tested, and
//! `proxy` only carries the steps out.

/// Where the picture goes, in the Host's surface's own logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    /// GTK gives a widget it has not laid out yet a one-pixel allocation, which
    /// is not a size to give anyone.
    fn is_laid_out(self) -> bool {
        self.width > 1 && self.height > 1
    }
}

/// The size mpv is told while the interface has not said one.
const PROVISIONAL: (i32, i32) = (1280, 720);

/// One thing to ask of the compositor, or to tell mpv.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Make mpv's surface a layer of the Host's, below it.
    Embed,
    /// Put that layer here.
    Place { x: i32, y: i32 },
    /// Tell mpv what size its window is.
    Configure { width: i32, height: i32 },
    /// Commit the Host's surface: a layer's place takes effect only then.
    CommitHost,
    /// mpv's surface is a layer no more.
    Release,
}

#[derive(Debug, Default)]
struct Picture {
    /// mpv made its first commit, the one that says it is ready to be told a
    /// size. Telling it one earlier is a protocol error.
    ready: bool,
    /// mpv put a buffer on its surface, which its next commit shows.
    attached: bool,
    /// mpv showed its first frame. No layer is made before it: a compositor says
    /// which screen a layer is on as soon as there is one, and mpv 0.42, told
    /// that before it has set itself up, never works out its scale. It divides
    /// by zero, asks for a 0x0 picture, and the connection is closed on it. A
    /// real window is on no screen until it has shown something.
    drawn: bool,
    embedded: bool,
    size: Option<(i32, i32)>,
}

/// What is known of the two windows, and what follows from it.
#[derive(Debug, Default)]
pub struct Arrangement {
    host: bool,
    /// The Host has said something its next commit completes: a frame, or that
    /// it takes a new size. That commit is its own to make, and carries the
    /// layer's place along. One made for it would say it took the size with the
    /// old frame still up, and KWin then puts a maximized window off the screen.
    host_drawing: bool,
    rect: Option<Rect>,
    picture: Option<Picture>,
}

impl Arrangement {
    pub fn host_appeared(&mut self) -> Vec<Step> {
        self.host = true;
        self.host_drawing = false;
        self.arrange()
    }

    /// The Host's surface is going: the layer goes first, and is made again
    /// should another surface take its place.
    pub fn host_gone(&mut self) -> Vec<Step> {
        self.host = false;
        match self.picture.as_mut() {
            Some(picture) if picture.embedded => {
                picture.embedded = false;
                vec![Step::Release]
            }
            _ => Vec::new(),
        }
    }

    pub fn host_attached(&mut self) {
        self.host_drawing = true;
    }

    pub fn host_took_a_size(&mut self) {
        self.host_drawing = true;
    }

    pub fn host_committed(&mut self) {
        self.host_drawing = false;
    }

    pub fn laid_out(&mut self, rect: Rect) -> Vec<Step> {
        if !rect.is_laid_out() || self.rect == Some(rect) {
            return Vec::new();
        }
        self.rect = Some(rect);
        self.arrange()
    }

    pub fn picture_appeared(&mut self) -> Vec<Step> {
        self.picture = Some(Picture::default());
        self.arrange()
    }

    pub fn picture_attached(&mut self) {
        if let Some(picture) = self.picture.as_mut() {
            picture.attached = true;
        }
    }

    pub fn picture_committed(&mut self) -> Vec<Step> {
        let Some(picture) = self.picture.as_mut() else {
            return Vec::new();
        };
        if picture.ready && (picture.drawn || !picture.attached) {
            return Vec::new();
        }
        picture.ready = true;
        picture.drawn = picture.attached;
        self.arrange()
    }

    /// mpv asked to be maximized, fullscreen or neither. A compositor answers
    /// with a size, and mpv keeps to the video's own until one does.
    pub fn picture_asked(&mut self) -> Vec<Step> {
        if let Some(picture) = self.picture.as_mut() {
            picture.size = None;
        }
        self.arrange()
    }

    pub fn picture_gone(&mut self) -> Vec<Step> {
        match self.picture.take() {
            Some(picture) if picture.embedded => vec![Step::Release],
            _ => Vec::new(),
        }
    }

    fn arrange(&mut self) -> Vec<Step> {
        let Some(picture) = self.picture.as_mut() else {
            return Vec::new();
        };

        // Never made to wait for the Host's window. mpv does nothing else until
        // it has a size, and the Host's main thread, which is what lays that
        // window out, may be waiting for mpv.
        let size = self
            .rect
            .map_or(PROVISIONAL, |rect| (rect.width, rect.height));
        let configure = (picture.ready && picture.size != Some(size)).then(|| {
            picture.size = Some(size);
            Step::Configure {
                width: size.0,
                height: size.1,
            }
        });

        let (true, true, Some(rect)) = (picture.drawn, self.host, self.rect) else {
            return configure.into_iter().collect();
        };
        let mut steps = Vec::new();
        if !picture.embedded {
            picture.embedded = true;
            steps.push(Step::Embed);
        }
        steps.push(Step::Place {
            x: rect.x,
            y: rect.y,
        });
        steps.extend(configure);
        if !self.host_drawing {
            steps.push(Step::CommitHost);
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect {
        x: 0,
        y: 30,
        width: 1100,
        height: 720,
    };
    const PLACE: Step = Step::Place { x: 0, y: 30 };
    const CONFIGURE: Step = Step::Configure {
        width: 1100,
        height: 720,
    };

    /// A Host with its picture behind it, settled.
    fn settled() -> Arrangement {
        let mut arrangement = Arrangement::default();
        arrangement.host_appeared();
        arrangement.laid_out(RECT);
        arrangement.picture_appeared();
        arrangement.picture_committed();
        draw(&mut arrangement);
        arrangement
    }

    /// mpv puts a frame up.
    fn draw(arrangement: &mut Arrangement) -> Vec<Step> {
        arrangement.picture_attached();
        arrangement.picture_committed()
    }

    #[test]
    fn there_is_no_layer_until_both_windows_and_the_rectangle_are_known() {
        let mut arrangement = Arrangement::default();

        assert_eq!(arrangement.picture_appeared(), []);
        arrangement.picture_committed();
        assert_eq!(draw(&mut arrangement), []);
        assert_eq!(arrangement.host_appeared(), []);
        assert_eq!(
            arrangement.laid_out(RECT),
            [Step::Embed, PLACE, CONFIGURE, Step::CommitHost]
        );
    }

    #[test]
    fn a_window_laid_out_before_mpv_draws_waits_for_the_frame_to_make_the_layer() {
        let mut arrangement = Arrangement::default();
        arrangement.host_appeared();
        arrangement.laid_out(RECT);

        assert_eq!(arrangement.picture_appeared(), []);
        assert_eq!(
            arrangement.picture_committed(),
            [CONFIGURE],
            "the size at once, and no layer: mpv divides by a scale it does not have yet \
             when it hears of a screen before it has drawn"
        );
        assert_eq!(
            draw(&mut arrangement),
            [Step::Embed, PLACE, Step::CommitHost]
        );
        assert_eq!(draw(&mut arrangement), [], "and only the first");
    }

    #[test]
    fn a_window_laid_out_while_mpv_prepares_its_first_frame_waits_for_it_too() {
        let mut arrangement = Arrangement::default();
        arrangement.host_appeared();
        arrangement.picture_appeared();
        arrangement.picture_committed();

        assert_eq!(arrangement.laid_out(RECT), [CONFIGURE]);
        assert!(draw(&mut arrangement).contains(&Step::Embed));
    }

    #[test]
    fn mpv_is_told_a_size_before_the_hosts_window_is_there() {
        let mut arrangement = Arrangement::default();
        arrangement.picture_appeared();

        assert_eq!(
            arrangement.picture_committed(),
            [Step::Configure {
                width: 1280,
                height: 720
            }],
            "the Host's main thread may be waiting for mpv, and it is what shows the window"
        );

        draw(&mut arrangement);
        arrangement.host_appeared();
        assert_eq!(
            arrangement.laid_out(RECT),
            [Step::Embed, PLACE, CONFIGURE, Step::CommitHost],
            "and then the real one"
        );
    }

    #[test]
    fn mpv_is_told_a_size_only_after_its_first_commit() {
        let mut arrangement = Arrangement::default();
        arrangement.host_appeared();
        arrangement.laid_out(RECT);

        assert!(!arrangement.picture_appeared().contains(&CONFIGURE));
        assert!(arrangement.picture_committed().contains(&CONFIGURE));
        assert_eq!(arrangement.picture_committed(), [], "and only the first");
    }

    #[test]
    fn a_resize_moves_the_layer_and_tells_mpv_the_size() {
        let mut arrangement = settled();

        assert_eq!(
            arrangement.laid_out(Rect {
                width: 2560,
                ..RECT
            }),
            [
                PLACE,
                Step::Configure {
                    width: 2560,
                    height: 720
                },
                Step::CommitHost
            ]
        );
    }

    #[test]
    fn a_move_alone_tells_mpv_nothing() {
        let mut arrangement = settled();

        assert_eq!(
            arrangement.laid_out(Rect { y: 0, ..RECT }),
            [Step::Place { x: 0, y: 0 }, Step::CommitHost]
        );
    }

    #[test]
    fn a_layout_that_changes_nothing_asks_nothing() {
        assert_eq!(settled().laid_out(RECT), []);
    }

    #[test]
    fn a_widget_not_laid_out_yet_is_not_a_rectangle() {
        let unplaced = Rect {
            x: -1,
            y: -1,
            width: 1,
            height: 1,
        };

        assert_eq!(settled().laid_out(unplaced), []);
    }

    #[test]
    fn a_state_mpv_asks_for_is_answered_with_the_size_it_has() {
        assert!(settled().picture_asked().contains(&CONFIGURE));
    }

    #[test]
    fn a_frame_the_host_is_drawing_is_never_committed_for_it() {
        let mut arrangement = settled();

        arrangement.host_attached();
        assert!(!arrangement.picture_asked().contains(&Step::CommitHost));

        arrangement.host_committed();
        assert!(arrangement.picture_asked().contains(&Step::CommitHost));
    }

    #[test]
    fn a_size_the_host_took_is_never_committed_before_its_frame() {
        let mut arrangement = settled();
        let maximized = Rect {
            width: 2560,
            ..RECT
        };

        arrangement.host_took_a_size();
        let steps = arrangement.laid_out(maximized);

        assert!(steps.contains(&PLACE));
        assert!(!steps.contains(&Step::CommitHost));
    }

    #[test]
    fn mpv_can_make_its_window_again() {
        let mut arrangement = settled();

        assert_eq!(arrangement.picture_gone(), [Step::Release]);
        arrangement.picture_appeared();
        assert!(arrangement.picture_committed().contains(&CONFIGURE));
        assert!(draw(&mut arrangement).contains(&Step::Embed));
    }

    #[test]
    fn the_layer_leaves_before_the_hosts_surface_and_returns_to_the_next() {
        let mut arrangement = settled();

        assert_eq!(arrangement.host_gone(), [Step::Release]);
        assert_eq!(arrangement.picture_gone(), [], "it was released already");

        let mut arrangement = settled();
        arrangement.host_gone();
        assert!(arrangement.host_appeared().contains(&Step::Embed));
    }
}
