//! The mouse on the view, as a browser tells it, while the controls are
//! lent: the primary button let go still clicks where it is, and moved past
//! [`client::TAP_PX`] drags and never clicks. A browser says one
//! `pointerdown` for the first button of a chord and one `pointerup` for
//! the last, and the buttons between as moves: the press is over as soon as
//! any event says the primary is no longer held, and only its own up, still,
//! clicks. The wheel counts as lines on one scale with the desktop's.

use client::{Tap, WHEEL_PT_A_LINE};

/// The primary button's bit among a pointer event's `buttons`.
const PRIMARY_HELD: u16 = 1;

/// A wheel event's `deltaMode`: how it measures its turn.
const DELTA_LINE: u32 = 1;
const DELTA_PAGE: u32 = 2;

/// The primary button gone down on the view, while it is down.
#[derive(Default)]
pub(crate) struct Primary(Option<Tap>);

impl Primary {
    /// Gone down at `at`, CSS pixels from the page's top left.
    pub(crate) fn down(&mut self, at: [f64; 2]) {
        self.0 = Some(Tap::new(Some(at)));
    }

    /// The pointer moved to `at` with `buttons` held: how far the press
    /// drags, CSS pixels. Let go within a chord, the press is over, and
    /// clicks nothing.
    pub(crate) fn moved(&mut self, at: [f64; 2], buttons: u16) -> [f64; 2] {
        if buttons & PRIMARY_HELD == 0 {
            self.0 = None;
        }
        self.0.as_mut().map_or([0.0; 2], |press| press.to(at))
    }

    /// The pointer let go, the primary button or another, or taken back by
    /// the browser: whether it clicks. Whichever it was, no button is held.
    pub(crate) fn up(&mut self, primary: bool, cancel: bool) -> bool {
        let press = self.0.take();
        primary && !cancel && press.is_some_and(|press| !press.dragging())
    }
}

/// The lines of zoom a wheel event turns, positive in: `delta` its
/// `deltaY`, measured as its `mode` says, in a view `page_pt` CSS pixels
/// tall.
pub(crate) fn wheel_lines(delta: f64, mode: u32, page_pt: f64) -> f32 {
    let lines = match mode {
        DELTA_LINE => delta,
        DELTA_PAGE => delta * page_pt / WHEEL_PT_A_LINE,
        _ => delta / WHEEL_PT_A_LINE,
    };
    -lines as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn let_go_still_it_clicks_and_moved_it_drags_and_never_clicks() {
        let mut primary = Primary::default();
        primary.down([100.0, 100.0]);
        assert_eq!(primary.moved([102.0, 101.0], 1), [0.0; 2]);
        assert!(primary.up(true, false));
        primary.down([100.0, 100.0]);
        assert_eq!(primary.moved([110.0, 100.0], 1), [10.0, 0.0]);
        assert!(!primary.up(true, false));
    }

    #[test]
    fn the_primary_let_go_within_a_chord_drags_no_more_and_clicks_nothing() {
        let mut primary = Primary::default();
        // Held, the secondary pressed beside it, then the primary let go:
        // moves, each, with the buttons they leave held.
        primary.down([100.0, 100.0]);
        assert_eq!(primary.moved([120.0, 100.0], 1 | 2), [20.0, 0.0]);
        assert_eq!(primary.moved([120.0, 100.0], 2), [0.0; 2]);
        // The secondary's up ends it; a hover after drags nothing.
        assert!(!primary.up(false, false));
        assert_eq!(primary.moved([200.0, 100.0], 0), [0.0; 2]);
    }

    #[test]
    fn taken_back_or_hovered_with_no_button_the_press_is_over() {
        let mut primary = Primary::default();
        primary.down([100.0, 100.0]);
        assert!(!primary.up(false, true), "taken back, it clicks nothing");
        assert_eq!(primary.moved([150.0, 100.0], 0), [0.0; 2]);
        // An up the page never heard: the next move says no button is held.
        primary.down([100.0, 100.0]);
        assert_eq!(primary.moved([150.0, 100.0], 0), [0.0; 2]);
        assert_eq!(primary.moved([200.0, 100.0], 0), [0.0; 2]);
        assert!(!primary.up(true, false));
    }

    #[test]
    fn a_wheel_turns_a_line_for_a_notch_whatever_it_measures_in() {
        assert_eq!(wheel_lines(100.0, 0, 800.0), -1.0);
        assert_eq!(wheel_lines(-3.0, DELTA_LINE, 800.0), 3.0);
        assert_eq!(wheel_lines(1.0, DELTA_PAGE, 800.0), -8.0);
    }
}
