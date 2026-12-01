//! Fingers on the canvas, as a phone is held: a finger put down on the left
//! half opens a stick where it lands and walks, one on the right looks, and
//! a second one beside it pinches the eye nearer or farther. While the
//! holder of the controls reads the pointer, a finger that lands on the
//! part of the view left clear is its: one drags, two pinch about their
//! middle. A finger that lifts where it went down, alone, taps: a click
//! there. What they come to reaches the client through [`Input`], as a
//! key's does: the client never knows a finger from a key.
//!
//! Plain logic over CSS pixels from the canvas's top left, so it is built
//! and tested on every target; the listeners in `web` feed it.

use client::Input;

/// How far a stick reaches, in CSS pixels: pulled past it, its centre
/// follows the finger, so the way back is never longer than the reach.
const REACH_PX: f32 = 48.0;
/// How far a finger moves before it drags, in CSS pixels, as phones tell a
/// drag from a tap: within it a finger lifted taps, its stick does not
/// walk and the eye does not turn, so a tap's tremble moves nothing.
const SLOP_PX: f32 = 8.0;
/// How much faster a finger dragged looks than a mouse moved as far: a
/// thumb across half a phone turns the eye about a right angle.
const LOOK_GAIN: f32 = 3.0;

/// The fingers on the canvas, by pointer id.
#[derive(Default, Debug)]
pub(crate) struct Fingers {
    stick: Option<Stick>,
    /// The finger that looks.
    look: Option<Finger>,
    /// A second finger beside the one that looks: the two pinch, and
    /// neither looks while they do.
    pinch: Option<Finger>,
    /// The fingers on the part of the view a holder reads the pointer on.
    view: Option<View>,
    /// The stick woke, moved or went since the page last heard of it.
    moved: bool,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: i32,
    at: [f32; 2],
    /// Where it went down, while it has stayed within [`SLOP_PX`] of it
    /// and pinched nothing: lifted alone, it taps there; it looks once it
    /// leaves.
    still: Option<[f32; 2]>,
    /// No other finger has touched the canvas while it is down.
    alone: bool,
}

/// One or two fingers on the part of the view the holder of the controls
/// reads the pointer on, and the canvas's size, CSS pixels: one drags once
/// past the slop, two pinch about their middle and drag it. The pointer is
/// the finger, or the middle, while they are down.
#[derive(Clone, Copy, Debug)]
struct View {
    size: [f32; 2],
    one: Finger,
    two: Option<Finger>,
}

impl View {
    fn has(&self, id: i32) -> bool {
        self.one.id == id || self.two.is_some_and(|two| two.id == id)
    }

    /// Where its fingers point: the one, or the two's middle.
    fn at(&self) -> [f32; 2] {
        match self.two {
            Some(two) => mid(self.one.at, two.at),
            None => self.one.at,
        }
    }

    /// How far apart its two fingers are; none with one.
    fn apart(&self) -> Option<f32> {
        self.two.map(|two| len(sub(self.one.at, two.at)))
    }

    /// `at` as fractions of the view.
    fn fraction(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x / self.size[0].max(1.0), y / self.size[1].max(1.0)]
    }
}

#[derive(Clone, Copy, Debug)]
struct Stick {
    id: i32,
    center: [f32; 2],
    at: [f32; 2],
    /// The finger has moved past [`SLOP_PX`]: the stick walks and is drawn.
    awake: bool,
    /// No other finger has touched the canvas while it is down.
    alone: bool,
}

impl Stick {
    /// `[right, forward]`, no longer than one.
    fn points(&self) -> [f32; 2] {
        let [dx, dy] = sub(self.at, self.center);
        [dx / REACH_PX, -dy / REACH_PX]
    }

    /// Drags the centre after a finger gone past the reach.
    fn follow(&mut self) {
        let away = sub(self.at, self.center);
        let length = len(away);
        if length > REACH_PX {
            let back = REACH_PX / length;
            self.center = [self.at[0] - away[0] * back, self.at[1] - away[1] * back];
        }
    }
}

impl Fingers {
    /// A finger goes down at `at` on a canvas `size` pixels wide and tall,
    /// with `viewed` the part of it the holder of the controls reads the
    /// pointer on, while one does. A finger that lands there is the view's,
    /// and a second one while the first is down pinches with it. Else the
    /// first on the left half holds the stick; any other looks, and a
    /// second one that does pinches. Says whether the finger is held: a
    /// third that would only look is left alone.
    pub fn down(
        &mut self,
        id: i32,
        at: [f32; 2],
        size: [f32; 2],
        viewed: Option<[f32; 4]>,
    ) -> bool {
        // Two fingers on the canvas at once, neither taps: a tap is a finger
        // alone, never a thumb lifted while the other walks or looks.
        let alone = self.stick.is_none()
            && self.look.is_none()
            && self.pinch.is_none()
            && self.view.is_none();
        if let Some(stick) = self.stick.as_mut() {
            stick.alone = false;
        }
        if let Some(look) = self.look.as_mut() {
            look.alone = false;
        }
        if let Some(view) = self.view.as_mut() {
            view.one.alone = false;
        }
        let finger = Finger {
            id,
            at,
            still: Some(at),
            alone,
        };
        let on_view = viewed.is_some_and(|[left, top, right, bottom]| {
            (left..=right).contains(&at[0]) && (top..=bottom).contains(&at[1])
        });
        match self.view.as_mut() {
            Some(view) if on_view && view.two.is_none() => {
                view.one.still = None;
                view.two = Some(Finger {
                    still: None,
                    ..finger
                });
                return true;
            }
            Some(_) if on_view => return false,
            None if on_view => {
                self.view = Some(View {
                    size,
                    one: finger,
                    two: None,
                });
                return true;
            }
            _ => {}
        }
        if self.stick.is_none() && at[0] < size[0] / 2.0 {
            self.stick = Some(Stick {
                id,
                center: at,
                at,
                awake: false,
                alone,
            });
        } else if self.look.is_none() {
            self.look = Some(finger);
        } else if self.pinch.is_none() {
            // Two fingers pinch, and neither looks while they do.
            self.pinch = Some(Finger {
                still: None,
                ..finger
            });
            if let Some(look) = self.look.as_mut() {
                look.still = None;
            }
        } else {
            return false;
        }
        true
    }

    /// A finger moves to `at`. Says whether it is one of these.
    pub fn moved(&mut self, id: i32, at: [f32; 2], input: &mut Input) -> bool {
        if let Some(view) = self.view.as_mut().filter(|view| view.has(id)) {
            let (from, apart) = (view.at(), view.apart());
            match view.two.as_mut() {
                Some(two) if two.id == id => two.at = at,
                // One finger drags once past the slop, from where it went
                // down, so what it holds stays under it.
                None => {
                    let one = &mut view.one;
                    one.still = one.still.filter(|&down| len(sub(at, down)) <= SLOP_PX);
                    if one.still.is_some() {
                        return true;
                    }
                    one.at = at;
                }
                Some(_) => view.one.at = at,
            }
            let to = view.at();
            if let (Some(before), Some(after)) = (apart, view.apart())
                && before > 0.0
            {
                input.zoom_by(after / before);
            }
            let [dx, dy] = view.fraction(sub(to, from));
            input.drag = [input.drag[0] + dx, input.drag[1] + dy];
            input.pointer = Some(view.fraction(to));
            return true;
        }
        if let Some(stick) = self.stick.as_mut().filter(|stick| stick.id == id) {
            stick.at = at;
            stick.awake |= len(sub(at, stick.center)) > SLOP_PX;
            if stick.awake {
                stick.follow();
                input.stick = stick.points();
                self.moved = true;
            }
            return true;
        }
        match (self.look.as_mut(), self.pinch.as_mut()) {
            (Some(look), Some(pinch)) if look.id == id || pinch.id == id => {
                let before = len(sub(look.at, pinch.at));
                if look.id == id {
                    look.at = at;
                } else {
                    pinch.at = at;
                }
                let after = len(sub(look.at, pinch.at));
                if before > 0.0 {
                    input.zoom_by(after / before);
                }
                true
            }
            (Some(look), None) if look.id == id => {
                look.still = look.still.filter(|&from| len(sub(at, from)) <= SLOP_PX);
                if look.still.is_none() {
                    let [dx, dy] = sub(at, look.at);
                    input.look[0] += dx * LOOK_GAIN;
                    input.look[1] += dy * LOOK_GAIN;
                }
                look.at = at;
                true
            }
            _ => false,
        }
    }

    /// A finger lifts from a canvas `lifted` pixels wide and tall, or the
    /// browser takes it back, `None`. Says whether it was one of these.
    /// Lifted where it went down, alone, it taps there.
    pub fn up(&mut self, id: i32, lifted: Option<[f32; 2]>, input: &mut Input) -> bool {
        let tap = |at: [f32; 2], input: &mut Input| {
            if let Some([width, height]) = lifted {
                input.click([at[0] / width.max(1.0), at[1] / height.max(1.0)]);
            }
        };
        if let Some(mut view) = self.view.filter(|view| view.has(id)) {
            // The one left of two drags on from where it is; the last
            // lifted gives the pointer back, a tap where it was still.
            self.view = match view.two.take() {
                Some(two) if two.id == id => Some(view),
                Some(two) => Some(View { one: two, ..view }),
                None => None,
            };
            if self.view.is_none() {
                input.pointer = None;
                if let Some(at) = view.one.still.filter(|_| view.one.alone) {
                    tap(at, input);
                }
            }
        } else if let Some(stick) = self.stick.filter(|stick| stick.id == id) {
            self.moved |= stick.awake;
            self.stick = None;
            input.stick = [0.0; 2];
            if !stick.awake && stick.alone {
                tap(stick.center, input);
            }
        } else if let Some(look) = self.look.filter(|look| look.id == id) {
            // The one left of a pinch looks on from where it is.
            self.look = self.pinch.take();
            if let Some(at) = look.still.filter(|_| look.alone) {
                tap(at, input);
            }
        } else if self.pinch.is_some_and(|pinch| pinch.id == id) {
            self.pinch = None;
        } else {
            return false;
        }
        true
    }

    /// Lets every finger go, for when the page loses focus.
    pub fn release(&mut self, input: &mut Input) {
        self.moved |= self.stick.is_some_and(|stick| stick.awake);
        if self.view.is_some() {
            input.pointer = None;
        }
        *self = Fingers {
            moved: self.moved,
            ..Fingers::default()
        };
        input.stick = [0.0; 2];
    }

    /// The stick as the page draws it, `stick` in the shell's own words,
    /// when it changed since the last time this was asked: where its
    /// centre is, where the finger is and how far it reaches, or `null`
    /// while there is none awake.
    pub fn told(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.moved) {
            return None;
        }
        Some(match self.stick.filter(|stick| stick.awake) {
            Some(Stick { center, at, .. }) => format!(
                r#"{{"type":"stick","stick":{{"center":[{:.1},{:.1}],"at":[{:.1},{:.1}],"reach":{REACH_PX}}}}}"#,
                center[0], center[1], at[0], at[1]
            ),
            None => r#"{"type":"stick","stick":null}"#.to_owned(),
        })
    }
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn len([x, y]: [f32; 2]) -> f32 {
    (x * x + y * y).sqrt()
}

fn mid(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 400.0;
    const SIZE: [f32; 2] = [WIDTH, 800.0];

    #[test]
    fn a_stick_wakes_past_a_few_pixels_and_walks_where_it_points() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        assert!(fingers.down(1, [100.0, 600.0], SIZE, None));
        fingers.moved(1, [106.0, 600.0], &mut input);
        assert_eq!(input.stick, [0.0; 2]);
        assert_eq!(fingers.told(), None);
        // Up the screen is forward.
        fingers.moved(1, [100.0, 600.0 - REACH_PX / 2.0], &mut input);
        assert_eq!(input.stick, [0.0, 0.5]);
        assert!(!input.sprinting());
        assert!(
            fingers
                .told()
                .is_some_and(|said| said.contains(r#""center":[100.0,600.0]"#))
        );
        assert_eq!(fingers.told(), None);
        assert!(fingers.up(1, Some(SIZE), &mut input));
        assert_eq!(input.stick, [0.0; 2]);
        assert_eq!(
            fingers.told().as_deref(),
            Some(r#"{"type":"stick","stick":null}"#)
        );
    }

    #[test]
    fn a_stick_pulled_past_its_reach_drags_its_centre_and_runs() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [100.0, 600.0], SIZE, None);
        fingers.moved(1, [100.0 + 3.0 * REACH_PX, 600.0], &mut input);
        assert_eq!(input.stick, [1.0, 0.0]);
        assert!(input.sprinting());
        // Back by the reach is back at the centre, which followed.
        fingers.moved(1, [100.0 + 2.0 * REACH_PX, 600.0], &mut input);
        assert_eq!(input.stick, [0.0, 0.0]);
    }

    #[test]
    fn the_right_half_looks_and_two_fingers_there_pinch() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [300.0, 400.0], SIZE, None);
        fingers.moved(1, [310.0, 395.0], &mut input);
        assert_eq!(input.look, [10.0 * LOOK_GAIN, -5.0 * LOOK_GAIN]);
        // A second finger pinches with the first: spread twice as far, the
        // eye comes twice as near, and neither looks meanwhile.
        fingers.down(2, [310.0, 495.0], SIZE, None);
        input.look = [0.0; 2];
        fingers.moved(2, [310.0, 595.0], &mut input);
        assert_eq!(input.look, [0.0; 2]);
        let mut twice = Input::default();
        twice.zoom_by(2.0);
        assert!((input.zoom - twice.zoom).abs() < 1e-5);
        // The first lifts: the second looks on from where it is.
        fingers.up(1, Some(SIZE), &mut input);
        fingers.moved(2, [320.0, 595.0], &mut input);
        assert_eq!(input.look, [10.0 * LOOK_GAIN, 0.0]);
    }

    #[test]
    fn a_stick_held_leaves_the_left_half_to_look_and_a_third_finger_alone() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [50.0, 600.0], SIZE, None);
        assert!(fingers.down(2, [60.0, 300.0], SIZE, None));
        fingers.moved(2, [70.0, 300.0], &mut input);
        assert_eq!(input.look[0], 10.0 * LOOK_GAIN);
        assert!(fingers.down(3, [300.0, 300.0], SIZE, None));
        assert!(!fingers.down(4, [350.0, 300.0], SIZE, None));
        assert!(!fingers.moved(4, [360.0, 300.0], &mut input));
        assert!(!fingers.up(4, Some(SIZE), &mut input));
    }

    #[test]
    fn a_finger_lifted_where_it_went_down_alone_taps_there() {
        // On the look's half, and on the stick's before it wakes: trembled
        // within the slop, it neither looked nor walked.
        for at in [[300.0, 400.0], [100.0, 200.0]] {
            let (mut fingers, mut input) = (Fingers::default(), Input::default());
            fingers.down(1, at, SIZE, None);
            fingers.moved(1, [at[0] + 5.0, at[1] - 5.0], &mut input);
            assert_eq!((input.look, input.stick), ([0.0; 2], [0.0; 2]));
            assert!(fingers.up(1, Some(SIZE), &mut input));
            assert_eq!(input.clicked(), Some([at[0] / SIZE[0], at[1] / SIZE[1]]));
        }
        // Dragged away and back, it looked; two fingers pinched; taken
        // back by the browser, it lifted nowhere: no tap.
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [300.0, 400.0], SIZE, None);
        fingers.moved(1, [340.0, 400.0], &mut input);
        fingers.moved(1, [300.0, 400.0], &mut input);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.down(1, [300.0, 400.0], SIZE, None);
        fingers.down(2, [320.0, 500.0], SIZE, None);
        fingers.up(2, Some(SIZE), &mut input);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.down(1, [300.0, 400.0], SIZE, None);
        fingers.up(1, None, &mut input);
        assert_eq!(input.clicked(), None);
    }

    #[test]
    fn a_finger_lifted_while_another_is_down_taps_nothing() {
        // A stick held still while the other thumb looks, lifted: no tap.
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [100.0, 600.0], SIZE, None);
        fingers.down(2, [300.0, 400.0], SIZE, None);
        fingers.moved(2, [340.0, 400.0], &mut input);
        assert!(fingers.up(1, Some(SIZE), &mut input));
        assert_eq!(input.clicked(), None);
        // Nor the other way: the look's finger still, lifted after a stick
        // touched and went; then alone again, it taps.
        fingers.up(2, Some(SIZE), &mut input);
        fingers.down(2, [300.0, 400.0], SIZE, None);
        fingers.down(1, [100.0, 600.0], SIZE, None);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.up(2, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), None);
        fingers.down(2, [300.0, 400.0], SIZE, None);
        fingers.up(2, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), Some([300.0 / SIZE[0], 400.0 / SIZE[1]]));
    }

    /// The part of an upright phone a holder reads the pointer on: over a
    /// pad at its foot.
    const VIEWED: Option<[f32; 4]> = Some([0.0, 0.0, WIDTH, 500.0]);

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn on_the_view_one_finger_drags_past_the_slop_and_never_walks() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        // On the left half, where a stick would open: the view's.
        assert!(fingers.down(1, [100.0, 300.0], SIZE, VIEWED));
        fingers.moved(1, [105.0, 300.0], &mut input);
        assert_eq!(input.drag, [0.0; 2], "within the slop, nothing moves");
        fingers.moved(1, [140.0, 260.0], &mut input);
        assert_eq!(input.stick, [0.0; 2]);
        assert_eq!(input.look, [0.0; 2]);
        // The whole way from where it went down, as fractions of the view.
        assert!(near(input.drag, [40.0 / SIZE[0], -40.0 / SIZE[1]]));
        assert_eq!(input.pointer, Some([140.0 / SIZE[0], 260.0 / SIZE[1]]));
        // Dragged, it taps nothing, and gives the pointer back.
        fingers.up(1, Some(SIZE), &mut input);
        assert_eq!((input.clicked(), input.pointer), (None, None));
        // Still, it taps where it went down.
        fingers.down(1, [300.0, 200.0], SIZE, VIEWED);
        fingers.up(1, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), Some([300.0 / SIZE[0], 200.0 / SIZE[1]]));
    }

    #[test]
    fn on_the_view_two_fingers_pinch_about_their_middle_and_drag_it() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [100.0, 200.0], SIZE, VIEWED);
        fingers.down(2, [300.0, 200.0], SIZE, VIEWED);
        // Spread twice as far about a middle that moved down 10 px.
        fingers.moved(1, [0.0, 210.0], &mut input);
        fingers.moved(2, [400.0, 210.0], &mut input);
        let mut twice = Input::default();
        twice.zoom_by(2.0);
        assert!((input.zoom - twice.zoom).abs() < 1e-4, "{}", input.zoom);
        assert!(near(input.drag, [0.0, 10.0 / SIZE[1]]), "{:?}", input.drag);
        assert_eq!(input.pointer, Some([200.0 / SIZE[0], 210.0 / SIZE[1]]));
        // The first lifts: the second drags on from where it is, no tap.
        fingers.up(1, Some(SIZE), &mut input);
        input.drag = [0.0; 2];
        fingers.moved(2, [380.0, 210.0], &mut input);
        assert!(near(input.drag, [-20.0 / SIZE[0], 0.0]));
        fingers.up(2, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), None);
    }

    #[test]
    fn off_the_view_the_stick_is_the_stick_and_with_no_reader_the_view_is_the_worlds() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        // Under the view, on the pad's half: the stick.
        fingers.down(1, [100.0, 700.0], SIZE, VIEWED);
        fingers.moved(1, [100.0, 700.0 - REACH_PX], &mut input);
        assert_eq!(input.stick, [0.0, 1.0]);
        fingers.up(1, Some(SIZE), &mut input);
        // Nobody reads the pointer: the left half walks wherever it lands.
        fingers.down(1, [100.0, 300.0], SIZE, None);
        fingers.moved(1, [100.0, 300.0 - REACH_PX], &mut input);
        assert_eq!(input.stick, [0.0, 1.0]);
        assert_eq!(input.drag, [0.0; 2]);
    }

    #[test]
    fn letting_go_of_the_page_lets_the_stick_go_and_says_so() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [50.0, 600.0], SIZE, None);
        fingers.moved(1, [50.0, 560.0], &mut input);
        let _ = fingers.told();
        fingers.release(&mut input);
        assert_eq!(input.stick, [0.0; 2]);
        assert_eq!(
            fingers.told().as_deref(),
            Some(r#"{"type":"stick","stick":null}"#)
        );
        assert!(!fingers.moved(1, [50.0, 500.0], &mut input));
    }
}
