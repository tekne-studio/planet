//! A keyboard's keys, as every shell with one hears them: which of the
//! core's keys each is, and where it goes as it goes down or up. A key is
//! named as the web names it (`KeyboardEvent.code`), and winit names its
//! codes the same.

use crate::{Chord, Input, Key, Pad};

/// The core's keys on a keyboard. A plugin's keys are asked for by name
/// ([`crate::Client::asks`]) and reach it by the same names; a game's are
/// the console's ([`Pad::keyed`]).
pub fn binding(code: &str) -> Option<Key> {
    Some(match code {
        "KeyW" | "ArrowUp" => Key::Forward,
        "KeyS" | "ArrowDown" => Key::Back,
        "KeyA" | "ArrowLeft" => Key::Left,
        "KeyD" | "ArrowRight" => Key::Right,
        "Space" => Key::Up,
        "KeyC" | "ControlLeft" => Key::Down,
        "ShiftLeft" | "ShiftRight" => Key::Sprint,
        "KeyF" => Key::ToggleMode,
        "KeyR" => Key::NewSeed,
        "KeyP" => Key::FirstPerson,
        "KeyE" => Key::Act,
        "KeyQ" => Key::Whistle,
        "Escape" => Key::Leave,
        _ => return None,
    })
}

/// A key going down or up into `input`, by the name the web gives it, with
/// what is held with it, `(down, repeat)`: `asked` whether a plugin asked
/// for it, `lent` whether the controls are. Says whether the world took it,
/// so a page leaves it be.
pub fn press(
    input: &mut Input,
    code: &str,
    chord: Chord,
    (down, repeat): (bool, bool),
    asked: bool,
    lent: bool,
) -> bool {
    input.chord = chord;
    // A game's keys stay its once its holder gives the controls back
    // without the person asking, until they press a key or a button that
    // is not one: what they pressed thinking they played, a tool's B or the
    // chat's Enter, does nothing. A person who leaves by Escape or E
    // pressed one that is not.
    let played = lent || input.playing();
    if !down {
        // A key let go is let go whatever is held with it: a game's key let
        // go under Control would otherwise hold its button on.
        let_go(input, code);
    } else if says(Held::default(), code).is_some() {
        // A modifier is kept down by its name, for an event that says it
        // up to let it go ([`settle`]).
        input.hold(code, true);
    }
    // Command Z takes back, with Shift puts back, as Command Y does: the
    // core's chords, which no plugin asks for.
    if chord.command && (code == "KeyZ" || code == "KeyY") {
        if down && !repeat {
            let key = match code == "KeyY" || chord.shift {
                true => Key::Redo,
                false => Key::Undo,
            };
            input.key(key, true);
        }
        true
    } else if played && !chord.command && Pad::keyed(code) != Pad::NONE {
        // While the controls are lent a key of the console's is the game's,
        // whatever it is on foot, the body's or a plugin's. With Command it
        // is not, so the browser's chords stay the browser's.
        if down && !repeat {
            input.play(code, true);
        }
        true
    } else if asked {
        // A key a plugin asked for is the plugin's, and the page has
        // nothing of its own to do with it here.
        if down && !repeat {
            input.code(code, chord, true);
        }
        true
    } else if let Some(key) = binding(code) {
        let Reach {
            input: heard,
            taken,
        } = reach(key, down, played);
        // One shot keys must not fire again while held.
        if heard && !(down && repeat) {
            input.key(key, down);
        }
        taken
    } else {
        false
    }
}

/// What an event says is held of the modifiers, a key's or a pointer's.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Held {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    /// Command on a Mac, the Windows key elsewhere.
    pub meta: bool,
}

impl Held {
    /// What a key going down with these held is held with: Command on a
    /// Mac, Control elsewhere.
    pub fn chord(self) -> Chord {
        Chord {
            command: self.meta || self.control,
            shift: self.shift,
        }
    }
}

/// Keeps what is held in step with what an event says, a key's or a
/// pointer's. A system may keep a modifier's key-up for itself, as Windows
/// does with the Alt and Shift that switch a layout: a modifier heard down
/// that the event says is up goes up, as its key-up would have, so Shift
/// leaves the body running no longer, nor Control sinking. What is held
/// with a key ([`Input::chord`]) is what the event says, Command among it.
pub fn settle(input: &mut Input, held: Held) {
    input.chord = held.chord();
    let lost: Vec<String> = input
        .codes_held()
        .iter()
        .filter(|code| says(held, code) == Some(false))
        .cloned()
        .collect();
    for code in lost {
        let_go(input, &code);
    }
}

/// Whether `held` says the modifier `code` is down: `None` for a key no
/// event says held.
fn says(held: Held, code: &str) -> Option<bool> {
    match code {
        "ShiftLeft" | "ShiftRight" => Some(held.shift),
        "ControlLeft" | "ControlRight" => Some(held.control),
        "AltLeft" | "AltRight" => Some(held.alt),
        _ => None,
    }
}

/// `code` let go, whatever went down by it.
fn let_go(input: &mut Input, code: &str) {
    input.hold(code, false);
    if let Some(key) = binding(code) {
        input.key(key, false);
    }
}

/// Where a bound key goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Reach {
    /// Whether the engine's input hears it.
    input: bool,
    /// Whether the world takes it from the page.
    taken: bool,
}

/// Where `key` going down or up goes, the controls `lent` or not. Escape
/// is a page's on foot, its panels'; lent, it leaves. A key let go is
/// heard whoever holds them.
fn reach(key: Key, down: bool, lent: bool) -> Reach {
    let pages = key == Key::Leave && !lent;
    Reach {
        input: !(pages && down),
        taken: !pages,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key of the console's, one person's: the keys of each button.
    fn console_keys() -> impl Iterator<Item = &'static str> {
        (0..7).flat_map(|bit| Pad::from_bits(1 << bit).keys())
    }

    /// `code` going down or up with nothing held, a plugin asking for it or
    /// not, the controls `lent` or not: whether the world took it.
    fn key(input: &mut Input, code: &str, down: bool, asked: bool, lent: bool) -> bool {
        press(input, code, Chord::default(), (down, false), asked, lent)
    }

    const COMMAND: Chord = Chord {
        command: true,
        shift: false,
    };

    #[test]
    fn escape_is_the_pages_on_foot_and_let_go_either_way() {
        let lent = |down| reach(Key::Leave, down, true);
        let foot = |down| reach(Key::Leave, down, false);
        assert_eq!(
            lent(true),
            Reach {
                input: true,
                taken: true
            }
        );
        assert_eq!(
            foot(true),
            Reach {
                input: false,
                taken: false
            }
        );
        assert_eq!(
            foot(false),
            Reach {
                input: true,
                taken: false
            },
            "Escape let go after leaving is let go"
        );
        assert_eq!(
            reach(Key::Act, true, false),
            Reach {
                input: true,
                taken: true
            }
        );
    }

    #[test]
    fn a_key_of_the_console_is_the_games_while_lent_and_as_it_was_on_foot() {
        assert!(console_keys().count() >= 7, "every button has a key");
        for code in console_keys() {
            // Lent, it is the game's alone: neither a plugin's that asked
            // for it nor the body's.
            let mut input = Input::default();
            assert!(key(&mut input, code, true, true, true), "{code}");
            assert_eq!(input.codes_held(), [code]);
            assert_eq!(
                input.keys_held().count(),
                0,
                "{code} holds none of the body's"
            );
            assert!(key(&mut input, code, false, true, true), "{code}");
            assert!(input.codes_held().is_empty(), "{code} let go");
            // On foot it is the body's, when it binds one, or the page's.
            let mut input = Input::default();
            let taken = key(&mut input, code, true, false, false);
            assert_eq!(taken, binding(code).is_some(), "{code}");
            assert!(input.codes_held().is_empty(), "{code}");
        }
    }

    #[test]
    fn a_stopped_games_keys_press_nothing_until_one_that_is_not_its() {
        // The way out of a stopped game, each from a person who played.
        let ways: [fn(&mut Input); 3] = [
            |input| assert!(key(input, "Escape", true, false, false)),
            |input| assert!(key(input, "KeyE", true, false, false)),
            |input| input.pointer_down(),
        ];
        for out in ways {
            let mut input = Input::default();
            key(&mut input, "KeyV", true, false, true);
            key(&mut input, "KeyV", false, false, true);
            input.take_frame();
            // The controls came back unasked: V and B, a shell's and a
            // plugin's on foot, are the game's still and press nothing.
            assert!(input.playing());
            for code in ["KeyV", "KeyB", "Enter"] {
                assert!(key(&mut input, code, true, true, false), "{code} taken");
                key(&mut input, code, false, true, false);
            }
            let taken = input.take_frame();
            assert!(taken.pressed.is_empty() && taken.codes.is_empty());
            // Another key or a button: on foot again.
            out(&mut input);
            assert!(!input.playing());
            input.take_frame();
            assert!(!key(&mut input, "KeyV", true, false, false));
            assert!(key(&mut input, "KeyB", true, true, false));
            assert_eq!(input.take_frame().codes.len(), 1);
        }
    }

    #[test]
    fn no_key_of_the_console_is_one_the_core_keeps_while_lent() {
        // Lent, the body's keys reach nothing but E, which acts on the
        // holder's offers, and Escape, which leaves.
        for code in console_keys() {
            let kept = matches!(binding(code), Some(Key::Act | Key::Leave));
            assert!(!kept, "{code}");
        }
    }

    #[test]
    fn command_with_a_key_of_the_console_is_never_the_games() {
        for code in console_keys() {
            let mut input = Input::default();
            press(&mut input, code, COMMAND, (true, false), false, true);
            assert!(input.codes_held().is_empty(), "Command {code}");
        }
    }

    #[test]
    fn a_modifier_whose_key_up_never_came_goes_up_with_an_event_that_says_so() {
        let shift = Held {
            shift: true,
            ..Held::default()
        };
        let control = Held {
            control: true,
            ..Held::default()
        };
        for (code, held, bound) in [
            ("ShiftLeft", shift, Key::Sprint),
            ("ShiftRight", shift, Key::Sprint),
            ("ControlLeft", control, Key::Down),
        ] {
            let mut input = Input::default();
            press(&mut input, code, held.chord(), (true, false), false, false);
            settle(&mut input, held);
            assert!(input.held(bound), "{code} held while an event says so");
            // Its key-up kept by the system, the next event says it up.
            settle(&mut input, Held::default());
            assert!(!input.held(bound), "{code} let go");
            assert!(input.codes_held().is_empty(), "{code}");
        }
        // Alt held for a plugin that asked for it goes the same way.
        let alt = Held {
            alt: true,
            ..Held::default()
        };
        let mut input = Input::default();
        press(
            &mut input,
            "AltLeft",
            alt.chord(),
            (true, false),
            true,
            false,
        );
        settle(&mut input, alt);
        assert_eq!(input.codes_held(), ["AltLeft"]);
        settle(&mut input, Held::default());
        assert!(input.codes_held().is_empty());
    }

    #[test]
    fn what_is_held_with_a_key_is_what_the_last_event_said() {
        let mut input = Input::default();
        let meta = Held {
            meta: true,
            ..Held::default()
        };
        settle(&mut input, meta);
        assert!(input.chord.command);
        settle(&mut input, Held::default());
        assert_eq!(input.chord, Chord::default());
    }

    #[test]
    fn a_key_let_go_with_command_held_is_let_go() {
        // A key held as A while a game is played, Control pressed, the key
        // let go: A is let go with it.
        let a = Pad::JUMP.keys().next().expect("a key presses A");
        let mut input = Input::default();
        key(&mut input, a, true, false, true);
        assert_eq!(input.codes_held(), [a]);
        press(&mut input, a, COMMAND, (false, false), false, true);
        assert!(input.codes_held().is_empty(), "{a} let go under Control");
    }
}
