//! A build seen alone: read from a file by a client with no world, stood on
//! a floor and turned about, with nothing of a planet drawn.

use client::{
    Cabinet, Client, Event, Feet, Frame, Input, Key, Level, Name, Part, PartPose, Portal, Recipe,
    Shape,
};
use serde_json::{Value, json};
use topology::SurfacePoint;
use voxel::{Gesture, Span};

const LAND: &str = "4-77AEYRG";

fn client() -> Client {
    let mut client = Client::new(Recipe::new(1)).expect("a world");
    client.plug(build_client::plugin());
    client
}

/// Lives half a second: its last frame, and what building said, in order.
fn lived(client: &mut Client, input: &mut Input) -> (Frame, Vec<Value>) {
    let mut frame = client.update(1.0 / 60.0, input);
    for _ in 0..30 {
        frame = client.update(1.0 / 60.0, input);
    }
    let events = client.drain_events().into_iter();
    let said = events.filter_map(|event| match event {
        Event::Plugin(event) => Some(event),
        _ => None,
    });
    (frame, said.collect())
}

/// The file of a wall so many blocks long, built and copied in a world.
fn wall(blocks: i32) -> Value {
    let mut client = client();
    client.go_to(LAND).expect("a place to stand");
    client.rehearse(Level::Builder);
    client.update(1.0 / 60.0, &mut Input::default());
    let mut host = client.host("build");
    let feet = host.feet();
    let [x, y] = [feet.point.u, feet.point.v].map(|n| n.floor() as i32);
    let z = (feet.height_m / topology::BLOCK_M).round() as i32 + 2;
    let point = SurfacePoint::new(feet.seat.sector(), f64::from(x), f64::from(y));
    host.open(feet.seat, point).unwrap();
    let span = Span::between([x, y, z], [x + blocks - 1, y, z + 3]);
    let wall = Gesture::Create { span, paint: 7 };
    assert_eq!(host.apply(feet.seat, &[wall]), Ok(true));
    client.command_json(&json!({"type": "build.reach", "reach": 30}).to_string());
    client.command_json(&json!({"type": "build.copy"}).to_string());
    lived(&mut client, &mut Input::default());
    client.command_json(&json!({"type": "build.write", "lengths": []}).to_string());
    let (_, said) = lived(&mut client, &mut Input::default());
    let written = said.iter().find(|event| event["type"] == "build.written");
    written.expect("a file")["head"].clone()
}

/// A client with no world, a file read and seen in it.
fn see(client: &mut Client, head: &Value) {
    see_with(client, head, 0);
}

/// The same, of a file with so many bytes after its head.
fn see_with(client: &mut Client, head: &Value, after: usize) {
    let text = head.as_str().unwrap();
    let length = text.len() / 4 * 3 - text.bytes().filter(|&c| c == b'=').count();
    let read = json!({"type": "build.read", "head": head, "length": length + after});
    client.command_json(&read.to_string());
    client.command_json(&json!({"type": "build.alone"}).to_string());
}

/// A part a block over the floor, so many blocks along from its middle.
fn standing(home: Feet, along: f64, shape: Shape) -> Part {
    let up = home.height_m / topology::BLOCK_M;
    Part {
        shape,
        pose: PartPose::upright([home.point.u + along, home.point.v, up + 1.0], [1.0; 3]),
        paint: 0,
        solid: false,
        shine: 0.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 1.0,
    }
}

fn refusals(said: &[Value]) -> usize {
    let refused = said.iter().filter(|event| event["type"] == "build.refused");
    refused.count()
}

#[test]
fn a_build_read_with_no_world_is_drawn_on_a_floor_and_nothing_of_a_planet() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    let (empty, _) = lived(&mut alone, &mut Input::default());
    assert_eq!(empty.volumes.len(), 1, "the floor alone");

    see(&mut alone, &wall(6));
    let (frame, said) = lived(&mut alone, &mut Input::default());
    assert_eq!(refusals(&said), 0, "{said:?}");
    assert!(frame.volumes.len() > 1, "the floor and the build");
    assert!(frame.patches.is_empty() && frame.shadow_patches.is_empty());
    assert!(frame.skinned.is_empty(), "no body");
}

#[test]
fn a_night_has_the_sun_under_it_and_the_moon_up_and_stays_for_the_next_build() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(4));
    let up = |frame: &scene::Frame| frame.camera.position.normalize().as_vec3();
    let (day, _) = lived(&mut alone, &mut Input::default());
    assert!(day.sun_direction.dot(up(&day)) > 0.5, "a morning");

    alone.command_json(r#"{"type":"set_light","light":"night"}"#);
    let night = |alone: &mut Client| {
        let (frame, _) = lived(alone, &mut Input::default());
        let up = up(&frame);
        let moon = (frame.moon.position - frame.camera.position).normalize();
        assert!(frame.sun_direction.dot(up) < -0.8, "the sun is under it");
        assert!(moon.as_vec3().dot(up) > 0.3, "the moon is up");
    };
    night(&mut alone);
    see(&mut alone, &wall(20));
    night(&mut alone);
}

#[test]
fn the_eye_turns_and_nears_and_a_wider_build_is_seen_from_farther() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(4));
    let mut input = Input::default();
    let (still, _) = lived(&mut alone, &mut input);
    input.look = [200.0, 0.0];
    let (turned, _) = lived(&mut alone, &mut input);
    assert!((turned.camera.position - still.camera.position).length() > 1.0);
    assert_eq!(turned.sun_direction, still.sun_direction);

    input.zoom = 6.0;
    let (near, _) = lived(&mut alone, &mut input);
    // The eye looks at the middle: how far off it is, by where two eyes
    // that look there cross.
    let ahead = near.camera.position - turned.camera.position;
    let toward = turned.camera.rotation * -glam::DVec3::Z;
    assert!(ahead.normalize().dot(toward) > 0.999, "straight ahead");

    // Another build takes the place of the first: it is seen anew, whole.
    see(&mut alone, &wall(20));
    let (wide, said) = lived(&mut alone, &mut input);
    assert_eq!(refusals(&said), 0, "{said:?}");
    let gone = (wide.camera.position - still.camera.position).length();
    assert!(gone > 1.0, "{gone}");
}

#[test]
fn a_world_shows_no_build_alone() {
    let head = wall(3);
    let mut world = client();
    world.go_to(LAND).unwrap();
    world.rehearse(Level::Builder);
    see(&mut world, &head);
    let (_, said) = lived(&mut world, &mut Input::default());
    assert_eq!(refusals(&said), 1, "{said:?}");
}

/// What a client said of a body walking what it sees alone, last.
fn walked(client: &mut Client) -> Option<bool> {
    let said = client.drain_events().into_iter().rev();
    said.into_iter().find_map(|event| match event {
        Event::AloneWalked { on } => Some(on),
        _ => None,
    })
}

#[test]
fn a_body_walks_the_floor_is_stopped_by_the_build_and_comes_back_when_it_falls() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(12));
    let mut input = Input::default();
    let (turned, _) = lived(&mut alone, &mut input);
    assert!(
        turned.boxes.is_empty() && turned.skinned.is_empty(),
        "no body"
    );
    let ground_m = alone.host("build").feet().height_m;

    alone.walk_alone(true);
    assert_eq!(walked(&mut alone), Some(true));
    let (walks, _) = lived(&mut alone, &mut input);
    assert!(
        !walks.boxes.is_empty() || !walks.skinned.is_empty(),
        "a body"
    );
    let start = alone.host("build").feet();
    assert!(
        start.height_m > ground_m + 10.0,
        "on the floor, not the ground"
    );

    // Ahead is the middle of the wall: it is met, and holds.
    input.key(Key::Forward, true);
    for _ in 0..600 {
        alone.update(1.0 / 60.0, &mut input);
    }
    let met = alone.host("build").feet();
    let went = (met.point.u - start.point.u).hypot(met.point.v - start.point.v);
    assert!(went > 3.0, "it walked {went} blocks");
    assert_eq!(met.height_m, start.height_m, "still on the floor");
    input.key(Key::Forward, false);

    // Back past the edge it falls, and is where it began.
    input.key(Key::Back, true);
    let mut fell = false;
    for _ in 0..3600 {
        alone.update(1.0 / 60.0, &mut input);
        let now = alone.host("build").feet();
        fell |= now.height_m < start.height_m - 1.0;
        if fell && now.height_m == start.height_m {
            break;
        }
    }
    let back = alone.host("build").feet();
    assert!(fell, "the floor has an edge");
    assert_eq!(back.height_m, start.height_m);
    let off = (back.point.u - start.point.u).hypot(back.point.v - start.point.v);
    assert!(off < 1.0, "{off} blocks off where it began");
    input.key(Key::Back, false);

    // Another build opened is turned about, and stands where the first did.
    see(&mut alone, &wall(6));
    let (turned, said) = lived(&mut alone, &mut input);
    assert_eq!(refusals(&said), 0, "{said:?}");
    assert!(turned.boxes.is_empty() && turned.skinned.is_empty());
    alone.walk_alone(true);
    assert_eq!(alone.host("build").feet().height_m, start.height_m);
}

/// A body on the floor of an empty view, walked back past its edge: under it
/// by the last frame, and where it began.
fn off_the_floor(alone: &mut Client, input: &mut Input) -> Feet {
    alone.stand_alone(LAND).unwrap();
    see(alone, &wall(12));
    lived(alone, input);
    alone.walk_alone(true);
    lived(alone, input);
    let start = alone.host("build").feet();
    input.key(Key::Back, true);
    for _ in 0..3600 {
        alone.update(1.0 / 60.0, input);
        if alone.host("build").feet().height_m < start.height_m {
            break;
        }
    }
    input.key(Key::Back, false);
    start
}

#[test]
fn a_body_that_left_the_floor_falls_a_while_and_goes_home_through_the_passage() {
    let (mut alone, mut input) = (client(), Input::default());
    let start = off_the_floor(&mut alone, &mut input);
    // Something in hand, and begun, as it leaves the floor.
    command(&mut alone, json!({"type": "build.take", "tool": "create"}));
    alone.update(1.0 / 60.0, &mut input);
    let hand = |alone: &mut Client| {
        let events = alone.drain_events().into_iter();
        let said: Vec<_> = events
            .filter(|e| !matches!(e, Event::Stats { .. }))
            .collect();
        let kept = |e: &Event| matches!(e, Event::Plugin(e) if e["type"] == "build.unsaved" && e["on"] == true);
        assert!(!said.iter().any(kept), "nothing built changed");
        said.into_iter().rev().find_map(|event| match event {
            Event::PointerChanged { plugin } => Some(plugin.is_some()),
            _ => None,
        })
    };
    assert_eq!(hand(&mut alone), Some(true), "a tool in hand");

    // It falls, seen by the same eye, and then the picture is drawn in.
    let (mut fell, mut low) = (0, start.height_m);
    let warp = loop {
        let frame = alone.update(1.0 / 60.0, &mut input);
        let now = alone.host("build").feet().height_m;
        assert!(now < low, "it falls on: {low} then {now}");
        (low, fell) = (now, fell + 1);
        if let Some(warp) = frame.warp {
            break warp;
        }
        assert!(fell < 60 * 4, "it is taken home");
    };
    assert!((130..=155).contains(&fell), "it fell {fell} frames");
    assert!(
        start.height_m - low > 30.0,
        "far enough to see it rise away"
    );
    assert!(warp.phase < 0.0, "falling in: {warp:?}");
    assert_eq!(hand(&mut alone), Some(false), "its hand is empty");

    // In, and out where it began, facing the build: a second more.
    let mut frames = 0;
    while alone.update(1.0 / 60.0, &mut input).warp.is_some() {
        frames += 1;
        assert!(frames < 80, "home is there already: no wait");
    }
    let back = alone.host("build").feet();
    assert_eq!(back.height_m, start.height_m, "on the floor");
    let off = (back.point.u - start.point.u).hypot(back.point.v - start.point.v);
    assert!(off < 0.1, "{off} blocks off where it began");
    hand(&mut alone);
}

#[test]
fn one_that_flies_under_the_floor_stays_there_and_falls_once_it_lets_go() {
    let (mut alone, mut input) = (client(), Input::default());
    let start = off_the_floor(&mut alone, &mut input);
    alone.command(client::Command::SetMode {
        mode: client::Mode::Fly,
    });
    for _ in 0..60 * 8 {
        assert!(alone.update(1.0 / 60.0, &mut input).warp.is_none());
    }
    assert!(alone.host("build").feet().height_m < start.height_m);
    alone.command(client::Command::SetMode {
        mode: client::Mode::Walk,
    });
    let taken = (0..60 * 4).any(|_| alone.update(1.0 / 60.0, &mut input).warp.is_some());
    assert!(taken, "it falls again, and goes home");
}

#[test]
fn whoever_looks_from_outside_leaves_the_fall_behind() {
    let (mut alone, mut input) = (client(), Input::default());
    off_the_floor(&mut alone, &mut input);
    while alone.update(1.0 / 60.0, &mut input).warp.is_none() {}
    alone.walk_alone(false);
    let seen = alone.update(1.0 / 60.0, &mut input);
    assert!(seen.warp.is_none() && alone.is_orbiting());
    let home = alone.host("build").alone_over().expect("seen alone");
    let floor = alone.host("build").corner(
        home.seat,
        [
            home.point.u as i32,
            home.point.v as i32,
            (home.height_m / topology::BLOCK_M) as i32,
        ],
    );
    assert!(
        seen.camera.position.length() > floor.length(),
        "over the floor"
    );
}

#[test]
fn one_entered_before_it_is_first_seen_is_walked_from_the_first_frame() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    alone.walk_alone(true);
    assert_eq!(walked(&mut alone), Some(true));
    lived(&mut alone, &mut Input::default());
    assert!(!alone.is_orbiting(), "the first frame took the body out");
}

fn command(client: &mut Client, body: Value) {
    client.command_json(&body.to_string());
}

/// The last a client said under a name.
fn last(said: &[Value], kind: &str) -> Option<Value> {
    said.iter().rfind(|event| event["type"] == kind).cloned()
}

/// Saves all that is seen alone: what it holds, and the head of its file.
fn save(client: &mut Client) -> (Value, Value) {
    command(client, json!({"type": "build.gather"}));
    let (_, said) = lived(client, &mut Input::default());
    let gathered = last(&said, "build.gathered").expect("something stands");
    command(
        client,
        json!({"type": "build.write", "lengths": [], "whole": true}),
    );
    let (_, said) = lived(client, &mut Input::default());
    let written = last(&said, "build.written").expect("a file");
    assert!(written["at"].is_u64(), "at which change it stood");
    let head = written["head"].clone();
    (gathered, head)
}

fn opened(head: &Value) -> buildfile::Build {
    let head = build_client::from_base64(head.as_str().unwrap()).unwrap();
    let length = head.len() as u64;
    buildfile::open(&head, length).expect("a build").build
}

#[test]
fn a_file_opened_and_saved_again_is_the_same_build_on_the_same_ground() {
    let was = wall(9);
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &was);
    let (_, once) = save(&mut alone);
    let (was, once_read) = (opened(&was), opened(&once));
    assert_eq!(was.generator, once_read.generator);
    assert_eq!(
        was.chunks().collect::<Vec<_>>(),
        once_read.chunks().collect::<Vec<_>>()
    );
    let (was, now) = (was.ground.unwrap(), once_read.ground.unwrap());
    assert_eq!((was.corner, was.across), (now.corner, now.across));
    for (was, now) in was.heights.iter().zip(&now.heights) {
        assert!((was - now).abs() < 1e-3, "{was} {now}");
    }
}

#[test]
fn from_nothing_a_platform_and_a_stroke_are_built_on_the_floor_undone_and_saved() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    let mut input = Input::default();
    lived(&mut alone, &mut input);
    assert!(alone.is_orbiting());

    // A tool in hand, taken by its key as in a world, works from the body.
    input.code("KeyB", client::Chord::default(), true);
    input.code("KeyB", client::Chord::default(), false);
    lived(&mut alone, &mut input);
    assert!(!alone.is_orbiting());
    let host = alone.host("build");
    let (feet, floor) = (host.feet(), host.alone_over().unwrap());
    assert!(
        (feet.height_m - floor.height_m).abs() < 1e-6,
        "on the floor"
    );
    assert_eq!(
        host.ground(feet.seat, feet.point),
        floor.height_m / topology::BLOCK_M
    );
    let over = host.cells().bounds_over(feet.seat, feet.point);
    assert!(over.is_some(), "the floor is room to build in");
    // The pointer on the floor meets it.
    let eye = host.body().position + host.body().up;
    let aim = host.sight(eye, -host.body().up, None).aim();
    let floor_cell = (floor.height_m / topology::BLOCK_M).round() as i32 - 1;
    assert_eq!(aim.map(|aim| aim.hit.cell[2]), Some(floor_cell));

    command(&mut alone, json!({"type": "build.platform", "side": 8}));
    command(&mut alone, json!({"type": "build.lay", "base": "solid"}));
    let (_, said) = lived(&mut alone, &mut input);
    assert_eq!(refusals(&said), 0, "{said:?}");
    let unsaved = last(&said, "build.unsaved").unwrap();
    assert_eq!(unsaved["on"], true);
    let laid = unsaved["at"].clone();
    let (gathered, head) = save(&mut alone);
    assert_eq!(gathered["cells"], 64, "a slab on the floor, and no pillar");
    let host = alone.host("build");
    let stands = host.feet().height_m - floor.height_m;
    assert!((stands - topology::BLOCK_M).abs() < 1e-6, "{stands} on it");
    let (_, said) = lived(&mut alone, &mut input);
    assert!(last(&said, "build.unsaved").is_none(), "said once saved");

    // Undone it is another build than the saved one, and put back the same.
    input.key(client::Key::Undo, true);
    let (_, said) = lived(&mut alone, &mut input);
    assert_eq!(last(&said, "build.unsaved").unwrap()["on"], true);
    input.key(client::Key::Redo, true);
    let (_, said) = lived(&mut alone, &mut input);
    let again = last(&said, "build.unsaved").unwrap();
    assert_eq!([&again["on"], &again["at"]], [&json!(false), &laid]);

    // Opened again there is nothing to undo, and no tool in hand.
    see(&mut alone, &head);
    let (_, said) = lived(&mut alone, &mut input);
    assert_eq!(refusals(&said), 0, "{said:?}");
    assert_eq!(alone.host("build").history(), (false, false));
    assert!(alone.is_orbiting() && !alone.pointing());
}

#[test]
fn a_portal_a_file_brings_is_saved_back_leading_to_the_same_landmark() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    lived(&mut alone, &mut Input::default());
    let mut host = alone.host("build");
    let home = host.alone_over().unwrap();
    let stands = |along: f64, shape: Shape| standing(home, along, shape);
    // Another landmark first, so leading to the right one is told apart.
    let named = |name: &str| Shape::Landmark(Name::new(name).unwrap());
    host.place_part(home.seat, stands(4.0, named("other")))
        .unwrap();
    let to = host
        .place_part(home.seat, stands(-4.0, named("square")))
        .unwrap();
    let portal = Portal {
        to: Some(to),
        rim: 7,
    };
    host.place_part(home.seat, stands(0.0, Shape::Portal(portal)))
        .unwrap();
    let (gathered, once) = save(&mut alone);
    assert_eq!(
        (&gathered["parts"], &gathered["astray"]),
        (&3.into(), &0.into())
    );

    let mut again = client();
    again.stand_alone(LAND).unwrap();
    see(&mut again, &once);
    let (gathered, twice) = save(&mut again);
    assert_eq!(
        (&gathered["parts"], &gathered["astray"]),
        (&3.into(), &0.into())
    );
    let read = opened(&twice);
    assert_eq!(opened(&once).parts(), read.parts());
    let leads = read.parts().iter().find_map(|part| match part.shape {
        Shape::Portal(portal) => portal.to,
        _ => None,
    });
    let to = &read.parts()[leads.expect("it leads").0 as usize - 1];
    assert_eq!(to.shape, named("square"));
}

#[test]
fn a_build_names_the_cartridge_of_its_cabinet_among_the_files_it_brings() {
    let cart = format!("{}.wasm", "ab".repeat(32));
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    lived(&mut alone, &mut Input::default());
    let mut host = alone.host("build");
    let home = host.alone_over().unwrap();
    let cabinet = Shape::Cabinet(Cabinet {
        cart: Cabinet::cart_of(&format!("asset://{cart}")),
        skin: None,
    });
    host.place_part(home.seat, standing(home, 0.0, cabinet))
        .unwrap();
    command(&mut alone, json!({"type": "build.gather"}));
    let (_, said) = lived(&mut alone, &mut Input::default());
    let gathered = last(&said, "build.gathered").unwrap();
    assert_eq!(gathered["files"], json!([cart]));

    // The file holds its bytes, and a client told of no game reads it there.
    let write = json!({"type": "build.write", "lengths": [5], "whole": true});
    command(&mut alone, write);
    let (_, said) = lived(&mut alone, &mut Input::default());
    let head = last(&said, "build.written").unwrap()["head"].clone();
    let head = build_client::from_base64(head.as_str().unwrap()).unwrap();
    let length = head.len() as u64;
    let read = buildfile::open(&head, length + 5).unwrap();
    assert_eq!(read.files[0].name, cart);
    assert_eq!(read.files[0].bytes, length..length + 5);
    assert_eq!(read.build.parts()[0].shape, cabinet);
}

/// The meshes under a build whose one part is so many blocks a side, and the
/// eye that sees it. The part hangs by its middle, far from where it is kept.
fn a_part_of(blocks: f64) -> (Vec<scene::VolumeMesh>, glam::DVec3, Vec<glam::DVec3>) {
    let head = file_of(Shape::Cube, blocks);
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    alone.update(1.0 / 60.0, &mut Input::default());
    alone.drain_volume_changes();
    see(&mut alone, &head);
    let (frame, said) = lived(&mut alone, &mut Input::default());
    assert_eq!(refusals(&said), 0, "{said:?}");
    let changes = alone.drain_volume_changes().into_iter();
    let meshes = changes.filter_map(|change| match change {
        scene::VolumeChange::Add(_, mesh) => Some(mesh),
        _ => None,
    });
    let stands = frame.models[0].transform;
    let corners = (0..8).map(|n| {
        let side = |bit: u32| f64::from(n >> bit & 1);
        stands.transform_point3(glam::DVec3::new(side(0) - 0.5, side(1) - 0.5, side(2)))
    });
    (meshes.collect(), frame.camera.position, corners.collect())
}

/// The file of one part so many blocks across, its files said to weigh a byte.
fn file_of(shape: Shape, blocks: f64) -> Value {
    let part = Part {
        pose: PartPose::upright([0.0, 0.0, -blocks + 4.0], [blocks; 3]),
        shape,
        paint: 0,
        solid: true,
        shine: 0.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 1.0,
    };
    let mut build = buildfile::Build::new(3);
    build.take_parts(&[(client::PartId(1), part)]);
    let lengths = vec![1; build.files().len()];
    json!(build_client::base64(&build.write(&lengths).unwrap()))
}

#[test]
fn a_part_as_large_as_one_may_be_is_seen_from_out_of_it_on_a_floor_a_phone_holds() {
    let (meshes, eye, corners) = a_part_of(part::MAX_SCALE);
    let middle = corners.iter().sum::<glam::DVec3>() / 8.0;
    let round = (corners.iter()).fold(0.0, |far, at| f64::max(far, (*at - middle).length()));
    assert!((eye - middle).length() > round, "the eye is out of it");
    let bytes = |mesh: &scene::VolumeMesh| size_of_val(&mesh.vertices[..]);
    let heaviest = meshes.iter().map(bytes).max().expect("a floor");
    assert!(heaviest < 8 << 20, "{heaviest} bytes in one buffer");
    // The floor goes on past the part on every side.
    let across = |mesh: &scene::VolumeMesh| {
        let at = |vertex: &scene::VolumeVertex| glam::Vec3::from(vertex.position);
        let far = mesh
            .vertices
            .iter()
            .map(|v| (at(v) - at(&mesh.vertices[0])).length());
        far.fold(0.0, f32::max)
    };
    let widest = meshes.iter().map(across).fold(0.0, f32::max);
    assert!(f64::from(widest) > part::MAX_SCALE * topology::BLOCK_M * 1.7 * 1.41);
}

#[test]
fn the_floor_is_whole_and_every_side_of_it_faces_out() {
    let (meshes, eye, _) = a_part_of(6.0);
    let vast = |mesh: &&scene::VolumeMesh| mesh.vertices.len();
    let floor = meshes.iter().max_by_key(vast).unwrap();
    let at = |n: u32| glam::Vec3::from(floor.vertices[n as usize].position);
    let mut seen_m2 = 0.0;
    for corners in floor.indices.chunks(3) {
        let [a, b, c] = [at(corners[0]), at(corners[1]), at(corners[2])];
        let wound = (b - a).cross(c - a);
        let normal = glam::Vec3::from(floor.vertices[corners[0] as usize].normal);
        assert!(wound.normalize().dot(normal) > 0.999, "wound as it faces");
        let toward = (eye - floor.origin).as_vec3() - a;
        seen_m2 += f32::from(u8::from(normal.dot(toward) > 0.0)) * wound.length() / 2.0;
    }
    // Its top is seen whole, by an eye over it: whole plots of 32 m.
    assert!(seen_m2 >= 32.0 * 32.0, "{seen_m2}");
}

#[test]
fn what_is_built_from_inside_is_what_the_eye_turns_about_once_it_is_out() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    let mut input = Input::default();
    lived(&mut alone, &mut input);
    alone.walk_alone(true);
    lived(&mut alone, &mut input);

    // A tower far from the middle of the empty floor.
    let mut host = alone.host("build");
    let home = host.alone_over().expect("seen alone");
    let [x, y] = [home.point.u, home.point.v].map(|n| n.floor() as i32);
    let z = (home.height_m / topology::BLOCK_M).round() as i32;
    let span = Span::between([x + 14, y, z], [x + 15, y + 1, z + 5]);
    let tower = Gesture::Create { span, paint: 7 };
    assert_eq!(host.apply(home.seat, &[tower]), Ok(true));
    let [low, high] = [span.min, span.max.map(|n| n + 1)].map(|p| host.corner(home.seat, p));
    let middle = (low + high) / 2.0;
    let end = span.max.map(|n| n + 1);
    let corners = [0, 1, 2, 3, 4, 5, 6, 7].map(|corner| {
        let side = |axis: usize| [span.min, end][corner >> axis & 1][axis];
        host.corner(home.seat, [side(0), side(1), side(2)])
    });

    // Its picture is of all of it from out of it, though a body walks it yet.
    let picture = alone.portrait().expect("a picture");
    assert!(picture.skinned.is_empty() && picture.boxes.is_empty());
    let (walked, _) = lived(&mut alone, &mut input);
    assert!(!walked.boxes.is_empty() || !walked.skinned.is_empty());

    alone.walk_alone(false);
    let (seen, _) = lived(&mut alone, &mut input);
    let away = |eye: glam::DVec3| (middle - eye).normalize();
    let side = away(picture.camera.position).dot(away(seen.camera.position));
    assert!(side > 0.9999, "from the side it is seen from");
    for corner in corners {
        let at = picture.camera.rotation.inverse() * (corner - picture.camera.position);
        let up = (at.y / -at.z).abs() / (f64::from(picture.camera.fov_y) / 2.0).tan();
        assert!(up < 1.0, "a corner out of the picture: {up}");
    }
    let toward = middle - seen.camera.position;
    let ahead = seen.camera.rotation * -glam::DVec3::Z;
    assert!(toward.normalize().dot(ahead) > 0.9999, "in the middle");
    assert!(toward.length() < 8.0, "as near as a tower asks: {toward}");
}

#[test]
fn a_build_stands_once_the_files_its_parts_show_came() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    let mut input = Input::default();
    let mut settles = |alone: &mut Client| {
        let mut asked = Vec::new();
        for _ in 0..30 {
            alone.update(1.0 / 60.0, &mut input);
            asked.extend(alone.drain_asset_requests());
        }
        let said = alone.drain_events();
        let settled = said.iter().any(|event| matches!(event, Event::Settled));
        (settled, asked)
    };
    let (_, asked) = settles(&mut alone);
    for request in asked {
        alone.asset_loaded(request.id, Err("no such file".into()));
    }
    assert!(settles(&mut alone).0, "an empty floor is all there is");
    // The byte its model weighs follows the head.
    let head = file_of(Shape::Vox([7; 32]), 6.0);
    see_with(&mut alone, &head, 1);
    let (settled, asked) = settles(&mut alone);
    assert!(!settled, "its model is on its way");
    let model = asked.iter().find(|request| request.path.ends_with(".vox"));
    alone.asset_loaded(model.expect("asked for").id, Err("unread".into()));
    assert!(settles(&mut alone).0, "no file is awaited");
}

/// How high the lowest cell a floor holds up is, and what stands over it:
/// how many cells, and parts.
fn standing_there(alone: &mut Client) -> (i32, usize, usize) {
    let host = alone.host("build");
    let seat = host.alone_over().unwrap().seat;
    let everywhere = Span {
        min: [i32::MIN / 2; 3],
        max: [i32::MAX / 2; 3],
    };
    let chunks = host.cells().stored(seat, everywhere);
    let cells = chunks.map(|(_, cells)| cells.iter().filter(|cell| !cell.is_air()).count());
    let (cells, parts) = (cells.sum(), host.parts().all().count());
    (host.floor().unwrap(), cells, parts)
}

#[test]
fn a_cut_takes_what_stands_under_it_brings_the_rest_to_the_floor_and_is_one_change() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(6));
    let mut input = Input::default();
    lived(&mut alone, &mut input);
    // One item stands low and one high: a part leaves by where it stands.
    let mut host = alone.host("build");
    let home = host.alone_over().unwrap();
    for up in [0.0, 2.0] {
        let mut part = standing(home, 0.0, Shape::Cube);
        part.pose.at[2] += up;
        host.place_part(home.seat, part).unwrap();
    }
    let whole = standing_there(&mut alone);
    assert_eq!(whole, (whole.0, 24, 2));
    let unsaved = |said: &[Value]| last(said, "build.unsaved").map(|event| event["on"].clone());

    let (_, before) = save(&mut alone);
    command(&mut alone, json!({"type": "build.take", "tool": "volume"}));
    command(&mut alone, json!({"type": "build.cut", "height": 0}));
    let (frame, said) = lived(&mut alone, &mut input);
    let cuts = last(&said, "build.cuts").unwrap()["now"].clone();
    assert_eq!([&cuts["height"], &cuts["cells"], &cuts["parts"]], [0, 0, 0]);
    assert_eq!(cuts["most"], 3, "something is always left");
    assert!(frame.ghost.is_none(), "nothing would leave");
    command(&mut alone, json!({"type": "build.cut_off"}));
    let (_, said) = lived(&mut alone, &mut input);
    assert_eq!(refusals(&said), 1);

    command(&mut alone, json!({"type": "build.cut", "height": 0}));
    command(&mut alone, json!({"type": "build.cut", "height": 2}));
    let (frame, said) = lived(&mut alone, &mut input);
    let cuts = last(&said, "build.cuts").unwrap()["now"].clone();
    assert_eq!([&cuts["cells"], &cuts["parts"]], [12, 1]);
    assert!(frame.ghost.is_some(), "what would leave is shown");
    assert_eq!(standing_there(&mut alone), whole, "and nothing left yet");

    command(&mut alone, json!({"type": "build.cut_off"}));
    let (frame, said) = lived(&mut alone, &mut input);
    assert!(last(&said, "build.cuts").unwrap()["now"].is_null() && frame.ghost.is_none());
    assert_eq!(standing_there(&mut alone), (whole.0 + 2, 12, 1));
    assert_eq!(unsaved(&said), Some(json!(true)));
    let (_, cut) = save(&mut alone);
    let kept = opened(&cut);
    assert_eq!(kept.parts().len(), 1);

    // One undo brings all of it back, and one redo takes it again.
    command(&mut alone, json!({"type": "build.undo"}));
    lived(&mut alone, &mut input);
    assert_eq!(standing_there(&mut alone), whole);
    let (_, again) = save(&mut alone);
    assert_eq!(opened(&again), opened(&before));
    command(&mut alone, json!({"type": "build.redo"}));
    lived(&mut alone, &mut input);
    assert_eq!(standing_there(&mut alone), (whole.0 + 2, 12, 1));
    assert!(alone.host("build").feet().height_m >= f64::from(whole.0 + 2) * topology::BLOCK_M);
}

#[test]
fn a_world_takes_no_cut() {
    let mut client = client();
    client.go_to(LAND).expect("a place to stand");
    client.rehearse(Level::Builder);
    client.update(1.0 / 60.0, &mut Input::default());
    command(&mut client, json!({"type": "build.take", "tool": "volume"}));
    command(&mut client, json!({"type": "build.cut", "height": 2}));
    let (_, said) = lived(&mut client, &mut Input::default());
    let refused = last(&said, "build.refused").expect("a refusal");
    assert_eq!(refused["reason"], "world");
}

#[test]
fn a_body_goes_on_from_where_it_is_when_what_it_walks_is_seen_again() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    lived(&mut alone, &mut input);
    alone.walk_alone(true);
    command(&mut alone, json!({"type": "build.take", "tool": "delete"}));
    lived(&mut alone, &mut input);
    let start = alone.host("build").feet();
    let apart = |a: Feet, b: Feet| (a.point.u - b.point.u).hypot(a.point.v - b.point.v);
    let again = |client: &mut Client, input: &mut Input, head: &Value| {
        let text = head.as_str().unwrap();
        let length = text.len() / 4 * 3 - text.bytes().filter(|&c| c == b'=').count();
        let read = json!({"type": "build.read", "head": head, "length": length});
        command(client, read);
        command(client, json!({"type": "build.alone", "stays": true}));
        lived(client, input).1
    };

    // A wall that stands clear of it.
    let said = again(&mut alone, &mut input, &wall(12));
    assert_eq!(refusals(&said), 0, "{said:?}");
    assert!(!alone.is_orbiting(), "it walks on");
    assert!(apart(alone.host("build").feet(), start) < 0.01);
    let hand = last(&said, "build.hand").expect("the hand told");
    assert_eq!(hand["tool"], "delete", "its tool in its hand");

    // One that stands where the body came to be: over the middle of the floor.
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    lived(&mut alone, &mut input);
    alone.walk_alone(true);
    let mut host = alone.host("build");
    let home = host.alone_over().expect("seen alone");
    let [x, y] = [home.point.u, home.point.v].map(|n| n.floor() as i32);
    let z = (home.height_m / topology::BLOCK_M).round() as i32;
    let span = Span::between([x - 2, y - 2, z], [x + 2, y + 2, z + 4]);
    let block = Gesture::Create { span, paint: 7 };
    assert_eq!(host.apply(home.seat, &[block]), Ok(true));
    let (_, block) = save(&mut alone);
    alone.host("build").take_back().unwrap();
    let off = |alone: &mut Client| apart(alone.host("build").feet(), home);
    input.key(Key::Forward, true);
    let mut near = f64::INFINITY;
    while off(&mut alone) < near {
        near = off(&mut alone);
        alone.update(1.0 / 60.0, &mut input);
    }
    input.key(Key::Forward, false);
    assert!(near < 1.0, "in the middle: {near}");
    again(&mut alone, &mut input, &block);
    assert!(!alone.is_orbiting());
    assert!(off(&mut alone) > 4.0, "out of the block");
}

/// Whether the last of what a client said put its eye off the middle.
fn panned(client: &mut Client) -> Option<bool> {
    client
        .drain_events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            Event::AlonePanned { on } => Some(on),
            _ => None,
        })
}

#[test]
fn the_eye_from_outside_is_moved_with_the_pointer_and_sent_back() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(40));
    let first = lived(&mut alone, &mut input).0.camera;
    let ahead = |camera: &scene::Camera| camera.rotation * -glam::DVec3::Z;

    // What the eye turns about goes along with the pointer, one to one.
    input.pan = [0.1, 0.0];
    let moved = alone.update(1.0 / 60.0, &mut input).camera;
    assert_eq!(panned(&mut alone), Some(true));
    assert_eq!(moved.rotation, first.rotation, "it turns nothing");
    let by = first.rotation.inverse() * (moved.position - first.position);
    assert!(
        by.x < -0.1 && by.y.abs() < 1e-6 && by.z.abs() < 1e-6,
        "{by}"
    );

    // It turns about the new point: the same one stays ahead of it.
    input.drag = [0.2, 0.0];
    let turned = alone.update(1.0 / 60.0, &mut input).camera;
    let away = |camera: &scene::Camera, far: f64| camera.position + ahead(camera) * far;
    let far = (0..4000).map(|n| f64::from(n) * 0.05).min_by(|&a, &b| {
        let apart = |far| (away(&moved, far) - away(&turned, far)).length();
        apart(a).total_cmp(&apart(b))
    });
    let far = far.unwrap();
    assert!((away(&moved, far) - away(&turned, far)).length() < 0.1);

    // However far it is taken, it stays by what is built and over the floor.
    for _ in 0..200 {
        input.pan = [0.3, -0.3];
        alone.update(1.0 / 60.0, &mut input);
    }
    let last = alone.update(1.0 / 60.0, &mut input).camera;
    let strayed = (away(&last, far) - away(&first, far)).length();
    assert!(strayed > 1.0 && strayed < 14.0, "{strayed}");

    // Sent back it is where it opened, from the side it is on.
    input.zoom = 3.0;
    alone.update(1.0 / 60.0, &mut input);
    alone.centre_alone();
    let back = lived(&mut alone, &mut input).0.camera;
    assert_eq!(back.rotation, last.rotation);
    let apart =
        |camera: &scene::Camera| (camera.position + ahead(camera) * far) - away(&first, far);
    assert!(apart(&back).length() < 0.1, "{}", apart(&back));
}

#[test]
fn moving_the_eye_changes_nothing_that_is_saved() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(12));
    lived(&mut alone, &mut input);
    input.pan = [0.2, 0.1];
    let (_, said) = lived(&mut alone, &mut input);
    assert!(last(&said, "build.unsaved").is_none(), "{said:?}");
}

#[test]
fn what_two_builds_hold_stands_where_it_stood_when_one_is_seen_again_as_the_other() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(12));
    alone.walk_alone(true);
    lived(&mut alone, &mut input);
    let solid = |client: &mut Client| {
        let home = client.host("build").alone_over().expect("seen alone");
        let [x, y] = [home.point.u, home.point.v].map(|n| n.floor() as i32);
        let z = (home.height_m / topology::BLOCK_M).round() as i32;
        let around = Span::between([x - 60, y - 60, z], [x + 60, y + 60, z + 8]);
        let cells = client.cells();
        let solid = around.cells();
        let solid = solid.filter(|&at| !cells.cell(home.seat.sector(), at).is_air());
        solid.collect::<std::collections::BTreeSet<_>>()
    };
    let was = solid(&mut alone);
    assert_eq!(
        was.len(),
        44,
        "eleven columns of the wall, as they were copied"
    );
    let (_, before) = save(&mut alone);

    // A tower far to one side of it: the middle of all of it is elsewhere.
    let mut host = alone.host("build");
    let home = host.alone_over().unwrap();
    let [x, y, z] = *was.first().unwrap();
    let span = Span::between([x + 24, y, z], [x + 25, y + 1, z + 5]);
    let tower = Gesture::Create { span, paint: 7 };
    assert_eq!(host.apply(home.seat, &[tower]), Ok(true));
    let grown = solid(&mut alone);
    let (_, after) = save(&mut alone);

    // There and back, as by another page's save or by going back.
    for (head, stands) in [(&before, &was), (&after, &grown), (&before, &was)] {
        let text = head.as_str().unwrap();
        let length = text.len() / 4 * 3 - text.bytes().filter(|&c| c == b'=').count();
        let read = json!({"type": "build.read", "head": head, "length": length});
        command(&mut alone, read);
        command(&mut alone, json!({"type": "build.alone", "stays": true}));
        lived(&mut alone, &mut input);
        assert_eq!(&solid(&mut alone), stands);
    }
}

#[test]
fn what_is_ahead_is_held_in_the_part_a_panel_leaves_clear() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(12));
    alone.set_view([390, 844]);
    for walks in [false, true] {
        alone.walk_alone(walks);
        alone.set_clear(None);
        let was = lived(&mut alone, &mut input).0.camera;
        // Where the point ahead of the eye was is seen now: from the middle
        // of the view, right and up, of half of it.
        let seen = |camera: &scene::Camera| {
            let ahead = was.rotation * -glam::DVec3::Z;
            let at = camera.rotation.inverse() * ahead;
            let high = (f64::from(camera.fov_y) / 2.0).tan() * -at.z;
            [at.x / high / (390.0 / 844.0), at.y / high]
        };
        alone.set_clear(Some([0.0, 100.0, 390.0, 480.0]));
        lived(&mut alone, &mut input);
        let now = lived(&mut alone, &mut input).0.camera;
        assert_eq!(now.position, was.position);
        let ([x, y], over) = (seen(&now), 1.0 - 580.0 / 844.0);
        assert!(x.abs() < 1e-6 && (y - over).abs() < 1e-6, "{x} {y}");
        alone.set_clear(None);
        lived(&mut alone, &mut input);
        let back = lived(&mut alone, &mut input).0.camera;
        assert_eq!(back.rotation, was.rotation);
    }
}

#[test]
fn a_hand_may_work_from_outside_with_the_body_in_it_and_goes_back_where_it_was_taken() {
    for walked in [false, true] {
        let (mut alone, mut input) = (client(), Input::default());
        alone.stand_alone(LAND).unwrap();
        see(&mut alone, &wall(12));
        command(&mut alone, json!({"type": "work_from_outside", "on": true}));
        lived(&mut alone, &mut input);
        alone.walk_alone(walked);
        let before = lived(&mut alone, &mut input).0.camera;
        assert!(!alone.is_seen_from_outside());
        command(&mut alone, json!({"type": "build.take", "tool": "volume"}));
        lived(&mut alone, &mut input);
        assert!(alone.is_seen_from_outside() && !alone.is_orbiting());
        // The body walks by the stick, away from an eye that stays.
        let (eye, stood) = (
            lived(&mut alone, &mut input).0.camera,
            alone.host("build").feet(),
        );
        input.key(Key::Forward, true);
        for _ in 0..10 {
            lived(&mut alone, &mut input);
        }
        input.key(Key::Forward, false);
        let far = |feet: Feet| {
            let at = |feet: Feet| glam::DVec2::new(feet.point.u, feet.point.v);
            at(feet).distance(at(stood))
        };
        assert!(far(alone.host("build").feet()) > 1.0);
        assert_eq!(
            lived(&mut alone, &mut input).0.camera.position,
            eye.position
        );
        command(&mut alone, json!({"type": "put_down"}));
        lived(&mut alone, &mut input);
        assert!(!alone.is_seen_from_outside());
        assert_eq!(alone.is_orbiting(), !walked);
        if !walked {
            let after = lived(&mut alone, &mut input).0.camera;
            assert!(after.position.distance(before.position) < 1e-6);
        }
    }
}

#[test]
fn a_build_carried_is_seen_whole_from_outside_beside_what_stands() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(12));
    lived(&mut alone, &mut input);
    command(&mut alone, json!({"type": "work_from_outside", "on": true}));
    command(&mut alone, json!({"type": "build.take", "tool": "volume"}));
    let settled = |alone: &mut Client, input: &mut Input| {
        for _ in 0..6 {
            lived(alone, input);
        }
        lived(alone, input).0.camera
    };
    let before = settled(&mut alone, &mut input);
    command(&mut alone, json!({"type": "build.bring"}));
    command(&mut alone, json!({"type": "build.shift", "by": [60, 0, 0]}));
    let carried = settled(&mut alone, &mut input);
    let went = |to: &scene::Camera| to.position.distance(before.position);
    assert!(went(&carried) > 20.0, "{} m", went(&carried));
    assert_eq!(carried.rotation, before.rotation, "from the same side");

    // Put down, it sees what it saw.
    command(&mut alone, json!({"type": "build.drop"}));
    let dropped = settled(&mut alone, &mut input);
    assert!(went(&dropped) < 0.1, "{} m", went(&dropped));

    // Stood, it goes on seeing both.
    command(&mut alone, json!({"type": "build.bring"}));
    command(&mut alone, json!({"type": "build.shift", "by": [60, 0, 0]}));
    settled(&mut alone, &mut input);
    command(&mut alone, json!({"type": "build.stand"}));
    let stood = settled(&mut alone, &mut input);
    assert!(went(&stood) > 20.0, "{} m", went(&stood));
    // And the hand put down turns about the same, with no jump.
    command(&mut alone, json!({"type": "put_down"}));
    let out = settled(&mut alone, &mut input);
    assert!(alone.is_orbiting());
    assert!(
        out.position.distance(stood.position) < 0.1,
        "it jumped {} m",
        out.position.distance(stood.position)
    );
}

#[test]
fn the_edge_of_the_floor_stops_a_body_seen_from_outside() {
    let (mut alone, mut input) = (client(), Input::default());
    alone.stand_alone(LAND).unwrap();
    see(&mut alone, &wall(12));
    lived(&mut alone, &mut input);
    command(&mut alone, json!({"type": "work_from_outside", "on": true}));
    command(&mut alone, json!({"type": "build.take", "tool": "volume"}));
    lived(&mut alone, &mut input);
    let floor_m = alone.host("build").feet().height_m;
    for way in [Key::Back, Key::Left] {
        input.key(way, true);
        for _ in 0..60 {
            lived(&mut alone, &mut input);
            let feet = alone.host("build").feet();
            assert!((feet.height_m - floor_m).abs() < 0.3, "{}", feet.height_m);
        }
        input.key(way, false);
    }
    assert!(alone.is_seen_from_outside(), "its hand keeps what it had");
}

#[test]
fn what_is_another_persons_is_seen_and_walked_and_neither_changed_nor_copied() {
    let mut alone = client();
    alone.stand_alone(LAND).unwrap();
    alone.only_look();
    see(&mut alone, &wall(6));
    let (frame, said) = lived(&mut alone, &mut Input::default());
    assert_eq!(refusals(&said), 0, "{said:?}");
    assert!(frame.volumes.len() > 1, "the build is seen");
    alone.walk_alone(true);
    lived(&mut alone, &mut Input::default());
    assert!(!alone.is_orbiting(), "and walked");

    let level = |said: &[Value]| {
        let refused = said.iter().filter(|event| event["type"] == "build.refused");
        refused.filter(|event| event["reason"] == "level").count()
    };
    for asked in [
        json!({"type": "build.lay", "base": "solid"}),
        json!({"type": "build.copy"}),
        json!({"type": "build.cut", "height": 1}),
        json!({"type": "build.gather"}),
    ] {
        command(&mut alone, asked.clone());
        let (_, said) = lived(&mut alone, &mut Input::default());
        assert_eq!(level(&said), 1, "{asked}: {said:?}");
    }
    let host = &mut alone.host("build");
    let home = host.alone_over().unwrap();
    let span = Span::between([0; 3], [1; 3]);
    let stroke = Gesture::Create { span, paint: 7 };
    assert!(host.apply(home.seat, &[stroke]).is_err(), "nor by a stroke");
}
