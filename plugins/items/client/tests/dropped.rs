//! A game of two pads whose player's link dropped is taken back only the
//! way it was played: a station of the world's while the world plays
//! together, a copy of one's own at player 1's pad while it plays each
//! their own, and never the one carried into the other.

mod support;

use client::Pad;
use support::World;

#[test]
fn a_game_whose_link_dropped_is_taken_back_only_the_way_it_was_played() {
    let mut world = World::found();
    let a = world.enter(protocol::Level::Admin);
    let b = world.enter(protocol::Level::Anonymous);
    world.live(0.5);
    world.cabinet(a);
    world.together(a, true);
    world.live(0.1);
    world.press(a, Pad::RIGHT);
    world.press(b, Pad::LEFT);
    world.play(a);
    world.live(0.5);
    world.play(b);
    world.live(3.0);
    let ran = world.at(b).fed.len();
    assert!(ran > 120, "together: {ran} updates");
    let last = world.at(b).fed[ran - 1];
    assert_eq!(Pad::of_pad(last, 0), Pad::RIGHT, "A at player 1's pad");
    assert_eq!(Pad::of_pad(last, 1), Pad::LEFT, "B at player 2's pad");

    // B's link drops, and the admin says each their own meanwhile. B
    // plays again: a copy of its own at player 1's pad, from its start,
    // with nothing of the pair's game in it.
    world.rejoin(b);
    world.together(a, false);
    world.live(0.5);
    assert_eq!(world.at(b).together, Some(false));
    world.play(b);
    world.live(1.0);
    let machine = world.at(b);
    assert!(machine.client.controls_lent(), "B plays");
    let fresh = machine.fed.len();
    assert!((40..90).contains(&fresh), "from its start: {fresh} updates");
    assert!(machine.pressed(10, Pad::LEFT, 0), "B at player 1's pad");

    // Its link drops again: back, B's copy is taken back as it ran, still
    // at player 1's pad.
    world.rejoin(b);
    world.live(0.5);
    world.play(b);
    world.live(0.5);
    let machine = world.at(b);
    assert!(machine.client.controls_lent(), "B plays again");
    assert!(
        machine.fed.len() > fresh + 20,
        "{fresh} then {}",
        machine.fed.len()
    );
    assert!(machine.pressed(10, Pad::LEFT, 0), "the same copy, B's own");
}
