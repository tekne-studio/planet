//! Controls lent: one plugin at a time may take a body's controls whole,
//! as one takes the pointer. While they are lent the body stands where it
//! is, as in a passage, and takes no movement; what the person presses goes
//! to the holder as a [`Pad`], each turn, in place of moving the body. The
//! eye goes with them: the holder gives a [`Look`], and the camera eases to
//! it from what the person saw, though the holder steps the body somewhere
//! as it takes them, and back to the body's camera once they come home.
//!
//! The holder says which controls it reads, so a front end shows those
//! alone, and whether it reads the pointer on the view, so a shell leaves
//! the fingers there to it; a look held on another part eases the eye
//! across to it.
//!
//! A key always leaves (`Key::Leave`), and so do a passage taking the body
//! and the holder switched off: nothing holds a person. The person away,
//! the page hidden or its window left, keeps them (`Client::away`).

use core::ops::BitOr;

use glam::{DQuat, DVec3};

use crate::PartId;
use crate::input::Input;

/// How long the eye takes to ease to a holder's look, and back, seconds.
pub const EASE_S: f64 = 0.35;

/// How far into the eye's ease a screen's picture starts to be laid over
/// the view: by then the screen stands nearly where it ends.
const LAID_FROM: f64 = 0.8;

/// How far a stick is pushed, of its reach, before it presses one of its
/// four ways.
const STICK_PRESSES: f32 = 0.5;

/// What the controls press, as their holder reads them: the stick's four
/// ways, jump, sprint and start, one bit each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Pad(u8);

impl Pad {
    pub const NONE: Pad = Pad(0);
    pub const LEFT: Pad = Pad(1);
    pub const RIGHT: Pad = Pad(1 << 1);
    /// The stick forward.
    pub const UP: Pad = Pad(1 << 2);
    /// The stick back.
    pub const DOWN: Pad = Pad(1 << 3);
    pub const JUMP: Pad = Pad(1 << 4);
    pub const SPRINT: Pad = Pad(1 << 5);
    pub const START: Pad = Pad(1 << 6);

    /// Each control by the name a command gives it.
    const NAMED: [(&'static str, Pad); 7] = [
        ("left", Pad::LEFT),
        ("right", Pad::RIGHT),
        ("up", Pad::UP),
        ("down", Pad::DOWN),
        ("jump", Pad::JUMP),
        ("sprint", Pad::SPRINT),
        ("start", Pad::START),
    ];

    pub const fn bits(self) -> u8 {
        self.0
    }

    /// A game's buttons for what the pad presses: the stick its arrows,
    /// jump A, sprint B, start start. The pad's bits are the cartridge's
    /// contract's, held name by name by a test against it, so a shell hands
    /// a game this and nothing of its own.
    pub const fn buttons(self) -> u32 {
        self.0 as u32
    }

    pub const fn has(self, control: Pad) -> bool {
        self.0 & control.0 == control.0
    }

    /// Every control, one bit each: the contract's buttons of one pad.
    pub const ALL: Pad = Pad(0x7f);

    /// The controls `bits` press, a bit no control has dropped.
    pub const fn from_bits(bits: u8) -> Pad {
        Pad(bits & Pad::ALL.0)
    }

    /// A game's buttons for what the pad presses as the pad at `index` of
    /// the game, from 0: its bits in that pad's place of an update's word.
    pub const fn at(self, index: usize) -> u32 {
        self.buttons() << (arcade::PAD_BITS as usize * index)
    }

    /// What the pad at `index` presses in an update's word: its own bits
    /// alone, never another pad's.
    pub const fn of_pad(word: u32, index: usize) -> Pad {
        match word.checked_shr(arcade::PAD_BITS * index as u32) {
            Some(bits) => Pad::from_bits(bits as u8),
            None => Pad::NONE,
        }
    }

    /// The name of each control it presses, in the pad's order.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        Pad::NAMED
            .into_iter()
            .filter(move |&(_, pad)| self.has(pad))
            .map(|(name, _)| name)
    }

    /// A control by its name: `left`, `right`, `up`, `down`, `jump`,
    /// `sprint`, `start`.
    pub fn named(name: &str) -> Option<Pad> {
        Pad::NAMED
            .iter()
            .find(|(named, _)| *named == name)
            .map(|&(_, pad)| pad)
    }

    /// What a key of a keyboard presses on the pad, by the name the web
    /// gives it: the console's own table, one person's keys
    /// ([`arcade::KEYS`]), so a cabinet is played by the keys every host of
    /// the console plays by. A key the table does not name presses nothing.
    pub fn keyed(code: &str) -> Pad {
        arcade::KEYS
            .iter()
            .find(|(key, _)| *key == code)
            .map_or(Pad::NONE, |&(_, bits)| Pad::from_bits(bits as u8))
    }

    /// The keys of a keyboard that press exactly this, by the names the
    /// web gives them, in the order of those names: `KeyK` before `KeyV`
    /// for A. One person plays by each alike, either hand's.
    pub fn keys(self) -> impl Iterator<Item = &'static str> {
        arcade::KEYS
            .iter()
            .filter(move |&&(_, bits)| bits == self.buttons())
            .map(|&(key, _)| key)
    }

    /// What the keys that went down since the last turn press: a key
    /// pressed and let go within one frame is pressed all the same.
    pub(crate) fn tapped(codes: &[String]) -> Pad {
        codes
            .iter()
            .map(|code| Pad::keyed(code))
            .fold(Pad::NONE, BitOr::bitor)
    }

    /// What the stick and the keys of `input` press now: the stick's four
    /// ways once it is pushed past half its reach, and the table's keys
    /// held.
    pub(crate) fn of(input: &Input) -> Pad {
        let [right, forward] = input.stick;
        let pressed = |on: bool, pad: Pad| if on { pad } else { Pad::NONE };
        pressed(right <= -STICK_PRESSES, Pad::LEFT)
            | pressed(right >= STICK_PRESSES, Pad::RIGHT)
            | pressed(forward >= STICK_PRESSES, Pad::UP)
            | pressed(forward <= -STICK_PRESSES, Pad::DOWN)
            | input
                .codes_held()
                .iter()
                .map(|code| Pad::keyed(code))
                .fold(Pad::NONE, BitOr::bitor)
    }
}

impl BitOr for Pad {
    type Output = Pad;
    fn bitor(self, other: Pad) -> Pad {
        Pad(self.0 | other.0)
    }
}

/// Where the eye looks from while the controls are lent, in the world.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub position: DVec3,
    /// World from camera: the camera looks down its `-Z`, `+Y` is up.
    pub rotation: DQuat,
    /// The part the eye is held on. A look held on another part than the
    /// last eases the eye across to it, from where it stands; on the same
    /// part, the look follows it at once. A cabinet's game is laid over
    /// the view as drawn once the eye is there ([`crate::overlay`]); a part
    /// that runs no game lays nothing.
    pub shows: Option<PartId>,
    /// How near the eye draws from here, metres along its view: what is
    /// nearer is not drawn, nor met by its lines of sight. As near as the
    /// body's eye, [`crate::EYE_NEAR_M`], or as far as a little before what
    /// the look shows, so nothing between covers it. Eased with the eye.
    pub near_m: f64,
}

/// The controls and the eye, and who they are lent to.
#[derive(Default)]
pub(crate) struct Controls {
    holder: Option<&'static str>,
    /// What the holder reads of the pad: a front end shows these alone.
    reads: Pad,
    /// Whether the holder reads the pointer on the view: a finger that
    /// lands on the part left clear is its, never the stick's.
    pointer: bool,
    /// The last look a holder gave, kept while the eye eases back from it.
    look: Option<Look>,
    /// Whether the holder gave a look: the eye eases to it while it does,
    /// and back from it once it does not.
    looking: bool,
    /// How far the eye has eased to the look, 0 to 1.
    eased: f64,
    /// What the eye eased from in the last frame drawn: the body's camera,
    /// or [`Controls::from`] while it holds.
    base: Option<scene::Camera>,
    /// What the eye eases in from while it does: the camera the person saw
    /// when the controls were lent, before a holder moved the body. Taken
    /// back before the eye arrived, it carries how far the eye had eased:
    /// from there home, it fades into the body's own camera.
    from: Option<(scene::Camera, f64)>,
    /// Where the eye was held when a look on another part came, and how
    /// far the hold has moved across from there to the look, 0 to 1.
    across: Option<(Look, f64)>,
    /// What a command holds down, until a command changes it.
    commanded: Pad,
    /// Whether the holder plays a game: come back without the person
    /// asking, a game's keys stay its, and nothing else's do.
    game: bool,
    /// What the front end was last told of them.
    told: Told,
}

impl Controls {
    /// The plugin that holds the controls, while one does.
    pub(crate) fn holder(&self) -> Option<&'static str> {
        self.holder
    }

    /// Lends the controls to `plugin`, in the place of whoever held them,
    /// with the look the eye eases to and what of the pad it reads; with no
    /// look, the eye stays with the body, or eases back to it. False for a
    /// look that is no place or draws nothing, and nothing is lent. Each
    /// lend reads no pointer until the holder asks again: one plugin may
    /// lend for things that read it and things that do not, as a picture
    /// viewed and a cabinet played.
    pub(crate) fn lend(&mut self, plugin: &'static str, look: Option<Look>, reads: Pad) -> bool {
        if let Some(look) = look
            && !(look.position.is_finite()
                && look.rotation.is_finite()
                && look.near_m.is_finite()
                && look.near_m > 0.0)
        {
            return false;
        }
        let held = self.holder == Some(plugin);
        if !held {
            self.commanded = Pad::NONE;
            self.game = false;
        }
        self.pointer = false;
        let Some(look) = look else {
            self.look_away();
            self.holder = Some(plugin);
            self.reads = reads;
            return true;
        };
        if !self.looking {
            self.from = self.base.map(|base| (base, 1.0));
        }
        // The same holder's look on the same part follows it at once. Any
        // other moves the hold across from where it stands, as far as the
        // eye has come, so the eye never cuts: arriving, leaving, or
        // already on its way across.
        let follows = held && self.looking && self.look.is_some_and(|was| was.shows == look.shows);
        if !follows {
            self.across = self
                .hold()
                .filter(|_| self.eased > 0.0)
                .map(|hold| (hold, 0.0));
        }
        self.holder = Some(plugin);
        self.reads = reads;
        self.looking = true;
        self.look = Some(Look {
            rotation: look.rotation.normalize(),
            ..look
        });
        true
    }

    /// Where the eye is held now: the look, or on its way across to it.
    fn hold(&self) -> Option<Look> {
        let look = self.look?;
        let Some((from, across)) = self.across else {
            return Some(look);
        };
        let t = smooth(across);
        Some(Look {
            position: from.position.lerp(look.position, t),
            rotation: from.rotation.slerp(look.rotation, t),
            near_m: from.near_m + (look.near_m - from.near_m) * t,
            ..look
        })
    }

    /// The eye leaves the look: it eases home from where it stands, the
    /// hold kept where it is, partway across or not.
    fn look_away(&mut self) {
        if self.looking
            && let Some((_, left)) = &mut self.from
        {
            *left = self.eased;
        }
        if self.eased == 0.0 {
            self.from = None;
        }
        self.look = self.hold();
        self.across = None;
        self.looking = false;
    }

    /// Takes the controls home: the body moves again at once, and the eye
    /// eases back.
    pub(crate) fn take_back(&mut self) {
        self.look_away();
        self.holder = None;
        self.reads = Pad::NONE;
        self.pointer = false;
        self.commanded = Pad::NONE;
    }

    /// The holder reads the pointer on the view, or stops: until the
    /// controls are lent again or go back.
    pub(crate) fn read_pointer(&mut self, on: bool) {
        self.pointer = on && self.holder.is_some();
    }

    /// Whether the holder reads the pointer on the view.
    pub(crate) fn reads_pointer(&self) -> bool {
        self.pointer
    }

    /// Takes the controls home with the eye at once: the body arrived
    /// somewhere new, and nothing eases from the place it left.
    pub(crate) fn arrive(&mut self) {
        self.take_back();
        self.eased = 0.0;
        self.ease(0.0);
    }

    /// The holder plays a game, as it says each frame it does.
    pub(crate) fn plays_game(&mut self) {
        self.game = self.holder.is_some();
    }

    /// Whether the controls are lent, or came back from a holder that
    /// played a game: what keeps a game's keys its.
    pub(crate) fn game_kept(&self) -> bool {
        self.holder.is_some() || self.game
    }

    /// Holds `pad` down, as a command does, in the place of what a command
    /// held: until a command changes it or the controls go back.
    pub(crate) fn command(&mut self, pad: Pad) {
        self.commanded = pad;
    }

    /// What the holder reads this turn: what the person holds, what went
    /// down since the last turn, and what a command holds.
    pub(crate) fn pad(&self, input: &Input, tapped: Pad) -> Pad {
        Pad::of(input) | tapped | self.commanded
    }

    /// The eye `dt` seconds on: toward the look while they are lent, back
    /// once they are not.
    pub(crate) fn ease(&mut self, dt: f64) {
        let toward = match self.looking {
            true => 1.0,
            false => 0.0,
        };
        // Steps toward where it goes and rests there.
        let step = dt.max(0.0) / EASE_S;
        self.eased = match toward > self.eased {
            true => (self.eased + step).min(toward),
            false => (self.eased - step).max(toward),
        };
        if self.eased == 0.0 && !self.looking {
            self.look = None;
            self.across = None;
        }
        // Arrived, or home, the eye eases from the body's camera again.
        if self.eased == toward {
            self.from = None;
        }
        if let Some((_, across)) = &mut self.across {
            *across += step;
            if *across >= 1.0 {
                self.across = None;
            }
        }
    }

    /// Whether the eye is more the holder's than the body's: the body's own
    /// figure casts its shadow and is not seen, as from its head, so it
    /// never stands between the eye and what the holder shows.
    pub(crate) fn eye_away(&self) -> bool {
        self.eased > 0.5
    }

    /// The camera, eased toward the holder's look as far as the eye is:
    /// from `camera`, the body's, or from what the person saw when the
    /// controls were lent while the eye eases in from it.
    pub(crate) fn eye(&mut self, camera: scene::Camera) -> scene::Camera {
        let camera = match self.from {
            None => camera,
            Some((from, _)) if self.looking => from,
            // Home from partway in: the body's own camera by the time the
            // eye is.
            Some((from, left)) => between(&camera, &from, smooth(self.eased) / smooth(left)),
        };
        self.base = Some(camera);
        self.toward(camera)
    }

    /// The camera eased from `camera` toward where the eye is held.
    fn toward(&self, camera: scene::Camera) -> scene::Camera {
        let Some(hold) = self.hold().filter(|_| self.eased > 0.0) else {
            return camera;
        };
        let to = scene::Camera {
            position: hold.position,
            rotation: hold.rotation,
            near: hold.near_m as f32,
            ..camera
        };
        // Eased all the way, the eye is the hold itself, whatever it eased
        // from.
        if self.eased >= 1.0 {
            return to;
        }
        between(&camera, &to, smooth(self.eased))
    }

    /// Whether the eye is the holder's at all: held by a look, on its way
    /// there, or on its way home.
    pub(crate) fn eye_lent(&self) -> bool {
        self.eased > 0.0
    }

    /// Where what is drawn is measured from, between where the body stands
    /// and where the eye is, as far as the eye is the holder's: the body's
    /// place at home, the eye's once there, and between them on the way,
    /// so nothing at the edge of a reach pops as the eye leaves or comes
    /// back.
    pub(crate) fn drawn_from(&self, body: DVec3, eye: DVec3) -> DVec3 {
        body.lerp(eye, smooth(self.eased))
    }

    /// The part the eye is held on, while a holder gives a look that names
    /// one: what plays before every other picture that moves.
    pub(crate) fn held_on(&self) -> Option<PartId> {
        self.looking.then_some(self.look?.shows).flatten()
    }

    /// The part whose screen the look shows, and how far its picture is
    /// laid over the view: from nothing at [`LAID_FROM`] of the ease, or of
    /// the way across to it, to whole at its end, and back as the eye
    /// leaves.
    pub(crate) fn shown(&self) -> Option<(PartId, f32)> {
        let shows = self.look?.shows?;
        let there = self
            .across
            .map_or(self.eased, |(_, across)| self.eased.min(across));
        let laid = ((there - LAID_FROM) / (1.0 - LAID_FROM)).clamp(0.0, 1.0);
        (laid > 0.0).then_some((shows, laid as f32))
    }

    /// Who holds them, what they read, and whether a game stopped under a
    /// person still `playing` ([`Input::playing`]), when that changed
    /// since the front end was told.
    pub(crate) fn tell(&mut self, playing: bool) -> Option<Told> {
        let now = Told {
            holder: self.holder,
            reads: self.holder.map_or(Pad::NONE, |_| self.reads),
            pointer: self.pointer,
            stopped: self.holder.is_none() && self.game && playing,
        };
        (self.told != now).then(|| {
            self.told = now;
            now
        })
    }
}

/// What a front end is told of the controls.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Told {
    /// The plugin that holds them, or none.
    pub holder: Option<&'static str>,
    /// What of the pad the holder reads: none while nobody holds them.
    pub reads: Pad,
    /// Whether the holder reads the pointer on the view.
    pub pointer: bool,
    /// Whether a game's holder gave them back without the person asking
    /// while they played: the console's keys still the game's, pressing
    /// nothing.
    pub stopped: bool,
}

/// How far along an ease `eased` of the way is: slow out of the start and
/// into the end.
fn smooth(eased: f64) -> f64 {
    eased * eased * (3.0 - 2.0 * eased)
}

/// The camera `t` of the way from `from` to `to`, as wide as `from`, and
/// drawing from as near as it is along the way: an eye backing away from
/// what it will show leaves behind it what it passes, and never cuts what
/// it shows.
fn between(from: &scene::Camera, to: &scene::Camera, t: f64) -> scene::Camera {
    scene::Camera {
        position: from.position.lerp(to.position, t),
        rotation: from.rotation.slerp(to.rotation, t),
        near: from.near + (to.near - from.near) * t as f32,
        ..*from
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Key;

    fn camera() -> scene::Camera {
        scene::Camera {
            position: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            fov_y: 1.0,
            near: crate::EYE_NEAR_M as f32,
        }
    }

    /// A key of a keyboard going down, as a shell passes it while the
    /// controls are lent.
    fn down(input: &mut Input, code: &str) {
        input.play(code, true);
    }

    #[test]
    fn the_keys_and_the_stick_press_the_pad() {
        let [left, a] = [Pad::LEFT, Pad::JUMP].map(|pad| pad.keys().next().expect("a key"));
        let mut input = Input::default();
        down(&mut input, left);
        down(&mut input, a);
        assert_eq!(Pad::of(&input), Pad::LEFT | Pad::JUMP);
        input.hold(left, false);
        input.stick = [0.0, 0.8];
        assert_eq!(Pad::of(&input), Pad::UP | Pad::JUMP);
        input.stick = [0.3, 0.0];
        input.hold(a, false);
        assert_eq!(Pad::of(&input), Pad::NONE, "a stick pushed a little");
    }

    #[test]
    fn each_control_presses_the_games_button_of_its_name() {
        // Each control, and the button the emulator names it plays.
        let controls = [
            ("left", "left"),
            ("right", "right"),
            ("up", "up"),
            ("down", "down"),
            ("jump", "a"),
            ("sprint", "b"),
            ("start", "start"),
        ];
        assert_eq!(controls.len(), Pad::NAMED.len());
        assert_eq!(controls.len(), arcade::BUTTONS.len());
        let button = |name| arcade::BUTTONS.iter().find(|(named, _)| *named == name);
        for (control, name) in controls {
            let bit = button(name).map(|&(_, bit)| bit);
            assert_eq!(Pad::named(control).map(Pad::buttons), bit, "{control}");
        }
        let all = Pad::NAMED
            .iter()
            .fold(Pad::NONE, |all, &(_, pad)| all | pad);
        let every = arcade::BUTTONS.iter().fold(0, |all, &(_, bit)| all | bit);
        assert_eq!(all.buttons(), every);
    }

    #[test]
    fn a_command_holds_until_a_command_changes_it_or_the_controls_go() {
        let mut controls = Controls::default();
        controls.lend("p", None, Pad::ALL);
        controls.command(Pad::RIGHT | Pad::JUMP);
        let input = Input::default();
        for _ in 0..3 {
            assert_eq!(controls.pad(&input, Pad::NONE), Pad::RIGHT | Pad::JUMP);
        }
        controls.command(Pad::RIGHT);
        assert_eq!(controls.pad(&input, Pad::START), Pad::RIGHT | Pad::START);
        controls.take_back();
        controls.lend("p", None, Pad::ALL);
        assert_eq!(controls.pad(&input, Pad::NONE), Pad::NONE);
    }

    #[test]
    fn a_key_tapped_within_a_frame_presses() {
        let [start, left] = [Pad::START, Pad::LEFT].map(|pad| pad.keys().next().expect("a key"));
        let mut input = Input::default();
        down(&mut input, start);
        down(&mut input, left);
        input.play(start, false);
        input.play(left, false);
        let taken = input.take_frame();
        assert_eq!(Pad::of(&input), Pad::NONE);
        assert_eq!(Pad::tapped(&taken.played), Pad::START | Pad::LEFT);
    }

    #[test]
    fn the_eye_eases_to_the_look_and_back() {
        let mut controls = Controls::default();
        let look = Look {
            position: DVec3::new(0.0, 0.0, 2.0),
            rotation: DQuat::from_rotation_y(1.0),
            shows: None,
            near_m: crate::EYE_NEAR_M,
        };
        controls.lend("p", Some(look), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, DVec3::ZERO);
        controls.ease(EASE_S / 2.0);
        let half = controls.eye(camera()).position.z;
        assert!(half > 0.0 && half < 2.0, "{half}");
        controls.ease(EASE_S);
        assert_eq!(controls.eye(camera()).position, look.position);
        // Held, it stays there frame after frame.
        for _ in 0..3 {
            controls.ease(1.0 / 60.0);
            assert_eq!(controls.eye(camera()).position, look.position);
        }
        controls.take_back();
        controls.ease(EASE_S / 2.0);
        assert!(controls.eye(camera()).position.z > 0.0, "it eases back");
        controls.ease(EASE_S);
        assert_eq!(controls.eye(camera()).position, DVec3::ZERO);
    }

    #[test]
    fn the_eye_draws_from_as_near_as_its_look_asks_eased_in_across_and_home() {
        let mut controls = Controls::default();
        // The body's eye's, as the camera holds it.
        let body = f64::from(crate::EYE_NEAR_M as f32);
        // A look backing away down +Z from what it shows, 0.5 m before the
        // body's eye, through a wall from 1 to 1.5 m behind it, drawing
        // from a metre before what it shows.
        let shown_z = -0.5;
        let wall_back_z = 1.5;
        let look = Look {
            position: DVec3::new(0.0, 0.0, 4.0),
            rotation: DQuat::IDENTITY,
            shows: Some(PartId(1)),
            near_m: 4.0 - shown_z - 1.0,
        };
        let near = |controls: &mut Controls| {
            let eye = controls.eye(camera());
            (eye.position.z, f64::from(eye.near))
        };
        assert_eq!(near(&mut controls), (0.0, body));
        assert!(controls.lend("p", Some(look), Pad::ALL));
        // On the way, what it shows is never cut, and once the eye is past
        // the wall the wall is not drawn.
        let way = |controls: &mut Controls| {
            for _ in 0..30 {
                controls.ease(EASE_S / 30.0);
                let (z, near) = near(controls);
                assert!(z - shown_z > near, "{z}: {near}");
                assert!(z < wall_back_z || z - wall_back_z < near, "{z}: {near}");
            }
        };
        way(&mut controls);
        assert_eq!(near(&mut controls), (4.0, look.near_m));
        // Across to a look on another part, its own near by the end.
        let across = Look {
            position: DVec3::new(1.0, 0.0, 4.0),
            shows: Some(PartId(2)),
            near_m: 2.0,
            ..look
        };
        assert!(controls.lend("p", Some(across), Pad::ALL));
        controls.ease(EASE_S / 2.0);
        let (_, partway) = near(&mut controls);
        assert!(partway > 2.0 && partway < look.near_m, "{partway}");
        controls.ease(EASE_S);
        assert_eq!(near(&mut controls).1, 2.0);
        // Home, as near as the body's eye again.
        controls.take_back();
        controls.ease(EASE_S / 2.0);
        let (_, partway) = near(&mut controls);
        assert!(partway > body && partway < 2.0, "{partway}");
        controls.ease(EASE_S);
        assert_eq!(near(&mut controls), (0.0, body));
        // A look that would draw nothing is no look.
        for near_m in [0.0, -1.0, f64::NAN] {
            assert!(!controls.lend("p", Some(Look { near_m, ..look }), Pad::ALL));
        }
    }

    /// The body's camera `x` metres along.
    fn moved(x: f64) -> scene::Camera {
        scene::Camera {
            position: DVec3::X * x,
            ..camera()
        }
    }

    #[test]
    fn the_eye_eases_in_from_what_was_seen_though_the_body_stepped_away() {
        let mut controls = Controls::default();
        let look = Look {
            position: DVec3::new(0.0, 0.0, 2.0),
            rotation: DQuat::IDENTITY,
            shows: None,
            near_m: crate::EYE_NEAR_M,
        };
        // Seen from where the body stood, then lent as the holder steps it
        // a metre along.
        assert_eq!(controls.eye(camera()).position, DVec3::ZERO);
        controls.lend("p", Some(look), Pad::ALL);
        assert_eq!(controls.eye(moved(1.0)).position, DVec3::ZERO, "no cut");
        let mut last = DVec3::ZERO;
        for _ in 0..30 {
            controls.ease(EASE_S / 30.0);
            let now = controls.eye(moved(1.0)).position;
            assert_eq!(now.x, 0.0, "from where it was seen, never the body's step");
            assert!(now.z >= last.z);
            last = now;
        }
        assert_eq!(last, look.position);
        // Home, it eases to where the body now stands.
        controls.take_back();
        controls.ease(EASE_S);
        assert_eq!(controls.eye(moved(1.0)).position, DVec3::X);
    }

    #[test]
    fn taken_back_partway_in_the_eye_turns_round_where_it_is_and_ends_with_the_body() {
        let mut controls = Controls::default();
        let look = Look {
            position: DVec3::new(0.0, 0.0, 2.0),
            rotation: DQuat::IDENTITY,
            shows: None,
            near_m: crate::EYE_NEAR_M,
        };
        controls.eye(camera());
        controls.lend("p", Some(look), Pad::ALL);
        controls.ease(EASE_S / 2.0);
        let there = controls.eye(moved(1.0)).position;
        controls.take_back();
        assert_eq!(controls.eye(moved(1.0)).position, there, "no cut");
        let mut last = there;
        for _ in 0..15 {
            controls.ease(EASE_S / 30.0);
            let now = controls.eye(moved(1.0)).position;
            assert!((now - last).length() < 0.25, "{last} to {now}");
            last = now;
        }
        assert!((last - DVec3::X).length() < 1e-9, "{last}");
        controls.ease(EASE_S);
        assert_eq!(controls.eye(moved(1.0)).position, DVec3::X);
    }

    #[test]
    fn lent_with_no_look_the_eye_goes_home_never_to_the_last_look() {
        let mut controls = Controls::default();
        let look = Look {
            position: DVec3::new(0.0, 0.0, 2.0),
            rotation: DQuat::IDENTITY,
            shows: None,
            near_m: crate::EYE_NEAR_M,
        };
        controls.lend("p", Some(look), Pad::ALL);
        controls.ease(EASE_S);
        controls.take_back();
        controls.ease(EASE_S / 2.0);
        // Lent again with no look while it eases back: it goes on home.
        controls.lend("q", None, Pad::ALL);
        let mut away = controls.eye(camera()).position.z;
        for _ in 0..30 {
            controls.ease(1.0 / 60.0);
            let now = controls.eye(camera()).position.z;
            assert!(now <= away, "it turned back to the old look");
            away = now;
        }
        assert_eq!(controls.eye(camera()).position, DVec3::ZERO);
        // Taken from a holder that looks by one that does not: it goes home.
        controls.lend("p", Some(look), Pad::ALL);
        controls.ease(EASE_S);
        controls.lend("q", None, Pad::ALL);
        controls.ease(EASE_S);
        assert_eq!(controls.eye(camera()).position, DVec3::ZERO);
    }

    #[test]
    fn a_look_that_is_no_place_is_refused() {
        let mut controls = Controls::default();
        let nowhere = Look {
            position: DVec3::new(f64::NAN, 0.0, 0.0),
            rotation: DQuat::IDENTITY,
            shows: None,
            near_m: crate::EYE_NEAR_M,
        };
        assert!(!controls.lend("p", Some(nowhere), Pad::ALL));
        assert_eq!(controls.holder(), None);
        let turned = Look {
            position: DVec3::ZERO,
            rotation: DQuat::from_xyzw(f64::INFINITY, 0.0, 0.0, 1.0),
            shows: None,
            near_m: crate::EYE_NEAR_M,
        };
        assert!(!controls.lend("p", Some(turned), Pad::ALL));
        assert!(controls.lend("p", None, Pad::ALL));
    }

    #[test]
    fn a_screen_shown_is_laid_over_the_end_of_the_ease_and_lifted_as_it_leaves() {
        let mut controls = Controls::default();
        let screen = PartId(7);
        let look = Look {
            position: DVec3::new(0.0, 0.0, 2.0),
            rotation: DQuat::IDENTITY,
            shows: Some(screen),
            near_m: crate::EYE_NEAR_M,
        };
        controls.lend("p", Some(look), Pad::ALL);
        controls.ease(EASE_S * LAID_FROM);
        assert_eq!(controls.shown(), None, "not before the eye is nearly there");
        controls.ease(EASE_S * (1.0 - LAID_FROM) / 2.0);
        let (shown, half) = controls.shown().expect("laid as the eye arrives");
        assert_eq!(shown, screen);
        assert!((half - 0.5).abs() < 1e-3, "{half}");
        controls.ease(EASE_S);
        assert_eq!(controls.shown(), Some((screen, 1.0)));
        controls.take_back();
        controls.ease(EASE_S * (1.0 - LAID_FROM) / 2.0);
        assert!(
            controls.shown().is_some_and(|(_, laid)| laid < 1.0),
            "lifted as it leaves"
        );
        controls.ease(EASE_S);
        assert_eq!(controls.shown(), None);
    }

    #[test]
    fn who_holds_them_is_told_on_change() {
        let told = |holder, reads, stopped| {
            Some(Told {
                holder,
                reads,
                pointer: false,
                stopped,
            })
        };
        let mut controls = Controls::default();
        assert_eq!(controls.tell(false), None);
        controls.lend("p", None, Pad::ALL);
        assert_eq!(controls.tell(true), told(Some("p"), Pad::ALL, false));
        controls.lend("p", None, Pad::ALL);
        assert_eq!(controls.tell(true), None);
        // What they read is told too.
        controls.lend("p", None, Pad::LEFT | Pad::RIGHT);
        assert_eq!(
            controls.tell(true),
            told(Some("p"), Pad::LEFT | Pad::RIGHT, false)
        );
        controls.plays_game();
        controls.take_back();
        assert_eq!(
            controls.tell(true),
            told(None, Pad::NONE, true),
            "a game stopped under one playing"
        );
        assert_eq!(controls.tell(false), told(None, Pad::NONE, false));
        controls.lend("p", None, Pad::ALL);
        controls.take_back();
        assert_eq!(controls.tell(false), None, "left as asked, nothing to tell");
        // A holder that plays no game stops none, under one playing or not.
        controls.lend("q", None, Pad::ALL);
        controls.take_back();
        assert_eq!(controls.tell(true), None, "nothing stopped");
        assert!(!controls.game_kept());
    }

    #[test]
    fn each_control_read_is_named_in_the_pads_order() {
        let names: Vec<_> = (Pad::RIGHT | Pad::LEFT | Pad::START).names().collect();
        assert_eq!(names, ["left", "right", "start"]);
        assert_eq!(Pad::ALL.names().count(), Pad::NAMED.len());
        assert_eq!(Pad::NONE.names().count(), 0);
    }

    /// A look a metre along `x`, two out, held on the part `part`.
    fn on(part: u64, x: f64) -> Look {
        Look {
            position: DVec3::new(x, 0.0, 2.0),
            rotation: DQuat::IDENTITY,
            shows: Some(PartId(part)),
            near_m: crate::EYE_NEAR_M,
        }
    }

    #[test]
    fn a_look_on_another_part_eases_across_and_one_on_the_same_part_follows_at_once() {
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", Some(on(1, 0.0)), Pad::ALL);
        controls.ease(EASE_S);
        assert_eq!(controls.eye(camera()).position, on(1, 0.0).position);
        // The same part moved: the eye is on it at once.
        controls.lend("p", Some(on(1, 0.5)), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, on(1, 0.5).position);
        // Another part: from where the eye stands, with no cut, eased; its
        // screen laid only once the eye is nearly there.
        controls.lend("p", Some(on(2, 2.5)), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, on(1, 0.5).position);
        assert_eq!(controls.shown(), None);
        let mut last = 0.5;
        for _ in 0..30 {
            controls.ease(EASE_S / 30.0);
            let x = controls.eye(camera()).position.x;
            assert!(x >= last && x - last < 0.2, "{last} to {x}");
            last = x;
        }
        assert_eq!(controls.eye(camera()).position, on(2, 2.5).position);
        // Arrived, it follows that part at once again.
        controls.lend("p", Some(on(2, 3.0)), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, on(2, 3.0).position);
    }

    #[test]
    fn taken_back_on_its_way_across_the_eye_goes_home_from_where_it_stands() {
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", Some(on(1, 1.0)), Pad::ALL);
        controls.ease(EASE_S);
        controls.eye(camera());
        controls.lend("p", Some(on(2, 3.0)), Pad::ALL);
        controls.ease(EASE_S / 2.0);
        let there = controls.eye(camera()).position;
        assert!(there.x > 1.0 && there.x < 3.0, "{there}");
        controls.take_back();
        assert_eq!(controls.eye(camera()).position, there, "no cut");
        let mut last = there;
        for _ in 0..30 {
            controls.ease(EASE_S / 30.0);
            let now = controls.eye(camera()).position;
            assert!(
                now.length() <= last.length(),
                "{last} to {now}: it went on across"
            );
            last = now;
        }
        controls.ease(EASE_S);
        assert_eq!(controls.eye(camera()).position, DVec3::ZERO);
    }

    /// The eye eased a whole ease's frames on from `there`, never more than
    /// `most` metres in one: where it ends.
    fn glide(controls: &mut Controls, there: DVec3, most: f64) -> DVec3 {
        let mut last = there;
        for _ in 0..30 {
            controls.ease(EASE_S / 30.0);
            let now = controls.eye(camera()).position;
            assert!((now - last).length() < most, "a cut, {last} to {now}");
            last = now;
        }
        controls.ease(EASE_S);
        controls.eye(camera()).position
    }

    #[test]
    fn a_look_that_comes_while_the_eye_is_on_its_way_moves_it_from_where_it_stands() {
        let (a, b) = (on(1, -3.0), on(2, 3.0));
        // Left, and held on another part while the eye eases home.
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", Some(a), Pad::ALL);
        controls.ease(EASE_S);
        controls.eye(camera());
        controls.take_back();
        controls.ease(EASE_S * 0.3);
        let there = controls.eye(camera()).position;
        controls.lend("p", Some(b), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, there, "no cut");
        assert_eq!(glide(&mut controls, there, 0.5), b.position);
        // Taken over by another holder on its way in.
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", Some(a), Pad::ALL);
        controls.ease(EASE_S / 2.0);
        let there = controls.eye(camera()).position;
        controls.lend("q", Some(b), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, there, "no cut");
        assert_eq!(glide(&mut controls, there, 0.5), b.position);
        // Left and held again in one turn, as an agent's leave and view.
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", Some(a), Pad::ALL);
        controls.ease(EASE_S);
        let there = controls.eye(camera()).position;
        controls.take_back();
        controls.lend("p", Some(b), Pad::ALL);
        assert_eq!(controls.eye(camera()).position, there, "no cut");
        assert_eq!(glide(&mut controls, there, 0.5), b.position);
        // Lent on its way in with no look: home from where it stands.
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", Some(a), Pad::ALL);
        controls.ease(EASE_S / 2.0);
        let there = controls.eye(camera()).position;
        controls.lend("p", None, Pad::ALL);
        assert_eq!(controls.eye(camera()).position, there, "no cut");
        assert_eq!(glide(&mut controls, there, 0.5), DVec3::ZERO);
    }

    #[test]
    fn the_eye_is_lent_from_a_look_until_it_is_home() {
        let mut controls = Controls::default();
        controls.eye(camera());
        controls.lend("p", None, Pad::ALL);
        controls.ease(EASE_S);
        assert!(!controls.eye_lent(), "lent with no look, the eye stays");
        controls.lend("p", Some(on(1, 1.0)), Pad::ALL);
        assert!(!controls.eye_lent(), "not yet on its way");
        controls.ease(EASE_S / 2.0);
        assert!(controls.eye_lent());
        controls.ease(EASE_S);
        controls.take_back();
        controls.ease(EASE_S / 2.0);
        assert!(controls.eye_lent(), "on its way home");
        controls.ease(EASE_S);
        assert!(!controls.eye_lent());
        // An arrival takes them home at once.
        controls.lend("p", Some(on(1, 1.0)), Pad::ALL);
        controls.ease(EASE_S);
        controls.arrive();
        assert!(!controls.eye_lent() && controls.holder().is_none());
        assert_eq!(controls.eye(camera()).position, camera().position);
    }

    #[test]
    fn each_key_of_the_console_presses_its_button_and_no_other_key_does() {
        let codes = |input: &mut Input| input.take_frame().played;
        for &(code, bits) in arcade::KEYS.iter() {
            let button = Pad::from_bits(bits as u8);
            assert_ne!(button, Pad::NONE, "{code}");
            assert!(button.keys().any(|key| key == code), "{code}");
            let mut input = Input::default();
            down(&mut input, code);
            assert_eq!(Pad::of(&input), button, "{code} held");
            assert_eq!(Pad::tapped(&codes(&mut input)), button, "{code} tapped");
        }
        // The body's own keys press nothing on the pad: the table's do.
        let mut input = Input::default();
        for key in [Key::Up, Key::Sprint, Key::Act, Key::Forward] {
            input.key(key, true);
        }
        down(&mut input, "KeyE");
        down(&mut input, "Escape");
        assert_eq!(Pad::of(&input), Pad::NONE);
        assert_eq!(Pad::tapped(&codes(&mut input)), Pad::NONE);
    }
}
