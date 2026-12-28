//! Fingers on the canvas, as a phone is held: a finger put down on the left
//! half opens a stick where it lands and walks, one on the right looks, and
//! a second one beside it pinches the eye nearer or farther. While the
//! holder of the controls reads the pointer, every finger is its: one
//! drags, two pinch about their middle. A finger that lifts where it went down, alone, taps: a click
//! there. What they come to reaches the client through [`Input`], as a
//! key's does: the client never knows a finger from a key.
//!
//! Plain logic over CSS pixels from the canvas's top left, so it is built
//! and tested on every target; the listeners in `web` feed it.

use std::collections::VecDeque;
use std::fmt::Write;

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
/// How many fingers' downs and lifts a readout keeps.
const HEARD: usize = 8;

/// The fingers on the canvas, by pointer id.
#[derive(Default, Debug)]
pub(crate) struct Fingers {
    stick: Option<Stick>,
    /// The finger that looks.
    look: Option<Finger>,
    /// A second finger beside the one that looks: the two pinch, and
    /// neither looks while they do.
    pinch: Option<Finger>,
    /// The fingers of a holder that reads the pointer.
    view: Option<View>,
    /// The stick woke, moved or went since the page last heard of it.
    moved: bool,
    /// What the last fingers came to, for a readout.
    heard: Heard,
}

/// The last fingers that went down or lifted, each with what it came to,
/// and what the moves since the last down gave the input: what a readout
/// shows, so a photo of a phone's screen says where its fingers went.
#[derive(Debug)]
struct Heard {
    /// The latest last.
    said: VecDeque<String>,
    moves: u32,
    drag: [f32; 2],
    /// How much nearer the pinches since the last down asked, as a ratio.
    nearer: f32,
}

impl Default for Heard {
    fn default() -> Self {
        Self {
            said: VecDeque::with_capacity(HEARD),
            moves: 0,
            drag: [0.0; 2],
            nearer: 1.0,
        }
    }
}

impl Heard {
    fn say(&mut self, line: String) {
        if self.said.len() == HEARD {
            self.said.pop_front();
        }
        self.said.push_back(line);
    }

    /// A finger went down as `role`: the moves count afresh.
    fn down(&mut self, id: i32, at: [f32; 2], role: &str) {
        self.say(format!("+{id} {role} {:.0},{:.0}", at[0], at[1]));
        (self.moves, self.drag, self.nearer) = (0, [0.0; 2], 1.0);
    }

    /// A finger lifted, `how`, with what its moves gave.
    fn up(&mut self, id: i32, how: &str) {
        let mut line = format!("-{id} {how}");
        if self.moves > 0 {
            let [x, y] = self.drag;
            let _ = write!(line, " {}m", self.moves);
            if self.drag != [0.0; 2] {
                let _ = write!(line, " drag {x:.2},{y:.2}");
            }
            if self.nearer != 1.0 {
                let _ = write!(line, " x{:.2}", self.nearer);
            }
        }
        self.say(line);
    }

    fn moved(&mut self, drag: [f32; 2], nearer: f32) {
        self.moves += 1;
        self.drag = [self.drag[0] + drag[0], self.drag[1] + drag[1]];
        self.nearer *= nearer;
    }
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

/// One or two fingers of the holder of the controls that reads the
/// pointer, and the canvas's size, CSS pixels: one drags once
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
    /// while the holder of the controls `reads` the pointer or not. Read,
    /// a finger is the view's wherever it lands, and a second one while the
    /// first is down pinches with it: no stick, so no half of the glass is
    /// lost to one. Else the first on the left half holds the stick; any
    /// other looks, and a second one that does pinches. Says whether the
    /// finger is held: a third is left alone.
    pub fn down(&mut self, id: i32, at: [f32; 2], size: [f32; 2], reads: bool) -> bool {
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
        let role = match self.view.as_mut() {
            Some(view) if reads && view.two.is_none() => {
                view.one.still = None;
                view.two = Some(Finger {
                    still: None,
                    ..finger
                });
                "view two"
            }
            Some(_) if reads => "none",
            None if reads => {
                self.view = Some(View {
                    size,
                    one: finger,
                    two: None,
                });
                "view"
            }
            _ if self.stick.is_none() && at[0] < size[0] / 2.0 => {
                self.stick = Some(Stick {
                    id,
                    center: at,
                    at,
                    awake: false,
                    alone,
                });
                "stick"
            }
            _ if self.look.is_none() => {
                self.look = Some(finger);
                "look"
            }
            _ if self.pinch.is_none() => {
                // Two fingers pinch, and neither looks while they do.
                self.pinch = Some(Finger {
                    still: None,
                    ..finger
                });
                if let Some(look) = self.look.as_mut() {
                    look.still = None;
                }
                "pinch"
            }
            _ => "none",
        };
        self.heard.down(id, at, role);
        role != "none"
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
            let mut nearer = 1.0;
            if let (Some(before), Some(after)) = (apart, view.apart())
                && before > 0.0
            {
                nearer = after / before;
                input.zoom_by(nearer);
            }
            let [dx, dy] = view.fraction(sub(to, from));
            // Two fingers take what is seen along with them.
            let by = match view.two {
                Some(_) => &mut input.pan,
                None => &mut input.drag,
            };
            *by = [by[0] + dx, by[1] + dy];
            input.pointer = Some(view.fraction(to));
            self.heard.moved([dx, dy], nearer);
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
            self.heard.moved([0.0; 2], 1.0);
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
                    self.heard.moved([0.0; 2], after / before);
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
                self.heard.moved([0.0; 2], 1.0);
                true
            }
            _ => false,
        }
    }

    /// A finger lifts from a canvas `lifted` pixels wide and tall, or the
    /// browser takes it back, `None`. Says whether it was one of these.
    /// Lifted where it went down, alone, it taps there.
    pub fn up(&mut self, id: i32, lifted: Option<[f32; 2]>, input: &mut Input) -> bool {
        let mut tapped = false;
        let mut tap = |at: [f32; 2], input: &mut Input| {
            if let Some([width, height]) = lifted {
                input.click([at[0] / width.max(1.0), at[1] / height.max(1.0)]);
                tapped = true;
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
            self.heard.up(id, "not held");
            return false;
        }
        let how = match (lifted, tapped) {
            (None, _) => "cancelled",
            (_, true) => "tap",
            _ => "lift",
        };
        self.heard.up(id, how);
        true
    }

    /// Lets every finger go, for when the page loses focus.
    pub fn release(&mut self, input: &mut Input) {
        self.heard.say("released".to_owned());
        self.let_go(input);
    }

    /// Every finger is off the screen, as the browser says of the first
    /// finger of a touch: one still held lifted where the page never heard
    /// it, as a phone's browser may when what the finger pressed leaves
    /// under it, and goes, tapping nothing. Left held, a stick would walk
    /// on and a finger would pair with the next: a pinch about where it was
    /// lost.
    pub fn all_lifted(&mut self, input: &mut Input) {
        let held = [
            self.stick.map(|stick| stick.id),
            self.look.map(|look| look.id),
            self.pinch.map(|pinch| pinch.id),
            self.view.map(|view| view.one.id),
            self.view.and_then(|view| view.two).map(|two| two.id),
        ];
        if held.iter().all(Option::is_none) {
            return;
        }
        for id in held.into_iter().flatten() {
            self.heard.up(id, "unheard");
        }
        self.let_go(input);
    }

    /// Drops every finger and what they press, the record of them kept.
    fn let_go(&mut self, input: &mut Input) {
        self.moved |= self.stick.is_some_and(|stick| stick.awake);
        if self.view.is_some() {
            input.pointer = None;
        }
        *self = Fingers {
            moved: self.moved,
            heard: std::mem::take(&mut self.heard),
            ..Fingers::default()
        };
        input.stick = [0.0; 2];
    }

    /// The fingers held now, each by its pointer id, as a readout shows
    /// them: `stick 3`, `look 4`, `pinch 5`, `view 6+7`.
    pub fn held(&self) -> Vec<String> {
        let mut held = Vec::new();
        if let Some(stick) = self.stick {
            held.push(format!("stick {}", stick.id));
        }
        if let Some(look) = self.look {
            held.push(format!("look {}", look.id));
        }
        if let Some(pinch) = self.pinch {
            held.push(format!("pinch {}", pinch.id));
        }
        if let Some(view) = self.view {
            held.push(match view.two {
                Some(two) => format!("view {}+{}", view.one.id, two.id),
                None => format!("view {}", view.one.id),
            });
        }
        held
    }

    /// The last fingers that went down (`+id`, what it became and where) or
    /// lifted (`-id`, a tap, a lift, cancelled or one not held, with how
    /// many moves, the drag as fractions of the view and how much nearer
    /// they asked), the latest last.
    pub fn heard(&self) -> impl Iterator<Item = &str> {
        self.heard.said.iter().map(String::as_str)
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
        assert!(fingers.down(1, [100.0, 600.0], SIZE, false));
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
        fingers.down(1, [100.0, 600.0], SIZE, false);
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
        fingers.down(1, [300.0, 400.0], SIZE, false);
        fingers.moved(1, [310.0, 395.0], &mut input);
        assert_eq!(input.look, [10.0 * LOOK_GAIN, -5.0 * LOOK_GAIN]);
        // A second finger pinches with the first: spread twice as far, the
        // eye comes twice as near, and neither looks meanwhile.
        fingers.down(2, [310.0, 495.0], SIZE, false);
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
        fingers.down(1, [50.0, 600.0], SIZE, false);
        assert!(fingers.down(2, [60.0, 300.0], SIZE, false));
        fingers.moved(2, [70.0, 300.0], &mut input);
        assert_eq!(input.look[0], 10.0 * LOOK_GAIN);
        assert!(fingers.down(3, [300.0, 300.0], SIZE, false));
        assert!(!fingers.down(4, [350.0, 300.0], SIZE, false));
        assert!(!fingers.moved(4, [360.0, 300.0], &mut input));
        assert!(!fingers.up(4, Some(SIZE), &mut input));
    }

    #[test]
    fn a_finger_lifted_where_it_went_down_alone_taps_there() {
        // On the look's half, and on the stick's before it wakes: trembled
        // within the slop, it neither looked nor walked.
        for at in [[300.0, 400.0], [100.0, 200.0]] {
            let (mut fingers, mut input) = (Fingers::default(), Input::default());
            fingers.down(1, at, SIZE, false);
            fingers.moved(1, [at[0] + 5.0, at[1] - 5.0], &mut input);
            assert_eq!((input.look, input.stick), ([0.0; 2], [0.0; 2]));
            assert!(fingers.up(1, Some(SIZE), &mut input));
            assert_eq!(input.clicked(), Some([at[0] / SIZE[0], at[1] / SIZE[1]]));
        }
        // Dragged away and back, it looked; two fingers pinched; taken
        // back by the browser, it lifted nowhere: no tap.
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [300.0, 400.0], SIZE, false);
        fingers.moved(1, [340.0, 400.0], &mut input);
        fingers.moved(1, [300.0, 400.0], &mut input);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.down(1, [300.0, 400.0], SIZE, false);
        fingers.down(2, [320.0, 500.0], SIZE, false);
        fingers.up(2, Some(SIZE), &mut input);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.down(1, [300.0, 400.0], SIZE, false);
        fingers.up(1, None, &mut input);
        assert_eq!(input.clicked(), None);
    }

    #[test]
    fn a_finger_lifted_while_another_is_down_taps_nothing() {
        // A stick held still while the other thumb looks, lifted: no tap.
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [100.0, 600.0], SIZE, false);
        fingers.down(2, [300.0, 400.0], SIZE, false);
        fingers.moved(2, [340.0, 400.0], &mut input);
        assert!(fingers.up(1, Some(SIZE), &mut input));
        assert_eq!(input.clicked(), None);
        // Nor the other way: the look's finger still, lifted after a stick
        // touched and went; then alone again, it taps.
        fingers.up(2, Some(SIZE), &mut input);
        fingers.down(2, [300.0, 400.0], SIZE, false);
        fingers.down(1, [100.0, 600.0], SIZE, false);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.up(2, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), None);
        fingers.down(2, [300.0, 400.0], SIZE, false);
        fingers.up(2, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), Some([300.0 / SIZE[0], 400.0 / SIZE[1]]));
    }

    /// The holder of the controls reads the pointer.
    const READ: bool = true;

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn on_the_view_one_finger_drags_past_the_slop_and_never_walks() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        // On the left half, where a stick opens on foot: the view's.
        assert!(fingers.down(1, [100.0, 300.0], SIZE, READ));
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
        fingers.down(1, [300.0, 200.0], SIZE, READ);
        fingers.up(1, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), Some([300.0 / SIZE[0], 200.0 / SIZE[1]]));
    }

    #[test]
    fn on_the_view_two_fingers_pinch_about_their_middle_and_drag_it() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [100.0, 200.0], SIZE, READ);
        fingers.down(2, [300.0, 200.0], SIZE, READ);
        // Spread twice as far about a middle that moved down 10 px.
        fingers.moved(1, [0.0, 210.0], &mut input);
        fingers.moved(2, [400.0, 210.0], &mut input);
        let mut twice = Input::default();
        twice.zoom_by(2.0);
        assert!((input.zoom - twice.zoom).abs() < 1e-4, "{}", input.zoom);
        assert!(near(input.pan, [0.0, 10.0 / SIZE[1]]), "{:?}", input.pan);
        assert_eq!(
            input.drag, [0.0; 2],
            "what is seen goes along, and never turns"
        );
        assert_eq!(input.pointer, Some([200.0 / SIZE[0], 210.0 / SIZE[1]]));
        // The first lifts: the second drags on from where it is, no tap.
        fingers.up(1, Some(SIZE), &mut input);
        fingers.moved(2, [380.0, 210.0], &mut input);
        assert!(near(input.drag, [-20.0 / SIZE[0], 0.0]));
        fingers.up(2, Some(SIZE), &mut input);
        assert_eq!(input.clicked(), None);
    }

    #[test]
    fn while_read_every_finger_is_the_views_and_with_no_reader_the_worlds() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        // Low on the left half, where a stick opens on foot: the view's,
        // and the one after it on the right pinches with it.
        fingers.down(1, [100.0, 700.0], SIZE, READ);
        fingers.down(2, [300.0, 700.0], SIZE, READ);
        assert_eq!(fingers.held(), ["view 1+2"]);
        fingers.moved(1, [100.0, 700.0 - REACH_PX], &mut input);
        assert_eq!(input.stick, [0.0; 2]);
        assert_eq!(input.look, [0.0; 2]);
        fingers.up(1, Some(SIZE), &mut input);
        fingers.up(2, Some(SIZE), &mut input);
        // Nobody reads the pointer: the left half walks wherever it lands.
        let mut input = Input::default();
        fingers.down(1, [100.0, 300.0], SIZE, false);
        fingers.moved(1, [100.0, 300.0 - REACH_PX], &mut input);
        assert_eq!(input.stick, [0.0, 1.0]);
        assert_eq!(input.drag, [0.0; 2]);
    }

    #[test]
    fn a_finger_whose_lift_went_unheard_goes_with_the_first_of_the_next_touch() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        // A finger on the view whose lift the page never hears.
        fingers.down(1, [100.0, 200.0], SIZE, READ);
        fingers.moved(1, [140.0, 200.0], &mut input);
        input.drag = [0.0; 2];
        // The next touch's first finger: none other is on the screen, so
        // it drags alone, and nears nothing as it goes up.
        fingers.all_lifted(&mut input);
        assert_eq!(input.pointer, None, "the unheard one gave the pointer back");
        fingers.down(2, [200.0, 400.0], SIZE, READ);
        fingers.moved(2, [200.0, 300.0], &mut input);
        assert_eq!(input.zoom, 0.0);
        assert!(
            near(input.drag, [0.0, -100.0 / SIZE[1]]),
            "{:?}",
            input.drag
        );
        assert_eq!(fingers.held(), ["view 2"]);
        // A stick walking and a look go the same way, the next touch landing
        // off the canvas as well, on a button of the page: the stick stops,
        // and none taps.
        fingers.up(2, Some(SIZE), &mut input);
        fingers.down(3, [100.0, 700.0], SIZE, false);
        fingers.down(4, [300.0, 700.0], SIZE, false);
        fingers.moved(3, [100.0, 700.0 - REACH_PX], &mut input);
        assert_ne!(input.stick, [0.0; 2], "the stick walks");
        fingers.all_lifted(&mut input);
        assert_eq!(input.stick, [0.0; 2]);
        assert!(fingers.held().is_empty());
        assert_eq!(input.clicked(), None);
        for id in ["-3 unheard", "-4 unheard"] {
            assert!(fingers.heard().any(|line| line.starts_with(id)), "{id}");
        }
    }

    #[test]
    fn letting_go_of_the_page_lets_the_stick_go_and_says_so() {
        let (mut fingers, mut input) = (Fingers::default(), Input::default());
        fingers.down(1, [50.0, 600.0], SIZE, false);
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
