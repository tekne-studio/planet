//! A build seen alone: read from a file by a client with no world, stood on
//! a floor and turned about, with nothing of a planet drawn.

use client::{Client, Event, Frame, Input, Key, Level, Recipe};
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
    let text = head.as_str().unwrap();
    let length = text.len() / 4 * 3 - text.bytes().filter(|&c| c == b'=').count();
    let read = json!({"type": "build.read", "head": head, "length": length});
    client.command_json(&read.to_string());
    client.command_json(&json!({"type": "build.alone"}).to_string());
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
