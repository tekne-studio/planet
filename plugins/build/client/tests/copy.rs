//! A copy of what stands around the body, written to a file and read back:
//! whatever volumes it stands in, in the place it had from the feet.

use buildfile::Opened;
use client::{Client, Event, Input, Level, Part, PartId, PartPose, Recipe, Seat, Shape};
use part::{ContentId, ImageKind, Media, Name, Portal};
use serde_json::{Value, json};
use topology::SurfacePoint;
use voxel::{Gesture, Span};

/// A client that stands in for its world, on dry land.
fn standing(level: Level) -> Client {
    let mut client = Client::new(Recipe::new(1)).expect("a world");
    client.plug(build_client::plugin());
    client.go_to("4-77AEYRG").expect("a place to stand");
    client.update(1.0 / 60.0, &mut Input::default());
    client.rehearse(level);
    client.drain_events();
    client
}

/// Lives a second, and what building said in it, by name.
fn heard(client: &mut Client, kind: &str) -> Vec<Value> {
    for _ in 0..60 {
        client.update(1.0 / 60.0, &mut Input::default());
    }
    let full = format!("build.{kind}");
    let events = client.drain_events().into_iter();
    let events = events.filter_map(|event| match event {
        Event::Plugin(event) if event["type"] == full.as_str() => Some(event),
        _ => None,
    });
    events.collect()
}

fn ask(client: &mut Client, command: Value) {
    client.command_json(&command.to_string());
}

/// The bytes base64 says.
fn bytes(base64: &str) -> Vec<u8> {
    let digits = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    for four in base64.trim_end_matches('=').as_bytes().chunks(4) {
        let value = |c: &u8| digits.iter().position(|d| d == c).unwrap() as u32;
        let bits = (0..4).fold(0, |bits, i| bits << 6 | four.get(i).map_or(0, value));
        out.extend(&bits.to_be_bytes()[1..four.len()]);
    }
    out
}

/// What was copied, read back from its file, the files it shows `lengths`
/// long.
fn written(client: &mut Client, lengths: &[u64]) -> Opened {
    ask(client, json!({"type": "build.write", "lengths": lengths}));
    let said = heard(client, "written");
    let head = bytes(said[0]["head"].as_str().unwrap());
    buildfile::open(&head, head.len() as u64 + lengths.iter().sum::<u64>()).unwrap()
}

/// The cell the feet are in: what a copy is counted from.
fn origin(client: &mut Client) -> (Seat, [i32; 3]) {
    let feet = client.host("build").feet();
    let height = (feet.height_m / topology::BLOCK_M).round() as i32;
    let [u, v] = [feet.point.u, feet.point.v].map(|at| at.floor() as i32);
    (feet.seat, [u, v, height])
}

fn part(shape: Shape, at: [f64; 3]) -> Part {
    Part {
        shape,
        pose: PartPose::upright(at, [2.0, 1.0, 3.0]),
        paint: 5,
        solid: true,
        shine: 0.0,
        reach_m: 0.0,
        name: None,
        muted: false,
        volume: 0.0,
    }
}

/// Lays a bar of cells along `u`, `from` to `to` blocks from the feet and
/// `up` over them, opening every volume it stands in.
fn bar(client: &mut Client, from: i32, to: i32, up: i32, paint: u8) {
    let (seat, [x, y, z]) = origin(client);
    let host = &mut client.host("build");
    for at in (from..=to).step_by(8).chain([to]) {
        let point = SurfacePoint::new(seat.sector(), f64::from(x + at), f64::from(y));
        host.open(seat, point).unwrap();
    }
    let span = Span::between([x + from, y, z + up], [x + to, y, z + up]);
    assert_eq!(
        host.apply(seat, &[Gesture::Create { span, paint }]),
        Ok(true)
    );
}

#[test]
fn what_stands_around_the_body_is_copied_whatever_volume_holds_it() {
    let mut client = standing(Level::Builder);
    // A bar of 101 cells stands in two volumes at the least.
    bar(&mut client, -50, 50, 3, 70);
    let (seat, origin) = origin(&mut client);
    let near = |by: [f64; 3]| [0, 1, 2].map(|i| f64::from(origin[i]) + by[i]);
    let media = Media {
        width: 4,
        height: 3,
        millis: 0,
        thumb: ContentId([1; 32]),
        low: ContentId([2; 32]),
        full: ContentId([3; 32]),
        kind: ImageKind::Png,
    };
    let mut host = client.host("build");
    let mut place = |shape, by| host.place_part(seat, part(shape, near(by))).unwrap();
    let star = place(
        Shape::Landmark(Name::new("here").unwrap()),
        [2.25, -3.5, 0.0],
    );
    let away = place(
        Shape::Landmark(Name::new("away").unwrap()),
        [900.0, 0.0, 0.0],
    );
    let door = |to: PartId| {
        Shape::Portal(Portal {
            to: Some(to),
            rim: 0,
        })
    };
    place(door(star), [-6.0, 1.0, 0.5]);
    place(door(away), [-9.0, 1.0, 0.5]);
    place(Shape::Image(media), [0.0, 7.0, 1.0]);

    let before = client.cells().revision();
    ask(&mut client, json!({"type": "build.reach", "reach": 60}));
    ask(&mut client, json!({"type": "build.copy"}));
    let copied = heard(&mut client, "copied");
    let files = [(1, "webp"), (2, "webp"), (3, "png")];
    let files = files.map(|(n, kind)| format!("{}.{kind}", ContentId([n; 32]).hex()));
    assert_eq!(
        copied,
        vec![json!({
            "type": "build.copied", "cells": 101, "parts": 4, "astray": 1,
            "cut": false, "files": files
        })]
    );
    assert_eq!(client.cells().revision(), before, "a copy changes nothing");

    // The cells alone, when asked: no part, and no file with them.
    ask(&mut client, json!({"type": "build.copy", "parts": false}));
    let bare = heard(&mut client, "copied");
    assert_eq!(bare[0]["cells"], 101);
    assert_eq!(
        (&bare[0]["parts"], &bare[0]["files"]),
        (&json!(0), &json!([]))
    );
    assert!(written(&mut client, &[]).build.parts().is_empty());
    ask(&mut client, json!({"type": "build.copy", "parts": true}));
    assert_eq!(heard(&mut client, "copied"), copied);

    let opened = written(&mut client, &[10, 20, 30]);
    assert_eq!(opened.files[2].name, files[2]);
    assert_eq!(opened.files[2].bytes.end - opened.files[2].bytes.start, 30);
    let build = opened.build;
    for x in -50..=50 {
        assert_eq!(build.cell([x, 0, 3]).paint(), Some(70), "{x}");
    }
    let parts = build.parts();
    assert_eq!(parts[0].pose.at, [2.25, -3.5, 0.0]);
    assert_eq!(parts[3].pose.at, [0.0, 7.0, 1.0]);
    let led = |at: usize| match parts[at].shape {
        Shape::Portal(portal) => portal.to,
        _ => panic!("no portal"),
    };
    // The one star that came is the first part; the other stayed.
    assert_eq!((led(1), led(2)), (Some(PartId(1)), None));

    // The ground under it is the world's, counted from the feet.
    let ground = build.ground.expect("a ground");
    let point = SurfacePoint::new(
        seat.sector(),
        f64::from(origin[0] + ground.corner[0]),
        f64::from(origin[1] + ground.corner[1]),
    );
    let there = client.host("build").ground(seat, point) - f64::from(origin[2]);
    assert!((f64::from(ground.heights[0]) - there).abs() < 1e-3);
    let last = ground.corner[0] + ((ground.across - 1) * ground.step) as i32;
    assert!(ground.corner[0] <= -50 && last > 50);
}

#[test]
fn a_copy_says_when_it_cuts_what_goes_on() {
    let mut client = standing(Level::Builder);
    bar(&mut client, -50, 50, 3, 1);
    ask(&mut client, json!({"type": "build.reach", "reach": 32}));
    ask(&mut client, json!({"type": "build.copy"}));
    let copied = heard(&mut client, "copied");
    assert_eq!(copied[0]["cut"], true);
    let cells = copied[0]["cells"].as_u64().unwrap();
    assert!((65..=80).contains(&cells), "{cells}");
}

#[test]
fn a_copy_is_a_builders_and_of_something() {
    let mut client = standing(Level::SignedIn);
    ask(&mut client, json!({"type": "build.copy"}));
    assert_eq!(heard(&mut client, "refused")[0]["reason"], "level");
    let mut client = standing(Level::Builder);
    ask(&mut client, json!({"type": "build.write", "lengths": []}));
    assert_eq!(heard(&mut client, "refused")[0]["reason"], "nothing");
    ask(&mut client, json!({"type": "build.copy"}));
    assert_eq!(heard(&mut client, "refused")[0]["reason"], "nothing");
}
