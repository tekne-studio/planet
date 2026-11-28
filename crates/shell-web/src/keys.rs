//! The core's keys on the web: which key a code is, and where it goes.
//! Plain logic, so its tests run natively.

use client::{Chord, Input, Key, Pad};

/// The core's key bindings. Mirrors `shell-desktop`, with DOM
/// `KeyboardEvent.code` names. A plugin's keys are asked for by name
/// ([`client::Client::asks`]) and reach it by the same names.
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
        "KeyV" => Key::NextAvatar,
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
/// so the page leaves it be.
pub fn press(
    input: &mut Input,
    code: &str,
    chord: Chord,
    (down, repeat): (bool, bool),
    asked: bool,
    lent: bool,
) -> bool {
    input.chord = chord;
    if !down {
        // A key let go is let go whatever is held with it: a game's key let
        // go under Control would otherwise hold its button on.
        input.hold(code, false);
        if let Some(key) = binding(code) {
            input.key(key, false);
        }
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
    } else if lent && !chord.command && Pad::keyed(code) != Pad::NONE {
        // While the controls are lent a key of the console's is the game's,
        // whatever it is on foot, the body's or a plugin's. With Command it
        // is not, so the browser's chords stay the browser's.
        if down && !repeat {
            input.code(code, chord, true);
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
        } = reach(key, down, lent);
        // One shot keys must not fire again while held.
        if heard && !(down && repeat) {
            input.key(key, down);
        }
        taken
    } else {
        false
    }
}

/// Where a bound key goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reach {
    /// Whether the engine's input hears it.
    pub input: bool,
    /// Whether the world takes it from the page.
    pub taken: bool,
}

/// Where `key` going down or up goes, the controls `lent` or not. Escape
/// is the page's on foot, the panels'; lent, it leaves. A key let go is
/// heard whoever holds them.
pub fn reach(key: Key, down: bool, lent: bool) -> Reach {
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
