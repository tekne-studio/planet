//! A game of two pads at one cabinet, played by whole clients in one world,
//! the server's own module between them: each plays a copy of their own
//! while the world plays each their own, its default, and together at the
//! cabinet's stations once its admin says so. A setting changed while games
//! run holds from the next Play: a game goes on as it began while it waits
//! for its player.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use client::{Client, Event, Input, Outbound, Pad, Recipe, Running};
use items_world::SIT;
use prost::Message;
use protocol::module::{Call, Describe, Op, Reply, Start, Who, call, reply};
use protocol::{client_message, server_message};
use scene::PictureId;

const TURN_S: f64 = 1.0 / 60.0;

/// A game of two pads, as the menu takes it by name.
const DUO: &str = "asset://2222222222222222222222222222222222222222222222222222222222222222.wasm";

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
struct Machine {
    session: u32,
    level: protocol::Level,
    client: Client,
    stance: Option<protocol::Stance>,
    /// What it presses while it plays.
    pressing: Pad,
    /// The game open here, and every pad's buttons it was fed since it
    /// opened, an update's word each.
    game: Option<PictureId>,
    fed: Vec<u32>,
    /// The ops of items it asked, by kind, and the relays it sent.
    asked: Vec<String>,
    relays: usize,
    /// Whether the world plays together, as its client last said it.
    together: Option<bool>,
}

/// A world of one module and the sessions in it: what the server's actor
/// does with a frame, less the socket.
struct World {
    recipe: protocol::Recipe,
    ground: Recipe,
    here: Vec<Machine>,
    /// The least level each op asks, by owner and kind, as the module says.
    levels: BTreeMap<(String, String), protocol::Level>,
    /// Who holds each owner's thing together, and relays about it.
    links: BTreeMap<(String, u64), Vec<u32>>,
    clock_ms: u64,
    _alone: MutexGuard<'static, ()>,
}

impl World {
    fn found() -> World {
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
            clock_ms: 1,
            _alone: alone,
        }
    }

    /// A client enters at a level, where every client starts. Its index.
    fn enter(&mut self, level: protocol::Level) -> usize {
        let session = self.here.len() as u32 + 1;
        let mut client = Client::new(self.ground.clone()).unwrap();
        client.plug(items_client::plugin());
        client.set_view([1600, 900]);
        client.link_opened();
        client.receive(&frame(server_message::Message::Welcome(
            protocol::Welcome {
                session,
                recipe: Some(self.recipe.clone()),
                level: level.into(),
                plugins: vec![protocol::Plugin {
                    name: items_client::NAME.into(),
                    version: items_client::VERSION,
                }],
                clock_ms: self.clock_ms,
                ..Default::default()
            },
        )));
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
        });
        self.here.len() - 1
    }

    fn command(&mut self, at: usize, json: &str) {
        self.here[at].client.command_json(json);
    }

    /// Every client lives `seconds` of frames, each pressing what it
    /// presses, and the world carries what they say after each.
    fn live(&mut self, seconds: f64) {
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
            for said in said {
                match said {
                    reply::Reply::Answered(answered) => code = answered.code,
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

    fn at(&self, at: usize) -> &Machine {
        &self.here[at]
    }

    /// Plays the cabinet before the body, by the prompt's key.
    fn play(&mut self, at: usize) {
        self.command(at, r#"{"type":"act"}"#);
    }

    fn leave(&mut self, at: usize) {
        self.command(at, r#"{"type":"leave"}"#);
    }

    /// The admin, or another, asks the world to play together or not.
    fn together(&mut self, at: usize, on: bool) {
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

    /// Hears what its client says: the world's settings among it.
    fn heard(&mut self) {
        for event in self.client.drain_events() {
            if let Event::Plugin(event) = event
                && event["type"] == "items.settings"
            {
                self.together = event["together"].as_bool();
            }
        }
    }

    /// The stations it asked the world for.
    fn sat(&self) -> usize {
        self.asked.iter().filter(|kind| *kind == SIT).count()
    }

    /// Whether every update fed since its game opened had `pad` held at
    /// station `at` and nothing at the other.
    fn pressed(&self, from: usize, pad: Pad, at: usize) -> bool {
        self.fed[from..]
            .iter()
            .all(|&word| Pad::of_pad(word, at) == pad && Pad::of_pad(word, 1 - at) == Pad::NONE)
    }
}

/// The updates both games ran, each with the same buttons on both: what
/// they agree on.
fn agreed(a: &Machine, b: &Machine) -> usize {
    let both = a.fed.len().min(b.fed.len());
    assert_eq!(a.fed[..both], b.fed[..both], "the two games differ");
    both
}

#[test]
fn a_game_of_two_pads_is_each_their_own_until_the_world_says_together() {
    let mut world = World::found();
    let a = world.enter(protocol::Level::Admin);
    let b = world.enter(protocol::Level::Builder);
    let c = world.enter(protocol::Level::Anonymous);
    world.live(0.5);
    // The admin places a cabinet of a game of two pads; everyone stands
    // before it.
    world.command(
        a,
        &format!(r#"{{"type":"items.games","games":[{{"name":"duo","cart":"{DUO}"}}]}}"#),
    );
    world.command(a, r#"{"type":"items.take","item":"cabinet","ahead":true}"#);
    world.live(1.0);
    world.command(a, r#"{"type":"items.edit","on":false}"#);
    world.live(0.1);
    for at in [a, b, c] {
        assert_eq!(world.at(at).together, Some(false), "a world never chose");
    }

    // Each their own: all three play at once, each a copy at player 1's
    // pad, and nobody asks a station or relays.
    world.here[a].pressing = Pad::RIGHT;
    world.here[b].pressing = Pad::LEFT;
    world.here[c].pressing = Pad::UP;
    for at in [a, b, c] {
        world.play(at);
    }
    world.live(2.0);
    for (at, pad) in [(a, Pad::RIGHT), (b, Pad::LEFT), (c, Pad::UP)] {
        let machine = world.at(at);
        assert!(machine.client.controls_lent(), "{at} plays");
        assert!(machine.fed.len() > 90, "{at} runs: {}", machine.fed.len());
        assert!(machine.pressed(10, pad, 0), "{at} plays its own at pad 1");
        assert_eq!((machine.sat(), machine.relays), (0, 0), "{at}");
    }

    // A builder and a visitor ask for it together: the world refuses them
    // at the level, and nothing changes.
    world.together(b, true);
    world.together(c, true);
    world.live(0.2);
    for at in [a, b, c] {
        assert_eq!(world.at(at).together, Some(false), "{at}");
    }

    // The admin says together while A and B play: each game goes on as it
    // began, a copy of their own.
    world.together(a, true);
    world.live(1.0);
    for at in [a, b] {
        let machine = world.at(at);
        assert_eq!(machine.together, Some(true), "{at} hears it");
        assert!(
            machine.fed.len() > 150,
            "{at} runs on: {}",
            machine.fed.len()
        );
        assert_eq!((machine.sat(), machine.relays), (0, 0), "{at}");
    }
    // Left and taken back inside the wait, each is the same game, alone.
    let ran = [world.at(a).fed.len(), world.at(b).fed.len()];
    world.leave(a);
    world.leave(b);
    world.live(1.0);
    world.play(a);
    world.play(b);
    world.live(1.0);
    for (at, ran) in [(a, ran[0]), (b, ran[1])] {
        let machine = world.at(at);
        assert!(machine.fed.len() > ran, "{at} goes on where it was");
        assert_eq!((machine.sat(), machine.relays), (0, 0), "{at}");
    }

    // Left past the wait, the games stop. The next Play follows the
    // setting: A holds pad 1, B pad 2, and both run one game.
    world.leave(a);
    world.leave(b);
    world.live(client::GAME_WAITS_S + 1.0);
    assert!(world.at(a).game.is_none() && world.at(b).game.is_none());
    world.play(a);
    world.live(0.5);
    world.play(b);
    world.live(3.0);
    assert_eq!((world.at(a).sat(), world.at(b).sat()), (1, 1));
    let together = agreed(world.at(a), world.at(b));
    assert!(together > 120, "{together} updates agreed");
    let last = world.at(a).fed[together - 1];
    assert_eq!(
        (Pad::of_pad(last, 0), Pad::of_pad(last, 1)),
        (Pad::RIGHT, Pad::LEFT),
        "each presses their own pad of one game"
    );
    // C played on through all of it, a copy of their own, while the world
    // said who holds the stations of the same cabinet.
    let machine = world.at(c);
    assert!(machine.client.controls_lent() && machine.fed.len() > 700);
    assert!(machine.pressed(10, Pad::UP, 0), "C's own game");
    assert_eq!((machine.sat(), machine.relays), (0, 0));

    // Each their own again while they play: their game goes on together
    // until its player rises.
    world.together(a, false);
    world.live(2.0);
    assert_eq!(world.at(b).together, Some(false));
    let relays = world.at(b).relays;
    world.live(1.0);
    assert!(world.at(b).relays > relays, "B relays on");
    let still = agreed(world.at(a), world.at(b));
    assert!(still > together + 120, "{together} then {still} agreed");

    // B leaves past the wait and plays again: a copy of their own, at
    // player 1's pad, nothing asked; A plays on alone at its station.
    world.leave(b);
    world.live(client::GAME_WAITS_S + 1.0);
    let relays = world.at(b).relays;
    world.play(b);
    world.live(2.0);
    let machine = world.at(b);
    assert_eq!(machine.sat(), 1, "no station asked");
    assert_eq!(machine.relays, relays, "nothing relayed");
    assert!(machine.fed.len() > 90 && machine.pressed(10, Pad::LEFT, 0));
    let a_ran = world.at(a).fed.len();
    world.live(1.0);
    assert!(world.at(a).fed.len() > a_ran + 30, "A plays on");
}
