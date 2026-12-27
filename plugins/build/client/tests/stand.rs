//! A build carried from one world to another: copied in the first, written to
//! a file, read in the second, shown, turned and stood there, with the
//! server's own module between the clients.

mod world;

use buildfile::Opened;
use client::{Client, Event, Host, Part, PartId, PartPose, Recipe, Seat, Shape};
use part::{ContentId, ImageKind, Media, Name, Portal};
use protocol::Level;
use serde_json::{Value, json};
use topology::SurfacePoint;
use voxel::{Cell, Gesture, Span};

use world::World;

const LAND: &str = "4-77AEYRG";

fn ask(world: &mut World, at: usize, command: Value) {
    world.client(at).command_json(&command.to_string());
}

/// All that was said to a client since last asked.
fn said(world: &mut World, at: usize) -> Vec<Value> {
    let events = world.client(at).drain_events().into_iter();
    let events = events.filter_map(|event| match event {
        Event::Plugin(event) => Some(event),
        _ => None,
    });
    events.collect()
}

/// What building said among it, by name.
fn named(said: &[Value], kind: &str) -> Vec<Value> {
    let full = format!("build.{kind}");
    let named = said.iter().filter(|event| event["type"] == full.as_str());
    named.cloned().collect()
}

/// What building said to a client since last asked, by name.
fn heard(world: &mut World, at: usize, kind: &str) -> Vec<Value> {
    named(&said(world, at), kind)
}

fn host(world: &mut World, at: usize) -> Host<'_> {
    world.client(at).host(build_client::NAME)
}

/// Writes what a client copied to a file, less the bytes of what it shows.
fn written(world: &mut World, at: usize, lengths: &[u64]) -> String {
    ask(
        world,
        at,
        json!({"type": "build.write", "lengths": lengths}),
    );
    let said = heard(world, at, "written");
    said[0]["head"].as_str().expect("a head").to_owned()
}

/// Reads a file whose head that is, and takes it in hand.
fn bring(world: &mut World, at: usize, head: &str, files: u64) {
    let length = head.trim_end_matches('=').len() as u64 * 3 / 4 + files;
    ask(
        world,
        at,
        json!({"type": "build.read", "head": head, "length": length}),
    );
    ask(world, at, json!({"type": "build.bring"}));
}

const PICTURE: Media = Media {
    width: 640,
    height: 480,
    millis: 0,
    thumb: ContentId([1; 32]),
    low: ContentId([2; 32]),
    full: ContentId([3; 32]),
    kind: ImageKind::Jpg,
};

/// A platform, a tower on it that has no side like another, and a picture,
/// a portal and the landmark it leads to, placed after it.
fn build_there(world: &mut World, at: usize) -> SurfacePoint {
    ask(world, at, json!({"type": "build.platform", "side": 16}));
    ask(world, at, json!({"type": "build.lay", "base": "solid"}));
    world.live(0.5);
    let feet = host(world, at).feet();
    let (seat, point) = (feet.seat, feet.point);
    let floor = (feet.height_m / topology::BLOCK_M).round() as i32;
    let (x, y) = (point.u.floor() as i32, point.v.floor() as i32);
    let wall = |from: [i32; 3], to: [i32; 3], paint| Gesture::Create {
        span: Span::between(
            [x + from[0], y + from[1], floor + from[2]],
            [x + to[0], y + to[1], floor + to[2]],
        ),
        paint,
    };
    let tower = [
        wall([2, 1, 0], [2, 4, 6], 9),
        wall([3, 1, 5], [5, 1, 5], 11),
    ];
    host(world, at).apply(seat, &tower).unwrap();
    let part = |shape, du: f64| Part {
        shape,
        pose: PartPose::upright([point.u + du, point.v, f64::from(floor)], [2.0; 3]),
        paint: 3,
        solid: false,
        shine: 0.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 0.0,
    };
    let star = part(Shape::Landmark(Name::new("square").unwrap()), 1.0);
    let star = host(world, at).place_part(seat, star).unwrap();
    world.live(0.2);
    // A portal leads to a landmark by the name the world gave it.
    let star = PartId(host(world, at).parts().known_as(star).expect("named"));
    let ring = Portal {
        to: Some(star),
        rim: 20,
    };
    host(world, at)
        .place_part(seat, part(Shape::Image(PICTURE), 2.0))
        .unwrap();
    host(world, at)
        .place_part(seat, part(Shape::Portal(ring), 3.0))
        .unwrap();
    world.live(0.5);
    point
}

/// The file of a build made in a world of its own, and what is in it.
fn carried() -> (String, Opened) {
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    world.live(0.5);
    build_there(&mut world, a);
    ask(&mut world, a, json!({"type": "build.reach", "reach": 32}));
    ask(&mut world, a, json!({"type": "build.copy"}));
    world.live(0.5);
    let said = heard(&mut world, a, "copied");
    assert_eq!(said[0]["astray"], 0, "{said:?}");
    let head = written(&mut world, a, &[10, 20, 30]);
    let bytes = build_client::from_base64(&head).unwrap();
    let opened = buildfile::open(&bytes, bytes.len() as u64 + 60).unwrap();
    (head, opened)
}

/// A world of another seed and another generator, and two builders by a
/// piece of dry land in it.
fn elsewhere() -> (World, usize, usize) {
    let mut ground = Recipe::new(77);
    ground.generator_version = 2;
    let mut world = World::on(ground, &[]);
    let a = world.enter(Level::Builder, LAND);
    let b = world.enter(Level::Builder, LAND);
    let here = host(&mut world, a).feet().point;
    let dry = (0..400)
        .map(|n| SurfacePoint::new(here.sector, 4000.0 + f64::from(n) * 150.0, 30_000.0))
        .find(|&point| {
            let host = host(&mut world, a);
            let high = [-20.0, 0.0, 20.0].map(|d| {
                let beside = SurfacePoint::new(point.sector, point.u + d, point.v + d);
                host.ground(point.sector.into(), beside)
            });
            high.iter().all(|&high| high > 10.0)
        })
        .expect("dry land");
    for at in [a, b] {
        world.client(at).teleport(dry);
    }
    world.live(1.5);
    (world, a, b)
}

/// Every solid cell of the volumes around a client.
fn solid(client: &Client, seat: Seat) -> Vec<([i32; 3], Cell)> {
    let all = Span {
        min: [i32::MIN / 2; 3],
        max: [i32::MAX / 2; 3],
    };
    let stored = client.cells().stored(seat, all);
    let mut cells: Vec<([i32; 3], Cell)> = stored
        .flat_map(|(span, cells)| span.cells().zip(cells).collect::<Vec<_>>())
        .filter(|(_, cell)| !cell.is_air())
        .collect();
    cells.sort_by_key(|(at, _)| *at);
    cells
}

/// A cell turned one quarter from `u` toward `v` about the origin.
fn quarter([x, y, z]: [i32; 3]) -> [i32; 3] {
    [-y - 1, x, z]
}

#[test]
fn a_build_is_carried_to_another_world_and_taken_back_whole() {
    let (head, carried) = carried();
    let (mut world, a, b) = elsewhere();
    let feet = host(&mut world, a).feet();
    let (seat, point) = (feet.seat, feet.point);
    world.client(a).drain_events();

    bring(&mut world, a, &head, 60);
    let copied = heard(&mut world, a, "copied");
    let inside = copied[0]["inside"].as_array().unwrap();
    let start = build_client::from_base64(&head).unwrap().len();
    assert_eq!(inside[0], json!([start, 10]));
    assert_eq!(inside[2], json!([start + 30, 30]));

    // Turned, it is shown and nothing stands yet.
    ask(&mut world, a, json!({"type": "build.turn", "quarters": 1}));
    world.live(0.5);
    let shown = heard(&mut world, a, "brought");
    assert_eq!(shown.last().unwrap()["now"]["ready"], true, "{shown:?}");
    assert!(!world.client(a).cells().guides_drawn().is_empty());
    assert!(solid(world.client(a), seat).is_empty());

    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    let landed = said(&mut world, a);
    assert_eq!(named(&landed, "refused"), Vec::<Value>::new());
    assert_eq!(named(&landed, "stood").len(), 1);
    assert!(world.client(a).cells().guides_drawn().is_empty());

    // Every cell of it stands turned about the feet, at one height, for
    // both; what stands besides goes down from it to the ground.
    let stands = solid(world.client(a), seat);
    assert_eq!(stands, solid(world.client(b), seat));
    let build: Vec<([i32; 3], Cell)> = carried
        .build
        .chunks()
        .flat_map(|(span, cells)| span.cells().zip(cells.to_vec()).collect::<Vec<_>>())
        .filter(|(_, cell)| !cell.is_air())
        .map(|(at, cell)| (quarter(at), cell))
        .collect();
    let top = |cells: &[([i32; 3], Cell)]| cells.iter().map(|(at, _)| at[2]).max().unwrap();
    let moved = [
        point.u.floor() as i32,
        point.v.floor() as i32,
        top(&stands) - top(&build),
    ];
    for (at, cell) in &build {
        let at = [0, 1, 2].map(|axis| at[axis] + moved[axis]);
        assert_eq!(world.client(b).cells().cell(seat, at), *cell, "{at:?}");
    }
    let lowest = |column: [i32; 2]| {
        let of = build.iter().filter(|(at, _)| [at[0], at[1]] == column);
        of.map(|(at, _)| at[2]).min()
    };
    for (at, _) in &stands {
        let from = [0, 1, 2].map(|axis| at[axis] - moved[axis]);
        let is_build = build.iter().any(|(cell, _)| *cell == from);
        let low = lowest([from[0], from[1]]);
        assert!(is_build || low.is_some_and(|low| from[2] < low), "{from:?}");
    }

    // Its parts, under names of this world, the portal to its own landmark.
    let parts: Vec<(PartId, Part)> = (host(&mut world, b).parts().all())
        .map(|(id, _, part)| (id, *part))
        .collect();
    assert_eq!(parts.len(), 3);
    let star = parts
        .iter()
        .find(|(_, part)| matches!(part.shape, Shape::Landmark(_)));
    let star = host(&mut world, b)
        .parts()
        .known_as(star.unwrap().0)
        .unwrap();
    let led = parts.iter().find_map(|(_, part)| match part.shape {
        Shape::Portal(portal) => Some(portal.to),
        _ => None,
    });
    let led = led.unwrap().expect("it leads somewhere");
    assert_eq!(led, PartId(star));
    assert!(
        parts
            .iter()
            .any(|(_, part)| part.shape == Shape::Image(PICTURE))
    );

    // One undo takes it back whole, for both, and one redo stands it again.
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);
    for at in [a, b] {
        assert!(solid(world.client(at), seat).is_empty());
        assert_eq!(host(&mut world, at).parts().all().count(), 0);
        assert!(!world.client(at).cells().covers(seat, point));
    }
    assert_eq!(host(&mut world, a).history(), (false, true));
    ask(&mut world, a, json!({"type": "build.redo"}));
    world.live(1.5);
    assert_eq!(solid(world.client(b), seat), stands);
    assert_eq!(host(&mut world, b).parts().all().count(), 3);
}

#[test]
fn a_file_that_is_no_build_is_refused_and_changes_nothing() {
    let (head, _) = carried();
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    world.live(0.5);
    let bytes = build_client::from_base64(&head).unwrap();
    let whole = bytes.len() as u64 + 60;
    world.client(a).drain_events();
    let mut read = |bytes: &[u8], length: u64| {
        let head = build_client::base64(bytes);
        ask(
            &mut world,
            a,
            json!({"type": "build.read", "head": head, "length": length}),
        );
        let refused = heard(&mut world, a, "refused");
        refused
            .first()
            .map(|said| said["reason"].as_str().unwrap().to_owned())
    };
    assert_eq!(
        read(b"no build at all, but long enough to be read", 43).as_deref(),
        Some("format")
    );
    let mut newer = bytes.clone();
    newer[8] = 9;
    assert_eq!(read(&newer, whole).as_deref(), Some("newer"));
    let mut damaged = bytes.clone();
    *damaged.last_mut().unwrap() ^= 1;
    assert_eq!(read(&damaged, whole).as_deref(), Some("damaged"));
    assert_eq!(
        read(&bytes, whole - 1).as_deref(),
        Some("damaged"),
        "cut short"
    );
    assert_eq!(read(&bytes, whole), None);

    // Its first bytes alone say how many more it takes.
    let head = build_client::base64(&bytes[..48]);
    ask(
        &mut world,
        a,
        json!({"type": "build.read", "head": head, "length": whole}),
    );
    let needs = heard(&mut world, a, "needs");
    assert_eq!(needs[0]["bytes"], bytes.len());
    let feet = host(&mut world, a).feet();
    assert!(solid(world.client(a), feet.seat).is_empty());
    assert_eq!(host(&mut world, a).history(), (false, false));
}

#[test]
fn a_build_the_world_refuses_on_the_way_leaves_nothing() {
    let (head, _) = carried();
    let (mut world, a, _) = elsewhere();
    let feet = host(&mut world, a).feet();
    bring(&mut world, a, &head, 60);
    world.live(0.5);
    // The cells land, and the world no longer lets this session place parts.
    world.refuses = Some("place_all");
    world.client(a).drain_events();
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(1.0);
    let refused = heard(&mut world, a, "refused");
    assert_eq!(refused[0]["reason"], "level");
    assert!(solid(world.client(a), feet.seat).is_empty());
    assert_eq!(host(&mut world, a).history(), (false, false));
    // It is still in hand, and lands once the world takes it.
    world.refuses = None;
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(1.0);
    assert_eq!(heard(&mut world, a, "stood").len(), 1);
}

#[test]
fn a_build_held_still_stays_as_the_body_walks_and_floats_where_it_is_told() {
    let (head, _) = carried();
    let (mut world, a, _) = elsewhere();
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.hold", "on": true}));
    ask(
        &mut world,
        a,
        json!({"type": "build.meet", "footing": "floating"}),
    );
    ask(
        &mut world,
        a,
        json!({"type": "build.shift", "by": [0, 0, 40]}),
    );
    world.live(0.3);
    let feet = host(&mut world, a).feet();
    let away = SurfacePoint::new(feet.point.sector, feet.point.u + 60.0, feet.point.v);
    world.client(a).teleport(away);
    world.live(0.5);
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    let stands = solid(world.client(a), feet.seat);
    let floor = (feet.height_m / topology::BLOCK_M).round() as i32;
    let lowest = stands.iter().map(|(at, _)| at[2]).min().unwrap();
    assert!(
        lowest > floor + 20,
        "it floats, nothing under it: {lowest} {floor}"
    );
    let x = stands.iter().map(|(at, _)| at[0]);
    let (low, high) = (x.clone().min().unwrap(), x.max().unwrap());
    let u = feet.point.u as i32;
    assert!(
        (low..=high).contains(&u),
        "where it was held: {low} {u} {high}"
    );
}

/// Lays a slab so wide that it takes more than one op.
fn slab(world: &mut World, at: usize) -> usize {
    let feet = host(world, at).feet();
    let (u, v) = (feet.point.u, feet.point.v);
    let floor = (feet.height_m / topology::BLOCK_M).round() as i32;
    let wide = 200;
    let build = {
        let mut chunks = Vec::new();
        for x in 0..wide / 16 {
            for y in 0..wide / 16 {
                let corner =
                    [x * 16 - wide / 2, y * 16 - wide / 2, 0].map(|n: i32| n.div_euclid(16) * 16);
                let cells = (0..4096).map(|n| match n < 256 {
                    true => Cell::solid((1 + (x + y) % 7) as u8),
                    false => Cell::AIR,
                });
                chunks.push((corner, cells.collect::<Vec<Cell>>()));
            }
        }
        let base = [u as i32, v as i32, floor + 60].map(|n| n.div_euclid(16) * 16);
        let moved = chunks
            .into_iter()
            .map(|(at, cells)| ([0, 1, 2].map(|axis| at[axis] + base[axis]), cells));
        client::Brought {
            chunks: moved.collect(),
            parts: Vec::new(),
        }
    };
    let solid = build.chunks.len() * 256;
    host(world, at).bring(feet.seat, build).unwrap();
    solid
}

#[test]
fn a_build_of_many_ops_is_one_change_or_none() {
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    world.live(0.5);
    let seat = host(&mut world, a).feet().seat;
    let cells = slab(&mut world, a);
    world.live(0.5);
    assert_eq!(host(&mut world, a).take_brought(), Some(Ok(())));
    assert_eq!(solid(world.client(a), seat).len(), cells);
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.0);
    assert!(solid(world.client(a), seat).is_empty());
    assert_eq!(host(&mut world, a).history(), (false, true));
    ask(&mut world, a, json!({"type": "build.redo"}));
    world.live(1.0);
    assert_eq!(solid(world.client(a), seat).len(), cells);
}

#[test]
fn a_volume_is_closed_with_what_stands_in_it_and_comes_back_whole() {
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    let b = world.enter(Level::Builder, LAND);
    world.live(0.5);
    build_there(&mut world, a);
    let feet = host(&mut world, a).feet();
    // One more, out of the volume: it stays whatever goes.
    let mut out = *host(&mut world, a).parts().all().next().unwrap().2;
    out.pose.at[0] += 64.0;
    out.shape = Shape::Image(PICTURE);
    host(&mut world, a).place_part(feet.seat, out).unwrap();
    world.live(0.3);
    let count = |world: &mut World, at| host(world, at).parts().all().count();
    let cells = solid(world.client(b), feet.seat);
    assert_eq!(count(&mut world, b), 4);

    // Alone, the volume leaves its parts where they are.
    ask(&mut world, a, json!({"type": "build.close"}));
    world.live(0.3);
    assert_eq!(
        (
            solid(world.client(b), feet.seat).len(),
            count(&mut world, b)
        ),
        (0, 4)
    );
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);

    ask(&mut world, a, json!({"type": "build.close", "parts": true}));
    world.live(0.5);
    for at in [a, b] {
        assert!(solid(world.client(at), feet.seat).is_empty());
        assert_eq!(count(&mut world, at), 1);
    }
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);
    for at in [a, b] {
        assert_eq!(solid(world.client(at), feet.seat), cells);
        assert_eq!(count(&mut world, at), 4);
    }
    ask(&mut world, a, json!({"type": "build.redo"}));
    world.live(1.5);
    assert_eq!(
        (
            solid(world.client(b), feet.seat).len(),
            count(&mut world, b)
        ),
        (0, 1)
    );

    // Refused half way, all of it stands.
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);
    world.refuses = Some("remove_all");
    ask(&mut world, a, json!({"type": "build.close", "parts": true}));
    world.live(1.5);
    assert_eq!(heard(&mut world, a, "refused").len(), 1);
    assert_eq!(solid(world.client(a), feet.seat), cells);
    assert_eq!(count(&mut world, a), 4);
}
