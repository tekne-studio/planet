//! A build carried from one world to another: copied in the first, written to
//! a file, read in the second, shown, turned and stood there, with the
//! server's own module between the clients.

mod world;

use buildfile::{Build, Ground, Opened};
use client::{Client, Event, Host, Part, PartId, PartPose, Recipe, Seat, Shape};
use glam::{DQuat, DVec2, DVec3};
use part::{ContentId, ImageKind, Media, Name, Portal};
use protocol::Level;
use serde_json::{Value, json};
use topology::{QuadSphere, SurfacePoint};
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
        met: client::PartMet::Own,
        motion: None,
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
    let head = written(&mut world, a, &[10, 20, 30]);
    let bytes = build_client::from_base64(&head).unwrap();
    let opened = buildfile::open(&bytes, bytes.len() as u64 + 60).unwrap();
    (head, opened)
}

/// The build a file says, by its head.
fn opened(head: &str) -> Build {
    let head = build_client::from_base64(head).expect("base64");
    let files = 1000;
    buildfile::open(&head, head.len() as u64 + files)
        .expect("a build")
        .build
}

/// The same file with a landmark in it and a portal that leads to it, as one
/// made of a space may hold.
fn with_a_way(carried: &Opened) -> String {
    let mut build = carried.build.clone();
    let mut star = build.parts()[0];
    star.shape = Shape::Landmark(Name::new("square").unwrap());
    let mut ring = star;
    ring.shape = Shape::Portal(Portal {
        to: Some(PartId(1)),
        rim: 20,
    });
    let picture = build.parts()[0];
    build.take_parts(&[(PartId(1), star), (PartId(2), picture), (PartId(3), ring)]);
    build_client::base64(&build.write(&[10, 20, 30]).unwrap())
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
    let (_, carried) = carried();
    let head = with_a_way(&carried);
    let (mut world, a, b) = elsewhere();
    let feet = host(&mut world, a).feet();
    let (seat, point) = (feet.seat, feet.point);
    world.client(a).drain_events();

    bring(&mut world, a, &head, 60);
    let copied = heard(&mut world, a, "copied");
    assert_eq!(copied[0]["parts"], 1, "what will be laid is counted");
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

    // Every cell of it stands turned round its middle, at one height, for
    // both, and none besides.
    let stands = solid(world.client(a), seat);
    assert_eq!(stands, solid(world.client(b), seat));
    let build: Vec<([i32; 3], Cell)> = carried
        .build
        .chunks()
        .flat_map(|(span, cells)| span.cells().zip(cells.to_vec()).collect::<Vec<_>>())
        .filter(|(_, cell)| !cell.is_air())
        .map(|(at, cell)| (quarter(at), cell))
        .collect();
    let top = |cells: &[([i32; 3], Cell)], axis: usize| {
        cells.iter().map(|(at, _)| at[axis]).max().unwrap()
    };
    let moved = [0, 1, 2].map(|axis| top(&stands, axis) - top(&build, axis));
    for (at, cell) in &build {
        let at = [0, 1, 2].map(|axis| at[axis] + moved[axis]);
        assert_eq!(world.client(b).cells().cell(seat, at), *cell, "{at:?}");
    }
    assert_eq!(stands.len(), build.len());

    // Kept, its picture lands once the world holds the last of its files, and
    // neither the landmark nor the portal does.
    let files = carried.build.files();
    ask(&mut world, a, json!({"type": "build.keep"}));
    for file in &files {
        world.live(0.1);
        assert_eq!(host(&mut world, b).parts().all().count(), 0);
        arrived(&mut world, a, file);
    }
    world.live(0.5);
    let parts: Vec<Shape> = (host(&mut world, b).parts().all())
        .map(|(.., part)| part.shape)
        .collect();
    assert_eq!(parts, [Shape::Image(PICTURE)]);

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
    assert_eq!(host(&mut world, b).parts().all().count(), 1);

    // Written to a file from here, it holds what was laid and no more.
    let again = written(&mut world, a, &[10, 20, 30]);
    let bytes = build_client::from_base64(&again).unwrap();
    let again = buildfile::open(&bytes, bytes.len() as u64 + 60).unwrap();
    assert_eq!(again.build.parts(), carried.build.parts());
}

#[test]
fn a_file_of_a_landmark_alone_is_read_and_lays_nothing() {
    let mut build = buildfile::Build::new(1);
    let star = Part {
        shape: Shape::Landmark(Name::new("square").unwrap()),
        pose: PartPose::upright([0.0; 3], [2.0; 3]),
        paint: 3,
        solid: false,
        met: client::PartMet::Own,
        motion: None,
        shine: 0.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 0.0,
    };
    build.take_parts(&[(PartId(1), star)]);
    let head = build_client::base64(&build.write(&[]).unwrap());
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    world.live(0.5);
    world.client(a).drain_events();
    bring(&mut world, a, &head, 0);
    let said = said(&mut world, a);
    assert_eq!(named(&said, "copied")[0]["parts"], 0);
    assert_eq!(named(&said, "refused")[0]["reason"], "nothing");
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
    let (_, carried) = carried();
    // An item that shows no file lands with the cells.
    let mut build = carried.build.clone();
    let picture = build.parts()[0];
    let mut cube = picture;
    cube.shape = Shape::Cube;
    build.take_parts(&[(PartId(1), picture), (PartId(2), cube)]);
    let head = build_client::base64(&build.write(&[10, 20, 30]).unwrap());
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
    assert_eq!(host(&mut world, a).parts().all().count(), 1, "the cube");
}

#[test]
fn a_build_held_still_stays_as_the_body_walks_and_rises_where_it_is_told() {
    let (head, _) = carried();
    let (mut world, a, _) = elsewhere();
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.hold", "on": true}));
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

/// The box the solid cells around a client fill, along the ground.
fn stands_in(world: &mut World, at: usize, seat: Seat) -> [[i32; 2]; 2] {
    let stands = solid(world.client(at), seat);
    let along = |axis: usize| {
        let n = stands.iter().map(|(at, _)| at[axis]);
        [n.clone().min().unwrap(), n.max().unwrap()]
    };
    [along(0), along(1)]
}

/// Takes a client so many blocks along `u`, and stays there a while.
fn walk(world: &mut World, at: usize, blocks: f64) {
    let point = host(world, at).feet().point;
    let away = SurfacePoint::new(point.sector, point.u + blocks, point.v);
    world.client(at).teleport(away);
    world.live(0.5);
}

#[test]
fn a_build_lands_where_it_was_held_however_often_it_is_held() {
    let (head, _) = carried();
    let (mut world, a, _) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    let hold = json!({"type": "build.hold", "on": true});
    let stand = json!({"type": "build.stand"});
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, hold.clone());
    world.live(0.5);
    ask(&mut world, a, stand.clone());
    world.live(0.5);
    let held = stands_in(&mut world, a, seat);
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);

    // Held, walked away from, held again and stood.
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, hold.clone());
    walk(&mut world, a, 30.0);
    ask(&mut world, a, hold.clone());
    world.live(0.5);
    ask(&mut world, a, stand.clone());
    world.live(0.5);
    assert_eq!(stands_in(&mut world, a, seat), held);
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);

    // Held only as it is asked to stand, it lands where that was.
    walk(&mut world, a, -30.0);
    bring(&mut world, a, &head, 60);
    world.live(0.5);
    ask(&mut world, a, hold.clone());
    walk(&mut world, a, 30.0);
    ask(&mut world, a, stand);
    world.live(0.5);
    assert_eq!(stands_in(&mut world, a, seat), held);
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.5);

    // Let go of, it goes with the body, and is held anew where that is.
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.hold", "on": true}));
    ask(&mut world, a, json!({"type": "build.hold", "on": false}));
    ask(&mut world, a, hold);
    world.live(0.5);
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    let here = stands_in(&mut world, a, seat);
    assert_eq!(here[0], held[0].map(|n| n + 30));
}

#[test]
fn a_build_turns_round_its_own_middle_however_far_that_is_from_where_it_was_copied() {
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    world.live(0.5);
    build_there(&mut world, a);
    walk(&mut world, a, 40.0);
    ask(&mut world, a, json!({"type": "build.reach", "reach": 64}));
    ask(&mut world, a, json!({"type": "build.copy"}));
    world.live(0.5);
    let head = written(&mut world, a, &[10, 20, 30]);
    // One world stands at a time.
    drop(world);

    let (mut world, a, _) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    let mut stood = |quarters: i32, held: bool, footing: &str| {
        bring(&mut world, a, &head, 60);
        if held {
            ask(&mut world, a, json!({"type": "build.hold", "on": true}));
        }
        for _ in 0..quarters {
            ask(&mut world, a, json!({"type": "build.turn", "quarters": 1}));
        }
        ask(
            &mut world,
            a,
            json!({"type": "build.meet", "footing": footing}),
        );
        world.live(0.5);
        ask(&mut world, a, json!({"type": "build.stand"}));
        world.live(0.5);
        let stands = stands_in(&mut world, a, seat);
        ask(&mut world, a, json!({"type": "build.undo"}));
        world.live(1.5);
        stands
    };
    let first = stood(0, true, "as_is");
    let twice_middle = |stands: [[i32; 2]; 2]| stands.map(|[low, high]| low + high);
    for quarters in 1..=4 {
        for held in [false, true] {
            let now = stood(quarters, held, "as_is");
            let (now, was) = (twice_middle(now), twice_middle(first));
            let off = [0, 1].map(|axis| (now[axis] - was[axis]).abs());
            assert!(
                off.iter().all(|&off| off <= 2),
                "{quarters} {held}: {off:?}"
            );
        }
    }
    assert_eq!(stood(4, true, "as_is"), first);
    assert_eq!(stood(0, true, "pillars"), first);
}

/// The way a side of a part runs along the ground, by the cells: of its box,
/// the address of its far end less that of its near one, made unit.
fn runs(sphere: QuadSphere, seat: Seat, part: &Part, side: DVec3) -> DVec2 {
    let stands = seat::seated(sphere, seat.sector(), &part.pose);
    let [near, far] = [-0.5, 0.5].map(|end| {
        let at = stands.transform_point3(side * end);
        let point = sphere.blocks().surface_point(at.to_array());
        DVec2::new(point.u, point.v)
    });
    (far - near).normalize()
}

/// A wall along `u` and one along `v`, a film on each as thin as one is hung,
/// a picture and a model that run along them, and a beam between the two:
/// the longer side of each along the ground, and the way it runs, degrees.
fn hung() -> (Build, [(DVec3, f64); 5]) {
    let mut build = Build::new(3);
    for n in 0..24 {
        for z in 0..14 {
            build.set([n, 0, z], Cell::solid(9));
            build.set([0, n, z], Cell::solid(9));
        }
    }
    let film = Media {
        millis: 9000,
        kind: ImageKind::Mp4,
        ..PICTURE
    };
    let hung = [
        (Shape::Image(film), [12.0, 1.1], 180.0, [12.85, 0.2, 12.1]),
        (Shape::Image(film), [1.1, 12.0], 90.0, [12.8, 0.2, 12.1]),
        (Shape::Image(PICTURE), [1.1, 4.0], -90.0, [2.0, 0.2, 3.0]),
        (Shape::Glb([4; 32]), [6.0, 12.0], 0.0, [2.0, 8.0, 2.0]),
        (Shape::Cube, [12.0, 12.0], 45.0, [20.0, 1.0, 1.0]),
    ];
    let parts = hung.map(|(shape, [x, y], degrees, scale)| Part {
        shape,
        pose: PartPose {
            at: [x, y, 1.0],
            rotation: DQuat::from_rotation_z(f64::to_radians(degrees)),
            scale,
        },
        paint: 3,
        solid: false,
        met: client::PartMet::Own,
        motion: None,
        shine: 0.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 0.0,
    });
    let named: Vec<(PartId, Part)> = (1..).map(PartId).zip(parts).collect();
    build.take_parts(&named);
    let (x, y) = (DVec3::X, DVec3::Y);
    let ways = [(x, 180.0), (x, 90.0), (x, -90.0), (y, 90.0), (x, 45.0)];
    (build, ways)
}

#[test]
fn what_hangs_along_a_wall_hangs_along_it_wherever_it_lands_however_it_is_turned() {
    let (build, ways) = hung();
    let files = build.files();
    let lengths = vec![1000 / files.len() as u64; files.len()];
    let head = build_client::base64(&build.write(&lengths).unwrap());
    let (mut world, a, _) = elsewhere();
    let feet = host(&mut world, a).feet();
    let (seat, sphere) = (feet.seat, Recipe::new(77).sphere().unwrap());
    let cells = sphere.blocks().tangents(feet.point);
    let corner = DVec3::from(cells.du).angle_between(DVec3::from(cells.dv));
    let leans = (corner.to_degrees() - 90.0).abs();
    assert!(leans > 2.0, "cells as good as square: {leans}");
    for quarters in 0..4 {
        bring(&mut world, a, &head, 1000);
        let turn = json!({"type": "build.turn", "quarters": quarters});
        ask(&mut world, a, turn);
        world.live(1.0);
        ask(&mut world, a, json!({"type": "build.stand"}));
        world.live(0.5);
        ask(&mut world, a, json!({"type": "build.keep"}));
        for file in &files {
            arrived(&mut world, a, file);
        }
        world.live(1.0);
        let stands = host(&mut world, a);
        let stands: Vec<Part> = stands.parts().all().map(|(_, _, part)| *part).collect();
        assert_eq!(stands.len(), ways.len());
        for (was, (side, degrees)) in build.parts().iter().zip(ways) {
            let same = |part: &&Part| part.pose.scale == was.pose.scale;
            let part = stands.iter().find(same).expect("it landed");
            let asked = DVec2::from_angle((degrees + 90.0 * f64::from(quarters)).to_radians());
            let off = asked.angle_to(runs(sphere, seat, part, side)).to_degrees();
            assert!(off.abs() < 0.1, "turned {quarters}, {degrees}: {off}");
        }
        // Copied from here, a file says it on square cells again.
        if quarters == 0 {
            ask(&mut world, a, json!({"type": "build.copy"}));
            world.live(0.5);
            let copied = opened(&written(&mut world, a, &lengths));
            for was in build.parts() {
                let same = |part: &&Part| part.pose.scale == was.pose.scale;
                let part = copied.parts().iter().find(same).expect("copied");
                let off = part.pose.rotation.angle_between(was.pose.rotation);
                assert!(off < 1e-6, "{off}");
            }
        }
        ask(&mut world, a, json!({"type": "build.undo"}));
        world.live(1.5);
    }
}

/// How far the lowest cell of each column stands over the ground under it,
/// in blocks: less than none is in it.
fn over_the_ground(world: &mut World, at: usize, seat: Seat) -> Vec<f64> {
    let mut lowest = std::collections::BTreeMap::new();
    for ([x, y, z], _) in solid(world.client(at), seat) {
        let held = lowest.entry([x, y]).or_insert(z);
        *held = z.min(*held);
    }
    let host = host(world, at);
    let over = lowest.into_iter().map(|([x, y], z)| {
        let middle = [x, y].map(|n| f64::from(n) + 0.5);
        f64::from(z) - host.ground(seat, SurfacePoint::new(seat.sector(), middle[0], middle[1]))
    });
    over.collect()
}

#[test]
fn a_build_rests_on_the_ground_as_it_is_or_takes_its_feet_down_to_it() {
    let (head, carried) = carried();
    let (mut world, a, _) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    let mut stood = |ask_first: Option<Value>| {
        bring(&mut world, a, &head, 60);
        if let Some(first) = ask_first {
            ask(&mut world, a, first);
        }
        world.live(0.5);
        ask(&mut world, a, json!({"type": "build.stand"}));
        world.live(0.5);
        let over = over_the_ground(&mut world, a, seat);
        let cells = solid(world.client(a), seat).len();
        ask(&mut world, a, json!({"type": "build.undo"}));
        world.live(1.5);
        let lowest = over.iter().copied().fold(f64::MAX, f64::min);
        let highest = over.into_iter().fold(f64::MIN, f64::max);
        (cells, lowest, highest)
    };
    let (cells, lowest, highest) = stood(None);
    assert_eq!(cells, carried.build.solid(), "nothing is added");
    // Between the places the ground is read it may rise by a part of a block.
    assert!((-0.5..1.5).contains(&lowest), "it touches: {lowest}");
    assert!(highest > 1.0, "on a slope: {highest}");

    // By hand it goes into the ground, by as many blocks as asked.
    let (cells, deeper, _) = stood(Some(json!({"type": "build.shift", "by": [0, 0, -3]})));
    assert_eq!(cells, carried.build.solid());
    assert!((deeper - (lowest - 3.0)).abs() < 1e-6, "{lowest} {deeper}");

    let (cells, foot, highest) = stood(Some(json!({"type": "build.meet", "footing": "pillars"})));
    assert!(cells > carried.build.solid(), "its feet reach down");
    assert!(foot > -3.0, "to the ground and no deeper: {foot}");
    assert!(highest <= 0.0, "every one of them: {highest}");

    // Taken down as well, less of them is left to reach the ground.
    ask(&mut world, a, json!({"type": "build.drop"}));
    let mut top = |up: i32| {
        bring(&mut world, a, &head, 60);
        ask(
            &mut world,
            a,
            json!({"type": "build.meet", "footing": "pillars"}),
        );
        ask(
            &mut world,
            a,
            json!({"type": "build.shift", "by": [0, 0, up]}),
        );
        world.live(0.5);
        ask(&mut world, a, json!({"type": "build.stand"}));
        world.live(0.5);
        let cells = solid(world.client(a), seat);
        ask(&mut world, a, json!({"type": "build.undo"}));
        world.live(1.5);
        let top = cells.iter().map(|(at, _)| at[2]).max().unwrap();
        (top, cells.len())
    };
    let ((high, more), (low, fewer)) = (top(0), top(-3));
    assert_eq!(low, high - 3);
    assert!(fewer < more, "{fewer} of {more}");
}

#[test]
fn a_build_goes_down_with_a_base_under_the_ground_and_no_further_than_a_volume() {
    let (head, carried) = carried();
    let (mut world, a, _) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    let mut offered = |down: i32| {
        ask(&mut world, a, json!({"type": "build.drop"}));
        bring(&mut world, a, &head, 60);
        ask(
            &mut world,
            a,
            json!({"type": "build.shift", "by": [0, 0, -down]}),
        );
        world.live(0.5);
        let said = heard(&mut world, a, "brought");
        said.last().unwrap()["now"]["refusal"].clone()
    };
    assert_eq!(offered(80), "low");
    assert_eq!(offered(28), Value::Null);
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    assert_eq!(solid(world.client(a), seat).len(), carried.build.solid());
    let over = over_the_ground(&mut world, a, seat);
    assert!(over.iter().any(|&over| over < -26.0), "{over:?}");
}

#[test]
fn the_ground_carries_the_body_over_what_is_sunk_in_it() {
    let (mut world, a, _) = elsewhere();
    let feet = host(&mut world, a).feet();
    let (seat, point) = (feet.seat, feet.point);
    let ground = host(&mut world, a).ground(seat, point);
    // A block under the feet, its top two metres under the ground.
    let at = [
        point.u.floor() as i32,
        point.v.floor() as i32,
        ground.floor() as i32 - 5,
    ];
    let corner = at.map(|n| n.div_euclid(16) * 16);
    let span = voxel::Volumes::chunk_span(corner);
    let mut cells = vec![Cell::AIR; 4096];
    cells[span.index(at)] = Cell::solid(1);
    let build = client::Brought {
        chunks: vec![(corner, cells)],
        parts: Vec::new(),
    };
    host(&mut world, a).bring(seat, build).unwrap();
    world.live(0.5);
    assert_eq!(solid(world.client(a), seat).len(), 1);
    world.client(a).teleport(point);
    world.live(1.5);
    let feet = host(&mut world, a).feet();
    let ground_m = ground * topology::BLOCK_M;
    assert!(
        (feet.height_m - ground_m).abs() < 0.3,
        "{} {ground_m}",
        feet.height_m
    );
}

#[test]
fn a_build_with_nothing_that_stood_on_the_ground_has_no_pillars_to_take_down() {
    let (head, carried) = carried();
    let (mut world, a, _) = elsewhere();
    let offered = |world: &mut World| {
        let brought = heard(world, a, "brought");
        brought.last().unwrap()["now"]["pillars"].clone()
    };
    bring(&mut world, a, &head, 60);
    world.live(0.5);
    assert_eq!(offered(&mut world), true);
    // The same, with all of it lifted clear of the ground it knows.
    let mut lifted = carried.build.clone();
    let ground = lifted.ground.as_mut().expect("read with it");
    ground.heights.iter_mut().for_each(|height| *height -= 40.0);
    let head = build_client::base64(&lifted.write(&[10, 20, 30]).unwrap());
    bring(&mut world, a, &head, 60);
    world.live(0.5);
    assert_eq!(offered(&mut world), false);
}

/// Stands a build of a file as it is met here, and says how it was offered.
fn met(world: &mut World, at: usize, (head, files): (&str, u64), footing: &str) -> Value {
    bring(world, at, head, files);
    ask(world, at, json!({"type": "build.hold", "on": true}));
    ask(world, at, json!({"type": "build.meet", "footing": footing}));
    world.live(1.0);
    let now = heard(world, at, "brought").last().unwrap()["now"].clone();
    ask(world, at, json!({"type": "build.stand"}));
    world.live(1.0);
    now
}

/// A hut on a hillside of its own: its foundation three blocks under the
/// ground, and a light buried with it. Every side of it stands on a slope
/// that rises two blocks in five.
fn dug_in(with_cells: bool) -> Build {
    let mut build = Build::new(3);
    let slope = |x: i32| f64::from(x) * 0.4;
    for (x, y) in (0..12).flat_map(|x| (0..8).map(move |y| (x, y))) {
        let (floor, inside) = (slope(x).floor() as i32, with_cells);
        for z in (floor - 3..8).filter(|_| inside) {
            build.set([x, y, z], Cell::solid(9));
        }
    }
    let light = Part {
        shape: Shape::Cube,
        pose: PartPose::upright([6.0, 4.0, slope(6) - 5.0], [2.0; 3]),
        paint: 3,
        solid: false,
        met: client::PartMet::Own,
        motion: None,
        shine: 4.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 0.0,
    };
    build.take_parts(&[(PartId(1), light)]);
    let heights = (0..3).flat_map(|_| (0..4).map(|n| slope(n * 4) as f32));
    build.ground = Some(Ground {
        corner: [0, 0],
        step: 4,
        across: 4,
        heights: heights.collect(),
    });
    build
}

#[test]
fn a_build_stands_as_it_stood_with_what_was_under_the_ground_under_it() {
    let (mut world, a, _) = elsewhere();
    let feet = host(&mut world, a).feet();
    let (seat, sector) = (feet.seat, feet.point.sector);
    let origin = [feet.point.u, feet.point.v].map(|n| n.floor() as i32);
    for with_cells in [true, false] {
        let build = dug_in(with_cells);
        let head = build_client::base64(&build.write(&[]).unwrap());
        let mut landed = |footing: &str| {
            let now = met(&mut world, a, (&head, 0), footing);
            assert_eq!(now["stood"], true);
            assert_eq!(now["pillars"], with_cells, "none of its cells, none");
            let cells = solid(world.client(a), seat).len();
            let parts = host(&mut world, a);
            let light = parts.parts().all().next().expect("its light").2.pose.at[2];
            ask(&mut world, a, json!({"type": "build.undo"}));
            world.live(1.5);
            (cells, light - build.parts()[0].pose.at[2])
        };
        let (cells, rise) = landed("as_it_stood");
        assert_eq!(cells, build.solid(), "nothing is added");
        let (_, rested) = landed("as_is");
        assert!(rested > rise, "out of the ground: {rested} {rise}");

        // As the ground says: nowhere deeper than it was, and by less than a
        // block as deep.
        let ground = build.ground.as_ref().unwrap();
        let host = host(&mut world, a);
        let over = ground.heights.iter().enumerate().map(|(n, &was)| {
            let (x, y) = (n as i32 % 4 * 4, n as i32 / 4 * 4);
            let at = [origin[0] + x, origin[1] + y].map(f64::from);
            let here = host.ground(seat, SurfacePoint::new(sector, at[0], at[1]));
            rise + f64::from(was) - here
        });
        let least = over.fold(f64::MAX, f64::min);
        assert!((-0.01..1.0).contains(&least), "{with_cells}: {least}");
    }
}

#[test]
fn a_build_put_back_where_it_was_copied_stands_to_the_block_where_it_stood() {
    let (mut world, a, _) = elsewhere();
    let point = host(&mut world, a).feet().point;
    build_there(&mut world, a);
    let seat = host(&mut world, a).feet().seat;
    let was = solid(world.client(a), seat);
    ask(&mut world, a, json!({"type": "build.reach", "reach": 32}));
    ask(&mut world, a, json!({"type": "build.copy"}));
    world.live(0.5);
    let head = written(&mut world, a, &[400, 300, 300]);
    ask(
        &mut world,
        a,
        json!({"type": "build.raze", "cells": true, "parts": true}),
    );
    world.live(1.0);
    assert!(solid(world.client(a), seat).is_empty());
    world.client(a).teleport(point);
    world.live(1.5);
    met(&mut world, a, (&head, 1000), "as_it_stood");
    assert_eq!(solid(world.client(a), seat), was);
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

/// The world holds a file, as the page says once it sent it.
fn arrived(world: &mut World, at: usize, file: &str) {
    ask(world, at, json!({"type": "build.arrived", "file": file}));
}

/// Whether a build is being tried, and may be adjusted, as last said.
fn trying(world: &mut World, at: usize) -> Value {
    ask(world, at, json!({"type": "build.state"}));
    heard(world, at, "trying").last().expect("said")["now"].clone()
}

#[test]
fn a_build_is_adjusted_as_often_as_it_takes_and_comes_back_in_hand_as_it_was() {
    let (head, _) = carried();
    let (mut world, a, b) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.turn", "quarters": 1}));
    ask(
        &mut world,
        a,
        json!({"type": "build.shift", "by": [3, -2, 4]}),
    );
    ask(&mut world, a, json!({"type": "build.hold", "on": true}));
    world.live(0.5);
    let in_hand = heard(&mut world, a, "brought").last().unwrap()["now"].clone();
    assert_eq!(in_hand["ready"], true);

    let mut stood = Vec::new();
    for round in 0..3 {
        ask(&mut world, a, json!({"type": "build.stand"}));
        world.live(0.5);
        assert_eq!(trying(&mut world, a), json!({"adjusts": true}));
        stood.push(solid(world.client(b), seat));
        assert!(!stood[round].is_empty());
        assert_eq!(stood[round], stood[0]);
        // It is tried where it stands, by a body that walks.
        walk(&mut world, a, 6.0);
        world.client(a).drain_events();
        // An undo is an adjusting too.
        let back = ["build.adjust", "build.undo"][round % 2];
        ask(&mut world, a, json!({ "type": back }));
        let again = heard(&mut world, a, "brought").last().unwrap()["now"].clone();
        assert_eq!(again, in_hand);
        world.live(0.5);
        assert!(solid(world.client(a), seat).is_empty());
        assert!(solid(world.client(b), seat).is_empty());
        ask(&mut world, a, json!({"type": "build.state"}));
        let said = said(&mut world, a);
        assert_eq!(named(&said, "trying").last().unwrap()["now"], Value::Null);
        assert_eq!(named(&said, "history").last().unwrap()["redo"], false);
    }

    // Let go in hand, nothing of it is left, and nothing comes for it.
    ask(&mut world, a, json!({"type": "build.drop"}));
    world.live(0.5);
    assert!(solid(world.client(b), seat).is_empty());
    assert_eq!(host(&mut world, b).parts().all().count(), 0);
}

#[test]
fn a_change_made_while_a_build_is_tried_is_never_taken_back_with_it() {
    let (head, opened) = carried();
    let (mut world, a, b) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    let mut cube = opened.build.parts()[0];
    cube.shape = Shape::Cube;
    let feet = host(&mut world, a).feet().point;
    cube.pose.at = [feet.u, feet.v, cube.pose.at[2]];
    host(&mut world, a).place_part(seat, cube).unwrap();
    world.live(0.5);
    assert_eq!(trying(&mut world, a), json!({"adjusts": false}));
    ask(&mut world, a, json!({"type": "build.adjust"}));
    world.live(0.5);
    assert_eq!(host(&mut world, b).parts().all().count(), 1);
    assert!(!solid(world.client(b), seat).is_empty());
    // Taken back by hand, the build may be adjusted again.
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(0.5);
    assert_eq!(trying(&mut world, a), json!({"adjusts": true}));
}

#[test]
fn what_waits_for_its_files_lands_once_whatever_the_link_does() {
    let (head, opened) = carried();
    let files = opened.build.files();
    let (mut world, a, b) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    ask(&mut world, a, json!({"type": "build.keep"}));
    assert_eq!(trying(&mut world, a), Value::Null);
    // The link drops with the build standing, and the files come meanwhile.
    world.drop_link(a);
    for file in files.iter().chain(&files) {
        arrived(&mut world, a, file);
    }
    world.live(0.5);
    assert_eq!(host(&mut world, b).parts().all().count(), 0);
    world.raise_link(a);
    world.live(1.0);
    for file in &files {
        arrived(&mut world, a, file);
    }
    world.live(0.5);
    assert_eq!(host(&mut world, b).parts().all().count(), 1);
    assert!(!solid(world.client(b), seat).is_empty());
}

#[test]
fn a_build_undone_before_its_files_came_leaves_nothing_to_land() {
    let (head, opened) = carried();
    let files = opened.build.files();
    let (mut world, a, b) = elsewhere();
    let seat = host(&mut world, a).feet().seat;
    bring(&mut world, a, &head, 60);
    ask(&mut world, a, json!({"type": "build.stand"}));
    world.live(0.5);
    ask(&mut world, a, json!({"type": "build.keep"}));
    arrived(&mut world, a, &files[0]);
    world.client(a).drain_events();
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(0.5);
    let waits = heard(&mut world, a, "waits");
    assert_eq!(waits.last().unwrap()["files"], json!([]));
    for file in &files {
        arrived(&mut world, a, file);
    }
    world.live(0.5);
    assert!(solid(world.client(b), seat).is_empty());
    assert_eq!(host(&mut world, b).parts().all().count(), 0);
}

/// What was last said to stand within reach of a client.
fn within(world: &mut World, at: usize) -> Value {
    let said = heard(world, at, "within");
    said.last().expect("said")["now"].clone()
}

#[test]
fn what_a_copy_would_take_is_counted_deleted_and_comes_back_whole() {
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    let b = world.enter(Level::Builder, LAND);
    world.live(0.5);
    build_there(&mut world, a);
    let feet = host(&mut world, a).feet();
    // One more, past the reach: it stays whatever goes.
    let mut out = *host(&mut world, a).parts().all().next().unwrap().2;
    out.pose.at[0] += 64.0;
    out.shape = Shape::Image(PICTURE);
    host(&mut world, a).place_part(feet.seat, out).unwrap();
    world.live(0.3);
    let count = |world: &mut World, at| host(world, at).parts().all().count();
    let cells = solid(world.client(b), feet.seat);
    let left = |world: &mut World, at| {
        let cells = solid(world.client(at), feet.seat).len();
        (cells, count(world, at))
    };
    let whole = (cells.len(), 4);
    assert_eq!(left(&mut world, b), whole);

    ask(
        &mut world,
        a,
        json!({"type": "build.take", "tool": "volume"}),
    );
    ask(&mut world, a, json!({"type": "build.reach", "reach": 32}));
    world.live(0.3);
    let stands = json!({
        "cells": cells.len(), "parts": 1, "landmarks": 1, "portals": 1, "empty": 0
    });
    assert_eq!(within(&mut world, a), stands);
    ask(&mut world, a, json!({"type": "build.copy"}));
    world.live(0.3);
    let copied = heard(&mut world, a, "copied");
    assert_eq!(
        (&copied[0]["cells"], &copied[0]["parts"]),
        (&stands["cells"], &stands["parts"]),
        "a copy with that reach takes the same"
    );

    // The cells alone leave the parts where they are, and their volume goes.
    let raze =
        |cells: bool, parts: bool| json!({"type": "build.raze", "cells": cells, "parts": parts});
    let undo = json!({"type": "build.undo"});
    ask(&mut world, a, raze(true, false));
    world.live(0.5);
    assert_eq!(left(&mut world, b), (0, 4));
    assert!(!world.client(b).cells().covers(feet.seat, feet.point));
    // With no cell near, the parts are found all the same.
    let now = within(&mut world, a);
    assert_eq!((&now["cells"], &now["landmarks"]), (&json!(0), &json!(1)));
    ask(&mut world, a, raze(true, true));
    world.live(0.5);
    assert_eq!(left(&mut world, b), (0, 1));
    ask(&mut world, a, raze(true, true));
    assert_eq!(heard(&mut world, a, "refused")[0]["reason"], "empty");
    for _ in 0..2 {
        ask(&mut world, a, undo.clone());
        world.live(1.5);
    }
    assert_eq!(left(&mut world, b), whole);

    // The parts alone leave the cells.
    ask(&mut world, a, raze(false, true));
    world.live(0.5);
    assert_eq!(left(&mut world, b), (cells.len(), 1));
    ask(&mut world, a, undo.clone());
    world.live(1.5);
    world.client(a).drain_events();

    // Both at once are one change, taken back and put back as one.
    ask(&mut world, a, raze(true, true));
    world.live(0.5);
    assert_eq!(heard(&mut world, a, "razed").len(), 1);
    for at in [a, b] {
        assert_eq!(left(&mut world, at), (0, 1));
    }
    ask(&mut world, a, undo.clone());
    world.live(1.5);
    for at in [a, b] {
        assert_eq!(solid(world.client(at), feet.seat), cells);
        assert_eq!(count(&mut world, at), 4);
    }
    ask(&mut world, a, json!({"type": "build.redo"}));
    world.live(1.5);
    assert_eq!(left(&mut world, b), (0, 1));

    // Refused half way, all of it stands.
    ask(&mut world, a, undo);
    world.live(1.5);
    world.refuses = Some("remove_all");
    ask(&mut world, a, raze(true, true));
    world.live(1.5);
    assert_eq!(heard(&mut world, a, "refused").len(), 1);
    assert_eq!(solid(world.client(a), feet.seat), cells);
    assert_eq!(count(&mut world, a), 4);
}

#[test]
fn a_reach_cuts_through_a_volume_and_leaves_what_is_past_it() {
    let mut world = World::found();
    let a = world.enter(Level::Builder, LAND);
    world.live(0.5);
    let seat = host(&mut world, a).feet().seat;
    let cells = slab(&mut world, a);
    world.live(1.0);
    host(&mut world, a).take_brought();
    ask(
        &mut world,
        a,
        json!({"type": "build.take", "tool": "volume"}),
    );
    ask(&mut world, a, json!({"type": "build.reach", "reach": 32}));
    world.live(0.5);
    let reached = within(&mut world, a)["cells"].as_u64().unwrap() as usize;
    assert!(reached > 0 && reached < cells, "{reached} of {cells}");
    ask(&mut world, a, json!({"type": "build.raze"}));
    world.live(1.0);
    assert_eq!(solid(world.client(a), seat).len(), cells - reached);
    ask(&mut world, a, json!({"type": "build.undo"}));
    world.live(1.0);
    assert_eq!(solid(world.client(a), seat).len(), cells);
}
