//! The items plugin's client half: the menu of things to place in the
//! world, the item in hand, the click that places it as a part, and the
//! gizmo that moves, turns and stretches a part picked. Building is the
//! cells; this is everything placed that is no cell.
//!
//! An item is what the menu offers: a cube in a paint, a model of voxels
//! from a `.vox` file or a 3D model from a `.glb`, each named by its asset,
//! a picture, taken with the record of its file, and an arcade cabinet,
//! taken with the cartridge it runs and the skin it wears. Each is a shape
//! of part, and each enters here as a kind with the words it needs. The
//! parts are the core's: this plugin asks its host to place and set them
//! and holds no part.
//!
//! The seam, under `items.`: the commands `edit`, `take`, `pick`, `mode`,
//! `set`, `duplicate`, `remove`, `paint`, `finish`, `edge`, `state`,
//! `list`, `chart`, `favour`, `home` and `together`; the events `hand`,
//! `picked`, `refused`, `near`, `landmarks`, `crossed` and `settings`. `take` with a model carries its file:
//! `{"type":"items.take","item":"model","asset":"asset://<sha256>.vox"}`,
//! or `"item":"glb"` with a `.glb`, and the file is asked for at once, so
//! its size is known when it is placed. A cabinet carries its game and its
//! skin: `{"type":"items.take","item":"cabinet","cart":"asset://<sha256>.wasm"}`,
//! or a game this version ships by its name, `"cart":"rocks"`; its skin
//! rides as a picture does, `"skin":{<media>}`. `set` gives the cabinet
//! picked another of either, or none with `""`. `games` tells it
//! the games shipped, as the front end reads them from the asset set; the
//! next cabinet starts on the first. A cabinet whose game runs is played
//! through the prompt (`play`).

mod copy;
mod cross;
mod facing;
mod gizmo;
mod place;
mod play;
mod reset;
mod stations;
mod versus;
mod view;

use client::{
    Act, Cabinet, Clip, ContentId, Eye, Host, ImageKind, KeyAsk, Landmarked, Media, Name, Part,
    PartId, PartMet, PartMotion, PartPose, PictureLevel, Plugin, Portal, Relayed, Seat, Shape,
    Someone, Turn,
};

use glam::{DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use topology::BLOCK_M;
use voxel::{Edge, Finish, Paint};

use gizmo::Gizmo;
pub use gizmo::Mode;
pub use items_world::{NAME, VERSION};

/// What the menu offers to place.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    /// A cube of a metre, in the paint in hand.
    Cube,
    /// A model of voxels from a `.vox` file, the one taken in hand, a voxel
    /// an eighth of a cell (`client::VOXEL`).
    Model,
    /// A 3D model from a `.glb` file, the one taken in hand, in its own
    /// metres, its front facing the eye as a picture's. Drawn in its own
    /// colours whatever the paint in hand; a body meets its box.
    Glb,
    /// A picture a metre tall in its own aspect, facing the eye, a pane
    /// nobody collides with: a screen in a light finish, a print in any
    /// other. Taken with its `media`, what the owner's client made of the
    /// file: its size in texels and three asset names, the original, a low
    /// version and a thumb.
    Picture,
    /// A video: a picture whose file is an MP4, placed as a picture is and
    /// heard within its reach. Taken with its `media`, as a picture is.
    Video,
    /// A sound: a file played where it is placed, looping, heard within its
    /// reach; nothing is drawn of it but its gizmo when picked, so the list
    /// of what is near finds it. Taken with its `clip`: the asset name of
    /// the file and how long it plays.
    Sound,
    /// A landmark: a star a metre across lying where it is placed, bearing
    /// the name in hand, in the colour in hand and always lit with its own
    /// light, a lamp; nobody collides with it. A place one travels to: the
    /// chart lists every landmark of the world with its place code.
    Landmark,
    /// A portal: a standing ring four metres across, its rim in the colour in
    /// hand and always lit with its own light, a lamp, round a dark pane,
    /// facing the body as a picture does; nobody collides with it. It leads to the landmark in hand, by
    /// the name the world gave it: a body that walks through its pane is
    /// taken to stand on that star, facing the way it points.
    Portal,
    /// An arcade cabinet of the engine's own drawing, 1.8 metres tall, its
    /// front facing the eye, solid. Its body is in the paint in hand, or
    /// wears the skin in hand, a picture painted by the cabinet's layout;
    /// its screen runs the cartridge in hand, and is dark with none.
    Cabinet,
}

impl Item {
    /// Whether it leads through a world, and so has no use where a build is
    /// seen alone: none is placed there. One a file brings stays as it is.
    pub(crate) fn is_of_a_world(self) -> bool {
        matches!(self, Item::Landmark | Item::Portal)
    }
}

/// Why an item was not handed over, or a part not placed or set. A front
/// end says it in its own words.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// What was asked is above the level the world named this session:
    /// placing is a builder's and an admin's, a setting an admin's.
    Level,
    /// The pose asked for is no pose.
    Pose,
    /// The part asked about is gone.
    Gone,
    /// The model in hand is still on its way: its size is not known yet.
    Unread,
    /// The model in hand is no model this engine reads.
    Broken,
    /// The 3D model in hand draws more triangles than a model may
    /// (`client::model3d::MAX_TRIANGLES`).
    Triangles,
    /// Its pictures hold more texels than a model's may.
    Texels,
    /// It draws with more materials than a model may.
    Materials,
    /// Its meshes hold more vertices than a model's may.
    Vertices,
    /// The name given is no name: empty, over sixty four bytes, or with a
    /// control character in it; or the part picked bears no name.
    Name,
    /// The destination given is no landmark this client holds, or the part
    /// picked is no portal.
    Nowhere,
    /// A build is being stood by this hand: nothing else changes until it
    /// has.
    Busy,
    /// It leads somewhere in a world, or is where one is led to, and what is
    /// seen alone is in none.
    Alone,
    /// It belongs to the place it stands at, a landmark or a portal, and is
    /// not copied.
    Place,
}

impl From<client::ModelRefusal> for Refusal {
    fn from(refusal: client::ModelRefusal) -> Refusal {
        match refusal {
            client::ModelRefusal::Broken => Refusal::Broken,
            client::ModelRefusal::Triangles => Refusal::Triangles,
            client::ModelRefusal::Texels => Refusal::Texels,
            client::ModelRefusal::Materials => Refusal::Materials,
            client::ModelRefusal::Vertices => Refusal::Vertices,
        }
    }
}

impl From<client::PartRefusal> for Refusal {
    fn from(refusal: client::PartRefusal) -> Refusal {
        match refusal {
            client::PartRefusal::Level => Refusal::Level,
            client::PartRefusal::Pose => Refusal::Pose,
            client::PartRefusal::Gone => Refusal::Gone,
            client::PartRefusal::Busy => Refusal::Busy,
        }
    }
}

/// `items.edit`: open the menu, the pointer picking parts, or close it.
pub const EDIT: &str = "edit";
/// `items.toggle`: what the I key does: open the menu, or close it.
pub const TOGGLE: &str = "toggle";
/// `items.take`: take an item in hand, or `null` to put it down. With
/// `asset`, the file of the model taken in hand, `asset://<sha256>.vox` or
/// `.glb`, of the item's kind. A
/// picture rides with its `media`, or with none while its file is still to
/// pick.
pub const TAKE: &str = "take";
/// `items.pick`: pick a part by its name, or `null` to let it go.
pub const PICK: &str = "pick";
/// `items.mode`: what a drag of a handle does.
pub const MODE: &str = "mode";
/// `items.set`: set the part picked: where it stands, how it is turned, how
/// long its sides are, in blocks, and whether it is solid. What is left out
/// stays. The turn is in degrees about its own axes, by the cells it stands
/// among, as `items.picked` says it: at 90 about `z` what is hung lies flat
/// on a wall along `v`.
/// With `media`, another picture takes the place of the one picked, as
/// wide as its aspect makes it at the same height. With `cart` or `skin`,
/// the cabinet picked runs another game, by its asset name, or wears
/// another skin, by its `media`; either none with `""`.
pub const SET: &str = "set";
/// `items.duplicate`: copy the part picked, or the one named by `id`,
/// and pick the copy: the whole of its record, its name one number on,
/// beside it by the step from the last part duplicated to its copy, else
/// along its own `x`, touching it. One place, taken back as one. What
/// belongs to its place, a landmark or a portal, is refused (`place`).
pub const DUPLICATE: &str = "duplicate";
/// `items.remove`: remove the part picked.
pub const REMOVE: &str = "remove";
/// `items.paint`: pick a colour of the palette for what is placed next, and
/// for the part picked.
pub const PAINT: &str = "paint";
/// `items.finish`: how it takes the light.
pub const FINISH: &str = "finish";
/// `items.edge`: the line around each side.
pub const EDGE: &str = "edge";
/// `items.state`: say what is in hand and the world's settings, for a layer
/// that just mounted.
pub const STATE: &str = "state";
/// `items.games`: the games this version ships, in the order offered, each
/// by its name and its file:
/// `{"type":"items.games","games":[{"name":"rocks","cart":"asset://<sha256>.wasm"}]}`.
/// A cabinet's `cart` names one by its name, and the next cabinet runs the
/// first while it runs none.
pub const GAMES: &str = "games";
/// `items.list`: say the parts near the body, nearest first, with `near`.
pub const LIST: &str = "list";
/// `items.chart`: say the landmarks of the world, wherever they stand, with
/// `landmarks`, once the world has answered. At any level.
pub const CHART: &str = "chart";
/// `items.favour`: make a landmark of the chart, by its name in the world,
/// one of this person's favourites, `"on":true`, or no longer one; the
/// chart is said again. An account's are kept by the world, a visitor's by
/// its front end.
pub const FAVOUR: &str = "favour";
/// `items.home`: make a landmark of the chart, by its name in the world,
/// this person's home, in the place of the last, or clear it with `null`;
/// the chart is said again. Kept as a favourite is.
pub const HOME: &str = "home";
/// `items.together`: the world's admin chooses whether a game of several
/// pads is played together, a player a station, `"on":true`, or by each
/// player on a copy of their own, the default. The world says it back to
/// everyone with `settings`, and to the asker alone when nothing changed;
/// any other level is refused with `refused`, `level`.
pub const TOGETHER: &str = "together";
/// `items.hand`: whether the menu is open, the item in hand, `null` when
/// none, the mode, the paint in hand, and the model's asset when one is in
/// hand, `null` otherwise.
pub const HAND: &str = "hand";
/// `items.picked`: the part picked, as it stands, and who placed it and
/// who set it last, or `null` when none.
pub const PICKED: &str = "picked";
/// `items.refused`: why what was asked was not done.
pub const REFUSED: &str = "refused";
/// `items.settings`: the world's settings as this session heard them,
/// `together` whether a game of several pads is played together: `null`
/// until the world says it, as a session begins and with no world. Said
/// when one changes, and as a session begins.
pub const SETTINGS: &str = "settings";
/// `items.near`: the parts within a plot's width of the body, the nearest
/// first: each by its name, what kind of item it is, how far, its paint and
/// whether it is solid.
pub const NEAR: &str = "near";
/// `items.landmarks`: the landmarks of the world, this person's home first,
/// then their favourites, then the rest, each the nearest first: each by
/// its name in the world, what it is called, its paint, how far it is, the
/// place code that takes a body to it, and whether it is the home and a
/// favourite.
pub const LANDMARKS: &str = "landmarks";
/// `items.view`: view a picture whole, the controls lent and the eye
/// before it, by its name, `{"type":"items.view","part":7}`, wherever it
/// hangs; or, while one is viewed, another on its wall, `"step":1` the
/// next in reading order, to the right as the eye sees it, `-1` the one
/// before, or `"rise":1` the nearest above, `-1` below. With a part or
/// alone, `"near":3` sees it three times as large as whole and
/// `"middle":[0.25,0.5]` puts that point of it, fractions from its top
/// left as the eye sees it, on the middle of the part of the view left
/// clear, eased there, held within what may be seen and said back so
/// (`items.viewing`). `leave` comes back.
pub const VIEW: &str = "view";
/// `items.crossed`: the body walked through a portal: which, the landmark
/// it leads to, and the place the body now stands, `null` when the portal
/// leads nowhere and the body stayed.
pub const CROSSED: &str = "crossed";

#[derive(Serialize)]
struct Crossed {
    portal: u64,
    to: Option<u64>,
    place: Option<String>,
}

#[derive(Serialize)]
struct LandmarkOne {
    id: u64,
    name: String,
    paint: u8,
    /// Infinite on another body.
    away_m: f64,
    place: String,
    home: bool,
    favourite: bool,
}

#[derive(Serialize)]
struct Landmarks {
    landmarks: Vec<LandmarkOne>,
}

/// How far from the body a part is listed, metres: a plot's width.
const LIST_M: f64 = 32.0;
/// The most parts listed.
const LISTED: usize = 64;

#[derive(Serialize)]
struct NearOne {
    id: u64,
    item: Item,
    away_m: f64,
    paint: u8,
    solid: bool,
    /// What its builder calls it, when named.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Serialize)]
struct Near {
    near: Vec<NearOne>,
}

#[derive(Deserialize)]
struct Edit {
    on: bool,
}

#[derive(Deserialize)]
struct Take {
    item: Option<Item>,
    #[serde(default)]
    asset: Option<String>,
    #[serde(default)]
    media: Option<MediaBody>,
    #[serde(default)]
    clip: Option<ClipBody>,
    /// Place it in front of the body at once, with no click: a file given
    /// is placed where it was given, as soon as it is ready.
    #[serde(default)]
    ahead: bool,
    /// The name the next landmark bears.
    #[serde(default)]
    name: Option<String>,
    /// The landmark the next portal leads to, by its name in the world; 0
    /// leads nowhere.
    #[serde(default)]
    to: Option<u64>,
    /// How wide the next portal's rim is, of its width: 0 is no rim, the
    /// pane alone; a half is the rim to the middle.
    #[serde(default)]
    rim: Option<f32>,
    /// The cartridge the next cabinet runs, `asset://<sha256>.wasm` or a
    /// game shipped by its name; `""` is none.
    #[serde(default)]
    cart: Option<String>,
    /// The skin the next cabinet wears, a still picture's `media`; `""` is
    /// none, its body in the paint in hand.
    #[serde(default)]
    skin: Option<SkinBody>,
}

/// A cabinet's cartridge as the seam names it: `""` is none, a game
/// shipped by its name, any other name a `.wasm` file's, else it is no
/// cartridge.
fn cart_named(name: &str, games: &[Game]) -> Option<Option<ContentId>> {
    match name {
        "" => Some(None),
        name => games
            .iter()
            .find(|game| game.name == name)
            .map(|game| game.cart)
            .or_else(|| Cabinet::cart_of(name))
            .map(Some),
    }
}

/// A game this version ships, as `items.games` says it.
#[derive(Deserialize)]
struct GameBody {
    name: String,
    cart: String,
}

#[derive(Deserialize)]
struct Games {
    games: Vec<GameBody>,
}

/// A game this version ships: the name a command gives it, and its file.
struct Game {
    name: String,
    cart: ContentId,
}

/// A cabinet's skin as the seam says it: a still picture's record, or
/// `""` for none.
#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum SkinBody {
    Media(MediaBody),
    None(String),
}

impl SkinBody {
    /// The skin it says, `Some(None)` for none; `None` when it is no skin:
    /// another word, a record that is no picture's, or one that moves.
    fn skin(&self) -> Option<Option<Media>> {
        match self {
            SkinBody::None(word) => word.is_empty().then_some(None),
            SkinBody::Media(body) => body.media().filter(Cabinet::wears).map(Some),
        }
    }
}

/// The name a skin is shown by: its original's asset name.
fn skin_name(skin: Media) -> String {
    skin.name(PictureLevel::Full)
}

/// A sound's record as the seam says it: its file and how long it plays.
#[derive(Deserialize)]
struct ClipBody {
    file: String,
    #[serde(default)]
    millis: u32,
}

impl ClipBody {
    fn clip(&self) -> Option<Clip> {
        Clip::parse(&self.file, self.millis)
    }
}

/// A picture's record as the seam says it.
#[derive(Deserialize, Debug)]
struct MediaBody {
    width: u32,
    height: u32,
    /// How long it plays, in milliseconds; a still says none.
    #[serde(default)]
    millis: u32,
    thumb: String,
    low: String,
    full: String,
}

impl MediaBody {
    fn media(&self) -> Option<Media> {
        Media::parse(
            self.width,
            self.height,
            self.millis,
            &self.thumb,
            &self.low,
            &self.full,
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewed {
    part: Option<u64>,
    step: Option<i32>,
    rise: Option<i32>,
    near: Option<f64>,
    middle: Option<[f64; 2]>,
}

#[derive(Deserialize)]
struct Pick {
    id: Option<u64>,
}

#[derive(Deserialize)]
struct Duplicate {
    #[serde(default)]
    id: Option<u64>,
}

#[derive(Deserialize)]
struct Moded {
    mode: Mode,
}

#[derive(Deserialize)]
struct Favoured {
    id: u64,
    on: bool,
}

#[derive(Deserialize)]
struct Homed {
    id: Option<u64>,
}

#[derive(Deserialize)]
struct Together {
    on: bool,
}

#[derive(Deserialize, Default)]
struct Set {
    at: Option<[f64; 3]>,
    rotation: Option<[f64; 3]>,
    scale: Option<[f64; 3]>,
    solid: Option<bool>,
    /// Whether a 3D model is met by its shape, in place of its box.
    by_shape: Option<bool>,
    /// How it moves by itself, whole.
    motion: Option<MotionBody>,
    /// How much the part shines with its own colour.
    shine: Option<f32>,
    /// How far its light goes, metres; 0 is by its size.
    reach_m: Option<f32>,
    /// Whether what sounds of it is silenced.
    muted: Option<bool>,
    /// How loud it sounds, 0 to 1.
    volume: Option<f32>,
    /// Another picture in the place of the one picked: its width follows
    /// the new aspect, its height stays.
    #[serde(default)]
    media: Option<MediaBody>,
    /// What the landmark picked is called.
    #[serde(default)]
    name: Option<String>,
    /// The landmark the portal picked leads to, by its name in the world; 0
    /// leads nowhere.
    #[serde(default)]
    to: Option<u64>,
    /// How wide the portal picked's rim is, of its width.
    #[serde(default)]
    rim: Option<f32>,
    /// The cartridge the cabinet picked runs, by its asset name or a game
    /// shipped by its name; `""` is none.
    #[serde(default)]
    cart: Option<String>,
    /// The skin the cabinet picked wears, a still picture's `media`; `""`
    /// is none.
    #[serde(default)]
    skin: Option<SkinBody>,
}

/// How a part moves by itself, as the panel says and shows it
/// ([`client::PartMotion`]).
#[derive(Clone, Copy, Serialize, Deserialize)]
struct MotionBody {
    on: bool,
    turn: [f32; 3],
    travel: [f32; 3],
    period_s: f32,
    pivot: [f32; 3],
}

impl MotionBody {
    /// What the panel shows of a part. One that never moved is offered a
    /// slow turn, so that ticking it shows one.
    fn of(part: &Part) -> Option<MotionBody> {
        let motion = part.motion.unwrap_or(PartMotion {
            turn: [0.0, 0.0, 6.0],
            period_s: 4.0,
            off: true,
            ..PartMotion::default()
        });
        part.shape.may_move().then_some(MotionBody {
            on: !motion.off,
            turn: motion.turn,
            travel: motion.travel,
            period_s: motion.period_s,
            pivot: motion.pivot,
        })
    }
}

impl From<MotionBody> for PartMotion {
    fn from(body: MotionBody) -> PartMotion {
        PartMotion {
            turn: body.turn,
            travel: body.travel,
            period_s: body.period_s,
            pivot: body.pivot,
            off: !body.on,
        }
    }
}

#[derive(Deserialize)]
struct Painted {
    paint: u8,
}

#[derive(Deserialize)]
struct Finished {
    finish: Finish,
}

#[derive(Deserialize)]
struct Edged {
    edge: Edge,
}

#[derive(Serialize)]
struct Hand {
    editing: bool,
    item: Option<Item>,
    mode: Mode,
    paint: u8,
    finish: Finish,
    edge: Edge,
    model: Option<String>,
    /// Whether the model in hand is still on its way: its file has not
    /// arrived, so what it places is a glass box until it does.
    loading: bool,
    /// The name the next landmark bears, when one was given.
    name: Option<String>,
    /// The landmark the next portal leads to, when one was chosen.
    to: Option<u64>,
    /// How wide the next portal's rim is, of its width.
    rim: f32,
    /// The cartridge and the skin the next cabinet carries, by their asset
    /// names, the skin by its original's, when given.
    cart: Option<String>,
    skin: Option<String>,
}

/// What the panel shows of a part that only its file tells.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Told {
    /// It gives a light of its own.
    emits: bool,
    /// Its shape has too much in it to be told apart.
    shapeless: bool,
}

/// A part as the panel shows it.
#[derive(Serialize)]
struct Picked {
    id: Option<u64>,
    /// What kind of item it is, by the part's shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rotation: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scale: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    solid: Option<bool>,
    /// Whether a 3D model is met by its shape, in place of its box; absent
    /// for anything else.
    #[serde(skip_serializing_if = "Option::is_none")]
    by_shape: Option<bool>,
    /// Whether its shape has too much in it to be told apart, so its box is
    /// met whatever `by_shape` says.
    #[serde(skip_serializing_if = "Option::is_none")]
    shapeless: Option<bool>,
    /// How it moves by itself; absent for what never does.
    #[serde(skip_serializing_if = "Option::is_none")]
    motion: Option<MotionBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shine: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reach_m: Option<f32>,
    /// Whether it is copied when asked: all but what belongs to its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    copies: Option<bool>,
    /// Whether it is a lamp: a cube in the light finish, or a landmark.
    #[serde(skip_serializing_if = "Option::is_none")]
    lamp: Option<bool>,
    /// Whether it is a 3D model whose file gives a light of its own, which
    /// its shine is the measure of.
    #[serde(skip_serializing_if = "Option::is_none")]
    emits: Option<bool>,
    /// Whether it is heard: a video. Its reach is how far.
    #[serde(skip_serializing_if = "Option::is_none")]
    sound: Option<bool>,
    /// Whether what sounds of it is silenced.
    #[serde(skip_serializing_if = "Option::is_none")]
    muted: Option<bool>,
    /// How loud it sounds, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<f32>,
    /// What a landmark is called.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// Where a portal leads: the landmark's name in the world, `null` when
    /// it leads nowhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<Option<u64>>,
    /// How wide a portal's rim is, of its width.
    #[serde(skip_serializing_if = "Option::is_none")]
    rim: Option<f32>,
    /// The cartridge a cabinet runs and the skin it wears, by their asset
    /// names, the skin by its original's, each `null` when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    cart: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skin: Option<Option<String>>,
    /// Who placed it and who set it last, as the world knew them then;
    /// each left out where nobody is known: offline, until the world named
    /// the part, and `set_by` while it was never set.
    #[serde(skip_serializing_if = "Option::is_none")]
    placed_by: Option<Changer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    set_by: Option<Changer>,
}

/// Someone who changed a part, as the panel shows them: their name, and
/// whether they came as a visitor.
#[derive(Serialize)]
struct Changer {
    name: String,
    visitor: bool,
}

impl From<&Someone> for Changer {
    fn from(someone: &Someone) -> Changer {
        Changer {
            name: someone.name.clone(),
            visitor: someone.visitor,
        }
    }
}

#[derive(Serialize)]
struct Refused {
    reason: Refusal,
}

mod key {
    /// Open the menu, or close it.
    pub const ITEMS: &str = "items";
    /// Drop what is in hand: a drag, the part picked, the item, the menu.
    pub const CANCEL: &str = "cancel";
    /// What a drag of a handle does.
    pub const MOVE: &str = "move";
    pub const ROTATE: &str = "rotate";
    pub const SCALE: &str = "scale";
    /// Remove the part picked.
    pub const REMOVE: &str = "remove";
    /// Duplicate the part picked.
    pub const DUPLICATE: &str = "duplicate";
}

/// The colours a hand can pick: as many as the world's palette holds.
const PAINTS: u8 = client::PALETTE.len() as u8;

/// The menu, the item in hand, the paint it is placed in, and the part
/// picked.
pub struct Items {
    /// Whether the menu is open: the pointer is this plugin's, picking
    /// parts where no item is in hand.
    editing: bool,
    item: Option<Item>,
    mode: Mode,
    paint: u8,
    finish: Finish,
    edge: Edge,
    picked: Option<Gizmo>,
    /// The picture placed next, once its file is picked.
    picture: Option<Media>,
    /// The sound placed next, once its file is given.
    clip: Option<Clip>,
    /// The model in hand, by its file: what the model or the 3D model item
    /// places, the one of its kind. None until a file is taken.
    model: Option<Shape>,
    /// Whether the model in hand was still on its way, as last said.
    loading: bool,
    /// What the file of the part picked said of it, as last said.
    told: Told,
    /// The name the next landmark bears. None until one is given.
    name: Option<Name>,
    /// The landmark the next portal leads to. None until one is chosen.
    to: Option<PartId>,
    /// How wide the next portal's rim is, in the part's units.
    rim: u8,
    /// The cartridge and the skin the next cabinet carries.
    cabinet: Cabinet,
    /// Where the body stood last turn, from the planet's centre: what a
    /// walk through a pane is read from. None right after a leap.
    feet: Option<DVec3>,
    /// Whether a walk through a pane counts: not until the body has stood
    /// clear of every pane since it last leapt, so a portal on the star one
    /// lands on does not send the body straight back.
    armed: bool,
    /// A crossing waiting on the chart: the portal walked through and the
    /// landmark it leads to, one this client does not hold.
    pending: Option<(PartId, PartId)>,
    /// The item in hand is to be placed in front of the body as soon as it
    /// is ready, with no click.
    ahead: bool,
    /// Whether the pointer's button was down last turn.
    using: bool,
    /// The cabinet played, while the controls are lent to its game.
    played: Option<PartId>,
    /// The picture viewed, while the controls are lent to the view.
    viewing: Option<view::Viewing>,
    /// The stations of games of several pads, and the one held.
    stations: stations::Stations,
    /// Start held on the game of one pad played, toward a reset.
    start: reset::Held,
    /// The reset's ring over the game played, as last said.
    ring: reset::Ring,
    /// The cabinets near the body with a cartridge, as last offered.
    near: Vec<(PartId, DVec3)>,
    /// The eye as last seen: the view a look is framed in.
    eye: Option<Eye>,
    /// The games this version ships, in the order offered.
    games: Vec<Game>,
    /// The last part duplicated and its copy: the step the next repeats.
    chain: Option<copy::Chain>,
}

impl Default for Items {
    fn default() -> Self {
        Items {
            editing: false,
            item: None,
            mode: Mode::Move,
            paint: 0,
            finish: Finish::Matte,
            edge: Edge::None,
            picked: None,
            picture: None,
            clip: None,
            model: None,
            loading: false,
            told: Told::default(),
            name: None,
            to: None,
            rim: Portal::RIM,
            cabinet: Cabinet::default(),
            feet: None,
            armed: true,
            pending: None,
            ahead: false,
            using: false,
            played: None,
            viewing: None,
            stations: stations::Stations::default(),
            start: reset::Held::default(),
            ring: reset::Ring::default(),
            near: Vec::new(),
            eye: None,
            games: Vec::new(),
            chain: None,
        }
    }
}

/// The plugin as a shell plugs it in.
pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Items::default())
}

/// A turn about each of a part's own axes, degrees, from its rotation.
fn degrees(rotation: DQuat) -> [f64; 3] {
    let (x, y, z) = rotation.to_euler(EulerRot::XYZ);
    [x, y, z].map(f64::to_degrees)
}

fn radians(degrees: [f64; 3]) -> DQuat {
    let [x, y, z] = degrees.map(f64::to_radians);
    DQuat::from_euler(EulerRot::XYZ, x, y, z)
}

/// A pose turned so many degrees about its own axes by the cells it stands
/// among: at 90 about `z` its longer side runs along `v` and so lies flat on
/// a wall built along it, wherever on its sector that is.
fn by_the_cells(degrees: [f64; 3], seat: Seat, pose: &PartPose, host: &Host<'_>) -> PartPose {
    let square = PartPose {
        rotation: radians(degrees),
        ..*pose
    };
    host.leaned(seat, &square)
}

/// Whether two quaternions are one turn: the same, or each other's
/// negative, within a hair.
fn same_turn(a: DQuat, b: DQuat) -> bool {
    a.dot(b).abs() > 1.0 - 1e-9
}

impl Items {
    /// The paint what is placed next is made of.
    fn made_of(&self) -> u8 {
        Paint {
            color: self.paint,
            finish: self.finish,
            edge: self.edge,
        }
        .byte()
    }

    /// The paint a shape is made of in the colour in hand: a landmark and a
    /// portal are always in the light finish with no edge, lit with their
    /// own light, so only their colour is the hand's; a picture that moves
    /// is a screen, in the light finish, until its shine says otherwise.
    pub(crate) fn paint_of(&self, shape: Shape) -> u8 {
        match shape {
            Shape::Landmark(_) | Shape::Portal(_) => Paint {
                color: self.paint,
                finish: Finish::Light,
                edge: Edge::None,
            }
            .byte(),
            Shape::Image(media) if media.moves() => Paint {
                color: self.paint,
                finish: Finish::Light,
                edge: self.edge,
            }
            .byte(),
            Shape::Cube | Shape::Vox(_) | Shape::Image(_) | Shape::Sound(_) | Shape::Cabinet(_) => {
                self.made_of()
            }
            // A 3D model's colours are its file's: its paint is nobody's.
            Shape::Glb(_) => 0,
        }
    }

    /// The name the next landmark bears: the one given, or the plain word.
    pub(crate) fn name_in_hand(&self) -> Name {
        self.name
            .unwrap_or_else(|| Name::new("Landmark").expect("a plain word is a name"))
    }

    /// Opens the menu or closes it. Open, the pointer is this plugin's.
    fn edit(&mut self, on: bool, host: &mut Host<'_>) {
        if on && !host.may_change() {
            return refuse(host, Refusal::Level);
        }
        if on {
            self.leave_while_editing(host);
        }
        self.editing = on;
        if !on {
            self.item = None;
            self.unpick(host);
        }
        host.point(on);
        self.say_hand(host);
    }

    /// A cabinet played or a picture viewed takes the pointer's place: the
    /// menu closes.
    fn close_while_lent(&mut self, host: &mut Host<'_>) {
        if (self.played.is_some() || self.viewing.is_some()) && self.editing {
            self.edit(false, host);
        }
    }

    /// The menu opened takes the place of a cabinet played or a picture
    /// viewed: the controls are let go, as the menu closes when either
    /// starts. What is asked last is what holds.
    fn leave_while_editing(&mut self, host: &mut Host<'_>) {
        self.leave_view(host);
        if self.played.is_some() {
            self.leave(host);
        }
    }

    /// Takes an item in hand or puts it down. The menu opens with it.
    pub(crate) fn take(&mut self, item: Option<Item>, host: &mut Host<'_>) {
        if item.is_none() {
            self.ahead = false;
        }
        if item.is_some() && !host.may_change() {
            return refuse(host, Refusal::Level);
        }
        if item.is_some() {
            self.leave_while_editing(host);
            self.editing = true;
            self.unpick(host);
            host.point(true);
        }
        self.item = item;
        self.say_hand(host);
    }

    /// Takes an item in hand, with the file of a model when one is named:
    /// the file is asked for at once, so its size is known by the click.
    fn take_with(&mut self, item: Option<Item>, asset: Option<String>, host: &mut Host<'_>) {
        if let Some(name) = asset {
            // A model's file, of the kind of the item taken.
            let Some(shape) = Shape::of_asset(&name).filter(|&shape| {
                matches!(shape, Shape::Vox(_) | Shape::Glb(_)) && Some(item_of(shape)) == item
            }) else {
                return host.reject(format!("`{name}` is no file of a {item:?}"));
            };
            if !host.may_change() {
                return refuse(host, Refusal::Level);
            }
            self.model = Some(shape);
            host.want_model(shape);
        }
        self.take(item, host);
    }

    /// Picks a part, or lets the one picked go.
    pub(crate) fn pick(&mut self, id: Option<PartId>, host: &mut Host<'_>) {
        self.picked = id.and_then(|id| Gizmo::new(host, id));
        if id.is_some() && self.picked.is_none() {
            refuse(host, Refusal::Gone);
        }
        self.say_picked(host);
    }

    fn unpick(&mut self, host: &mut Host<'_>) {
        if self.picked.take().is_some() {
            host.rest_part(None);
            host.mark(&[]);
            self.say_picked(host);
        }
    }

    /// Sets the part picked as the panel asks.
    fn set(&mut self, set: Set, host: &mut Host<'_>) {
        let Some(gizmo) = &self.picked else {
            return refuse(host, Refusal::Gone);
        };
        let mut part = gizmo.part;
        if let Some(at) = set.at {
            part.pose.at = at;
        }
        if let Some(scale) = set.scale {
            part.pose.scale = scale;
        }
        if let Some(solid) = set.solid {
            part.solid = solid;
        }
        if let Some(by_shape) = set.by_shape {
            part.met = match by_shape {
                true => PartMet::Shape,
                false => PartMet::Own,
            };
        }
        if let Some(motion) = set.motion {
            part.motion = Some(motion.into());
        }
        if let Some(shine) = set.shine {
            part.shine = shine;
        }
        if let Some(reach_m) = set.reach_m {
            part.reach_m = reach_m;
        }
        if let Some(muted) = set.muted {
            part.muted = muted;
        }
        if let Some(volume) = set.volume {
            part.volume = volume.clamp(0.0, 1.0);
        }
        if let Some(body) = &set.media {
            let Some(media) = body.media() else {
                return host.reject("a picture names three asset:// files".into());
            };
            part.shape = Shape::Image(media);
            part.pose.scale[0] = part.pose.scale[2] * media.aspect();
        }
        if let Some(text) = &set.name {
            // A landmark's name is its shape's, and it bears one always;
            // any other part is named for the list, or unnamed again.
            if let Shape::Landmark(_) = part.shape {
                let Some(name) = Name::new(text) else {
                    return refuse(host, Refusal::Name);
                };
                part.shape = Shape::Landmark(name);
            } else if text.trim().is_empty() {
                part.name = None;
            } else {
                let Some(name) = Name::new(text) else {
                    return refuse(host, Refusal::Name);
                };
                part.name = Some(name);
            }
        }
        if set.to.is_some() || set.rim.is_some() {
            let Shape::Portal(mut portal) = part.shape else {
                return refuse(host, Refusal::Nowhere);
            };
            if let Some(to) = set.to {
                portal.to = destination(to);
            }
            if let Some(rim) = set.rim {
                portal.rim = rim_units(rim);
            }
            part.shape = Shape::Portal(portal);
        }
        if set.cart.is_some() || set.skin.is_some() {
            let Shape::Cabinet(mut cabinet) = part.shape else {
                return host.reject("only a cabinet runs a cartridge and wears a skin".into());
            };
            if let Some(name) = &set.cart {
                let Some(cart) = cart_named(name, &self.games) else {
                    return host.reject(format!("`{name}` is no cartridge"));
                };
                cabinet.cart = cart;
            }
            if let Some(body) = &set.skin {
                let Some(skin) = body.skin() else {
                    return host.reject("no skin: a still picture's media, or \"\"".into());
                };
                cabinet.skin = skin;
            }
            part.shape = Shape::Cabinet(cabinet);
        }
        let (id, seat) = (gizmo.id, gizmo.seat);
        // By the cells where it is to stand, and by its sides as they are
        // to be.
        if let Some(rotation) = set.rotation {
            part.pose = by_the_cells(rotation, seat, &part.pose, host);
        }
        if let (Some(rotation), Some(gizmo)) = (set.rotation, &mut self.picked) {
            // Said angles are shown back as said; a turn made another way
            // is read off the part.
            gizmo.euler = Some(rotation);
        }
        self.apply(id, seat, part, host);
    }

    /// Sets a part and keeps the gizmo on it.
    fn apply(&mut self, id: PartId, seat: client::Seat, part: Part, host: &mut Host<'_>) {
        if let Err(refusal) = host.set_part(id, seat, part) {
            return refuse(host, refusal.into());
        }
        if let Some(gizmo) = &mut self.picked {
            gizmo.refresh(host);
        }
        self.say_picked(host);
    }

    /// Repaints the part picked, when one is, in the paint in hand.
    fn repaint(&mut self, host: &mut Host<'_>) {
        if let Some(gizmo) = &self.picked {
            let (id, seat, mut part) = (gizmo.id, gizmo.seat, gizmo.part);
            part.paint = self.paint_of(part.shape);
            self.apply(id, seat, part, host);
        }
    }

    fn remove(&mut self, host: &mut Host<'_>) {
        let Some(gizmo) = &self.picked else {
            return refuse(host, Refusal::Gone);
        };
        let id = gizmo.id;
        if let Err(refusal) = host.remove_part(id) {
            return refuse(host, refusal.into());
        }
        self.unpick(host);
    }

    /// The games this version ships, as the front end read them: the next
    /// cabinet starts on the first while it runs none.
    fn shipped(&mut self, games: Vec<GameBody>, host: &mut Host<'_>) {
        let mut shipped = Vec::with_capacity(games.len());
        for GameBody { name, cart } in games {
            let Some(cart) = Cabinet::cart_of(&cart) else {
                return host.reject(format!("`{cart}` is no cartridge"));
            };
            shipped.push(Game { name, cart });
        }
        self.games = shipped;
        if self.cabinet.cart.is_none()
            && let Some(first) = self.games.first()
        {
            self.cabinet.cart = Some(first.cart);
            self.say_hand(host);
        }
    }

    fn say_hand(&self, host: &mut Host<'_>) {
        host.emit(
            HAND,
            &Hand {
                editing: self.editing,
                item: self.item,
                mode: self.mode,
                paint: self.paint,
                finish: self.finish,
                edge: self.edge,
                // The model in hand is said while its kind is the item's.
                model: self
                    .model
                    .filter(|&shape| Some(item_of(shape)) == self.item)
                    .and_then(|shape| shape.asset()),
                loading: self.loading,
                name: self.name.map(|name| name.to_string()),
                to: self.to.map(|to| to.0),
                rim: rim_of_width(self.rim),
                cart: self.cabinet.cart.map(Cabinet::cart_name),
                skin: self.cabinet.skin.map(skin_name),
            },
        );
    }

    /// Says the parts near the body, the nearest first: those on the seat
    /// the body is over, within a plot's width of its feet in the flat
    /// frame.
    fn say_near(&self, host: &mut Host<'_>) {
        let feet = host.feet();
        let here = [feet.point.u, feet.point.v, feet.height_m / BLOCK_M];
        let mut near: Vec<NearOne> = host
            .parts()
            .all()
            .filter(|(_, seat, _)| *seat == feet.seat)
            .map(|(id, _, part)| {
                let at = part.pose.at;
                let away_m = (0..3)
                    .map(|i| (at[i] - here[i]).powi(2))
                    .sum::<f64>()
                    .sqrt()
                    * BLOCK_M;
                NearOne {
                    id: id.0,
                    item: item_of(part.shape),
                    away_m,
                    paint: part.paint,
                    solid: part.solid,
                    name: name_of(part),
                }
            })
            .filter(|one| one.away_m <= LIST_M)
            .collect();
        near.sort_by(|a, b| a.away_m.total_cmp(&b.away_m));
        near.truncate(LISTED);
        host.emit(NEAR, &Near { near });
    }

    /// Says the landmarks of the world as the chart answered: the home,
    /// the favourites, the rest, each the nearest first, with the place
    /// code that takes a body to it.
    fn say_landmarks(&self, charted: &[Landmarked], host: &mut Host<'_>) {
        let landmarks = charted
            .iter()
            .filter_map(|landmark| {
                let Shape::Landmark(name) = landmark.part.shape else {
                    return None;
                };
                Some(LandmarkOne {
                    id: landmark.id,
                    name: name.to_string(),
                    paint: landmark.part.paint,
                    away_m: landmark.away_m,
                    place: host.place_at(landmark.seat, &landmark.part.pose),
                    home: landmark.home,
                    favourite: landmark.favourite,
                })
            })
            .collect();
        host.emit(LANDMARKS, &Landmarks { landmarks });
    }

    /// Places the item in hand in front of the body, when it is to be and
    /// is ready: a model waits for its file.
    fn place_when_ready(&mut self, host: &mut Host<'_>) {
        if !self.ahead || self.is_loading(host) {
            return;
        }
        self.ahead = false;
        if let Some(item) = self.item {
            self.place_ahead(item, host);
        }
    }

    /// Whether the model in hand is still on its way.
    fn is_loading(&self, host: &Host<'_>) -> bool {
        self.model
            .is_some_and(|shape| host.model_size(shape).is_none())
    }

    /// What the file of the part picked says of it: said anew when it
    /// arrives.
    fn told_of_picked(&self, host: &Host<'_>) -> Told {
        let Some(gizmo) = &self.picked else {
            return Told::default();
        };
        Told {
            emits: host.model_emits(gizmo.part.shape),
            shapeless: host.model_shapeless(gizmo.part.shape),
        }
    }

    fn say_picked(&mut self, host: &mut Host<'_>) {
        self.told = self.told_of_picked(host);
        let parts = host.parts();
        let by = self
            .picked
            .as_ref()
            .and_then(|gizmo| parts.by(gizmo.id))
            .cloned();
        let by = by.as_ref();
        let picked = match &self.picked {
            Some(gizmo) => Picked {
                id: Some(gizmo.id.0),
                item: Some(item_of(gizmo.part.shape)),
                at: Some(gizmo.part.pose.at),
                rotation: Some(gizmo.degrees(host)),
                scale: Some(gizmo.part.pose.scale),
                solid: Some(gizmo.part.solid),
                by_shape: matches!(gizmo.part.shape, Shape::Glb(_))
                    .then_some(gizmo.part.met == PartMet::Shape),
                shapeless: Some(self.told.shapeless),
                motion: MotionBody::of(&gizmo.part),
                shine: Some(gizmo.part.shine),
                reach_m: Some(gizmo.part.reach_m),
                copies: Some(!gizmo.part.shape.is_of_the_place()),
                lamp: Some(client::is_lamp(&gizmo.part)),
                emits: Some(self.told.emits),
                sound: Some(match gizmo.part.shape {
                    Shape::Image(media) => media.sounds(),
                    Shape::Sound(_) => true,
                    _ => false,
                }),
                name: name_of(&gizmo.part),
                muted: Some(gizmo.part.muted),
                volume: Some(if gizmo.part.volume > 0.0 {
                    gizmo.part.volume
                } else {
                    1.0
                }),
                to: match gizmo.part.shape {
                    Shape::Portal(portal) => Some(portal.to.map(|to| to.0)),
                    _ => None,
                },
                rim: match gizmo.part.shape {
                    Shape::Portal(portal) => Some(rim_of_width(portal.rim)),
                    _ => None,
                },
                cart: match gizmo.part.shape {
                    Shape::Cabinet(cabinet) => Some(cabinet.cart.map(Cabinet::cart_name)),
                    _ => None,
                },
                skin: match gizmo.part.shape {
                    Shape::Cabinet(cabinet) => Some(cabinet.skin.map(skin_name)),
                    _ => None,
                },
                placed_by: by.and_then(|by| by.placed.as_ref()).map(Changer::from),
                set_by: by.and_then(|by| by.set.as_ref()).map(Changer::from),
            },
            None => Picked {
                id: None,
                item: None,
                at: None,
                rotation: None,
                scale: None,
                solid: None,
                by_shape: None,
                shapeless: None,
                motion: None,
                shine: None,
                reach_m: None,
                copies: None,
                lamp: None,
                emits: None,
                sound: None,
                muted: None,
                volume: None,
                name: None,
                to: None,
                rim: None,
                cart: None,
                skin: None,
                placed_by: None,
                set_by: None,
            },
        };
        host.emit(PICKED, &picked);
    }

    /// One turn with the menu open and no item in hand: a handle dragged
    /// moves the part picked; a click picks a handle, a part, or nothing.
    fn edit_turn(&mut self, turn: &Turn<'_>, host: &mut Host<'_>) {
        let (eye, toward) = turn.eye.sight();
        let pressed = turn.using && !self.using;
        let released = !turn.using && self.using;
        if let Some(gizmo) = &mut self.picked {
            if !gizmo.refresh(host) {
                self.unpick(host);
                return;
            }
        }
        // Shift held while stretching: every side alike.
        let uniform = turn.chord.shift;
        if let Some(gizmo) = &mut self.picked {
            // The gizmo works on the part's body, which may be moving.
            let from = gizmo.on_body(host, eye);
            if gizmo.drag.is_some() {
                if released || turn.interrupted {
                    gizmo.drag = None;
                } else if let Some(frame) =
                    gizmo.dragged(mode_of(self.mode, gizmo), uniform, from, toward)
                    && let Some((seat, pose)) =
                        host.reseat(gizmo.seat.body(), &gizmo.in_world(host, &frame))
                {
                    let (id, mut part) = (gizmo.id, gizmo.part);
                    part.pose = pose;
                    if let Err(refusal) = host.set_part(id, seat, part) {
                        refuse(host, refusal.into());
                    } else {
                        gizmo.refresh(host);
                        self.say_picked(host);
                    }
                }
            } else {
                let hit = gizmo.handle_hit(mode_of(self.mode, gizmo), from, toward);
                gizmo.hot = hit.map(|(axis, _)| axis);
                if pressed && let Some((axis, _)) = hit {
                    gizmo.press(mode_of(self.mode, gizmo), axis, from, toward);
                }
            }
        }
        let dragging = self
            .picked
            .as_ref()
            .is_some_and(|gizmo| gizmo.drag.is_some());
        let on_handle = self
            .picked
            .as_ref()
            .is_some_and(|gizmo| gizmo.hot.is_some());
        if pressed && !dragging && !on_handle {
            let id = host.pick(eye, toward).map(|(id, _)| id);
            if id != self.picked.as_ref().map(|gizmo| gizmo.id) {
                self.pick(id, host);
            }
        }
        // A handle held, the part is at the handles and not on its way.
        let held = self.picked.as_ref().filter(|gizmo| gizmo.drag.is_some());
        host.rest_part(held.map(|gizmo| gizmo.id));
        let mut marks = Vec::new();
        if let Some(gizmo) = &self.picked {
            marks = gizmo.marks(host, mode_of(self.mode, gizmo));
            // A landmark shows the way one arriving at it faces.
            if let Shape::Landmark(_) = gizmo.part.shape {
                marks.extend(facing::arrow(host, gizmo.id, &turn.eye));
            }
        }
        host.mark(&marks);
    }
}

fn refuse(host: &mut Host<'_>, reason: Refusal) {
    host.emit(REFUSED, &Refused { reason });
}

/// What kind of item a shape is.
/// What a part is called: a landmark by its shape's name, any other by the
/// name its builder gave it, if one.
fn name_of(part: &Part) -> Option<String> {
    match part.shape {
        Shape::Landmark(name) => Some(name.to_string()),
        _ => part.name.map(|name| name.to_string()),
    }
}

/// The handles a part takes: a sound has a place and nothing else, so its
/// handles move it whatever mode is in hand.
fn mode_of(mode: Mode, gizmo: &Gizmo) -> Mode {
    match gizmo.part.shape {
        Shape::Sound(_) => Mode::Move,
        _ => mode,
    }
}

pub(crate) fn item_of(shape: Shape) -> Item {
    match shape {
        Shape::Cube => Item::Cube,
        Shape::Vox(_) => Item::Model,
        Shape::Glb(_) => Item::Glb,
        Shape::Image(media) if media.kind == ImageKind::Mp4 => Item::Video,
        Shape::Image(_) => Item::Picture,
        Shape::Landmark(_) => Item::Landmark,
        Shape::Sound(_) => Item::Sound,
        Shape::Portal(_) => Item::Portal,
        Shape::Cabinet(_) => Item::Cabinet,
    }
}

/// The landmark a destination on the seam names: 0 is none.
fn destination(to: u64) -> Option<PartId> {
    (to != 0).then_some(PartId(to))
}

/// A rim's width as the seam says it, of the portal's width, in the part's
/// units: none under nothing, the middle at most.
fn rim_units(rim: f32) -> u8 {
    let units = (rim.max(0.0) * f32::from(Portal::RIM_UNITS)).round();
    units.min(f32::from(Portal::RIM_MAX)) as u8
}

/// A rim's width in the part's units, of the portal's width.
fn rim_of_width(rim: u8) -> f32 {
    Portal { to: None, rim }.rim_of_width()
}

impl Plugin for Items {
    fn name(&self) -> &'static str {
        NAME
    }

    fn version(&self) -> u32 {
        VERSION
    }

    fn command(&mut self, kind: &str, body: Value, host: &mut Host<'_>) {
        fn read<T: for<'de> Deserialize<'de>>(body: Value, host: &mut Host<'_>) -> Option<T> {
            serde_json::from_value(body)
                .map_err(|error| host.reject(error.to_string()))
                .ok()
        }
        match kind {
            TOGGLE => self.key(key::ITEMS, host),
            EDIT => {
                if let Some(Edit { on }) = read(body, host) {
                    self.edit(on, host);
                }
            }
            GAMES => {
                if let Some(Games { games }) = read(body, host) {
                    self.shipped(games, host);
                }
            }
            TAKE => {
                if let Some(Take {
                    item,
                    asset,
                    media,
                    clip,
                    ahead,
                    name,
                    to,
                    rim,
                    cart,
                    skin,
                }) = read(body, host)
                {
                    if host.is_alone() && item.is_some_and(Item::is_of_a_world) {
                        return refuse(host, Refusal::Alone);
                    }
                    if let Some(name) = &cart {
                        let Some(cart) = cart_named(name, &self.games) else {
                            return host.reject(format!("`{name}` is no cartridge"));
                        };
                        self.cabinet.cart = cart;
                    }
                    if let Some(body) = &skin {
                        let Some(skin) = body.skin() else {
                            return host.reject("no skin: a still picture's media, or \"\"".into());
                        };
                        self.cabinet.skin = skin;
                    }
                    if item == Some(Item::Sound) {
                        match clip.as_ref().map(ClipBody::clip) {
                            Some(None) => {
                                return host.reject("a sound names an asset:// file".into());
                            }
                            given => self.clip = given.flatten(),
                        }
                    }
                    if let Some(text) = name {
                        let Some(name) = Name::new(&text) else {
                            return refuse(host, Refusal::Name);
                        };
                        self.name = Some(name);
                    }
                    if let Some(to) = to {
                        self.to = destination(to);
                    }
                    if let Some(rim) = rim {
                        self.rim = rim_units(rim);
                    }
                    if matches!(item, Some(Item::Picture | Item::Video)) {
                        match media.as_ref().map(MediaBody::media) {
                            Some(None) => {
                                return host.reject("a picture names three asset:// files".into());
                            }
                            picked => self.picture = picked.flatten(),
                        }
                    }
                    self.take_with(item, asset, host);
                    self.ahead = ahead && self.item.is_some();
                    self.place_when_ready(host);
                }
            }
            PICK => {
                if let Some(Pick { id }) = read(body, host) {
                    self.pick(id.map(PartId), host);
                }
            }
            MODE => {
                if let Some(Moded { mode }) = read(body, host) {
                    self.mode = mode;
                    self.say_hand(host);
                }
            }
            SET => {
                if let Some(set) = read(body, host) {
                    self.set(set, host);
                }
            }
            DUPLICATE => {
                if let Some(Duplicate { id }) = read(body, host) {
                    self.duplicate(id.map(PartId), host);
                }
            }
            REMOVE => self.remove(host),
            PAINT => {
                if let Some(Painted { paint }) = read(body, host) {
                    self.paint = paint.min(PAINTS - 1);
                    self.say_hand(host);
                    self.repaint(host);
                }
            }
            FINISH => {
                if let Some(Finished { finish }) = read(body, host) {
                    self.finish = finish;
                    self.say_hand(host);
                    self.repaint(host);
                }
            }
            EDGE => {
                if let Some(Edged { edge }) = read(body, host) {
                    self.edge = edge;
                    self.say_hand(host);
                    self.repaint(host);
                }
            }
            STATE => {
                self.say_hand(host);
                self.say_picked(host);
                self.say_settings(host);
            }
            LIST => self.say_near(host),
            CHART => host.chart(),
            VIEW => match read(body, host) {
                Some(Viewed {
                    part,
                    step: None,
                    rise: None,
                    near,
                    middle,
                }) if part.is_some() || near.is_some() || middle.is_some() => {
                    // A picture asked and not viewed takes no detail; the
                    // one viewed keeps how near it is.
                    let viewed = match part {
                        Some(part)
                            if self
                                .viewing
                                .is_some_and(|viewing| viewing.picture == PartId(part)) =>
                        {
                            true
                        }
                        Some(part) => {
                            self.view(PartId(part), host);
                            self.close_while_lent(host);
                            self.viewing
                                .is_some_and(|viewing| viewing.picture == PartId(part))
                        }
                        None => true,
                    };
                    if viewed && (near.is_some() || middle.is_some()) {
                        self.view_detail(near, middle, host);
                    }
                }
                Some(Viewed {
                    part: None,
                    step: Some(step),
                    rise: None,
                    near: None,
                    middle: None,
                }) => self.view_step(step, 0, host),
                Some(Viewed {
                    part: None,
                    step: None,
                    rise: Some(rise),
                    near: None,
                    middle: None,
                }) => self.view_step(0, rise, host),
                Some(_) => host.reject(
                    "a picture by its `part`, how `near` and its `middle`, a `step` along its \
                     wall or a `rise` up it"
                        .into(),
                ),
                None => {}
            },
            FAVOUR => {
                if let Some(Favoured { id, on }) = read(body, host) {
                    host.favour(id, on);
                    host.chart();
                }
            }
            HOME => {
                if let Some(Homed { id }) = read(body, host) {
                    host.home(id);
                    host.chart();
                }
            }
            TOGETHER => {
                if let Some(Together { on }) = read(body, host) {
                    self.choose_together(on, host);
                }
            }
            _ => host.reject(format!("`{kind}` is no command of items")),
        }
    }

    fn keys(&self) -> Vec<KeyAsk> {
        vec![
            KeyAsk::pressed(key::ITEMS, "KeyI"),
            KeyAsk::pressed(key::CANCEL, "Escape"),
            KeyAsk::pressed(key::MOVE, "KeyG"),
            KeyAsk::pressed(key::ROTATE, "KeyR"),
            KeyAsk::pressed(key::SCALE, "KeyT"),
            KeyAsk::pressed(key::REMOVE, "Delete"),
            KeyAsk::pressed(key::REMOVE, "Backspace"),
            KeyAsk::command(key::DUPLICATE, "KeyD", false),
        ]
    }

    fn key(&mut self, name: &str, host: &mut Host<'_>) {
        match name {
            key::ITEMS => self.edit(!self.editing, host),
            // What is in hand goes first: a drag, the part picked, the
            // item, then the menu itself.
            key::CANCEL if self.editing => {
                if let Some(gizmo) = &mut self.picked
                    && gizmo.drag.is_some()
                {
                    gizmo.drag = None;
                } else if self.picked.is_some() {
                    self.unpick(host);
                } else if self.item.is_some() {
                    self.take(None, host);
                } else {
                    self.edit(false, host);
                }
            }
            key::MOVE | key::ROTATE | key::SCALE if self.editing => {
                self.mode = match name {
                    key::MOVE => Mode::Move,
                    key::ROTATE => Mode::Rotate,
                    _ => Mode::Scale,
                };
                self.say_hand(host);
            }
            key::REMOVE if self.picked.is_some() => self.remove(host),
            key::DUPLICATE if self.picked.is_some() => self.duplicate(None, host),
            _ => {}
        }
    }

    fn receive(&mut self, kind: &str, payload: &[u8], host: &mut Host<'_>) {
        match kind {
            items_world::STATIONS => self.stations_said(payload, host),
            items_world::SETTINGS => self.settings_said(payload, host),
            _ => {}
        }
    }

    fn relayed(&mut self, relayed: Relayed<'_>, _host: &mut Host<'_>) {
        self.stations_relayed(&relayed);
    }

    fn left(&mut self, session: u32, _host: &mut Host<'_>) {
        self.stations_left(session);
    }

    fn act(&mut self, id: u64, act: Act, host: &mut Host<'_>) {
        match id >= view::OFFER_LEAVE {
            true if act == Act::Tap => self.view_act(id, host),
            true => {}
            false => self.play_act(id, act, host),
        }
        self.close_while_lent(host);
    }

    /// One turn: a tap of the secondary button on a part picks it, from
    /// anywhere, and opens the menu on it; with an item in hand a click
    /// places it; with the menu open the gizmo works.
    fn turn(&mut self, turn: &Turn<'_>, host: &mut Host<'_>) {
        self.eye = Some(turn.eye);
        let mut offers = self.play_turn(turn, host);
        offers.extend(self.view_turn(turn, host));
        host.offer(offers);
        // While a cabinet is played or a picture viewed, it is all of the
        // turn.
        if self.played.is_some() || self.viewing.is_some() {
            return;
        }
        // The body moved: through a pane, it is taken where the portal leads.
        // Seen alone, no place it leads to is there.
        if !host.is_alone() {
            self.cross(host);
        }
        // The chart answered: a crossing that waited on it leaps, and the
        // landmarks are said.
        if let Some(charted) = host.take_charted() {
            self.charted(&charted, host);
            self.say_landmarks(&charted, host);
        }
        // The model in hand arrived, or a new one is on its way: the hand
        // says so.
        let loading = self.is_loading(host);
        if loading != self.loading {
            self.loading = loading;
            self.say_hand(host);
        }
        if self.told_of_picked(host) != self.told {
            self.say_picked(host);
        }
        // A place that waits on a file is tried every turn: a file read from
        // disk may be in before any turn saw it on its way.
        self.place_when_ready(host);
        if turn.inspected && host.may_change() {
            let (from, toward) = turn.eye.sight();
            if let Some((id, _)) = host.pick(from, toward) {
                if !self.editing {
                    self.editing = true;
                    host.point(true);
                }
                self.item = None;
                self.say_hand(host);
                self.pick(Some(id), host);
            }
        }
        if !self.editing {
            self.using = turn.using;
            return;
        }
        match self.item {
            Some(item) => {
                let pressed = turn.using && !self.using && !turn.interrupted;
                if pressed {
                    self.place(item, &turn.eye, host);
                }
            }
            None => self.edit_turn(turn, host),
        }
        self.using = turn.using;
    }

    fn rest(&mut self, host: &mut Host<'_>) {
        self.using = false;
        self.leave(host);
        self.leave_view(host);
        self.rest_station(host);
        if self.editing {
            self.edit(false, host);
        }
    }

    /// The menu is a builder's. A game played and a picture viewed are
    /// everyone's, and go on.
    fn granted(&mut self, host: &mut Host<'_>) {
        if self.editing && !host.may_change() {
            self.edit(false, host);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use client::{Client, Event, Input, Key, Level, Recipe};
    use topology::SurfacePoint;

    pub(crate) fn client() -> Client {
        let mut client = Client::new(Recipe::new(1)).unwrap();
        client.plug(plugin());
        client.rehearse(Level::Admin);
        client.set_view([1600, 900]);
        client
    }

    pub(crate) fn events(client: &mut Client) -> Vec<Value> {
        client
            .drain_events()
            .into_iter()
            .filter_map(|event| match event {
                Event::Plugin(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn click(client: &mut Client, at: [f32; 2]) {
        let mut input = Input::default();
        input.pointer = Some(at);
        input.key(Key::Use, true);
        client.update(1.0 / 60.0, &mut input);
        input.key(Key::Use, false);
        client.update(1.0 / 60.0, &mut input);
    }

    const ROCKS: &str =
        "asset://1111111111111111111111111111111111111111111111111111111111111111.wasm";
    const DOT: &str =
        "asset://2222222222222222222222222222222222222222222222222222222222222222.wasm";

    pub(crate) fn games(client: &mut Client) {
        client.command_json(&format!(
            r#"{{"type":"items.games","games":[{{"name":"rocks","cart":"{ROCKS}"}},{{"name":"dot","cart":"{DOT}"}}]}}"#
        ));
    }

    pub(crate) fn update(client: &mut Client, input: &mut Input) {
        client.update(1.0 / 60.0, input);
    }

    #[test]
    fn a_recipe_of_another_size_seats_the_parts_held_anew() {
        let mut client = client();
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        let id = client.parts().all().next().unwrap().0;
        // Half the size: the same address on a body of half the radius.
        let mut recipe = client.recipe().clone();
        recipe.sector_bits -= 1;
        client.command(client::Command::SetRecipe { recipe });
        update(&mut client, &mut input);
        let host = client.host("items");
        let middle =
            (host.part_transform(id).unwrap()).transform_point3(glam::DVec3::new(0.0, 0.0, 0.5));
        let up = middle.normalize();
        // A line of sight down onto it meets it where it now stands.
        let seen = host.seen(middle + up * 4.0, -up).map(|(seen, _)| seen);
        assert_eq!(seen, Some(id));
    }

    /// Frames past the while a game left waits for its player.
    fn wait_out(client: &mut Client, input: &mut Input) {
        for _ in 0..(client::GAME_WAITS_S * 60.0) as u32 + 2 {
            update(client, input);
        }
    }

    /// What the prompt was last said to offer a tap of, in the events
    /// drained.
    pub(crate) fn tap(client: &mut Client) -> Option<&'static str> {
        client
            .drain_events()
            .into_iter()
            .rev()
            .find_map(|event| match event {
                Event::Prompt { prompt } => Some(prompt.and_then(|prompt| prompt.tap)),
                _ => None,
            })
            .flatten()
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

    /// Answers what the shell was asked to show, a cover or a game, as
    /// shown, and says the picture of the last.
    pub(crate) fn shown(client: &mut Client) -> Option<scene::PictureId> {
        let mut last = None;
        for run in client.drain_running() {
            if let client::Running::Open { picture, .. } | client::Running::Cover { picture, .. } =
                run
            {
                client.running_opened(picture, Ok((160, 120)));
                last = Some(picture);
            }
        }
        last
    }

    /// A cabinet placed in front of the body, nobody playing it: its cover
    /// shows in this picture.
    pub(crate) fn placed(client: &mut Client) -> scene::PictureId {
        let mut input = Input::default();
        client.command_json(r#"{"type":"items.take","item":"cabinet","ahead":true}"#);
        for _ in 0..30 {
            update(client, &mut input);
            if let Some(picture) = shown(client) {
                update(client, &mut input);
                return picture;
            }
        }
        panic!("no cover shown");
    }

    /// A cabinet placed in front of the body and played, its game running
    /// in this picture.
    pub(crate) fn running(client: &mut Client) -> scene::PictureId {
        let cover = placed(client);
        let mut input = Input::default();
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(client, &mut input);
        client.command_json(r#"{"type":"act"}"#);
        update(client, &mut input);
        let picture = shown(client).expect("the game opens");
        assert_ne!(picture, cover, "in a picture of its cabinet's");
        update(client, &mut input);
        picture
    }

    #[test]
    fn a_cabinet_nobody_plays_shows_its_cover_and_runs_only_once_played() {
        let mut client = client();
        games(&mut client);
        let picture = placed(&mut client);
        let mut input = Input::default();
        for _ in 0..90 {
            update(&mut client, &mut input);
        }
        assert!(client.drain_running().is_empty(), "nothing runs");
        // Played, it runs; left, it waits for its player, then stops and
        // its cover, kept meanwhile, shows again.
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"act"}"#);
        update(&mut client, &mut input);
        let running = client.drain_running();
        let [client::Running::Open { picture: game, .. }] = running.as_slice() else {
            panic!("{running:?}");
        };
        client.running_opened(*game, Ok((160, 120)));
        client.command_json(r#"{"type":"leave"}"#);
        update(&mut client, &mut input);
        assert_eq!(client.drain_running(), [client::Running::Hold(*game)]);
        wait_out(&mut client, &mut input);
        assert_eq!(client.drain_running(), [client::Running::Close(*game)]);
        let frame = client.update(1.0 / 60.0, &mut input);
        assert!(
            frame
                .pictures
                .iter()
                .any(|drawn| drawn.picture == Some(picture))
        );
    }

    #[test]
    fn a_game_running_is_heard_at_its_screen_until_it_stops() {
        let mut client = client();
        games(&mut client);
        let picture = running(&mut client);
        let mut input = Input::default();
        let frame = client.update(1.0 / 60.0, &mut input);
        let screen = frame
            .pictures
            .iter()
            .find(|drawn| drawn.picture == Some(picture))
            .expect("the game's screen drawn")
            .transform
            .translation;
        let heard = |client: &Client| {
            client
                .sounds()
                .iter()
                .filter(|sound| sound.source == client::SoundSource::Game(picture))
                .copied()
                .collect::<Vec<_>>()
        };
        let [sound] = heard(&client)[..] else {
            panic!("{:?}", client.sounds());
        };
        assert_eq!(sound.position, screen);
        assert_eq!(sound.reach_m, 12.0);
        // Left, it is held where it is heard, then stops and is not.
        client.command_json(r#"{"type":"leave"}"#);
        update(&mut client, &mut input);
        assert_eq!(heard(&client).len(), 1, "held, at its screen");
        wait_out(&mut client, &mut input);
        assert!(
            client
                .drain_running()
                .contains(&client::Running::Close(picture))
        );
        assert!(heard(&client).is_empty(), "stopped, it is silent");
    }

    #[test]
    fn the_next_cabinet_starts_on_the_first_game_shipped_and_takes_one_by_name() {
        let mut client = client();
        games(&mut client);
        client.command_json(r#"{"type":"items.take","item":"cabinet"}"#);
        assert_eq!(events(&mut client).last().unwrap()["cart"], ROCKS);
        client.command_json(r#"{"type":"items.take","item":"cabinet","cart":"dot"}"#);
        assert_eq!(events(&mut client).last().unwrap()["cart"], DOT);
        client.command_json(r#"{"type":"items.take","item":"cabinet","cart":"pong"}"#);
        assert!(
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. }))
        );
    }

    /// A skin is a picture: its levels are asked for as a picture's are,
    /// never its original, and once one lands the cabinet is the dressed
    /// body showing it. A picture that moves is no skin, and `""` takes it
    /// off.
    #[test]
    fn a_cabinet_wears_its_skin_as_a_picture_from_the_level_it_is_seen_at() {
        let mut client = client();
        let hex = |byte: &str| byte.repeat(32);
        let skin = format!(
            r#"{{"width":512,"height":512,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.png"}}"#,
            hex("0a"),
            hex("0b"),
            hex("0c")
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"cabinet","ahead":true,"skin":{skin}}}"#
        ));
        let said = events(&mut client);
        let hand = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.hand")
            .unwrap();
        assert_eq!(hand["skin"], format!("asset://{}.png", hex("0c")));
        let mut input = Input::default();
        let mut asked = Vec::new();
        for _ in 0..10 {
            update(&mut client, &mut input);
            asked.extend(client.drain_asset_requests());
        }
        let levels: Vec<&str> = asked
            .iter()
            .filter(|request| {
                ["0a", "0b", "0c"]
                    .iter()
                    .any(|h| request.path.contains(&hex(h)))
            })
            .map(|request| request.path.as_str())
            .collect();
        assert!(!levels.is_empty(), "its levels are asked for");
        assert!(
            levels.iter().all(|path| path.ends_with(".webp")),
            "a skin is never fetched whole: {levels:?}"
        );
        let undressed = client.settled_frame();
        assert!(
            undressed.models.iter().all(|model| model.picture.is_none()),
            "in its paint until a level lands"
        );
        for request in asked
            .iter()
            .filter(|request| request.path.ends_with(".webp"))
        {
            let image = scene::Image {
                width: 4,
                height: 4,
                rgba: vec![200; 64],
            };
            client.picture_loaded(request.id, Ok(image));
        }
        update(&mut client, &mut input);
        let dressed = client.settled_frame();
        let worn: Vec<_> = dressed
            .models
            .iter()
            .filter_map(|model| model.picture)
            .collect();
        assert_eq!(worn.len(), 1, "the cabinet shows its skin");

        let gif = skin
            .replace(".png", ".gif")
            .replace(r#""width""#, r#""millis":800,"width""#);
        client.command_json(&format!(r#"{{"type":"items.set","skin":{gif}}}"#));
        assert!(
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. })),
            "a picture that moves is no skin"
        );
        client.command_json(r#"{"type":"items.set","skin":""}"#);
        update(&mut client, &mut input);
        let bare = client.settled_frame();
        assert!(bare.models.iter().all(|model| model.picture.is_none()));
    }

    /// Holds down or lets go a key of the console's that presses `pad`, as
    /// a shell passes it while the controls are lent.
    pub(crate) fn key(input: &mut Input, pad: client::Pad, down: bool) {
        let code = pad.keys().next().expect("a key presses it");
        input.play(code, down);
    }

    #[test]
    fn a_cabinet_is_played_pressed_and_left() {
        let mut client = client();
        games(&mut client);
        let cover = placed(&mut client);
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.drain_events();
        // The prompt offers playing it: the key that acts plays, and its
        // game opens.
        client.command_json(r#"{"type":"act"}"#);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(Some(NAME.to_owned())));
        let picture = shown(&mut client).expect("its game opens");
        assert_ne!(picture, cover);
        assert!(client.controls_lent());
        // The keys press the game's buttons, and a command holds them until
        // the next.
        key(&mut input, client::Pad::LEFT, true);
        update(&mut client, &mut input);
        let pressed = |client: &mut Client| {
            client
                .drain_running()
                .into_iter()
                .find_map(|run| match run {
                    client::Running::Press { picture: at, pad } if at == picture => Some(pad),
                    _ => None,
                })
        };
        assert_eq!(pressed(&mut client), Some(client::Pad::LEFT));
        key(&mut input, client::Pad::LEFT, false);
        client.command_json(r#"{"type":"press","controls":["start"]}"#);
        update(&mut client, &mut input);
        assert_eq!(pressed(&mut client), Some(client::Pad::START));
        update(&mut client, &mut input);
        assert_eq!(pressed(&mut client), None, "held, nothing changed");
        client.command_json(r#"{"type":"press","controls":[]}"#);
        update(&mut client, &mut input);
        assert_eq!(pressed(&mut client), Some(client::Pad::NONE));
        // The key that always leaves gives them back.
        client.command_json(r#"{"type":"leave"}"#);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(None));
        // Played again, a game that stops lets its player go.
        client.command_json(r#"{"type":"act"}"#);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(Some(NAME.to_owned())));
        client.running_stopped(picture);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(None));
        assert!(!client.controls_lent());
    }

    #[test]
    fn a_cabinet_left_waits_for_its_player_and_is_played_again_where_it_was() {
        let mut client = client();
        games(&mut client);
        let picture = running(&mut client);
        let mut input = Input::default();
        client.drain_events();
        // Left by the command that leaves, as an agent does: the game holds,
        // and the cabinet offers to go on with it.
        client.command_json(r#"{"type":"leave"}"#);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        assert_eq!(client.drain_running(), [client::Running::Hold(picture)]);
        assert_eq!(tap(&mut client), Some(play::word::RESUME));
        let waiting = |client: &mut Client| {
            client
                .drain_events()
                .into_iter()
                .rev()
                .find_map(|event| match event {
                    Event::Waiting { waiting } => Some(waiting),
                    _ => None,
                })
        };
        update(&mut client, &mut input);
        let marks = waiting(&mut client).expect("it says it waits");
        let [mark] = marks.as_slice() else {
            panic!("{marks:?}");
        };
        assert!(mark.remains < 1.0 && mark.remains > 0.9, "{mark:?}");
        // Played again: the same game goes on, never opened again.
        client.command_json(r#"{"type":"act"}"#);
        update(&mut client, &mut input);
        assert_eq!(client.drain_running(), [client::Running::Resume(picture)]);
        assert!(client.controls_lent());
        assert_eq!(waiting(&mut client), Some(Vec::new()), "said once empty");
        // Away, the page hidden: held at once, before any frame, and the
        // controls still lent, pressing nothing.
        client.away(true);
        assert_eq!(client.drain_running(), [client::Running::Hold(picture)]);
        key(&mut input, client::Pad::LEFT, true);
        update(&mut client, &mut input);
        assert!(client.controls_lent());
        assert!(client.drain_running().is_empty(), "nothing pressed");
        // Back after long, its first frame carrying all the time it hid:
        // it runs on where it was, nothing to press to say so.
        client.update(600.0, &mut input);
        assert!(client.drain_running().is_empty(), "never stopped");
        client.away(false);
        update(&mut client, &mut input);
        assert_eq!(
            client.drain_running(),
            [
                client::Running::Resume(picture),
                client::Running::Press {
                    picture,
                    pad: client::Pad::LEFT
                }
            ]
        );
        assert!(client.controls_lent());
    }

    #[test]
    fn start_held_on_a_game_of_one_pad_runs_it_again_from_its_cover() {
        let mut client = client();
        games(&mut client);
        let picture = running(&mut client);
        let mut input = Input::default();
        client.drain_events();
        let ring = |client: &mut Client| {
            client
                .drain_events()
                .into_iter()
                .rev()
                .find_map(|event| match event {
                    Event::Plugin(event) if event["type"] == "items.reset" => {
                        Some(event["closed"].as_f64())
                    }
                    _ => None,
                })
        };
        // Held short of the reset: the game is pressed Start, and the ring
        // over it fills.
        key(&mut input, client::Pad::START, true);
        for _ in 0..60 {
            update(&mut client, &mut input);
        }
        assert_eq!(
            client.drain_running(),
            [client::Running::Press {
                picture,
                pad: client::Pad::START
            }]
        );
        let closed = ring(&mut client).flatten().expect("the ring shows");
        assert!(closed > 0.4 && closed < 0.5, "{closed}");
        // Held on past the reset: the game stops and opens again from its
        // seed, and the ring goes.
        for _ in 0..62 {
            update(&mut client, &mut input);
        }
        assert_eq!(client.drain_running(), [client::Running::Close(picture)]);
        assert_eq!(ring(&mut client), Some(None), "said gone once");
        update(&mut client, &mut input);
        let again = shown(&mut client).expect("it opens again");
        // The Start that reset it is the game's no more until let go.
        for _ in 0..180 {
            update(&mut client, &mut input);
        }
        assert!(client.drain_running().is_empty(), "nothing pressed");
        assert_eq!(ring(&mut client), None, "no ring while it is held still");
        key(&mut input, client::Pad::START, false);
        update(&mut client, &mut input);
        key(&mut input, client::Pad::START, true);
        update(&mut client, &mut input);
        assert_eq!(
            client.drain_running(),
            [client::Running::Press {
                picture: again,
                pad: client::Pad::START
            }]
        );
        // An agent holds it by the same controls, and resets it the same.
        key(&mut input, client::Pad::START, false);
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"press","controls":["start"]}"#);
        for _ in 0..124 {
            update(&mut client, &mut input);
        }
        let running = client.drain_running();
        assert!(
            running.contains(&client::Running::Close(again)),
            "{running:?}"
        );
    }

    /// A plugin that takes the controls when told to, with no look.
    struct Taker;

    impl client::Plugin for Taker {
        fn name(&self) -> &'static str {
            "taker"
        }

        fn version(&self) -> u32 {
            1
        }

        fn command(&mut self, _kind: &str, _body: Value, host: &mut Host<'_>) {
            host.hold_controls(None, client::Pad::ALL);
        }
    }

    /// A client playing a cabinet, its game running, with a second plugin
    /// that takes the controls when told to.
    fn playing() -> (Client, Input) {
        let mut client = Client::new(Recipe::new(1)).unwrap();
        client.plug(plugin());
        client.plug(Box::new(Taker));
        client.rehearse(Level::Admin);
        client.set_view([1600, 900]);
        games(&mut client);
        placed(&mut client);
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"act"}"#);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(Some(NAME.to_owned())));
        (client, input)
    }

    /// `code` going down, or up, as a shell hands it to `client`.
    pub(crate) fn press(client: &Client, input: &mut Input, code: &str, down: bool) {
        let chord = client::Chord::default();
        let (asked, lent) = (client.asks(code, chord), client.controls_lent());
        client::keys::press(input, code, chord, (down, false), asked, lent);
    }

    /// Whether the controls were last said to have come back from a game
    /// stopped under one playing, in the events drained.
    pub(crate) fn stopped(client: &mut Client) -> Option<bool> {
        client
            .drain_events()
            .into_iter()
            .rev()
            .find_map(|event| match event {
                Event::ControlsChanged { stopped, .. } => Some(stopped),
                _ => None,
            })
    }

    #[test]
    fn a_game_that_stops_under_one_playing_keeps_its_keys_until_they_leave() {
        let (mut client, mut input) = playing();
        let right = client::Pad::RIGHT.keys().next().unwrap();
        press(&client, &mut input, right, true);
        update(&mut client, &mut input);
        press(&client, &mut input, right, false);
        // An agent leaves: the person, still playing, is told the game
        // stopped, and the stick's key, the game's a moment ago, walks
        // nowhere.
        client.command_json(r#"{"type":"leave"}"#);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        assert_eq!(stopped(&mut client), Some(true));
        press(&client, &mut input, right, true);
        assert!(!input.held(Key::Right), "the game's key walks nowhere");
        press(&client, &mut input, right, false);
        // Escape, as they would leave a game: told, and the key walks.
        press(&client, &mut input, "Escape", true);
        update(&mut client, &mut input);
        assert_eq!(stopped(&mut client), Some(false));
        press(&client, &mut input, right, true);
        assert!(input.held(Key::Right), "on foot, the key walks");
    }

    #[test]
    fn the_cabinet_going_lets_its_player_go() {
        let (mut client, mut input) = playing();
        let (id, _, _) = client.parts().all().next().unwrap();
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
        client.command_json(r#"{"type":"items.remove"}"#);
        assert_eq!(client.parts().all().count(), 0);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(None));
        assert!(!client.controls_lent());
    }

    #[test]
    fn the_menu_opened_leaves_the_game() {
        let (mut client, mut input) = playing();
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(None));
        assert!(!client.controls_lent() && client.pointing());
    }

    #[test]
    fn a_cabinet_played_never_takes_the_controls_back_from_a_second_holder() {
        let (mut client, mut input) = playing();
        client.command_json(r#"{"type":"taker.take"}"#);
        for _ in 0..10 {
            update(&mut client, &mut input);
        }
        assert_eq!(holder(&mut client), Some(Some("taker".to_owned())));
        // Its prompt is gone with it: E acts on nothing of the cabinet's.
        client.command_json(r#"{"type":"leave"}"#);
        update(&mut client, &mut input);
        assert_eq!(holder(&mut client), Some(None));
        update(&mut client, &mut input);
        assert!(!client.controls_lent(), "the cabinet took them back");
    }

    #[test]
    fn an_agent_reads_the_screen_of_the_game_played_or_of_a_cabinet_by_part() {
        let mut client = client();
        games(&mut client);
        // Nobody plays it: what is read is its cover.
        let picture = placed(&mut client);
        let refused = |client: &mut Client| {
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. }))
        };
        // Nothing played, nothing read without naming a cabinet.
        client.command_json(r#"{"type":"screen"}"#);
        assert!(refused(&mut client));
        let (id, _, _) = client.parts().all().next().unwrap();
        client.command_json(&format!(
            r#"{{"type":"screen","part":{},"indices":true}}"#,
            id.0 + 1
        ));
        assert!(refused(&mut client), "no cabinet by that name");
        let reads = |client: &mut Client| {
            client
                .drain_running()
                .into_iter()
                .filter(|run| matches!(run, client::Running::Read(_)))
                .collect::<Vec<_>>()
        };
        // Named, its pixels too; asked twice before the answer, read once.
        client.command_json(&format!(
            r#"{{"type":"screen","part":{},"indices":true}}"#,
            id.0
        ));
        client.command_json(&format!(r#"{{"type":"screen","part":{}}}"#, id.0));
        assert_eq!(reads(&mut client), [client::Running::Read(picture)]);
        let mut palette = [[0, 0, 0, 255]; 16];
        palette[1] = [255, 128, 0, 255];
        let mut pixels = vec![0; 160 * 120];
        pixels[1] = 1;
        client.running_read(picture, &pixels, &palette);
        let screen = |client: &mut Client| {
            client
                .drain_events()
                .into_iter()
                .find_map(|event| match event {
                    Event::Screen {
                        part,
                        width,
                        height,
                        hash,
                        palette,
                        indices,
                    } => Some((part, width, height, hash, palette, indices)),
                    _ => None,
                })
        };
        let (part, width, height, hash, colours, indices) = screen(&mut client).unwrap();
        assert_eq!((part, width, height), (id.0, 160, 120));
        assert_eq!(colours[1], "#ff8000");
        let indices = indices.unwrap();
        assert_eq!(indices.len(), 160 * 120);
        assert!(indices.starts_with("010"));
        // Played, it is the game read, its hash alone, the same for the
        // same screen and another for another.
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"act"}"#);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        client.drain_events();
        let read = |client: &mut Client, pixels: &[u8]| {
            client.command_json(r#"{"type":"screen"}"#);
            assert_eq!(reads(client), [client::Running::Read(picture)]);
            client.running_read(picture, pixels, &palette);
            screen(client).unwrap()
        };
        let again = read(&mut client, &pixels);
        assert_eq!((again.3.as_str(), again.5), (hash.as_str(), None));
        pixels[2] = 1;
        assert_ne!(read(&mut client, &pixels).3, hash);
    }

    /// The eye held on a cabinet's screen, frame after frame, entered from
    /// third person or from first.
    fn held_eye(first_person: bool) -> Vec<scene::Frame> {
        let mut client = client();
        games(&mut client);
        placed(&mut client);
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        let mut input = Input::default();
        if first_person {
            input.key(Key::FirstPerson, true);
            update(&mut client, &mut input);
            input.key(Key::FirstPerson, false);
            for _ in 0..60 {
                update(&mut client, &mut input);
            }
        }
        client.command_json(r#"{"type":"act"}"#);
        let mut frames: Vec<_> = (0..90)
            .map(|_| client.update(1.0 / 60.0, &mut input))
            .collect();
        frames.split_off(30)
    }

    #[test]
    fn the_eye_lent_holds_one_pose_from_either_person() {
        let third = held_eye(false);
        let first = held_eye(true);
        let pose = &third[0].camera;
        for frame in third.iter().chain(&first) {
            assert_eq!(frame.camera.position, pose.position, "one steady pose");
            assert_eq!(frame.camera.rotation, pose.rotation);
            // The body's own figure, drawn first, never stands before the
            // screen: it only casts its shadow.
            assert!(frame.boxes.first().is_some_and(|part| part.shadow_only));
        }
    }

    #[test]
    fn a_click_with_a_cube_in_hand_places_a_part_and_picks_it() {
        let mut client = client();
        client.command_json(r#"{"type":"items.paint","paint":11}"#);
        client.command_json(r#"{"type":"items.take","item":"cube"}"#);
        let hand = events(&mut client);
        assert_eq!(hand.last().unwrap()["item"], "cube");
        assert!(client.pointing());
        click(&mut client, [0.5, 0.7]);
        let placed: Vec<(PartId, Part)> = client
            .parts()
            .all()
            .map(|(id, _, part)| (id, *part))
            .collect();
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].1.paint, 11);
        assert!(placed[0].1.solid);
        // Placed, the part is picked and the hand is empty: the menu stays
        // open to move it.
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["id"], placed[0].0.0);
        let hand = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.hand")
            .unwrap();
        assert!(hand["item"].is_null() && hand["editing"] == true);
        assert!(client.pointing());
        // Closed, the pointer goes back.
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        assert!(!client.pointing());
    }

    #[test]
    fn the_panel_sets_the_part_picked_and_a_key_removes_it() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube"}"#);
        click(&mut client, [0.5, 0.7]);
        events(&mut client);
        client.command_json(
            r#"{"type":"items.set","rotation":[0,0,90],"scale":[4,2,1],"solid":false}"#,
        );
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["scale"], serde_json::json!([4.0, 2.0, 1.0]));
        assert!((picked["rotation"][2].as_f64().unwrap() - 90.0).abs() < 1e-6);
        assert_eq!(picked["solid"], false);
        let part = client.parts().all().next().unwrap().2;
        assert!(!part.solid);
        // A pose that is none is refused and the part keeps its own.
        client.command_json(r#"{"type":"items.set","scale":[0,2,1]}"#);
        let said = events(&mut client);
        assert_eq!(said.last().unwrap()["reason"], "pose");
        client.command_json(r#"{"type":"items.remove"}"#);
        assert_eq!(client.parts().all().count(), 0);
        let said = events(&mut client);
        assert!(said.last().unwrap()["id"].is_null());
    }

    /// A `.vox` of one voxel, as MagicaVoxel writes one: `SIZE` and `XYZI`
    /// under `MAIN`, the default palette.
    pub(crate) fn one_voxel() -> Vec<u8> {
        let chunk = |id: &[u8; 4], content: &[u8]| {
            let mut out = id.to_vec();
            out.extend((content.len() as u32).to_le_bytes());
            out.extend(0u32.to_le_bytes());
            out.extend(content);
            out
        };
        let mut size = Vec::new();
        for n in [1u32, 1, 1] {
            size.extend(n.to_le_bytes());
        }
        let mut xyzi = 1u32.to_le_bytes().to_vec();
        xyzi.extend([0, 0, 0, 1]);
        let children = [chunk(b"SIZE", &size), chunk(b"XYZI", &xyzi)].concat();
        let mut main = b"MAIN".to_vec();
        main.extend(0u32.to_le_bytes());
        main.extend((children.len() as u32).to_le_bytes());
        main.extend(children);
        let mut file = b"VOX ".to_vec();
        file.extend(150u32.to_le_bytes());
        file.extend(main);
        file
    }

    #[test]
    fn a_model_taken_in_hand_is_fetched_and_placed_by_a_click() {
        let mut client = client();
        let asset = format!("asset://{}.vox", "ab".repeat(32));
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"model","asset":"{asset}"}}"#
        ));
        let hand = events(&mut client);
        let hand = hand.last().unwrap();
        assert_eq!(hand["item"], "model");
        assert_eq!(hand["model"], asset);
        // The file is asked for at once, by its asset name.
        let asked = client.drain_asset_requests();
        let asked = asked
            .iter()
            .find(|request| request.path == asset)
            .expect("the model is asked for");
        // A click before it arrives places nothing: its size is unknown.
        click(&mut client, [0.5, 0.7]);
        assert_eq!(events(&mut client).last().unwrap()["reason"], "unread");
        assert_eq!(client.parts().all().count(), 0);
        // The file arrives: the next click places it, a voxel an eighth of
        // a cell, its mesh is announced, and the part is picked.
        client.asset_loaded(asked.id, Ok(one_voxel()));
        assert!(!client.drain_model_changes().is_empty());
        click(&mut client, [0.5, 0.7]);
        let said = events(&mut client);
        assert!(said.iter().all(|e| e["type"] != "items.refused"));
        let placed: Vec<Part> = client.parts().all().map(|(_, _, part)| *part).collect();
        assert_eq!(placed.len(), 1);
        assert!(matches!(placed[0].shape, Shape::Vox(_)));
        assert_eq!(placed[0].pose.scale, [0.125, 0.125, 0.125]);
        assert!(
            said.iter()
                .any(|e| e["type"] == "items.picked" && !e["id"].is_null())
        );
        // A name that is no model's is rejected and leaves the hand as it is.
        client.command_json(r#"{"type":"items.take","item":"model","asset":"asset://nope.png"}"#);
        assert!(
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. }))
        );
        // A model with none picked places nothing and refuses nothing.
        let mut fresh = self::client();
        fresh.command_json(r#"{"type":"items.take","item":"model"}"#);
        assert_eq!(events(&mut fresh).last().unwrap()["model"], Value::Null);
        click(&mut fresh, [0.5, 0.7]);
        assert!(events(&mut fresh).is_empty());
        assert_eq!(fresh.parts().all().count(), 0);
    }

    /// A GLB of one triangle standing in its own `xy` plane, 2 m wide and
    /// 1 m tall, its front toward `+z`; with a picture of `side` texels
    /// square, its header alone, when one is given.
    fn standing_glb(side: Option<u32>) -> Vec<u8> {
        glb_in(side, "")
    }

    /// The same in the material `said` writes, when it writes one and the
    /// picture none.
    fn glb_in(side: Option<u32>, said: &str) -> Vec<u8> {
        let mut bin = Vec::new();
        for value in [-1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend(value.to_le_bytes());
        }
        let material = match side {
            Some(side) => {
                bin.extend([0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
                bin.extend(13u32.to_be_bytes());
                bin.extend(b"IHDR");
                bin.extend(side.to_be_bytes());
                bin.extend(side.to_be_bytes());
                bin.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
                r#""materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
                "textures": [{"source": 0}],
                "images": [{"bufferView": 1, "mimeType": "image/png"}],"#
            }
            None => said,
        };
        let picture = bin.len() - 36;
        let json = format!(
            r#"{{"asset": {{"version": "2.0"}},
            "scenes": [{{"nodes": [0]}}],
            "nodes": [{{"mesh": 0}}],
            "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}{}}}]}}],
            {material}
            "accessors": [{{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                "min": [-1, 0, 0], "max": [1, 1, 0]}}],
            "bufferViews": [{{"buffer": 0, "byteLength": 36}},
                {{"buffer": 0, "byteOffset": 36, "byteLength": {picture}}}],
            "buffers": [{{"byteLength": {}}}]}}"#,
            if !material.is_empty() {
                r#", "material": 0"#
            } else {
                ""
            },
            bin.len(),
        );
        let mut json = json.into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend(((12 + 8 + json.len() + 8 + bin.len()) as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
        out
    }

    #[test]
    fn a_3d_model_that_gives_light_is_placed_shining_as_its_file_says() {
        let red = r#""materials": [{"emissiveFactor": [1, 0, 0]}],"#;
        for (said, shine, emits) in [(red, 1.0, true), ("", 0.0, false)] {
            let mut client = client();
            let asset = format!("asset://{}.glb", "cd".repeat(32));
            client.command_json(&format!(
                r#"{{"type":"items.take","item":"glb","asset":"{asset}"}}"#
            ));
            let asked = client.drain_asset_requests();
            let asked = asked.iter().find(|request| request.path == asset).unwrap();
            client.asset_loaded(asked.id, Ok(glb_in(None, said)));
            click(&mut client, [0.5, 0.7]);
            let (id, part) = client
                .parts()
                .all()
                .map(|(id, _, part)| (id, *part))
                .next()
                .unwrap();
            assert_eq!(part.shine, shine);
            client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
            let said = events(&mut client);
            let picked = said
                .iter()
                .rfind(|event| event["type"] == "items.picked" && !event["id"].is_null());
            assert_eq!(picked.unwrap()["emits"], emits);
            let frame = client.settled_frame();
            let drawn = frame.models.iter().map(|model| model.emission);
            assert_eq!(drawn.fold(0.0, f32::max), shine);
        }
    }

    /// Two people who came at other moments, at other frame rates, see a
    /// part that moves at the same angle and place at the same instant, a
    /// month into a world's life, and nothing is sent for it. Who has it
    /// picked sees it move too.
    #[test]
    fn a_part_that_moves_is_in_the_same_place_for_everyone() {
        let month_s = 30.0 * 24.0 * 3600.0;
        let moving = |came_s: f64, frames: u32, fps: f64| {
            let mut client = client();
            client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
            update(&mut client, &mut Input::default());
            let id = client.parts().all().next().unwrap().0;
            let placed = client.host(NAME).part_transform(id).unwrap();
            client.command_json(
                r#"{"type":"items.set","motion":{"on":true,"turn":[3,-7.5,31],"travel":[0,4,2],"period_s":3.3,"pivot":[0.5,0,0]}}"#,
            );
            client.set_clock(month_s + came_s);
            let picked = client.host(NAME).part_transform(id).unwrap();
            assert_ne!(picked, placed, "picked, it moves");
            assert_eq!(client.host(NAME).part_placed(id), Some(placed));
            client.host(NAME).rest_part(Some(id));
            let held = client.host(NAME).part_transform(id).unwrap();
            assert_eq!(held, placed, "a handle held, it rests");
            for _ in 0..frames {
                client.update(1.0 / fps, &mut Input::default());
            }
            (client, id, placed)
        };
        let (mut early, a, placed) = moving(0.0, 600, 60.0);
        let (mut late, b, _) = moving(7.0, 69, 23.0);
        let seen = early.host(NAME).part_transform(a).unwrap();
        let other = late.host(NAME).part_transform(b).unwrap();
        assert!((seen.translation - placed.translation).length() > 0.1);
        for corner in [[0.5, 0.5, 1.0], [-0.5, 0.5, 0.0], [0.5, -0.5, 1.0]] {
            let [x, y] = [seen, other].map(|at| at.transform_point3(corner.into()));
            assert!((x - y).length() < 1e-5, "{x} and {y}");
        }

        // Stopped, it is back where it was placed and its numbers are kept.
        early.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, a.0));
        let mut motion = told(&mut early)["motion"].clone();
        assert_eq!(motion["turn"], serde_json::json!([3.0, -7.5, 31.0]));
        motion["on"] = false.into();
        early.command_json(&serde_json::json!({"type": "items.set", "motion": motion}).to_string());
        early.command_json(r#"{"type":"items.pick","id":null}"#);
        assert_eq!(early.host(NAME).part_transform(a).unwrap(), placed);
        let part = *early.parts().get(a).unwrap().1;
        assert_eq!(part.motion.unwrap().turn, [3.0, -7.5, 31.0]);
    }

    /// Travelling along a wall it was turned to, a part keeps to the wall
    /// wherever on a sector that is: its axes are by the cells already.
    #[test]
    fn a_part_moves_along_the_cells_it_stands_among() {
        let sphere = Recipe::new(1).sphere().unwrap();
        let side = f64::from(sphere.blocks().side());
        let mut client = client();
        let sector = client.host(NAME).feet().point.sector;
        client.teleport(SurfacePoint::new(sector, side * 0.05, side * 0.1));
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        update(&mut client, &mut Input::default());
        client.command_json(
            r#"{"type":"items.set","scale":[6,0.2,4],"rotation":[0,0,90],"motion":{"on":true,"turn":[0,0,0],"travel":[8,0,0],"period_s":4,"pivot":[0,0,0]}}"#,
        );
        let (id, part) = client
            .parts()
            .all()
            .map(|(id, _, part)| (id, *part))
            .next()
            .unwrap();
        let [u, v, _] = part.pose.at;
        let wall = DVec3::from(sphere.blocks().tangents(SurfacePoint::new(sector, u, v)).dv);
        client.command_json(r#"{"type":"items.pick","id":null}"#);
        client.set_clock(0.0);
        let from = client.host(NAME).part_transform(id).unwrap().translation;
        client.set_clock(2.0);
        let to = client.host(NAME).part_transform(id).unwrap().translation;
        assert!(((to - from).length() - 4.0).abs() < 1e-6, "eight blocks");
        assert!((to - from).angle_between(wall).to_degrees() < 1e-4);
    }

    /// A part that moves is picked where it is seen, and not where it was
    /// placed.
    #[test]
    fn a_part_that_moves_is_picked_where_it_is_seen() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        update(&mut client, &mut Input::default());
        client.command_json(
            r#"{"type":"items.set","motion":{"on":true,"turn":[0,0,0],"travel":[0,0,40],"period_s":4,"pivot":[0,0,0]}}"#,
        );
        client.command_json(r#"{"type":"items.pick","id":null}"#);
        let id = client.parts().all().next().unwrap().0;
        let ahead = |client: &mut Client| {
            let at = client.host(NAME).part_transform(id).unwrap();
            let middle = at.transform_point3(DVec3::new(0.0, 0.0, 0.5));
            (middle + at.x_axis.normalize() * 5.0, -at.x_axis.normalize())
        };
        client.set_clock(0.0);
        let (from, toward) = ahead(&mut client);
        let (found, away_m) = client.parts().pick(from, toward).unwrap();
        assert_eq!(found, id);
        client.set_clock(2.0);
        assert!(
            client
                .parts()
                .pick(from, toward)
                .is_none_or(|(id, _)| id != found)
        );
        let (from, toward) = ahead(&mut client);
        let (found, again_m) = client.parts().pick(from, toward).unwrap();
        assert_eq!(found, id);
        assert!((again_m - away_m).abs() < 1e-6);
    }

    /// The shape of a 3D model costs to read, so nobody pays for one not
    /// asked for: its file comes again when a part is first met by it, and
    /// one met by its box is asked for once.
    #[test]
    fn a_3d_model_is_read_for_its_shape_only_when_one_is_met_by_it() {
        let asset = format!("asset://{}.glb", "cd".repeat(32));
        let mut client = client();
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"glb","asset":"{asset}"}}"#
        ));
        let asked = |client: &mut Client| -> Vec<u64> {
            let asked = client.drain_asset_requests().into_iter();
            asked
                .filter(|request| request.path == asset)
                .map(|request| request.id)
                .collect()
        };
        let first = asked(&mut client);
        assert_eq!(first.len(), 1);
        client.asset_loaded(first[0], Ok(standing_glb(None)));
        client.settled_frame();
        assert!(asked(&mut client).is_empty(), "in hand, none is met by it");

        // Placed by its shape, and made to be met by its box before its file
        // came again; the same file serves both.
        click(&mut client, [0.5, 0.7]);
        let (id, seat, part) = client
            .parts()
            .all()
            .map(|(id, seat, part)| (id, seat, *part))
            .next()
            .unwrap();
        assert_eq!(part.met, PartMet::Shape, "from now on");
        let again = asked(&mut client);
        assert_eq!(again.len(), 1);
        // A file that does not come is asked for by the next that wants it.
        client.asset_loaded(again[0], Err("away".into()));
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
        client.command_json(r#"{"type":"items.set","by_shape":false}"#);
        assert!(
            asked(&mut client).is_empty(),
            "met by its box, nothing is read"
        );
        client.command_json(r#"{"type":"items.set","by_shape":true}"#);
        let again = asked(&mut client);
        assert_eq!(again.len(), 1);
        client.asset_loaded(again[0], Ok(standing_glb(None)));
        client.command_json(r#"{"type":"items.set","by_shape":false}"#);
        client.command_json(r#"{"type":"items.set","by_shape":true}"#);
        client.settled_frame();
        assert!(asked(&mut client).is_empty(), "read once");
        let said = events(&mut client);
        let picked = said.iter().rfind(|event| event["type"] == "items.picked");
        assert_eq!(picked.unwrap()["by_shape"], true);
        assert_eq!(picked.unwrap()["shapeless"], false);

        // A second part of the same file, met by its box, asks nothing.
        let boxed = Part {
            met: PartMet::Own,
            ..part
        };
        client.host("items").place_part(seat, boxed).unwrap();
        assert!(asked(&mut client).is_empty());
    }

    #[test]
    fn a_3d_model_stands_facing_the_eye_and_one_over_the_budget_is_refused() {
        let mut client = client();
        let asset = format!("asset://{}.glb", "cd".repeat(32));
        // A 3D model's file is no voxel model's.
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"model","asset":"{asset}"}}"#
        ));
        assert!(
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. }))
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"glb","asset":"{asset}"}}"#
        ));
        let hand = events(&mut client);
        assert_eq!(hand.last().unwrap()["model"], asset);
        let asked = client.drain_asset_requests();
        let asked = asked.iter().find(|request| request.path == asset).unwrap();
        client.asset_loaded(asked.id, Ok(standing_glb(None)));
        // With no picture to wait for, its mesh is announced at once.
        assert!(
            client
                .drain_model_changes()
                .iter()
                .any(|change| matches!(change, scene::ModelChange::Textured(..)))
        );
        click(&mut client, [0.5, 0.7]);
        let placed: Vec<Part> = client.parts().all().map(|(_, _, part)| *part).collect();
        assert_eq!(placed.len(), 1);
        assert!(matches!(placed[0].shape, Shape::Glb(_)));
        // In its own metres, two blocks each; a sheet as thin as a part is.
        assert_eq!(placed[0].pose.scale, [4.0, part::MIN_SCALE, 2.0]);
        assert_eq!(placed[0].paint, 0, "its colours are its file's");
        assert_eq!(
            placed[0].met,
            PartMet::Shape,
            "met by its shape from now on"
        );
        let frame = client.settled_frame();
        let model = frame
            .models
            .iter()
            .find(|model| model.pass == scene::ModelPass::Solid)
            .expect("drawn solid");
        let to_eye = frame.camera.position - model.transform.translation;
        assert!(
            -model.transform.matrix3.y_axis.dot(to_eye) > 0.0,
            "its front faces the eye"
        );

        // A picture of 4096 texels square is over the budget: the click
        // says why, and places nothing.
        let heavy = format!("asset://{}.glb", "ef".repeat(32));
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"glb","asset":"{heavy}"}}"#
        ));
        let asked = client.drain_asset_requests();
        let asked = asked.iter().find(|request| request.path == heavy).unwrap();
        client.asset_loaded(asked.id, Ok(standing_glb(Some(4096))));
        events(&mut client);
        click(&mut client, [0.5, 0.7]);
        assert_eq!(events(&mut client).last().unwrap()["reason"], "texels");
        assert_eq!(client.parts().all().count(), 1);
    }

    #[test]
    fn a_picture_in_hand_is_placed_facing_the_eye_and_asks_for_its_level() {
        let mut client = client();
        let hex = |byte: &str| byte.repeat(32);
        let media = format!(
            r#"{{"width":3000,"height":2000,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.jpg"}}"#,
            hex("01"),
            hex("02"),
            hex("03")
        );
        // Taken with no file yet, a click places nothing.
        client.command_json(r#"{"type":"items.take","item":"picture"}"#);
        click(&mut client, [0.5, 0.7]);
        assert_eq!(client.parts().all().count(), 0);
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"picture","media":{media}}}"#
        ));
        assert!(
            !client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. })),
            "a sound picture is taken quietly"
        );
        click(&mut client, [0.5, 0.7]);
        // Placed, the picture is picked, and the pick says what kind it is.
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["item"], "picture");

        let frame = client.settled_frame();
        assert_eq!(frame.pictures.len(), 1);
        assert!(
            frame
                .models
                .iter()
                .all(|model| model.transform != frame.pictures[0].transform),
            "a picture is no model"
        );
        let picture = frame.pictures[0];
        assert_eq!(picture.picture, None, "a card until its level lands");
        // A metre tall, in its aspect, its face turned to the eye.
        let (width, height) = (
            picture.transform.matrix3.x_axis.length(),
            picture.transform.matrix3.y_axis.length(),
        );
        assert!((height - 1.0).abs() < 0.05, "{height}");
        assert!((width / height - 1.5).abs() < 0.05, "{width} by {height}");
        let to_eye = frame.camera.position - picture.transform.translation;
        assert!(
            picture.transform.matrix3.z_axis.dot(to_eye) > 0.0,
            "faces the eye"
        );

        // Close and in view, the low version is what is asked for, as pixels.
        let asked = client.drain_asset_requests();
        let levels: Vec<_> = asked
            .iter()
            .filter(|request| matches!(request.form, client::Form::Picture { .. }))
            .collect();
        assert_eq!(levels.len(), 1, "{asked:?}");
        assert_eq!(levels[0].path, format!("asset://{}.webp", hex("02")));
        client.picture_loaded(
            levels[0].id,
            Ok(scene::Image {
                width: 1024,
                height: 683,
                rgba: vec![128; 1024 * 683 * 4],
            }),
        );
        let frame = client.settled_frame();
        assert!(
            frame.pictures[0].picture.is_some(),
            "the level landed is shown"
        );
        assert_eq!(client.drain_picture_changes().len(), 1);

        // No picture names three files: refused, and nothing changes hands.
        client.command_json(
            r#"{"type":"items.take","item":"picture","media":{"width":1,"height":1,"thumb":"a","low":"b","full":"c"}}"#,
        );
        assert!(
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. }))
        );
        // Another picture in the picked one's place keeps its height and
        // takes the new aspect.
        let square = format!(
            r#"{{"width":1000,"height":1000,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.png"}}"#,
            hex("04"),
            hex("05"),
            hex("06")
        );
        client.command_json(&format!(r#"{{"type":"items.set","media":{square}}}"#));
        let part = client.parts().all().next().unwrap().2;
        assert!(matches!(part.shape, Shape::Image(media) if media.width == 1000));
        assert!(
            (part.pose.scale[0] - part.pose.scale[2]).abs() < 1e-9,
            "{:?}",
            part.pose.scale
        );
        // The picture placed is picked: a cube beside it is placed off it.
        client.command_json(r#"{"type":"items.take","item":"cube"}"#);
        click(&mut client, [0.3, 0.7]);
        assert_eq!(client.parts().all().count(), 2, "a cube beside the picture");
        // A picture that moves is placed as a screen, whatever the hand's finish.
        let gif = format!(
            r#"{{"width":320,"height":240,"millis":1500,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.gif"}}"#,
            hex("07"),
            hex("08"),
            hex("09")
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"picture","media":{gif}}}"#
        ));
        click(&mut client, [0.7, 0.7]);
        let (_, _, screen) = client
            .parts()
            .all()
            .find(|(_, _, part)| matches!(part.shape, Shape::Image(media) if media.moves()))
            .expect("the moving picture is placed");
        assert_eq!(voxel::Paint::of(screen.paint).finish, voxel::Finish::Light);
        // A video is taken by its own name, placed as a picture is, and the
        // pick says it is a video.
        let video = format!(
            r#"{{"width":640,"height":360,"millis":4000,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.mp4"}}"#,
            hex("0a"),
            hex("0b"),
            hex("0c")
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"video","media":{video}}}"#
        ));
        events(&mut client);
        click(&mut client, [0.5, 0.85]);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .expect("the video placed is picked");
        assert_eq!(picked["item"], "video");
        assert!(
            client
                .parts()
                .all()
                .any(|(_, _, part)| matches!(part.shape, Shape::Image(media) if media.sounds())),
            "the video is placed as a picture that sounds"
        );
    }

    #[test]
    fn a_tap_of_the_secondary_button_picks_a_part_from_anywhere() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube"}"#);
        click(&mut client, [0.5, 0.7]);
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        events(&mut client);
        assert!(!client.pointing());
        let mut input = Input::default();
        input.pointer = Some([0.5, 0.7]);
        input.inspect();
        client.update(1.0 / 60.0, &mut input);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert!(picked["id"].is_number());
        let hand = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.hand")
            .unwrap();
        assert_eq!(hand["editing"], true);
        assert!(client.pointing());
    }

    #[test]
    fn any_part_is_named_for_the_list_and_unnamed_again() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube"}"#);
        click(&mut client, [0.5, 0.7]);
        events(&mut client);
        client.command_json(r#"{"type":"items.set","name":"  Fountain "}"#);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["name"], "Fountain");
        client.command_json(r#"{"type":"items.list","on":true}"#);
        let said = events(&mut client);
        let near = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.near")
            .unwrap();
        assert_eq!(near["near"][0]["name"], "Fountain");
        // Unnamed again: nothing said of a name.
        client.command_json(r#"{"type":"items.set","name":""}"#);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert!(picked.get("name").is_none());
        // Over the bound: refused, the part keeps its name.
        client.command_json(&format!(
            r#"{{"type":"items.set","name":"{}"}}"#,
            "x".repeat(65)
        ));
        assert!(
            events(&mut client)
                .iter()
                .any(|e| e["type"] == "items.refused" && e["reason"] == "name")
        );
    }

    #[test]
    fn a_turn_said_in_degrees_is_shown_back_as_said() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube"}"#);
        click(&mut client, [0.5, 0.7]);
        events(&mut client);
        // Past 90 degrees about y, the one decomposition would say
        // [180, 60, 180]; the panel hears what it said.
        client.command_json(r#"{"type":"items.set","rotation":[0,120,0]}"#);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["rotation"], serde_json::json!([0.0, 120.0, 0.0]));
        client.command_json(r#"{"type":"items.set","rotation":[30,120,0]}"#);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["rotation"], serde_json::json!([30.0, 120.0, 0.0]));
        // Turned another way, the part's own turn is read off it.
        client.command_json(r#"{"type":"items.set","rotation":[0,0,0]}"#);
        events(&mut client);
        let part = client.parts().all().next().unwrap().2;
        assert!(same_turn(part.pose.rotation, DQuat::IDENTITY));
    }

    /// What the panel was last told of the part picked.
    fn told(client: &mut Client) -> Value {
        let said = events(client);
        let picked = said.into_iter().rev().find(|e| e["type"] == "items.picked");
        picked.expect("a part picked")
    }

    fn turned_by(client: &mut Client) -> [f64; 3] {
        serde_json::from_value(told(client)["rotation"].clone()).unwrap()
    }

    #[test]
    fn a_part_typed_along_a_wall_lies_along_it_wherever_on_a_sector_it_is() {
        let sphere = Recipe::new(1).sphere().unwrap();
        let side = f64::from(sphere.blocks().side());
        // The cells lean more the nearer a corner: not in the middle, and
        // past twenty degrees here, each way.
        for (at, leans) in [([0.5, 0.5], 0.0), ([0.05, 0.1], 20.0), ([0.05, 0.9], -20.0)] {
            let mut client = client();
            let sector = client.host(NAME).feet().point.sector;
            client.teleport(SurfacePoint::new(sector, side * at[0], side * at[1]));
            client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
            update(&mut client, &mut Input::default());
            client.command_json(r#"{"type":"items.set","scale":[12.85,0.2,12.1]}"#);
            let held = |client: &Client| *client.parts().all().next().expect("placed").2;
            let id = client.parts().all().next().unwrap().0.0;
            let part = held(&client);
            let cells = sphere.blocks().tangents(SurfacePoint::new(
                sector,
                part.pose.at[0],
                part.pose.at[1],
            ));
            let (along_u, along_v) = (DVec3::from(cells.du), DVec3::from(cells.dv));
            let corner = along_u.angle_between(along_v).to_degrees() - 90.0;
            assert!(
                corner.abs() >= f64::abs(leans) && corner * leans >= 0.0,
                "{corner}"
            );
            for (degrees, wall) in [
                (0, along_u),
                (90, along_v),
                (180, -along_u),
                (-90, -along_v),
            ] {
                client.command_json(&format!(
                    r#"{{"type":"items.set","rotation":[0,0,{degrees}]}}"#
                ));
                assert_eq!(turned_by(&mut client), [0.0, 0.0, f64::from(degrees)]);
                let part = held(&client);
                let stands = client.host(NAME).part_transform(PartId(id)).unwrap();
                let off = stands.transform_vector3(DVec3::X).angle_between(wall);
                assert!(off.to_degrees() < 1e-4, "{degrees}: {off}");

                // Let go and picked anew, it is read off as it stands, and
                // looking at it changes nothing.
                client.command_json(r#"{"type":"items.pick","id":null}"#);
                client.command_json(&format!(r#"{{"type":"items.pick","id":{id}}}"#));
                let read = turned_by(&mut client);
                assert!(
                    (read[2].abs() - f64::from(degrees).abs()).abs() < 1e-6,
                    "{read:?}"
                );
                assert_eq!(held(&client), part);
                // Said back as it was read, it is the same turn.
                client.command_json(
                    &serde_json::json!({"type": "items.set", "rotation": read}).to_string(),
                );
                let again = held(&client).pose.rotation;
                assert!(again.angle_between(part.pose.rotation) < 1e-7);

                // Its copy stands beside it along the same wall.
                client.command_json(r#"{"type":"items.duplicate"}"#);
                let copy = *client.parts().all().last().unwrap().2;
                let step = DVec3::from(copy.pose.at) - DVec3::from(part.pose.at);
                let across = [step.y, step.x][usize::from(degrees % 180 != 0)];
                assert!(across.abs() < 1e-4, "{degrees}: {step}");
                client.take_back();
                client.command_json(&format!(r#"{{"type":"items.pick","id":{id}}}"#));
                events(&mut client);
            }
        }
    }

    #[test]
    fn a_sound_given_is_placed_ahead_invisible_and_heard() {
        let mut client = client();
        let hex = "0a".repeat(32);
        // Taken with no file yet, nothing is placed.
        client.command_json(r#"{"type":"items.take","item":"sound","ahead":true}"#);
        client.settled_frame();
        assert_eq!(client.parts().all().count(), 0);
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"sound","clip":{{"file":"asset://{hex}.mp3","millis":4000}},"ahead":true}}"#
        ));
        let frame = client.settled_frame();
        let (_, _, part) = client.parts().all().next().expect("placed ahead");
        assert!(matches!(part.shape, Shape::Sound(clip) if clip.millis == 4000));
        assert!(!part.solid, "nobody collides with a sound");
        assert!(
            frame.models.is_empty() && frame.pictures.is_empty(),
            "nothing to the eye"
        );
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .expect("picked once placed");
        assert_eq!(picked["item"], "sound");
        assert_eq!(picked["sound"], true);
        // Standing beside it, the shell is asked to play it, and it is heard where it stands.
        assert!(
            matches!(client.drain_sounding().as_slice(), [client::Sounding::Open { path, .. }] if path.ends_with(".mp3"))
        );
        assert_eq!(client.sounds().len(), 1);
        // A name that is no file: refused, nothing in hand.
        client.command_json(r#"{"type":"items.take","item":"sound","clip":{"file":"song.mp3"}}"#);
        assert!(
            client
                .drain_events()
                .iter()
                .any(|event| matches!(event, Event::Rejected { .. }))
        );
    }

    /// A model's file read from disk is in before the next turn: the place
    /// that waited on it is not missed.
    #[test]
    fn a_take_ahead_of_a_model_is_placed_when_its_file_came_before_a_turn() {
        let mut client = client();
        let asset = format!("asset://{}.glb", "ab".repeat(32));
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"glb","asset":"{asset}","ahead":true}}"#
        ));
        assert_eq!(client.parts().all().count(), 0, "the file is on its way");
        let asked = client.drain_asset_requests();
        let asked = asked.iter().find(|request| request.path == asset).unwrap();
        client.asset_loaded(asked.id, Ok(standing_glb(None)));
        client.update(1.0 / 60.0, &mut client::Input::default());
        assert_eq!(client.parts().all().count(), 1);
    }

    #[test]
    fn a_take_ahead_places_in_front_of_the_body_with_no_click() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        assert_eq!(client.parts().all().count(), 1, "placed at once");
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert!(picked["id"].is_number(), "and picked");
        let hand = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.hand")
            .unwrap();
        assert!(hand["item"].is_null(), "the hand is empty again");
        // In front of the feet, a step or so, on the ground.
        let feet = client.host("test").feet();
        let (_, _, part) = client.parts().all().next().unwrap();
        let [du, dv] = [
            part.pose.at[0] - feet.point.u,
            part.pose.at[1] - feet.point.v,
        ];
        let away = (du * du + dv * dv).sqrt();
        assert!((3.0..8.0).contains(&away), "{away} blocks ahead");
    }

    /// Standing on the ground, an add lands on it; high up, the cube floats
    /// in front of the body at its own height.
    #[test]
    fn a_take_ahead_lands_on_ground_within_reach_and_floats_over_a_drop() {
        let mut client = client();
        let mut input = Input::default();
        // On foot, settled on the ground.
        for _ in 0..30 {
            client.update(1.0 / 60.0, &mut input);
        }
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        let (_, seat, part) = client
            .parts()
            .all()
            .map(|(id, seat, part)| (id, seat, *part))
            .next()
            .unwrap();
        let under = client.host("test").ground(
            seat,
            topology::SurfacePoint::new(seat.sector(), part.pose.at[0], part.pose.at[1]),
        );
        assert!(
            (part.pose.at[2] - under).abs() < 1.0,
            "stands on the ground: at {} blocks, the ground under it at {under}",
            part.pose.at[2]
        );
        // Ten metres up: in the air on purpose, the cube floats level with
        // the feet.
        client.pose(10.0, 0.0, 4.0);
        client.update(1.0 / 60.0, &mut input);
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        let feet = client.host("test").feet();
        let (_, _, part) = client.parts().all().last().unwrap();
        assert!(
            (part.pose.at[2] - feet.height_m / BLOCK_M).abs() < 1.0,
            "floats at the feet's height {} blocks, placed at {}",
            feet.height_m / BLOCK_M,
            part.pose.at[2]
        );
        assert!(part.pose.at[2] - under > 10.0, "well over the ground");
    }

    #[test]
    fn a_part_placed_over_another_stands_on_its_top() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        client.command_json(r#"{"type":"items.set","scale":[6,6,6]}"#);
        let (_, _, under) = client.parts().all().next().unwrap();
        let under_top = under.pose.at[2] + 6.0;
        // The line down from over the body's front meets the big cube's
        // top first, and the next cube stands there, not on the ground.
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        assert_eq!(client.parts().all().count(), 2);
        let (_, _, over) = client
            .parts()
            .all()
            .max_by(|a, b| a.2.pose.at[2].total_cmp(&b.2.pose.at[2]))
            .unwrap();
        assert!(
            (over.pose.at[2] - under_top).abs() < 1e-6,
            "{} on {under_top}",
            over.pose.at[2]
        );
    }

    #[test]
    fn a_landmark_bears_the_name_in_hand_is_a_lamp_and_is_renamed() {
        let mut client = client();
        client.command_json(r#"{"type":"items.paint","paint":11}"#);
        client.command_json(r#"{"type":"items.finish","finish":"glass"}"#);
        client.command_json(
            r#"{"type":"items.take","item":"landmark","name":" Praça ","ahead":true}"#,
        );
        let (_, _, part) = *client.parts().all().collect::<Vec<_>>().first().unwrap();
        assert!(matches!(part.shape, Shape::Landmark(name) if name.as_str() == "Praça"));
        assert!(!part.solid);
        let paint = Paint::of(part.paint);
        assert_eq!(
            (paint.color, paint.finish, paint.edge),
            (11, Finish::Light, Edge::None),
            "always lit, whatever finish is in hand"
        );
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["item"], "landmark");
        assert_eq!(picked["name"], "Praça");
        assert_eq!(picked["lamp"], true);
        // Renamed by the panel; a name that is no name is refused.
        client.command_json(r#"{"type":"items.set","name":"Sé"}"#);
        let (_, _, part) = client.parts().all().next().unwrap();
        assert!(matches!(part.shape, Shape::Landmark(name) if name.as_str() == "Sé"));
        client.command_json(r#"{"type":"items.set","name":"   "}"#);
        assert_eq!(events(&mut client).last().unwrap()["reason"], "name");
        // Repainted, it stays lit.
        client.command_json(r#"{"type":"items.paint","paint":2}"#);
        let (_, _, part) = client.parts().all().next().unwrap();
        assert_eq!(Paint::of(part.paint).finish, Finish::Light);
        // With no name given, the plain word.
        client.command_json(r#"{"type":"items.take","item":"landmark","ahead":true}"#);
        assert!(
            client
                .parts()
                .all()
                .any(|(_, _, part)| matches!(part.shape, Shape::Landmark(name) if name.as_str() == "Praça")),
            "the name in hand stays in hand"
        );
    }

    #[test]
    fn the_chart_lists_every_landmark_with_a_place_at_any_level() {
        let mut client = client();
        for name in ["Far", "Near"] {
            client.command_json(&format!(
                r#"{{"type":"items.take","item":"landmark","name":"{name}","ahead":true}}"#
            ));
        }
        // The first placed is set further along than the second.
        let (id, _, part) = client.parts().all().next().unwrap();
        let mut far = *part;
        far.pose.at[0] += 40.0;
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{},{},{}]}}"#,
            far.pose.at[0], far.pose.at[1], far.pose.at[2]
        ));
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        events(&mut client);
        client.command_json(r#"{"type":"items.chart"}"#);
        let mut input = Input::default();
        client.update(1.0 / 60.0, &mut input);
        let said = events(&mut client);
        let landmarks = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.landmarks")
            .expect("the chart is answered in the turn");
        let rows = landmarks["landmarks"].as_array().unwrap();
        let names: Vec<&str> = rows
            .iter()
            .map(|row| row["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Near", "Far"], "the landmarks alone, nearest first");
        assert!(rows[0]["away_m"].as_f64().unwrap() < rows[1]["away_m"].as_f64().unwrap());
        let place = rows[1]["place"].as_str().unwrap();
        assert!(client.go_to(place).is_ok(), "{place} takes a body there");
        // A visitor asks the chart too.
        let mut visitor = Client::new(Recipe::new(1)).unwrap();
        visitor.plug(plugin());
        visitor.rehearse(Level::SignedIn);
        visitor.command_json(r#"{"type":"items.chart"}"#);
        visitor.update(1.0 / 60.0, &mut input);
        let said = events(&mut visitor);
        assert!(said.iter().any(|e| e["type"] == "items.landmarks"));
        assert!(said.iter().all(|e| e["type"] != "items.refused"));
    }

    #[test]
    fn a_home_and_favourites_climb_the_chart_and_alone_are_told_to_keep() {
        // Two landmarks, the first placed the further.
        let landmarks = |client: &mut Client| {
            for name in ["Far", "Near"] {
                client.command_json(&format!(
                    r#"{{"type":"items.take","item":"landmark","name":"{name}","ahead":true}}"#
                ));
            }
            let (id, _, part) = client.parts().all().next().unwrap();
            let mut far = *part;
            far.pose.at[0] += 40.0;
            client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
            client.command_json(&format!(
                r#"{{"type":"items.set","at":[{},{},{}]}}"#,
                far.pose.at[0], far.pose.at[1], far.pose.at[2]
            ));
            client.drain_events();
        };
        // The chart as said, each row its name, home and favourite, and
        // what the core said for a front end to keep.
        let chart = |client: &mut Client| {
            client.command_json(r#"{"type":"items.chart"}"#);
            client.update(1.0 / 60.0, &mut Input::default());
            let said = client.drain_events();
            let kept: Vec<(Option<u64>, Vec<u64>)> = said
                .iter()
                .filter_map(|event| match event {
                    Event::Choices { home, favourites } => Some((*home, favourites.clone())),
                    _ => None,
                })
                .collect();
            let landmarks = said
                .into_iter()
                .rev()
                .find_map(|event| match event {
                    Event::Plugin(event) if event["type"] == "items.landmarks" => Some(event),
                    _ => None,
                })
                .expect("the chart is answered in the turn");
            let rows: Vec<(u64, String, bool, bool)> = landmarks["landmarks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| {
                    (
                        row["id"].as_u64().unwrap(),
                        row["name"].as_str().unwrap().to_owned(),
                        row["home"].as_bool().unwrap(),
                        row["favourite"].as_bool().unwrap(),
                    )
                })
                .collect();
            (rows, kept)
        };
        let mut client = client();
        landmarks(&mut client);
        let (rows, kept) = chart(&mut client);
        let names: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
        assert_eq!(names, ["Near", "Far"], "nearest first, with nothing chosen");
        assert!(kept.is_empty(), "nothing changed, nothing to keep");
        let (near, far) = (rows[0].0, rows[1].0);

        // Far a favourite climbs over Near; Near the home climbs over it.
        client.command_json(&format!(
            r#"{{"type":"items.favour","id":{far},"on":true}}"#
        ));
        let (rows, kept) = chart(&mut client);
        assert_eq!(rows[0], (far, "Far".into(), false, true));
        assert_eq!(kept, [(None, vec![far])], "alone, the front end keeps it");
        client.command_json(&format!(r#"{{"type":"items.home","id":{near}}}"#));
        let (rows, kept) = chart(&mut client);
        assert_eq!(rows[0], (near, "Near".into(), true, false));
        assert_eq!(rows[1], (far, "Far".into(), false, true));
        assert_eq!(kept, [(Some(near), vec![far])]);

        // What a front end kept, handed to a new client, stands there.
        let mut again = super::tests::client();
        landmarks(&mut again);
        again.command_json(&format!(
            r#"{{"type":"set_choices","home":{near},"favourites":[{far}]}}"#
        ));
        let (rows, kept) = chart(&mut again);
        assert_eq!(rows[0], (near, "Near".into(), true, false));
        assert_eq!(rows[1], (far, "Far".into(), false, true));
        assert!(kept.is_empty(), "handed back is not told again");

        // The home cleared and the favourite let go, the chart is nearest
        // first again.
        again.command_json(r#"{"type":"items.home","id":null}"#);
        again.command_json(&format!(
            r#"{{"type":"items.favour","id":{far},"on":false}}"#
        ));
        let (rows, kept) = chart(&mut again);
        assert_eq!(rows[0], (near, "Near".into(), false, false));
        assert_eq!(rows[1], (far, "Far".into(), false, false));
        assert_eq!(kept, [(None, vec![])]);
    }

    /// Walks the body forward until the plugin says it crossed, or gives up.
    fn walk_until_crossed(client: &mut Client, frames: usize) -> Option<Value> {
        let mut input = Input::default();
        input.key(Key::Forward, true);
        for _ in 0..frames {
            client.update(1.0 / 60.0, &mut input);
            if let Some(crossed) = events(client)
                .into_iter()
                .find(|e| e["type"] == "items.crossed")
            {
                return Some(crossed);
            }
        }
        None
    }

    #[test]
    fn a_portal_leads_to_the_landmark_in_hand_and_a_walk_through_it_lands_on_the_star() {
        let mut client = client();
        client
            .command_json(r#"{"type":"items.take","item":"landmark","name":"Praça","ahead":true}"#);
        let (star, _, part) = client.parts().all().next().unwrap();
        // The star is set sixty metres along the seat: a leap, never a walk.
        let mut far = *part;
        far.pose.at[1] += 120.0;
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, star.0));
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{},{},{}]}}"#,
            far.pose.at[0], far.pose.at[1], far.pose.at[2]
        ));
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"portal","to":{},"ahead":true}}"#,
            star.0
        ));
        let (portal, _, part) = client
            .parts()
            .all()
            .find(|(id, _, _)| *id != star)
            .expect("a portal placed ahead");
        assert_eq!(
            part.shape,
            Shape::Portal(Portal {
                to: Some(star),
                rim: Portal::RIM
            })
        );
        assert!(!part.solid);
        assert_eq!(part.pose.scale, [8.0, 0.1, 8.0], "four metres across");
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["item"], "portal");
        assert_eq!(picked["to"], star.0);
        let hand = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.hand")
            .unwrap();
        assert_eq!(hand["to"], star.0, "the destination stays in hand");
        // The ring stands in front of the body, facing it: a walk forward
        // goes through its pane and out onto the star, facing its way.
        let crossed = walk_until_crossed(&mut client, 600).expect("walked through the ring");
        assert_eq!(crossed["portal"], portal.0);
        assert_eq!(crossed["to"], star.0);
        let place = crossed["place"].as_str().expect("the place arrived at");
        assert!(place.contains(','), "{place} says which way to face");
        // The body falls into the portal the moment it crosses, the picture
        // drawn into it, and stands where it crossed though the walk goes
        // on: it never walks out the far side of the ring.
        let mut input = Input::default();
        input.key(Key::Forward, true);
        let crossed_at = client.host("items").feet();
        let frame = client.update(1.0 / 60.0, &mut input);
        let warp = frame.warp.expect("the picture is drawn into the portal");
        assert!(warp.phase < 0.0, "{warp:?}");
        for _ in 0..10 {
            client.update(1.0 / 60.0, &mut input);
        }
        let falling = client.host("items").feet();
        assert_eq!(falling.point, crossed_at.point, "held where it crossed");
        // Through, it is held drawn in until the ground at the star has
        // come, then the picture bursts out where it stands.
        let mut input = Input::default();
        let mut burst = false;
        let mut frames = 0;
        loop {
            let frame = client.update(1.0 / 60.0, &mut input);
            frames += 1;
            match frame.warp {
                Some(warp) => burst |= warp.phase > 0.0,
                None => break,
            }
            assert!(frames < 60 * 10, "the passage ends");
        }
        assert!(burst, "the picture burst out past the portal");
        let feet = client.host("items").feet();
        assert!(
            (feet.point.u - far.pose.at[0]).abs() < 2.0
                && (feet.point.v - far.pose.at[1]).abs() < 2.0,
            "landed at {:?}, the star at {:?}",
            feet.point,
            far.pose.at
        );
        // Landed, the body walks on without being sent anywhere.
        assert!(walk_until_crossed(&mut client, 60).is_none());
    }

    #[test]
    fn a_portal_leading_nowhere_says_so_and_the_body_stays() {
        let mut client = client();
        client.command_json(r#"{"type":"items.take","item":"portal","ahead":true}"#);
        let (portal, _, part) = client.parts().all().next().unwrap();
        assert_eq!(
            part.shape,
            Shape::Portal(Portal {
                to: None,
                rim: Portal::RIM
            })
        );
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert!(picked["to"].is_null(), "{picked}");
        let before = client.here().place(client.sphere().blocks());
        let crossed = walk_until_crossed(&mut client, 600).expect("walked through the ring");
        assert_eq!(crossed["portal"], portal.0);
        assert!(
            crossed["to"].is_null() && crossed["place"].is_null(),
            "{crossed}"
        );
        let after = client.here().place(client.sphere().blocks());
        assert_eq!(
            &before[..6],
            &after[..6],
            "a walk, no leap: {before} to {after}"
        );
        // Aimed by the panel at a landmark, the portal leads there; aiming a
        // part that is no portal is refused.
        client.command_json(r#"{"type":"items.take","item":"landmark","ahead":true}"#);
        let (star, _, _) = client
            .parts()
            .all()
            .find(|(_, _, part)| matches!(part.shape, Shape::Landmark(_)))
            .unwrap();
        client.command_json(&format!(r#"{{"type":"items.set","to":{}}}"#, star.0));
        assert_eq!(events(&mut client).last().unwrap()["reason"], "nowhere");
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, portal.0));
        client.command_json(&format!(r#"{{"type":"items.set","to":{}}}"#, star.0));
        assert_eq!(
            client.parts().get(portal).unwrap().1.shape,
            Shape::Portal(Portal {
                to: Some(star),
                rim: Portal::RIM
            })
        );
        let picked = events(&mut client)
            .into_iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["to"], star.0);
        // The rim is the hand's: none at all, or to the middle at most.
        client.command_json(r#"{"type":"items.set","rim":0}"#);
        assert!(matches!(
            client.parts().get(portal).unwrap().1.shape,
            Shape::Portal(Portal { rim: 0, .. })
        ));
        assert_eq!(
            events(&mut client)
                .into_iter()
                .rev()
                .find(|e| e["type"] == "items.picked")
                .unwrap()["rim"],
            0.0
        );
        client.command_json(r#"{"type":"items.set","rim":0.9}"#);
        assert!(matches!(
            client.parts().get(portal).unwrap().1.shape,
            Shape::Portal(Portal {
                rim: Portal::RIM_MAX,
                ..
            })
        ));
        client.command_json(r#"{"type":"items.take","item":"portal","rim":0.25,"ahead":true}"#);
        let (_, _, part) = client.parts().all().last().unwrap();
        assert!(
            matches!(part.shape, Shape::Portal(Portal { rim: 50, .. })),
            "{:?}",
            part.shape
        );
    }

    #[test]
    fn a_visitor_opens_nothing() {
        let mut client = Client::new(Recipe::new(1)).unwrap();
        client.plug(plugin());
        client.rehearse(Level::SignedIn);
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        let said = events(&mut client);
        assert_eq!(said.last().unwrap()["reason"], "level");
        assert!(!client.pointing());
    }

    #[test]
    fn seen_alone_items_are_placed_and_taken_back_and_none_that_leads_through_a_world() {
        const LAND: &str = "4-77AEYRG";
        let mut client = client();
        client.go_to(LAND).unwrap();
        client.stand_alone(LAND).unwrap();
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        update(&mut client, &mut input);
        assert!(!client.is_orbiting(), "the menu works from the body");
        let floor = client.host("items").alone_over().unwrap();

        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        update(&mut client, &mut input);
        let all = |client: &Client| client.parts().all().map(|one| *one.2).collect::<Vec<_>>();
        let [cube] = all(&client)[..] else {
            panic!("one cube")
        };
        let stands = cube.pose.at[2] - floor.height_m / BLOCK_M;
        assert!((-1e-3..4.0).contains(&stands), "{stands} over the floor");

        // Nor is what was in hand placed in its stead.
        events(&mut client);
        for item in ["landmark", "portal"] {
            client.command_json(&format!(
                r#"{{"type":"items.take","item":"{item}","ahead":true}}"#
            ));
            update(&mut client, &mut input);
            let said = events(&mut client);
            let refused = said.iter().find(|e| e["type"] == "items.refused");
            assert_eq!(refused.unwrap()["reason"], "alone", "{item}");
            assert_eq!(all(&client).len(), 1);
        }

        input.key(Key::Undo, true);
        update(&mut client, &mut input);
        assert!(all(&client).is_empty());
        input.key(Key::Redo, true);
        update(&mut client, &mut input);
        assert_eq!(all(&client).len(), 1);

        // A portal a file brings stands, is picked, and is not made two.
        let portal = Part {
            shape: Shape::Portal(Portal {
                to: None,
                rim: Portal::RIM,
            }),
            ..cube
        };
        let [u, v, h] = cube.pose.at.map(|n| n.floor() as i32);
        let build = client::Brought {
            chunks: Vec::new(),
            parts: vec![portal],
        };
        let round = voxel::Span::between([u - 2, v - 2, h], [u + 2, v + 2, h + 3]);
        assert!(client.pointing() && !client.is_orbiting());
        client.host("items").see_alone(build, round, false);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        let closed = !client.pointing() && client.is_orbiting();
        assert!(closed, "one opened is seen from the eye, the menu closed");
        let id = client.parts().all().next().unwrap().0.0;
        client.command_json(&format!(r#"{{"type":"items.duplicate","id":{id}}}"#));
        update(&mut client, &mut input);
        assert!(
            events(&mut client)
                .iter()
                .any(|e| e["type"] == "items.refused" && e["reason"] == "place")
        );
        assert_eq!(all(&client), [portal]);
    }
    #[test]
    fn seen_alone_a_walk_through_a_portal_goes_on_and_leads_nowhere() {
        const LAND: &str = "4-77AEYRG";
        let mut client = client();
        client.go_to(LAND).unwrap();
        client.stand_alone(LAND).unwrap();
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.walk_alone(true);
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        update(&mut client, &mut input);
        let cube = *client.parts().all().next().expect("a cube ahead").2;
        let mut star = cube;
        star.pose.at[1] += 60.0;
        star.shape = Shape::Landmark(client::Name::new("square").unwrap());
        let mut ring = cube;
        ring.pose.scale = [8.0, 0.1, 8.0];
        ring.solid = false;
        // Farther ahead than the cube, or the body would begin within it.
        let from = client.host("items").feet().point;
        let away = [cube.pose.at[0] - from.u, cube.pose.at[1] - from.v];
        ring.pose.at[0] += 2.0 * away[0];
        ring.pose.at[1] += 2.0 * away[1];
        // What a file brings names its parts by their place in it, from one.
        ring.shape = Shape::Portal(Portal {
            to: Some(PartId(1)),
            rim: Portal::RIM,
        });
        let [u, v, h] = cube.pose.at.map(|n| n.floor() as i32);
        let build = client::Brought {
            chunks: Vec::new(),
            parts: vec![star, ring],
        };
        let round = voxel::Span::between([u - 40, v - 40, h], [u + 40, v + 40, h + 8]);
        client.host("items").see_alone(build, round, true);
        client.only_look();
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);

        let side = |client: &mut Client| {
            let host = client.host("items");
            let feet = host.feet().point;
            [feet.u - ring.pose.at[0], feet.v - ring.pose.at[1]]
        };
        let before = side(&mut client);
        let crossed = walk_until_crossed(&mut client, 240);
        assert!(crossed.is_none(), "{crossed:?}");
        let after = side(&mut client);
        assert!(
            before[0] * after[0] + before[1] * after[1] < 0.0,
            "past the ring: {before:?} to {after:?}"
        );
    }
}
