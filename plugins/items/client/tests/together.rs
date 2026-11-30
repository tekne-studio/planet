//! A game of two pads at one cabinet, played by whole clients in one world,
//! the server's own module between them: each plays a copy of their own
//! while the world plays each their own, its default, and together at the
//! cabinet's stations once its admin says so. A setting changed while games
//! run holds from the next Play: a game goes on as it began while it waits
//! for its player.

mod support;

use client::Pad;
use support::{World, agreed};

#[test]
fn a_game_of_two_pads_is_each_their_own_until_the_world_says_together() {
    let mut world = World::found();
    let a = world.enter(protocol::Level::Admin);
    let b = world.enter(protocol::Level::Builder);
    let c = world.enter(protocol::Level::Anonymous);
    world.live(0.5);
    // The admin places a cabinet of a game of two pads; everyone stands
    // before it.
    world.cabinet(a);
    world.live(0.1);
    for at in [a, b, c] {
        assert_eq!(world.at(at).together, Some(false), "a world never chose");
    }

    // Each their own: all three play at once, each a copy at player 1's
    // pad, and nobody asks a station or relays.
    world.press(a, Pad::RIGHT);
    world.press(b, Pad::LEFT);
    world.press(c, Pad::UP);
    for at in [a, b, c] {
        world.play(at);
    }
    world.live(2.0);
    for (at, pad) in [(a, Pad::RIGHT), (b, Pad::LEFT), (c, Pad::UP)] {
        let machine = world.at(at);
        assert!(machine.client.controls_lent(), "{at} plays");
        assert!(machine.fed.len() > 90, "{at} runs: {}", machine.fed.len());
        assert!(machine.pressed(10, pad, 0), "{at} plays its own at pad 1");
        assert_eq!((machine.sat(), machine.relays), (0, 0), "{at}");
    }

    // A builder and a visitor ask for it together: refused at the level,
    // as the world would refuse them, nothing asked of it, and nothing
    // changes.
    world.together(b, true);
    world.together(c, true);
    world.live(0.2);
    for at in [b, c] {
        let machine = world.at(at);
        assert_eq!(machine.refused, ["level"], "{at}");
        assert!(!machine.asked.iter().any(|kind| kind == "together"), "{at}");
    }
    for at in [a, b, c] {
        assert_eq!(world.at(at).together, Some(false), "{at}");
    }

    // The admin asks for the setting in force: said again at once, nothing
    // asked of the world.
    let said = world.at(a).said;
    world.together(a, false);
    world.live(0.1);
    let machine = world.at(a);
    assert_eq!(machine.said, said + 1, "said again");
    assert!(!machine.asked.iter().any(|kind| kind == "together"));

    // The admin says together while A and B play: each game goes on as it
    // began, a copy of their own.
    world.together(a, true);
    world.live(1.0);
    for at in [a, b] {
        let machine = world.at(at);
        assert_eq!(machine.together, Some(true), "{at} hears it");
        assert!(
            machine.fed.len() > 150,
            "{at} runs on: {}",
            machine.fed.len()
        );
        assert_eq!((machine.sat(), machine.relays), (0, 0), "{at}");
    }
    // Left and taken back inside the wait, each is the same game, alone.
    let ran = [world.at(a).fed.len(), world.at(b).fed.len()];
    world.leave(a);
    world.leave(b);
    world.live(1.0);
    world.play(a);
    world.play(b);
    world.live(1.0);
    for (at, ran) in [(a, ran[0]), (b, ran[1])] {
        let machine = world.at(at);
        assert!(machine.fed.len() > ran, "{at} goes on where it was");
        assert_eq!((machine.sat(), machine.relays), (0, 0), "{at}");
    }

    // Left past the wait, the games stop. The next Play follows the
    // setting: A holds pad 1, B pad 2, and both run one game.
    world.leave(a);
    world.leave(b);
    world.live(client::GAME_WAITS_S + 1.0);
    assert!(world.at(a).game.is_none() && world.at(b).game.is_none());
    world.play(a);
    world.live(0.5);
    world.play(b);
    world.live(3.0);
    assert_eq!((world.at(a).sat(), world.at(b).sat()), (1, 1));
    let together = agreed(world.at(a), world.at(b));
    assert!(together > 120, "{together} updates agreed");
    let last = world.at(a).fed[together - 1];
    assert_eq!(
        (Pad::of_pad(last, 0), Pad::of_pad(last, 1)),
        (Pad::RIGHT, Pad::LEFT),
        "each presses their own pad of one game"
    );
    // C played on through all of it, a copy of their own, while the world
    // said who holds the stations of the same cabinet.
    let machine = world.at(c);
    assert!(machine.client.controls_lent() && machine.fed.len() > 700);
    assert!(machine.pressed(10, Pad::UP, 0), "C's own game");
    assert_eq!((machine.sat(), machine.relays), (0, 0));

    // Each their own again while they play: their game goes on together
    // until its player rises.
    world.together(a, false);
    world.live(2.0);
    assert_eq!(world.at(b).together, Some(false));
    let relays = world.at(b).relays;
    world.live(1.0);
    assert!(world.at(b).relays > relays, "B relays on");
    let still = agreed(world.at(a), world.at(b));
    assert!(still > together + 120, "{together} then {still} agreed");

    // B leaves past the wait and plays again: a copy of their own, at
    // player 1's pad, nothing asked; A plays on alone at its station.
    world.leave(b);
    world.live(client::GAME_WAITS_S + 1.0);
    let relays = world.at(b).relays;
    world.play(b);
    world.live(2.0);
    let machine = world.at(b);
    assert_eq!(machine.sat(), 1, "no station asked");
    assert_eq!(machine.relays, relays, "nothing relayed");
    assert!(machine.fed.len() > 90 && machine.pressed(10, Pad::LEFT, 0));
    let a_ran = world.at(a).fed.len();
    world.live(1.0);
    assert!(world.at(a).fed.len() > a_ran + 30, "A plays on");
}
