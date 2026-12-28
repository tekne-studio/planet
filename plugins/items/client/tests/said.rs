//! A game of two pads asks the world how it is played as a session begins:
//! until the world says, it is neither offered nor played, a copy of one's
//! own no more than a station.

mod support;

use support::World;

#[test]
fn a_game_of_two_pads_waits_for_the_world_to_say_how_it_is_played() {
    let mut world = World::found();
    let a = world.enter(protocol::Level::Admin);
    let b = world.enter(protocol::Level::Anonymous);
    world.live(0.5);
    world.cabinet(a);
    world.together(a, true);
    world.live(0.1);
    assert_eq!(world.at(b).together, Some(true));
    world.play(b);
    world.live(1.0);
    assert_eq!(world.at(b).sat(), 1, "B sits at a station of the world's");
    assert!(world.at(b).client.controls_lent());

    // B's link drops and comes back: the game B left waits where it was.
    // Its new session has not heard the world's settings yet: B plays, and
    // nothing starts, neither a copy of its own nor a station asked.
    let left = world.at(b).game;
    world.rejoin(b);
    world.command(b, r#"{"type":"items.state"}"#);
    world.unanswered(b, 0.5);
    assert_eq!(world.at(b).together, None, "not known, never assumed off");
    let ran = world.at(b).fed.len();
    world.play(b);
    world.unanswered(b, 0.5);
    let machine = world.at(b);
    assert!(!machine.client.controls_lent(), "nothing plays");
    assert_eq!((machine.game, machine.fed.len()), (left, ran));
    world.live(0.5);
    let machine = world.at(b);
    assert_eq!(machine.together, Some(true), "the world said it");
    assert_eq!(machine.sat(), 1, "the Play before it asked nothing");
    assert!(!machine.client.controls_lent());

    // Once the world said it, B plays together again, from the station it
    // held, with how the game ran.
    world.play(b);
    world.live(1.0);
    let machine = world.at(b);
    assert_eq!(machine.sat(), 2, "a station of the world's asked");
    assert!(machine.client.controls_lent());
    assert!(machine.game.is_some());
}
