//! A world of whole clients with the items plugin, the server's own module
//! between them: what the server's actor does with a frame, less the
//! socket. The module and its store are one per process, as on the server,
//! so a test file is one world, and its tests run one at a time.

// Each test file takes the part of the harness its world needs.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use client::{Client, Event, Input, Outbound, Pad, Recipe, Running};
use items_world::SIT;
use prost::Message;
use protocol::module::{Call, Describe, Gone, Op, Reply, Start, Who, call, reply};
use protocol::{client_message, server_message};
use scene::PictureId;

pub const TURN_S: f64 = 1.0 / 60.0;

/// A game of two pads, as the menu takes it by name.
pub const DUO: &str =
    "asset://2222222222222222222222222222222222222222222222222222222222222222.wasm";

/// The module is one per process, as on the server: one world at a time
/// holds it.
static MODULE: Mutex<()> = Mutex::new(());

fn serve(call: call::Call) -> Vec<reply::Reply> {
    let said = module::serve(&Call { call: Some(call) }.encode_to_vec());
    said.iter()
        .filter_map(|reply| Reply::decode(reply.as_slice()).ok()?.reply)
        .collect()
}

fn frame(message: server_message::Message) -> Vec<u8> {
    protocol::encode(&protocol::ServerMessage {
        message: Some(message),
    })
}

/// One session: its client, what the world holds of it, and what it did.
pub struct Machine {
    pub session: u32,
    pub level: protocol::Level,
    pub client: Client,
    pub stance: Option<protocol::Stance>,
    /// What it presses while it plays.
    pub pressing: Pad,
    /// The game open here, and every pad's buttons it was fed since it
    /// opened, an update's word each.
    pub game: Option<PictureId>,
    pub fed: Vec<u32>,
    /// The ops of items it asked, by kind, and the relays it sent.
    pub asked: Vec<String>,
    pub relays: usize,
    /// Whether the world plays together, as its client last said it, and
    /// how many times it said it.
    pub together: Option<bool>,
    pub said: usize,
    /// Why its client refused what it was asked, each time.
    pub refused: Vec<String>,
}

/// A world of one module and the sessions in it: what the server's actor
/// does with a frame, less the socket.
pub struct World {
    recipe: protocol::Recipe,
    ground: Recipe,
    here: Vec<Machine>,
    /// The least level each op asks, by owner and kind, as the module says.
    levels: BTreeMap<(String, String), protocol::Level>,
    /// Who holds each owner's thing together, and relays about it.
    links: BTreeMap<(String, u64), Vec<u32>>,
    /// A client whose ops of items wait on their way, and those ops, in
    /// order: the world has not had them yet.
    slow: Option<usize>,
    waiting: Vec<(usize, protocol::Envelope)>,
    clock_ms: u64,
    _alone: MutexGuard<'static, ()>,
}

impl World {
    pub fn found() -> World {
        let alone = MODULE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let ground = Recipe::new(1);
        let recipe = protocol::Recipe {
            seed: worldgen::format_seed(ground.seed),
            generator_version: ground.generator_version,
            params_json: serde_json::to_string(&ground.params).unwrap(),
        };
        serve(call::Call::Start(Start {
            recipe: Some(recipe.clone()),
            field: Vec::new(),
        }));
        let mut levels = BTreeMap::new();
        for said in serve(call::Call::Describe(Describe {})) {
            let reply::Reply::Statement(statement) = said else {
                continue;
            };
            for owner in statement.plugins {
                for op in &owner.ops {
                    levels.insert((owner.name.clone(), op.kind.clone()), op.level());
                }
            }
        }
        World {
            recipe,
            ground,
            here: Vec::new(),
            levels,
            links: BTreeMap::new(),
            slow: None,
            waiting: Vec::new(),
            clock_ms: 1,
            _alone: alone,
        }
    }

    /// A client enters at a level, where every client starts. Its index.
    pub fn enter(&mut self, level: protocol::Level) -> usize {
        let session = self.here.len() as u32 + 1;
        let mut client = Client::new(self.ground.clone()).unwrap();
        client.plug(items_client::plugin());
        client.set_view([1600, 900]);
        client.link_opened();
        client.receive(&self.welcome(session, level));
        self.here.push(Machine {
            session,
            level,
            client,
            stance: None,
            pressing: Pad::NONE,
            game: None,
            fed: Vec::new(),
            asked: Vec::new(),
            relays: 0,
            together: None,
            said: 0,
            refused: Vec::new(),
        });
        self.here.len() - 1
    }

    /// What the server says a session as it begins: the items plugin on.
    fn welcome(&self, session: u32, level: protocol::Level) -> Vec<u8> {
        frame(server_message::Message::Welcome(protocol::Welcome {
            session,
            recipe: Some(self.recipe.clone()),
            level: level.into(),
            plugins: vec![protocol::Plugin {
                name: items_client::NAME.into(),
                version: items_client::VERSION,
            }],
            clock_ms: self.clock_ms,
            ..Default::default()
        }))
    }

    /// A client's link drops and comes back, a session of its own again,
    /// as the server gives one: the world lets the old session go, and
    /// everyone hears it left.
    pub fn rejoin(&mut self, at: usize) {
        let gone = self.here[at].session;
        self.here[at].client.link_closed();
        let said = serve(call::Call::Gone(Gone {
            plugin: items_client::NAME.into(),
            session: gone,
        }));
        self.deliver(said);
        let left = frame(server_message::Message::Left(protocol::Left {
            session: gone,
        }));
        for (other, here) in self.here.iter_mut().enumerate() {
            if other != at {
                here.client.receive(&left);
            }
        }
        let session = self.here.iter().map(|here| here.session).max().unwrap_or(0) + 1;
        let welcome = self.welcome(session, self.here[at].level);
        let machine = &mut self.here[at];
        machine.session = session;
        machine.client.link_opened();
        machine.client.receive(&welcome);
    }

    /// Everyone lives `seconds` of frames while the ops of items the client
    /// `at` asks wait on their way: the world has them, in order, at the
    /// next [`World::live`]. The rest of what it says arrives.
    pub fn unanswered(&mut self, at: usize, seconds: f64) {
        self.slow = Some(at);
        self.live(seconds);
        self.slow = None;
    }

    /// The admin `at` places a cabinet of a game of two pads before
    /// everyone, its menu closed after.
    pub fn cabinet(&mut self, at: usize) {
        self.command(
            at,
            &format!(r#"{{"type":"items.games","games":[{{"name":"duo","cart":"{DUO}"}}]}}"#),
        );
        self.command(at, r#"{"type":"items.take","item":"cabinet","ahead":true}"#);
        self.live(1.0);
        self.command(at, r#"{"type":"items.edit","on":false}"#);
    }

    /// What the client `at` presses from now on, while it plays.
    pub fn press(&mut self, at: usize, pad: Pad) {
        self.here[at].pressing = pad;
    }

    pub fn command(&mut self, at: usize, json: &str) {
        self.here[at].client.command_json(json);
    }

    /// Every client lives `seconds` of frames, each pressing what it
    /// presses, and the world carries what they say after each.
    pub fn live(&mut self, seconds: f64) {
        if self.slow.is_none() {
            for (at, envelope) in std::mem::take(&mut self.waiting) {
                self.op(at, envelope);
            }
        }
        for _ in 0..(seconds * 60.0).round() as u32 {
            self.clock_ms += (TURN_S * 1000.0) as u64;
            for machine in &mut self.here {
                let names: Vec<String> = machine
                    .pressing
                    .names()
                    .map(|name| format!("\"{name}\""))
                    .collect();
                machine.client.command_json(&format!(
                    r#"{{"type":"press","controls":[{}]}}"#,
                    names.join(",")
                ));
                machine.client.update(TURN_S, &mut Input::default());
                machine.run();
                machine.heard();
            }
            self.carry();
        }
    }

    /// Carries what every client said to the module and what the module
    /// said back, until nobody has more to say.
    fn carry(&mut self) {
        loop {
            let mut said = Vec::new();
            for at in 0..self.here.len() {
                for out in self.here[at].client.drain_outbound() {
                    if let Outbound::Frame(frame) = out {
                        said.push((at, frame));
                    }
                }
            }
            if said.is_empty() {
                return;
            }
            for (at, frame) in said {
                let message = protocol::ClientMessage::decode(&frame[..]).unwrap();
                match message.message {
                    Some(client_message::Message::Stance(stance)) => {
                        self.here[at].stance = Some(stance);
                    }
                    Some(client_message::Message::Envelope(envelope))
                        if self.slow == Some(at) && envelope.plugin == items_client::NAME =>
                    {
                        self.waiting.push((at, envelope));
                    }
                    Some(client_message::Message::Envelope(envelope)) => self.op(at, envelope),
                    Some(client_message::Message::Relay(relay)) => self.relay(at, relay),
                    _ => {}
                }
            }
        }
    }

    /// One op on its way to its owner: the level its owner states is asked
    /// first, as the server's actor asks it, and the asker is answered.
    fn op(&mut self, at: usize, envelope: protocol::Envelope) {
        if envelope.plugin == items_client::NAME {
            self.here[at].asked.push(envelope.kind.clone());
        }
        let least = self
            .levels
            .get(&(envelope.plugin.clone(), envelope.kind.clone()));
        let may = least.is_some_and(|&least| self.here[at].level >= least);
        let mut code = match may {
            true => String::new(),
            false => "level".to_owned(),
        };
        if may {
            let here = self.here.iter().map(|here| Who {
                session: here.session,
                level: here.level.into(),
                stance: here.stance.clone(),
                ..Default::default()
            });
            let said = serve(call::Call::Op(Op {
                plugin: envelope.plugin.clone(),
                kind: envelope.kind.clone(),
                payload: envelope.payload,
                session: self.here[at].session,
                now_ms: self.clock_ms,
                here: here.collect(),
            }));
            if let Some(answered) = self.deliver(said) {
                code = answered;
            }
        }
        if envelope.id != 0 {
            let answer = protocol::Answer {
                id: envelope.id,
                code,
            };
            self.here[at]
                .client
                .receive(&frame(server_message::Message::Answer(answer)));
        }
    }

    /// What the module said back: each told what is theirs, the links kept.
    /// The answer to the op, if one.
    fn deliver(&mut self, said: Vec<reply::Reply>) -> Option<String> {
        let mut code = None;
        for said in said {
            match said {
                reply::Reply::Answered(answered) => code = Some(answered.code),
                reply::Reply::Tell(tell) => {
                    let event = frame(server_message::Message::Envelope(protocol::Envelope {
                        plugin: tell.plugin,
                        kind: tell.kind,
                        payload: tell.payload,
                        id: 0,
                    }));
                    for here in &mut self.here {
                        if tell.to.contains(&here.session) {
                            here.client.receive(&event);
                        }
                    }
                }
                reply::Reply::Link(link) => {
                    self.links.insert((link.owner, link.thing), link.sessions);
                }
                _ => {}
            }
        }
        code
    }

    /// Bytes for those who hold a thing together, the sender among them:
    /// every holder hears them, in the order taken, stamped by the clock.
    fn relay(&mut self, at: usize, relay: protocol::Relay) {
        self.here[at].relays += 1;
        let session = self.here[at].session;
        let Some(linked) = self.links.get(&(relay.plugin.clone(), relay.thing)) else {
            return;
        };
        if !linked.contains(&session) {
            return;
        }
        let relayed = frame(server_message::Message::Relayed(protocol::Relayed {
            plugin: relay.plugin,
            thing: relay.thing,
            session,
            payload: relay.payload,
            clock_ms: self.clock_ms,
        }));
        for here in &mut self.here {
            if linked.contains(&here.session) {
                here.client.receive(&relayed);
            }
        }
    }

    pub fn at(&self, at: usize) -> &Machine {
        &self.here[at]
    }

    /// Plays the cabinet before the body, by the prompt's key.
    pub fn play(&mut self, at: usize) {
        self.command(at, r#"{"type":"act"}"#);
    }

    pub fn leave(&mut self, at: usize) {
        self.command(at, r#"{"type":"leave"}"#);
    }

    /// The admin, or another, asks the world to play together or not.
    pub fn together(&mut self, at: usize, on: bool) {
        self.command(at, &format!(r#"{{"type":"items.together","on":{on}}}"#));
    }
}

impl Machine {
    /// Runs what the client asks of its games, as a shell does: every game
    /// reads two pads.
    fn run(&mut self) {
        for running in self.client.drain_running() {
            match running {
                Running::Cover { picture, .. } => {
                    self.client.running_plays(picture, 2);
                    self.client.running_opened(picture, Ok((160, 120)));
                }
                Running::Open { picture, .. } => {
                    self.client.running_plays(picture, 2);
                    self.client.running_opened(picture, Ok((160, 120)));
                    self.game = Some(picture);
                    self.fed.clear();
                }
                Running::Feed {
                    picture, buttons, ..
                } if self.game == Some(picture) => self.fed.extend(buttons),
                Running::Close(picture) if self.game == Some(picture) => self.game = None,
                _ => {}
            }
        }
    }

    /// Hears what its client says: the world's settings and its refusals.
    fn heard(&mut self) {
        for event in self.client.drain_events() {
            let Event::Plugin(event) = event else {
                continue;
            };
            match event["type"].as_str() {
                Some("items.settings") => {
                    self.together = event["together"].as_bool();
                    self.said += 1;
                }
                Some("items.refused") => {
                    self.refused
                        .push(event["reason"].as_str().unwrap_or("").to_owned());
                }
                _ => {}
            }
        }
    }

    /// The stations it asked the world for.
    pub fn sat(&self) -> usize {
        self.asked.iter().filter(|kind| *kind == SIT).count()
    }

    /// Whether every update fed since its game opened had `pad` held at
    /// station `at` and nothing at the other.
    pub fn pressed(&self, from: usize, pad: Pad, at: usize) -> bool {
        self.fed[from..]
            .iter()
            .all(|&word| Pad::of_pad(word, at) == pad && Pad::of_pad(word, 1 - at) == Pad::NONE)
    }
}

/// The updates both games ran, each with the same buttons on both: what
/// they agree on.
pub fn agreed(a: &Machine, b: &Machine) -> usize {
    let both = a.fed.len().min(b.fed.len());
    assert_eq!(a.fed[..both], b.fed[..both], "the two games differ");
    both
}
