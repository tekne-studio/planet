//! A flight of stairs ahead of a body: up to the top of what stands there,
//! down from the edge of a floor to the ground, and taken back as one.

mod world;

use client::{Event, Host, Seat};
use protocol::Level;
use serde_json::{Value, json};
use topology::{BLOCK_M, SurfacePoint};
use voxel::{Gesture, Span};

use world::World;

const LAND: &str = "4-77AEYRG";
const PAINT: u8 = 7;

fn ask(world: &mut World, command: Value) {
    world.client(0).command_json(&command.to_string());
}

fn host(world: &mut World) -> Host<'_> {
    world.client(0).host(build_client::NAME)
}

fn refused(world: &mut World) -> Vec<Value> {
    let events = world.client(0).drain_events().into_iter();
    let said = events.filter_map(|event| match event {
        Event::Plugin(event) if event["type"] == "build.refused" => Some(event["reason"].clone()),
        _ => None,
    });
    said.collect()
}

/// The seat, the column and the height of the feet, in cells.
fn feet(world: &mut World) -> (Seat, SurfacePoint, [i32; 3]) {
    let feet = host(world).feet();
    let at = [
        feet.point.u.floor() as i32,
        feet.point.v.floor() as i32,
        (feet.height_m / BLOCK_M).round() as i32,
    ];
    (feet.seat, feet.point, at)
}

fn fill(world: &mut World, seat: Seat, from: [i32; 3], to: [i32; 3]) {
    let span = Span::between(from, to);
    let made = host(world).apply(seat, &[Gesture::Create { span, paint: 1 }]);
    assert_eq!(made, Ok(true));
}

/// A builder with the stairs in hand on a platform of its own.
fn stands() -> World {
    let mut world = World::found();
    world.enter(Level::Builder, LAND);
    world.live(0.2);
    ask(&mut world, json!({"type": "build.platform", "side": 32}));
    ask(&mut world, json!({"type": "build.lay", "base": "solid"}));
    world.live(0.5);
    ask(&mut world, json!({"type": "build.take", "tool": "stairs"}));
    ask(&mut world, json!({"type": "build.paint", "paint": PAINT}));
    world.live(0.1);
    assert_eq!(refused(&mut world), Vec::<Value>::new());
    world
}

/// The cells laid in the paint of the stairs.
fn laid(world: &mut World, seat: Seat, near: [i32; 3]) -> Vec<[i32; 3]> {
    let around = Span::between(near.map(|n| n - 48), near.map(|n| n + 48));
    let host = host(world);
    let cells = host.cells();
    let paint = voxel::Cell::solid(PAINT);
    let of = |(held, cells): (Span, Vec<voxel::Cell>)| {
        let laid = held.cells().zip(cells).filter(|(_, cell)| *cell == paint);
        laid.map(|(at, _)| at).collect::<Vec<_>>()
    };
    cells.stored(seat, around).flat_map(of).collect()
}

/// The heights of the steps, each the highest cell of its columns.
fn heights(cells: &[[i32; 3]]) -> Vec<i32> {
    let mut tops = std::collections::BTreeMap::new();
    for [x, y, z] in cells {
        let top = tops.entry([x, y]).or_insert(*z);
        *top = (*top).max(*z);
    }
    let mut heights: Vec<i32> = tops.into_values().collect();
    heights.sort_unstable();
    heights.dedup();
    heights
}

#[test]
fn stairs_go_up_to_the_top_of_what_is_ahead() {
    let mut world = stands();
    let (seat, point, [x, y, z]) = feet(&mut world);
    // A wall all round, so there is one whichever way the body looks.
    let top = z + 4;
    let plot = host(&mut world).cells().bounds_over(seat, point).unwrap();
    let low = [0, 1].map(|i| ([x, y][i] - 12).max(plot.min[i]));
    let high = [0, 1].map(|i| ([x, y][i] + 12).min(plot.max[i]));
    for (from, to) in [
        ([low[0], low[1]], [high[0], low[1]]),
        ([low[0], high[1]], [high[0], high[1]]),
        ([low[0], low[1]], [low[0], high[1]]),
        ([high[0], low[1]], [high[0], high[1]]),
    ] {
        fill(&mut world, seat, [from[0], from[1], z], [to[0], to[1], top]);
    }
    world.live(0.2);
    ask(&mut world, json!({"type": "build.climb", "solid": true}));
    world.live(0.3);
    assert_eq!(refused(&mut world), Vec::<Value>::new());
    let cells = laid(&mut world, seat, [x, y, z]);
    // A block a step, from the floor to one under the top of the wall.
    assert_eq!(heights(&cells), (z..top).collect::<Vec<_>>());

    ask(&mut world, json!({"type": "build.undo"}));
    world.live(0.3);
    assert!(laid(&mut world, seat, [x, y, z]).is_empty());
}

#[test]
fn stairs_go_down_from_an_edge_to_the_ground() {
    let mut world = stands();
    let (seat, point, [x, y, z]) = feet(&mut world);
    fill(
        &mut world,
        seat,
        [x - 3, y - 3, z + 5],
        [x + 3, y + 3, z + 5],
    );
    host(&mut world).lift(f64::from(z + 6) * BLOCK_M);
    world.live(0.2);
    assert_eq!(feet(&mut world).2[2], z + 6);
    ask(&mut world, json!({"type": "build.climb", "solid": false}));
    world.live(0.3);
    assert_eq!(refused(&mut world), Vec::<Value>::new());
    let cells = laid(&mut world, seat, [x, y, z]);
    let heights = heights(&cells);
    assert_eq!(heights.last(), Some(&(z + 4)), "a step under the edge");
    let whole: Vec<i32> = (heights[0]..=z + 4).collect();
    assert_eq!(heights, whole, "a block a step");
    let ground = host(&mut world).ground(seat, point);
    assert!(
        f64::from(heights[0]) <= ground + 4.0,
        "it reaches the floor"
    );
}

#[test]
fn stairs_with_nothing_to_reach_take_the_steps_asked_for() {
    let mut world = stands();
    let (seat, _, [x, y, z]) = feet(&mut world);
    ask(
        &mut world,
        json!({"type": "build.stairs", "way": "up", "width": 2, "depth": 1, "steps": 4}),
    );
    world.live(0.1);
    ask(&mut world, json!({"type": "build.climb", "solid": false}));
    world.live(0.3);
    let cells = laid(&mut world, seat, [x, y, z]);
    assert_eq!(heights(&cells), [z, z + 1, z + 2, z + 3]);

    ask(
        &mut world,
        json!({"type": "build.stairs", "way": "down", "width": 2, "depth": 1, "steps": null}),
    );
    ask(&mut world, json!({"type": "build.undo"}));
    // Walls take the floor's edges out of reach: nowhere to go down.
    fill(
        &mut world,
        seat,
        [x - 30, y - 30, z - 1],
        [x + 30, y + 30, z - 1],
    );
    world.live(0.3);
    refused(&mut world);
    ask(&mut world, json!({"type": "build.climb", "solid": false}));
    assert_eq!(refused(&mut world), ["steps"]);
}
