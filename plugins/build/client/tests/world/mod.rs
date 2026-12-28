//! A world a test holds: clients in it, each with building plugged in, and
//! between them the server's own module, run here as the server runs it.
#![allow(dead_code)]

use std::sync::{Mutex, MutexGuard};

use client::{Client, Input, Outbound, Recipe};
use prost::Message;
use protocol::module::{Call, Op, Reply, Start, Who, call, reply};
use protocol::{client_message, server_message};
use topology::SurfacePoint;
use worldgen::{Field, Source};

/// One session of the world: its client, and what the world holds of it.
pub struct Here {
    pub session: u32,
    pub level: protocol::Level,
    pub client: Client,
    pub stance: Option<protocol::Stance>,
    /// Whether its link is up.
    pub linked: bool,
}

/// A world of one module and the sessions in it: what the server's actor
/// does with a frame, less the socket.
pub struct World {
    recipe: protocol::Recipe,
    /// The ground each client makes, and the field it is made of.
    ground: Recipe,
    field: Option<Field>,
    pub here: Vec<Here>,
    /// An op the world takes from nobody, as if from a level under it.
    pub refuses: Option<&'static str>,
    /// The module is one per process, as on the server: one world at a time
    /// holds it.
    _alone: MutexGuard<'static, ()>,
}

static MODULE: Mutex<()> = Mutex::new(());

/// The Earth every checkout carries, as the image does.
const EARTH: &[u8] = include_bytes!("../../../../../assets/fields/earth.field");

pub fn serve(call: call::Call) -> Vec<reply::Reply> {
    let said = module::serve(&Call { call: Some(call) }.encode_to_vec());
    said.iter()
        .filter_map(|reply| Reply::decode(reply.as_slice()).ok()?.reply)
        .collect()
}

pub fn frame(message: server_message::Message) -> Vec<u8> {
    protocol::encode(&protocol::ServerMessage {
        message: Some(message),
    })
}

impl World {
    pub fn found() -> World {
        World::on(Recipe::new(1), &[])
    }

    /// A world over the Earth: the server hands its module the file, and
    /// each client makes the same ground of it.
    pub fn on_the_earth() -> World {
        let field = Field::parse(EARTH).expect("the Earth");
        let mut ground = Recipe::new(1);
        ground.params.source = Source::Field(field.id());
        World::on(ground, EARTH)
    }

    pub fn on(ground: Recipe, file: &[u8]) -> World {
        let alone = MODULE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let recipe = protocol::Recipe {
            seed: worldgen::format_seed(ground.seed),
            generator_version: ground.generator_version,
            params_json: serde_json::to_string(&ground.params).unwrap(),
        };
        module::forget();
        serve(call::Call::Start(Start {
            recipe: Some(recipe.clone()),
            field: file.to_vec(),
        }));
        World {
            recipe,
            ground,
            field: (!file.is_empty()).then(|| Field::parse(file).expect("a field")),
            here: Vec::new(),
            refuses: None,
            _alone: alone,
        }
    }

    /// A client enters at a level and stands at a place. Its index here.
    pub fn enter(&mut self, level: protocol::Level, place: &str) -> usize {
        let session = self.here.len() as u32 + 1;
        let mut client = match &self.field {
            Some(field) => Client::with_field(self.ground.clone(), field.clone()),
            None => Client::new(self.ground.clone()),
        }
        .unwrap();
        client.plug(build_client::plugin());
        client.go_to(place).expect("a place to stand");
        self.here.push(Here {
            session,
            level,
            client,
            stance: None,
            linked: false,
        });
        let at = self.here.len() - 1;
        self.raise_link(at);
        at
    }

    /// What the server says a session as it begins.
    pub fn welcome(&self, at: usize) -> protocol::Welcome {
        protocol::Welcome {
            session: self.here[at].session,
            recipe: Some(self.recipe.clone()),
            level: self.here[at].level.into(),
            plugins: vec![protocol::Plugin {
                name: build_client::NAME.into(),
                version: build_client::VERSION,
            }],
            ..Default::default()
        }
    }

    /// A client's link comes up, and the world welcomes it.
    pub fn raise_link(&mut self, at: usize) {
        let welcome = frame(server_message::Message::Welcome(self.welcome(at)));
        let here = &mut self.here[at];
        here.linked = true;
        here.client.link_opened();
        here.client.receive(&welcome);
    }

    /// The world gives a session another level while it is here.
    pub fn grant(&mut self, at: usize, level: protocol::Level) {
        let here = &mut self.here[at];
        here.level = level;
        let granted = protocol::Granted {
            level: level.into(),
        };
        here.client
            .receive(&frame(server_message::Message::Granted(granted)));
    }

    /// A client's link drops: what it says is lost, and it hears nothing.
    pub fn drop_link(&mut self, at: usize) {
        let here = &mut self.here[at];
        here.linked = false;
        here.client.link_closed();
        here.client.drain_outbound();
    }

    /// Carries what every client said to the module and what the module
    /// said back, until nobody has more to say.
    pub fn carry(&mut self) {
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
                    _ => {}
                }
            }
        }
    }

    /// One op on its way to its owner: the level is asked first, as the
    /// server's actor asks it, and the asker is answered.
    fn op(&mut self, at: usize, envelope: protocol::Envelope) {
        let builder = [
            "open",
            "change",
            "lay",
            "close",
            "take_back",
            "put_back",
            "place",
            "place_all",
            "set",
            "remove",
            "remove_all",
        ];
        let builder = builder.contains(&envelope.kind.as_str());
        let may = self.refuses != Some(envelope.kind.as_str())
            && (!builder || self.here[at].level >= protocol::Level::Builder);
        let mut code = match may {
            true => String::new(),
            false => "level".to_owned(),
        };
        if may {
            let linked = self.here.iter().filter(|here| here.linked);
            let here = linked.map(|here| Who {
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
                now_ms: 1,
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
                        for here in self.here.iter_mut().filter(|here| here.linked) {
                            if tell.to.contains(&here.session) {
                                here.client.receive(&event);
                            }
                        }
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

    /// Every client lives `seconds` of frames, and the world carries what
    /// they say after each.
    pub fn live(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as u32 {
            for here in &mut self.here {
                here.client.update(1.0 / 60.0, &mut Input::default());
                here.client.drain_volume_changes();
                here.client.drain_terrain_changes();
            }
            self.carry();
        }
    }

    pub fn client(&mut self, at: usize) -> &mut Client {
        &mut self.here[at].client
    }
}

/// The solid cells two clients hold of the volume over a column, when both
/// hold it: the same, cell for cell.
pub fn same(a: &Client, b: &Client, point: SurfacePoint) -> Option<usize> {
    let (held, also) = (
        a.cells().bounds_over(point.sector.into(), point)?,
        b.cells().bounds_over(point.sector.into(), point)?,
    );
    assert_eq!(held, also);
    let mut solid = 0;
    for at in held.cells() {
        let cell = a.cells().cell(point.sector, at);
        assert_eq!(cell, b.cells().cell(point.sector, at), "{at:?}");
        solid += usize::from(!cell.is_air());
    }
    Some(solid)
}
