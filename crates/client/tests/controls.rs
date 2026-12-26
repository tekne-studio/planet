//! The controls lent: one plugin holds them at a time, the body stands
//! while it does, and every way they come back without the holder asking.

use client::{
    Chord, Client, Command, Event, Host, Input, Key, KeyAsk, Look, Pad, Plugin, Recipe, Turn, keys,
};
use glam::{DQuat, DVec3};
use protocol::server_message;
use serde_json::{Value, json};

/// A plugin that takes the controls when told to, and says each turn what
/// they press while it holds them, and what the wheel and a drag did. Told
/// to, it reads the pointer on the view. On foot it asks for B, a key of
/// the console's, and says when it hears it.
struct Player(&'static str);

impl Plugin for Player {
    fn name(&self) -> &'static str {
        self.0
    }

    fn version(&self) -> u32 {
        1
    }

    fn command(&mut self, kind: &str, _body: Value, host: &mut Host<'_>) {
        let look = Look {
            position: DVec3::new(0.0, 0.0, 1.0),
            rotation: DQuat::IDENTITY,
            shows: None,
            near_m: client::EYE_NEAR_M,
        };
        match kind {
            "play" if host.hold_controls(Some(look), Pad::ALL) => {}
            "play" => host.reject("no controls to hold".into()),
            "read" => host.read_pointer(true),
            _ => host.reject(format!("`{kind}` is no command of {}", self.0)),
        }
    }

    fn turn(&mut self, turn: &Turn<'_>, host: &mut Host<'_>) {
        if let Some(pad) = turn.controls {
            host.emit("pressed", &json!({ "pad": pad.bits() }));
        }
        if turn.zoom != 0.0 || turn.drag != [0.0; 2] {
            host.emit("moved", &json!({ "zoom": turn.zoom, "drag": turn.drag }));
        }
    }

    fn keys(&self) -> Vec<KeyAsk> {
        vec![KeyAsk::pressed("b", "KeyB")]
    }

    fn key(&mut self, name: &str, host: &mut Host<'_>) {
        host.emit("heard", &json!({ "key": name }));
    }
}

fn server(message: server_message::Message) -> Vec<u8> {
    protocol::encode(&protocol::ServerMessage {
        message: Some(message),
    })
}

fn on(names: &[&str]) -> Vec<u8> {
    server(server_message::Message::Plugins(protocol::Plugins {
        plugins: names
            .iter()
            .map(|name| protocol::Plugin {
                name: (*name).into(),
                version: 1,
            })
            .collect(),
    }))
}

/// A client with two players on, its body settled on the ground.
fn client() -> Client {
    let mut client = Client::new(Recipe::new(1)).unwrap();
    client.plug(Box::new(Player("one")));
    client.plug(Box::new(Player("two")));
    client.link_opened();
    client.receive(&on(&["one", "two"]));
    client.settled_frame();
    client.drain_events();
    client
}

fn run(client: &mut Client, input: &mut Input, frames: usize) {
    for _ in 0..frames {
        client.update(1.0 / 60.0, input);
    }
}

/// Who the controls were last said lent to, in the events drained.
fn holder(client: &mut Client) -> Option<Option<String>> {
    client
        .drain_events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            Event::ControlsChanged { plugin, .. } => Some(plugin),
            _ => None,
        })
}

/// Lends the controls to `plugin`, and checks the seam heard it.
fn play(client: &mut Client, plugin: &str) {
    client.command_json(&format!(r#"{{"type":"{plugin}.play"}}"#));
    run(client, &mut Input::default(), 1);
    assert_eq!(holder(client), Some(Some(plugin.to_owned())));
}

/// Holds down or lets go a key of the console's that presses `pad`, as a
/// shell passes it while the controls are lent.
fn key(input: &mut Input, pad: Pad, down: bool) {
    let code = pad.keys().next().expect("a key presses it");
    input.play(code, down);
}

/// What the holder was last said pressed, in the events drained.
fn pressed(client: &mut Client) -> Option<u8> {
    client
        .drain_events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            Event::Plugin(body) if body["type"] == "one.pressed" => {
                body["pad"].as_u64().map(|pad| pad as u8)
            }
            _ => None,
        })
}

#[test]
fn away_from_the_world_the_holder_keeps_them_and_is_pressed_nothing() {
    let mut client = client();
    play(&mut client, "one");
    let mut input = Input::default();
    key(&mut input, Pad::LEFT, true);
    run(&mut client, &mut input, 1);
    assert_eq!(pressed(&mut client), Some(Pad::LEFT.bits()));
    // The window left: every key let go, and the person away.
    input.release_all();
    client.away(true);
    key(&mut input, Pad::LEFT, true);
    run(&mut client, &mut input, 1);
    assert!(client.controls_lent());
    assert_eq!(pressed(&mut client), None, "nothing said pressed");
    // Back: pressed again at once, nothing asked.
    client.away(false);
    run(&mut client, &mut input, 1);
    assert_eq!(pressed(&mut client), Some(Pad::LEFT.bits()));
}

#[test]
fn a_passage_takes_them_back_and_none_holds_them_through_it() {
    let mut client = client();
    play(&mut client, "one");
    client.command_json(r#"{"type":"travel","place":"0-1"}"#);
    run(&mut client, &mut Input::default(), 1);
    assert_eq!(holder(&mut client), Some(None));
    client.command_json(r#"{"type":"one.play"}"#);
    let refused = client
        .drain_events()
        .iter()
        .any(|event| matches!(event, Event::Rejected { .. }));
    assert!(refused, "a body in a passage is the passage's");
}

#[test]
fn an_arrival_takes_them_back_and_the_eye_with_them_at_once() {
    let mut client = client();
    play(&mut client, "one");
    run(&mut client, &mut Input::default(), 60);
    // The look is the planet's middle: the eye is there.
    let at = client.settled_frame().camera.position;
    assert!((at - DVec3::Z).length() < 1e-9, "{at}");
    client.go_to("0-1").unwrap();
    run(&mut client, &mut Input::default(), 1);
    assert_eq!(holder(&mut client), Some(None));
    assert!(
        client.settled_frame().camera.position.length() > 1000.0,
        "home"
    );
}

#[test]
fn the_body_stands_while_they_are_lent_and_walks_once_back() {
    let mut client = client();
    let mut input = Input::default();
    let stood = client.here();
    play(&mut client, "one");
    // The body's walk held from before, and the game's up.
    input.key(Key::Forward, true);
    key(&mut input, Pad::UP, true);
    run(&mut client, &mut input, 60);
    assert_eq!(client.here(), stood, "lent, the body takes no movement");
    let pressed = client.drain_events().into_iter().any(|event| {
        matches!(event, Event::Plugin(value)
            if value["type"] == "one.pressed" && value["pad"] == Pad::UP.bits())
    });
    assert!(pressed, "the game's key presses up");
    client.command_json(r#"{"type":"leave"}"#);
    run(&mut client, &mut input, 60);
    assert_ne!(client.here(), stood, "back, the body walks");
}

#[test]
fn a_key_of_the_games_is_its_though_they_come_back_before_the_turn() {
    let mut client = client();
    play(&mut client, "one");
    // B goes down while lent, as a shell hands it, and an agent leaves
    // before the next update: the plugins that asked for B hear nothing.
    let mut input = Input::default();
    let (asked, lent) = (
        client.asks("KeyB", Chord::default()),
        client.controls_lent(),
    );
    keys::press(
        &mut input,
        "KeyB",
        Chord::default(),
        (true, false),
        asked,
        lent,
    );
    client.command_json(r#"{"type":"leave"}"#);
    run(&mut client, &mut input, 1);
    let heard = client.drain_events().into_iter().any(|event| {
        matches!(event, Event::Plugin(value) if value["type"].as_str().is_some_and(|kind| kind.ends_with(".heard")))
    });
    assert!(!heard, "B was the game's");
}

/// `code` going down then up, as a shell hands it to `client`.
fn tap(client: &Client, input: &mut Input, code: &str) {
    let (asked, lent) = (client.asks(code, Chord::default()), client.controls_lent());
    for down in [true, false] {
        keys::press(input, code, Chord::default(), (down, false), asked, lent);
    }
}

/// Whether the controls were last said to have come back unasked from one
/// playing, in `events`.
fn stopped(events: &[Event]) -> Option<bool> {
    events.iter().rev().find_map(|event| match event {
        Event::ControlsChanged { stopped, .. } => Some(*stopped),
        _ => None,
    })
}

#[test]
fn a_holder_that_plays_no_game_gives_the_keys_back_with_the_controls() {
    let mut client = client();
    play(&mut client, "one");
    let mut input = Input::default();
    tap(&client, &mut input, "KeyB");
    run(&mut client, &mut input, 1);
    // An agent leaves: no game stopped, and B, the holder's a moment ago,
    // is the plugin's on foot at once.
    client.command_json(r#"{"type":"leave"}"#);
    run(&mut client, &mut input, 1);
    assert_eq!(stopped(&client.drain_events()), Some(false));
    assert!(!input.playing());
    tap(&client, &mut input, "KeyB");
    run(&mut client, &mut input, 1);
    let heard = client
        .drain_events()
        .into_iter()
        .any(|event| matches!(event, Event::Plugin(value) if value["type"] == "one.heard"));
    assert!(heard, "on foot, B is the plugin's");
}

#[test]
fn the_world_switching_the_holder_off_takes_them_back() {
    let mut client = client();
    play(&mut client, "one");
    client.receive(&on(&["two"]));
    run(&mut client, &mut Input::default(), 1);
    assert_eq!(holder(&mut client), Some(None));
    assert!(!client.controls_lent());
}

#[test]
fn a_second_holder_takes_them_from_the_first() {
    let mut client = client();
    play(&mut client, "one");
    play(&mut client, "two");
    let mut input = Input::default();
    key(&mut input, Pad::RIGHT, true);
    run(&mut client, &mut input, 1);
    let pressed: Vec<_> = client
        .drain_events()
        .into_iter()
        .filter_map(|event| match event {
            Event::Plugin(value) => Some(value["type"].as_str()?.to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(pressed, ["two.pressed"], "only the holder reads them");
}

#[test]
fn press_and_leave_are_refused_alike_while_nobody_holds_them() {
    let mut client = client();
    for command in [
        r#"{"type":"press","controls":["start"]}"#,
        r#"{"type":"leave"}"#,
    ] {
        client.command_json(command);
        let refused = client
            .drain_events()
            .iter()
            .any(|event| matches!(event, Event::Rejected { .. }));
        assert!(refused, "{command}");
    }
}

/// Serves what the client asked for from the committed assets.
fn serve(client: &mut Client) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    for request in client.drain_asset_requests() {
        let bytes = std::fs::read(root.join(&request.path)).map_err(|e| e.to_string());
        client.asset_loaded(request.id, bytes);
    }
}

#[test]
fn the_bodys_keys_wait_while_they_are_lent() {
    // The next avatar's key, heard while a game holds the controls, wears
    // nothing: a key of the console's may be one of the body's on foot.
    let mut client = client();
    client.command(Command::SetAvatar {
        path: "avatars/Skull.vrm".into(),
        proof: String::new(),
    });
    serve(&mut client);
    play(&mut client, "one");
    let mut input = Input::default();
    let changed = |client: &mut Client| {
        serve(client);
        client
            .drain_events()
            .iter()
            .any(|event| matches!(event, Event::AvatarChanged { .. }))
    };
    input.key(Key::NextAvatar, true);
    run(&mut client, &mut input, 1);
    assert!(!changed(&mut client), "lent, the body wears what it wore");
    input.key(Key::NextAvatar, false);
    client.command_json(r#"{"type":"leave"}"#);
    run(&mut client, &mut input, 1);
    input.key(Key::NextAvatar, true);
    run(&mut client, &mut input, 1);
    assert!(changed(&mut client), "back, it wears the next");
}

/// What each player heard the wheel and a drag do, in the events drained.
fn moved(client: &mut Client) -> Vec<Value> {
    client
        .drain_events()
        .into_iter()
        .filter_map(|event| match event {
            Event::Plugin(event) => Some(event),
            _ => None,
        })
        .filter(|event| {
            event["type"]
                .as_str()
                .is_some_and(|t| t.ends_with(".moved"))
        })
        .collect()
}

/// Whether the holder was last said to read the pointer, in `events`.
fn reads_pointer(events: &[Event]) -> Option<bool> {
    events.iter().rev().find_map(|event| match event {
        Event::ControlsChanged { pointer, .. } => Some(*pointer),
        _ => None,
    })
}

#[test]
fn the_wheel_and_a_drag_are_the_holders_alone_and_the_bodys_on_foot() {
    let mut client = client();
    let mut input = Input::default();
    let eye =
        |client: &mut Client, input: &mut Input| client.update(1.0 / 60.0, input).camera.position;
    // On foot, the wheel is the camera's, and no plugin hears it: the boom
    // draws in, and the eye with it.
    let still = eye(&mut client, &mut input);
    assert_eq!(
        eye(&mut client, &mut input),
        still,
        "a still body's eye stands"
    );
    input.zoom = 2.0;
    input.drag = [0.1, 0.0];
    let wheeled = eye(&mut client, &mut input);
    assert!(
        wheeled.distance(still) > 0.1,
        "the camera took the wheel: {still} to {wheeled}"
    );
    assert!(moved(&mut client).is_empty());
    play(&mut client, "one");
    input.zoom = 2.0;
    input.drag = [0.25, -0.5];
    run(&mut client, &mut input, 1);
    let heard = moved(&mut client);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0]["type"], "one.moved");
    assert_eq!(heard[0]["zoom"], 2.0);
    assert_eq!(heard[0]["drag"], json!([0.25, -0.5]));
    // Taken once: the next turn hears nothing.
    run(&mut client, &mut input, 1);
    assert!(moved(&mut client).is_empty());
}

#[test]
fn the_pointer_read_is_said_and_goes_back_with_the_controls() {
    let mut client = client();
    // Nobody holds them: nothing to read.
    client.command_json(r#"{"type":"one.read"}"#);
    run(&mut client, &mut Input::default(), 1);
    assert!(!client.reads_pointer());
    play(&mut client, "one");
    client.command_json(r#"{"type":"one.read"}"#);
    run(&mut client, &mut Input::default(), 1);
    assert!(client.reads_pointer());
    assert_eq!(reads_pointer(&client.drain_events()), Some(true));
    // Lent again, to the same holder or another, it reads none of it until
    // it asks again.
    client.command_json(r#"{"type":"one.play"}"#);
    run(&mut client, &mut Input::default(), 1);
    assert!(!client.reads_pointer());
    assert_eq!(reads_pointer(&client.drain_events()), Some(false));
    play(&mut client, "two");
    assert!(!client.reads_pointer());
    client.command_json(r#"{"type":"two.read"}"#);
    run(&mut client, &mut Input::default(), 1);
    assert!(client.reads_pointer());
    client.command_json(r#"{"type":"leave"}"#);
    run(&mut client, &mut Input::default(), 1);
    assert!(!client.reads_pointer());
    assert_eq!(reads_pointer(&client.drain_events()), Some(false));
}
