//! The wire messages between a client and a world server.
//!
//! Generated from `proto/planet/v1/world.proto` by `bun run proto`, which
//! writes `src/gen/`, with the cells' and the parts' payloads and the
//! bridge of the server's module beside it.
//! Nothing here is written by hand except this file; the same schemas
//! generate the Go side, so the two cannot drift.

pub use prost::Message;

/// The protocol a client speaks, said in `Hello`, as the schema numbers it;
/// the server refuses every other number.
pub const PROTOCOL: u32 = v1::Protocol::Current as u32;

/// The lengths of a day a world's admin chooses among, as the schema's
/// [`DayLength`] lists them, shortest first.
pub const DAY_LENGTHS: [DayLength; 4] = [
    DayLength::Of24,
    DayLength::Of48,
    DayLength::Of120,
    DayLength::Of240,
];

pub mod v1 {
    #![allow(clippy::all, clippy::pedantic)]
    include!("gen/planet/v1/planet.v1.rs");
}

pub use v1::*;

/// The bridge between the server and the module it runs, generated from
/// `proto/planet/module/v1/module.proto`: what the server asks of the world
/// halves and what they say back.
pub mod module {
    pub mod v1 {
        #![allow(clippy::all, clippy::pedantic)]
        include!("gen/planet/module/v1/planet.module.v1.rs");
    }

    pub use v1::*;
}

/// The cells of a world on the wire, generated from
/// `proto/planet/cells/v1/cells.proto`: the payloads of the envelopes whose
/// owner is [`cells::OWNER`].
pub mod cells {
    pub mod v1 {
        #![allow(clippy::all, clippy::pedantic)]
        include!("gen/planet/cells/v1/planet.cells.v1.rs");
    }

    pub use v1::*;

    /// The name the envelope says for the cells, a system of the core.
    pub const OWNER: &str = "cells";
    /// The ops a client asks of the cells.
    pub const OPEN: &str = "open";
    pub const CHANGE: &str = "change";
    pub const LAY: &str = "lay";
    pub const RAZE: &str = "raze";
    pub const TAKE_BACK: &str = "take_back";
    pub const PUT_BACK: &str = "put_back";
    pub const LOOK: &str = "look";
    /// The events the world says of them.
    pub const OPENED: &str = "opened";
    pub const CHANGED: &str = "changed";
    pub const LAID: &str = "laid";
    pub const RESEATED: &str = "reseated";
    pub const RESTORED: &str = "restored";
    pub const SEEN: &str = "seen";
}

/// The parts of a world on the wire, generated from
/// `proto/planet/parts/v1/parts.proto`: the payloads of the envelopes whose
/// owner is [`parts::OWNER`].
pub mod parts {
    pub mod v1 {
        #![allow(clippy::all, clippy::pedantic)]
        include!("gen/planet/parts/v1/planet.parts.v1.rs");
    }

    pub use v1::*;

    /// The name the envelope says for the parts, a system of the core.
    pub const OWNER: &str = "parts";
    /// The ops a client asks of the parts.
    pub const PLACE: &str = "place";
    pub const PLACE_ALL: &str = "place_all";
    pub const SET: &str = "set";
    pub const REMOVE: &str = "remove";
    pub const REMOVE_ALL: &str = "remove_all";
    pub const TAKE_BACK: &str = "take_back";
    pub const PUT_BACK: &str = "put_back";
    pub const LOOK: &str = "look";
    pub const CHART: &str = "chart";
    pub const FAVOUR: &str = "favour";
    pub const HOME: &str = "home";
    /// The events the world says of them.
    pub const PLACED: &str = "placed";
    pub const CHANGED: &str = "changed";
    pub const REMOVED: &str = "removed";
    pub const SEEN: &str = "seen";
    pub const CHARTED: &str = "charted";
}

/// A build in a file, generated from `proto/planet/build/v1/build.proto`:
/// the manifest of what leaves a world and stands again in another.
pub mod build {
    pub mod v1 {
        #![allow(clippy::all, clippy::pedantic)]
        include!("gen/planet/build/v1/planet.build.v1.rs");
    }

    pub use v1::*;
}

/// The life of a world on the wire, generated from
/// `proto/planet/life/v1/life.proto`: the payloads of the envelopes whose
/// owner is [`life::OWNER`], the pets the world keeps.
pub mod life {
    pub mod v1 {
        #![allow(clippy::all, clippy::pedantic)]
        include!("gen/planet/life/v1/planet.life.v1.rs");
    }

    pub use v1::*;

    /// The name the envelope says for life, a system of the core: the
    /// world's statement says it by the same name.
    pub const OWNER: &str = "gaia";
    /// The ops a client asks of life.
    pub const TAME: &str = "tame";
    pub const NAME: &str = "name";
    pub const LEAVE: &str = "leave";
    pub const CALL: &str = "call";
    pub const RELEASE: &str = "release";
    pub const PETS: &str = "pets";
    pub const KEEP: &str = "keep";
    /// The events the world says of it; `pets` answers the op of that name.
    pub const PET: &str = "pet";
    pub const FREED: &str = "freed";
}

/// One message as one WebSocket frame.
pub fn encode<M: Message>(message: &M) -> Vec<u8> {
    message.encode_to_vec()
}

/// A frame as a message, or why it is not one.
pub fn decode<M: Message + Default>(frame: &[u8]) -> Result<M, prost::DecodeError> {
    M::decode(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_survives_the_wire() {
        let sent = ClientMessage {
            message: Some(client_message::Message::Stance(Stance {
                body: Body::Moon.into(),
                sector: 4,
                u: 40_000.25,
                v: 9_001.5,
                height_m: 12.0,
                facing_x: 0.0,
                facing_y: 0.0,
                facing_z: -1.0,
                gait: Gait::Run.into(),
                speed_mps: 7.5,
                sprint: true,
                way: "test.way".into(),
                carrier: 0,
                hand: "test.thing".into(),
            })),
        };
        let frame = encode(&sent);
        assert_eq!(decode::<ClientMessage>(&frame).unwrap(), sent);
    }

    /// The list is the schema's, every length of it and nothing else: a
    /// length the schema gains and the list lacks is named here.
    #[test]
    fn the_day_lengths_are_the_schema_s() {
        let schema: Vec<DayLength> = (1..=24 * 60)
            .filter_map(|minutes| DayLength::try_from(minutes).ok())
            .collect();
        assert_eq!(schema, DAY_LENGTHS);
    }

    #[test]
    fn what_is_not_a_message_is_refused() {
        assert!(decode::<ServerMessage>(&[0xff, 0xff, 0xff]).is_err());
    }

    /// A client that does not know a volume's `last` reads all the rest of
    /// it, and one that does reads a world that never says it.
    #[test]
    fn a_volume_is_read_across_the_version_that_says_its_last_part() {
        #[derive(Clone, PartialEq, prost::Message)]
        struct Before {
            #[prost(message, optional, tag = "1")]
            seat: Option<cells::Seat>,
            #[prost(message, optional, tag = "2")]
            stood: Option<cells::Stood>,
            #[prost(message, repeated, tag = "3")]
            chunks: Vec<cells::Chunk>,
            #[prost(uint32, tag = "4")]
            afar: u32,
        }
        let now = cells::Volume {
            stood: Some(cells::Stood {
                plot_x: 3,
                version: 9,
                ..Default::default()
            }),
            chunks: vec![cells::Chunk {
                x: -16,
                cells: vec![1, 2, 3],
                ..Default::default()
            }],
            last: Some(false),
            ..Default::default()
        };
        let before: Before = decode(&encode(&now)).unwrap();
        assert_eq!((&before.stood, &before.chunks), (&now.stood, &now.chunks));
        let read: cells::Volume = decode(&encode(&before)).unwrap();
        assert_eq!(read, cells::Volume { last: None, ..now });
    }
}
