//! The build plugin's client half: how a hand arrives at gestures. A tool in
//! hand, a stroke from a click and a drag, a platform where the body stands
//! or a volume opened with nothing in it, the key that turns a stroke and
//! the chord that takes one back. It builds on the planet and on the moon
//! alike: wherever the body stands is a seat. What it lays is a paint: a
//! colour in hand, in a finish, with an edge or none. While it builds it shows where cells are: the
//! volume the body is in, and with the platform tool the slab one would
//! lay. The cells are the core's: this half reads them and asks for
//! gestures through its host, and holds none.
//!
//! Over the seam, JSON tagged by `type`. What a front end or an agent asks:
//!
//! ```json
//! {"type":"build.take","tool":"create"}
//! {"type":"build.paint","paint":4}
//! {"type":"build.finish","finish":"glass"}
//! {"type":"build.edge","edge":"black"}
//! {"type":"build.platform","side":32}
//! {"type":"build.stairs","way":"auto","width":4,"depth":2,"steps":null}
//! {"type":"build.climb","solid":false}
//! {"type":"build.lay","base":"deck"}
//! {"type":"build.open"}
//! {"type":"build.raze","cells":true,"parts":true}
//! {"type":"build.outline","on":true}
//! {"type":"build.undo"}
//! {"type":"build.redo"}
//! {"type":"build.reach","reach":128}
//! {"type":"build.copy","parts":true}
//! {"type":"build.gather"}
//! {"type":"build.write","lengths":[10240],"whole":false}
//! {"type":"build.read","head":"iUJMRA0K...","length":48211}
//! {"type":"build.bring"}
//! {"type":"build.alone"}
//! {"type":"build.turn","quarters":1}
//! {"type":"build.shift","by":[4,0,0]}
//! {"type":"build.meet","footing":"pillars"}
//! {"type":"build.hold","on":true}
//! {"type":"build.stand"}
//! {"type":"build.drop"}
//! {"type":"build.state"}
//! ```
//!
//! And what it hears:
//!
//! ```json
//! {"type":"build.hand","tool":"create","paint":4,"finish":"glass","edge":"black","platform":32}
//! {"type":"build.over","volume":true}
//! {"type":"build.stroke","size":[12,1,5]}
//! {"type":"build.within","now":{"cells":9120,"parts":3,"landmarks":2,"portals":1,"empty":0}}
//! {"type":"build.razed"}
//! {"type":"build.refused","reason":"sea"}
//! {"type":"build.history","undo":true,"redo":false}
//! {"type":"build.copied","cells":9120,"parts":3,"cut":false,"files":["<sha256>.webp"]}
//! {"type":"build.gathered","cells":9120,"parts":3,"cut":false,"files":["<sha256>.webp"]}
//! {"type":"build.unsaved","on":true,"at":7}
//! {"type":"build.written","head":"iUJMRA0K..."}
//! {"type":"build.needs","bytes":9120}
//! {"type":"build.brought","now":{"quarters":0,"by":[0,0,0],"footing":"as_is","stood":true,"pillars":true,"held":false,"ready":true,"refusal":null}}
//! {"type":"build.stood"}
//! ```

mod copy;
mod cut;
mod raze;
mod stairs;
mod stand;
mod stroke;
mod trial;

use std::collections::BTreeSet;

use build_world::Platform;
use client::{Aim, Feet, Guide, Host, KeyAsk, PartId, Plugin, Seat, Turn};
use part::Part;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use topology::{BLOCK_M, SurfacePoint};
use voxel::Span;
/// How what is laid takes the light, and the line drawn around each of its
/// sides: a cell's own words, said at the seam as the cells say them.
pub use voxel::{Edge, Finish};

use copy::{Copied, Copying, REACHES};
pub use copy::{base64, from_base64};
use cut::{Cuts, Cutting};
use raze::{Counting, Within};
use stairs::{Flight, Stairs};
pub use stand::Footing;
use stand::{Landing, Standing, Stands, Stood};
use stroke::Stroke;
use trial::{Trial, Tried, Waiting};

/// The plugin's name, its version and the sides a platform can have are said
/// once, by its world half.
pub use build_world::{NAME, PLATFORMS, VERSION};

/// What a hand does while building. Three make a stroke in a volume: fill
/// air with the paint, from what is built, its ground or its sides, empty
/// cells, or repaint what is solid, and one drag is one stroke, however many
/// cells it covers. The fourth shows the slab a platform would lay where the
/// body stands until a base is asked for, and the fifth a flight of stairs
/// ahead of the body until it is asked for. The sixth works with what stands
/// whole: it opens a volume, copies what is built and stands it again, and
/// deletes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Create,
    Delete,
    Paint,
    Platform,
    Stairs,
    Volume,
}

/// What carries the slab of a platform down to the ground: a deck's pillars
/// at the corners of every bay, a solid block of every column filled, or
/// nothing, a slab that floats where it is laid.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Base {
    #[default]
    Deck,
    Solid,
    Floating,
}

impl Base {
    fn kind(self) -> build_world::Base {
        match self {
            Base::Deck => build_world::Base::Deck,
            Base::Solid => build_world::Base::Solid,
            Base::Floating => build_world::Base::Floating,
        }
    }
}

/// Why a tool was not handed over, or no platform laid where the body
/// stands. A front end says it in its own words.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The ground here is under the sea.
    Sea,
    /// The plot is on the edge of a sector: a volume stays inside one.
    Seam,
    /// The feet are over the top of the volume: it holds what is built from
    /// its lowest ground to a height over its highest, and no further.
    High,
    /// The box from the lowest ground under it to its top is more than one
    /// change may be.
    Large,
    /// Building is a builder's and an admin's, and the world named this
    /// session a lower level.
    Level,
    /// Nothing asked to be deleted stands within reach of the body.
    Empty,
    /// More stands within reach than one undo could bring back.
    Much,
    /// Nothing built stands within reach of the body.
    Nothing,
    /// No flight of stairs fits ahead of the body that way.
    Steps,
    /// What stands within reach has not all come from the world yet.
    Far,
    /// More stands within reach than a file holds.
    Size,
    /// A build is being stood: nothing else changes until it has.
    Busy,
    /// Part of a build would stand under what a volume holds, deep in the
    /// ground.
    Low,
    /// A file is no build.
    Format,
    /// A file was made by a later engine, and holds what this one does not
    /// know.
    Newer,
    /// A file is cut short, or changed since it was made.
    Damaged,
    /// The world did not take a build, and nothing of it stands.
    World,
}

impl From<buildfile::Refusal> for Refusal {
    fn from(refusal: buildfile::Refusal) -> Refusal {
        match refusal {
            buildfile::Refusal::Format => Refusal::Format,
            buildfile::Refusal::Newer => Refusal::Newer,
            buildfile::Refusal::Damaged => Refusal::Damaged,
            buildfile::Refusal::Size => Refusal::Size,
        }
    }
}

/// Why the world refused a build, by the code it said.
fn refused_by(code: &str) -> Refusal {
    match code {
        "sea" => Refusal::Sea,
        "seam" => Refusal::Seam,
        "level" => Refusal::Level,
        "size" => Refusal::Size,
        _ => Refusal::World,
    }
}

impl From<client::Refusal> for Refusal {
    fn from(refusal: client::Refusal) -> Refusal {
        match refusal {
            client::Refusal::Level => Refusal::Level,
            client::Refusal::Sea => Refusal::Sea,
            client::Refusal::Seam => Refusal::Seam,
            client::Refusal::Busy => Refusal::Busy,
            client::Refusal::Large => Refusal::Large,
        }
    }
}

/// `build.take`: build with a tool, or stop building with `null`. It builds
/// nothing: a stroke starts in a volume, on what is built or on its ground,
/// and a platform or `build.open` opens one.
pub const TAKE: &str = "take";
/// `build.toggle`: what the B key does: build with the tool put down last, or stop.
pub const TOGGLE: &str = "toggle";
/// `build.paint`: the colour the next stroke lays, an index into the world's
/// palette.
pub const PAINT: &str = "paint";
/// `build.finish`: how what the next stroke lays takes the light.
pub const FINISH: &str = "finish";
/// `build.edge`: the line around each side of what the next stroke lays.
pub const EDGE: &str = "edge";
/// `build.platform`: the side of the platform laid next, in cells. The size
/// on offer nearest to it is taken.
pub const PLATFORM: &str = "platform";
/// `build.stairs`: how the next flight of stairs is made: the way it goes, its
/// width and how deep each step is, in blocks, and how many steps it has,
/// null for as many as reach; the nearest on offer of each.
pub const STAIRS: &str = "stairs";
/// `build.climb`: stands the flight of stairs shown ahead of the body, open
/// under its steps or solid.
pub const CLIMB: &str = "climb";
/// `build.lay`: lays a platform where the body stands, opening the volume of
/// its plot where none stands: a slab as high as the higher of the highest
/// ground under it and the feet, on a base. A deck when the base is left out.
pub const LAY: &str = "lay";
/// `build.open`: opens the volume of the plot the body is over, where none
/// stands, with nothing built in it: room to build in from the ground up.
pub const OPEN: &str = "open";
/// `build.raze`: deletes what stands within reach of the body, as far as
/// [`REACH`] shows and at any height, whoever made it: the `cells`, the
/// `parts`, landmarks and portals among them, or both, as one change taken
/// back as one. A volume left with nothing in it closes, and its plot is
/// nature again. Answered with [`RAZED`], or refused, and then all stands.
pub const RAZE: &str = "raze";
/// `build.undo`: takes back the last change that landed.
pub const UNDO: &str = "undo";
/// `build.redo`: puts back the last change taken back.
pub const REDO: &str = "redo";
/// `build.outline`: shows the volume that would open under the body, or shows
/// it no more. With the volume tool in hand, and where none stands.
pub const OUTLINE: &str = "outline";
/// `build.reach`: shows what a copy or a raze would take around the body,
/// this many blocks each way along the ground, or with `null` shows it no
/// more. The reach on offer nearest to it is taken, and both use it. While it
/// is shown, [`WITHIN`] says what stands in it.
pub const REACH: &str = "reach";
/// `build.copy`: copies every cell within reach of the body, and unless asked
/// for the cells alone every part but the landmarks and the portals, which
/// belong to the place, answered with [`COPIED`] once the ground under them is read. It changes
/// nothing in the world. A builder's and an admin's, whoever built what
/// stands there.
pub const COPY: &str = "copy";
/// `build.gather`: gathers all that is seen alone, to be saved. Answered
/// with [`GATHERED`], and refused in a world.
pub const GATHER: &str = "gather";
/// `build.cut`: sets a cut across what is seen alone, this many blocks over
/// its floor, and shows what stands under it, which would leave; with
/// `null`, no cut. With the volume tool in hand, and refused in a world.
/// Answered with [`CUTS`].
pub const CUT: &str = "cut";
/// `build.cut_off`: takes away what stands under the cut set, blocks and
/// items, as one change. What is left comes down to the floor.
pub const CUT_OFF: &str = "cut_off";
/// `build.write`: writes what was copied to a file, or what was gathered when
/// it says the `whole`, given how long each file it shows is, in the order
/// [`COPIED`] or [`GATHERED`] named them. Answered with [`WRITTEN`].
pub const WRITE: &str = "write";
/// `build.read`: reads a build from a file as what was copied, given its
/// first bytes in base64 and how long the whole of it is. Answered with
/// [`COPIED`], with [`NEEDS`] when it takes more of its first bytes, or
/// refused, and then what was copied before stays.
pub const READ: &str = "read";
/// `build.bring`: takes what was copied in hand, to stand it: it is shown
/// see-through around the body, and goes where the body does. The landmarks
/// and the portals a file holds are no part of it.
pub const BRING: &str = "bring";
/// `build.alone`: shows what was copied, or read from a file, alone on a
/// floor, in place of what was shown before: in a client that shows what is
/// built with no world, and refused in any other. `stays`: a body that
/// walked what was there goes on from where it is, its tool in its hand,
/// and what both builds hold stands where it stood.
pub const ALONE: &str = "alone";
/// `build.turn`: turns the build in hand so many quarters, round its middle.
pub const TURN: &str = "turn";
/// `build.shift`: moves the build in hand, in blocks along each way of the
/// seat.
pub const SHIFT: &str = "shift";
/// `build.meet`: how the build in hand meets the ground: on it, or
/// `floating` at the height of the feet.
pub const MEET: &str = "meet";
/// `build.hold`: holds the build in hand where it is, or lets it follow the
/// body again. One that is held stays where it was held.
pub const HOLD: &str = "hold";
/// `build.stand`: stands the build in hand where it is shown, as one change:
/// its blocks and the items that show no file it brought. Answered with
/// [`STOOD`], or refused, and then nothing of it stands. It is tried from
/// then on, as [`TRYING`] says, until it is kept or adjusted.
pub const STAND: &str = "stand";
/// `build.adjust`: takes the build being tried back in hand, where it stood
/// and as it was turned, and nothing of it stands.
pub const ADJUST: &str = "adjust";
/// `build.keep`: keeps the build being tried. What of it shows a file it
/// brought lands from then on, each item once the world holds its files.
pub const KEEP: &str = "keep";
/// `build.arrived`: the world holds a file, by its name, `<sha256>.<kind>`.
pub const ARRIVED: &str = "arrived";
/// `build.drop`: puts the build in hand down. What was copied stays.
pub const DROP: &str = "drop";
/// `build.state`: asks what is in hand, what the body is over what there is
/// to take back and what is being tried. It changes nothing, and is answered
/// with [`HAND`], [`OVER`], [`HISTORY`] and [`TRYING`].
pub const STATE: &str = "state";

/// `build.hand`: the tool in hand, `null` when not building, the colour it
/// lays, in which finish and with which edge, and the side of the platform
/// laid next, whenever one changes.
pub const HAND: &str = "hand";
/// `build.trying`: the build that landed and is not kept yet, and whether it
/// may be adjusted: not once something else was changed after it. `null` with
/// none. Whenever that changes.
pub const TRYING: &str = "trying";
/// `build.waits`: the files the builds kept still wait for, once one of them
/// was undone: what only it showed is wanted no more.
pub const WAITS: &str = "waits";
/// `build.over`: whether a volume stands under the body, whenever that
/// changes while building.
pub const OVER: &str = "over";
/// `build.stroke`: how many cells the stroke being drawn covers each way of
/// its seat, across, along and up, and `null` when none is drawn: what a hand
/// counts by. Whenever that changes.
pub const STROKE: &str = "stroke";
/// `build.within`: what stands within the reach shown, as `now`: how many
/// cells, `null` while they are counted, how many parts, landmarks and
/// portals, and how many volumes with nothing in them. Whenever that changes,
/// and `null` once no reach is shown.
pub const WITHIN: &str = "within";
/// `build.razed`: what was asked to be deleted is gone.
pub const RAZED: &str = "razed";
/// `build.refused`: a tool, a platform, the opening of a volume or a raze was
/// asked for and not given.
pub const REFUSED: &str = "refused";
/// `build.history`: whether there is a change to take back and one to put
/// back, whenever that changes.
pub const HISTORY: &str = "history";
/// `build.copied`: what was copied: how many cells and parts it lays,
/// whether something built goes on past the reach and is cut there, and the
/// files the parts show, by name; with, for a build read from a file, the first byte and
/// how many of each in it.
pub const COPIED: &str = "copied";
/// `build.gathered`: all that stands alone, said as what was copied is, to
/// be written.
pub const GATHERED: &str = "gathered";
/// `build.cuts`: the cut set: how high it is, how high it may be, and how
/// many blocks and items stand under it, as `now`, `null` with none. Whenever that
/// changes.
pub const CUTS: &str = "cuts";
/// `build.unsaved`: whether anything seen alone was changed since it was
/// opened or last written, and `at` which change it stands, whenever either
/// changes. The same `at` again is the same build: a change taken back.
pub const UNSAVED: &str = "unsaved";
/// `build.written`: the first bytes of the file of what was copied, in
/// base64: the bytes of each file it shows follow them, in order.
pub const WRITTEN: &str = "written";
/// `build.needs`: how many of the first bytes of a file it takes to read it.
pub const NEEDS: &str = "needs";
/// `build.brought`: the build in hand: how it is turned, moved and meets the
/// ground, whether it is held still, whether it would land where it is
/// shown, and why not. Whenever that changes, and `null` once it is down.
pub const BROUGHT: &str = "brought";
/// `build.stood`: the build in hand stands, and is in hand no more, or the
/// one to be seen alone does.
pub const STOOD: &str = "stood";

#[derive(Deserialize)]
struct CutAt {
    height: Option<i32>,
}

#[derive(Deserialize)]
struct Take {
    tool: Option<Tool>,
}

#[derive(Deserialize)]
struct Paint {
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

#[derive(Deserialize)]
struct Side {
    side: u32,
}

#[derive(Deserialize)]
struct Lay {
    #[serde(default)]
    base: Base,
}

#[derive(Deserialize)]
struct Seen {
    #[serde(default)]
    stays: bool,
}

#[derive(Deserialize)]
struct CopyOf {
    #[serde(default = "yes")]
    parts: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct Raze {
    #[serde(default = "yes")]
    cells: bool,
    #[serde(default = "yes")]
    parts: bool,
}

#[derive(Deserialize)]
struct Outline {
    on: bool,
}

#[derive(Deserialize)]
struct Reach {
    reach: Option<u32>,
}

#[derive(Deserialize)]
struct Write {
    lengths: Vec<u64>,
    /// What was gathered, else what was copied.
    #[serde(default)]
    whole: bool,
}

#[derive(Deserialize)]
struct Read {
    head: String,
    length: u64,
}

#[derive(Deserialize)]
struct Quarters {
    quarters: i32,
}

#[derive(Deserialize)]
struct Shift {
    by: [i32; 3],
}

#[derive(Deserialize)]
struct Meet {
    footing: Footing,
}

#[derive(Deserialize)]
struct Hold {
    on: bool,
}

#[derive(Deserialize)]
struct Arrived {
    file: String,
}

#[derive(Serialize)]
struct Trying {
    now: Option<Tried>,
}

#[derive(Serialize)]
struct Waits<'a> {
    files: BTreeSet<&'a String>,
}

#[derive(Serialize)]
struct Needs {
    bytes: usize,
}

#[derive(Serialize)]
struct InHand {
    now: Option<Stands>,
}

#[derive(Serialize)]
struct Empty {}

#[derive(Serialize)]
struct Taken {
    cells: usize,
    parts: usize,
    cut: bool,
    files: Vec<String>,
    /// Where each is in the file it was read from: its first byte, and how
    /// many.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    inside: Vec<[u64; 2]>,
}

impl Taken {
    fn of(copied: &Copied, parts: usize, inside: Vec<[u64; 2]>) -> Taken {
        let build = &copied.build;
        Taken {
            cells: build.solid(),
            parts,
            cut: copied.cut,
            files: build.files(),
            inside,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
struct Unsaved {
    on: bool,
    at: u64,
}

#[derive(Serialize)]
struct Written {
    head: String,
    /// The change what was gathered stood at, as `build.unsaved` says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<u64>,
}

#[derive(Deserialize)]
struct Climb {
    solid: bool,
}

#[derive(Serialize)]
struct Hand {
    tool: Option<Tool>,
    paint: u8,
    finish: Finish,
    edge: Edge,
    platform: u32,
    stairs: Stairs,
}

#[derive(Serialize)]
struct Over {
    volume: bool,
}

#[derive(Serialize)]
struct Reached {
    now: Option<Within>,
}

#[derive(Serialize)]
struct CutSet {
    now: Option<Cuts>,
}

#[derive(Serialize)]
struct Drawn {
    size: Option<[u32; 3]>,
}

#[derive(Serialize)]
struct Refused {
    reason: Refusal,
}

#[derive(Serialize)]
struct History {
    undo: bool,
    redo: bool,
}

/// The keys building asks for, by the names it hears them by.
mod key {
    /// Start building with the last tool, or stop.
    pub const BUILD: &str = "build";
    /// Take a tool, which starts building if it was not.
    pub const CREATE: &str = "create";
    pub const DELETE: &str = "delete";
    pub const PAINT: &str = "paint";
    pub const PLATFORM: &str = "platform";
    pub const STAIRS: &str = "stairs";
    pub const VOLUME: &str = "volume";
    /// Each time it goes down, the stroke turns to the next of the three
    /// layers through its start: on its side, then standing one way, then
    /// the other.
    pub const TURN: &str = "turn";
    /// Drop the stroke being drawn, or else stop building.
    pub const CANCEL: &str = "cancel";
}

/// The colours a hand can pick: as many as the world's palette holds.
const PAINTS: u8 = client::PALETTE.len() as u8;
/// Rows of the ground under a platform read in one turn: a platform of 64
/// reads 65 rows of 65 corners, each a sample of the ground in full detail.
const GROUND_ROWS_PER_TURN: usize = 13;
/// Columns of the ground under a copy read in one turn: as many samples as
/// a platform's rows come to.
const GROUND_COLUMNS_PER_TURN: usize = 845;

/// The ground under the square of a platform, read a few rows a turn: the
/// height of each corner of each column, in blocks, row by row.
#[derive(Clone)]
struct Survey {
    seat: Seat,
    /// The square, its top left unsaid.
    square: Platform,
    /// The cells the volume of its plot holds, or would hold once opened.
    /// None where no volume can stand, and no platform be laid.
    room: Option<Span>,
    corners: Vec<f64>,
}

impl Survey {
    /// The square of `2^bits` columns a side that a body's feet are over.
    fn square(feet: Feet, bits: u32) -> Platform {
        let (x, y) = (feet.point.u.floor() as i32, feet.point.v.floor() as i32);
        Platform::over(x, y, bits, 0)
    }

    /// The square of `2^bits` columns a side that a body's feet are over,
    /// with none of its ground read.
    fn under(feet: Feet, bits: u32, host: &Host<'_>) -> Survey {
        let square = Survey::square(feet, bits);
        let across = square.side as usize + 1;
        Survey {
            seat: feet.seat,
            square,
            room: host.room(feet.seat, feet.point).ok(),
            corners: Vec::with_capacity(across * across),
        }
    }

    /// Whether it is of the square of `2^bits` columns a side that a body's
    /// feet are over.
    fn is_under(&self, feet: Feet, bits: u32) -> bool {
        self.seat == feet.seat && self.square == Survey::square(feet, bits)
    }

    fn across(&self) -> usize {
        self.square.side as usize + 1
    }

    /// Whether every corner of every column is read.
    fn read(&self) -> bool {
        self.corners.len() >= self.across() * self.across()
    }

    /// Reads up to `rows` more rows of the ground. True once all is read.
    fn more(&mut self, host: &Host<'_>, rows: usize) -> bool {
        let across = self.across();
        let [x0, y0] = self.square.corner;
        let read = self.corners.len() / across;
        for row in read..(read.saturating_add(rows)).min(across) {
            self.corners.extend((0..across).map(|dx| {
                let (u, v) = (x0 + dx as i32, y0 + row as i32);
                let point = SurfacePoint::new(self.seat.sector(), f64::from(u), f64::from(v));
                host.ground(self.seat, point)
            }));
        }
        self.read()
    }

    /// The platform a body with its feet `feet` cells high is given on this
    /// square: its top is the higher of the highest ground under it and the
    /// feet. Over that ground, never level with it, or the two would be drawn
    /// in one another: a floor is as high as a cell's edge.
    fn platform(&self, feet: i32) -> Platform {
        let highest = self.corners.iter().copied().fold(f64::MIN, f64::max);
        Platform {
            top: (highest.floor() as i32 + 1).max(feet),
            ..self.square
        }
    }

    /// The lowest ground at the foot of a column, in cells: a base reaches
    /// it, so no ground shows under it.
    fn foot(&self, x: i32, y: i32) -> i32 {
        let across = self.across();
        let [x0, y0] = self.square.corner;
        let (dx, dy) = ((x - x0) as usize, (y - y0) as usize);
        let at = |dx: usize, dy: usize| self.corners[dy * across + dx];
        let lowest = at(dx, dy)
            .min(at(dx + 1, dy))
            .min(at(dx, dy + 1))
            .min(at(dx + 1, dy + 1));
        lowest.floor() as i32
    }
}

/// How high a body's feet stand, in cells. To the nearest, so a body on a
/// slab is given the next one level with it, whichever side of the cell's
/// edge its feet are.
fn level(feet: Feet) -> i32 {
    (feet.height_m / BLOCK_M).round() as i32
}

/// A platform asked for, whose ground is still being read.
struct Laying {
    survey: Survey,
    base: Base,
    paint: u8,
    /// How high the feet of the one who asked stand, in cells: the slab
    /// stands no lower.
    feet: i32,
}

/// The tool in hand and what it is drawing.
pub struct Build {
    tool: Option<Tool>,
    /// The tool taken last, which starting to build again takes. The volume
    /// tool the first time: a stroke starts in a volume, and it opens one.
    last_tool: Tool,
    /// The colour in hand, its finish and its edge: the paint a stroke lays.
    paint: u8,
    finish: Finish,
    edge: Edge,
    /// The side of the next platform, in cells, as a power of two.
    platform_bits: u32,
    aim: Option<Aim>,
    stroke: Option<Stroke>,
    using: bool,
    /// Whether the key that turns a stroke was down last turn: a stroke
    /// turns as it goes down.
    turning: bool,
    /// How many times the stroke being drawn, or the next one, was turned.
    turned: usize,
    /// The platform asked for whose ground is still being read.
    laying: Option<Laying>,
    /// The ground under the square the body is over, read while the
    /// platform tool is in hand: what the slab of the next one is shown by.
    survey: Option<Survey>,
    /// Whether laying a slab would make a cell, as last worked out: the
    /// slab, and the count of the cells' changes it was read at.
    lays: Option<(Span, u64, bool)>,
    /// How far around the body a copy takes, in blocks.
    reach: u32,
    /// Whether what a copy or a raze would take is shown, what of it is
    /// counted, and what was last said of it.
    reaching: bool,
    counting: Option<Counting>,
    within: Option<Within>,
    /// Whether the volume that would open is shown.
    outlining: bool,
    /// The cut set across what is seen alone, and what was last said of it.
    cutting: Option<Cutting>,
    cuts: Option<Cuts>,
    /// The copy asked for whose ground is still being read.
    copying: Option<Copying>,
    /// What was copied last.
    copied: Option<Copied>,
    /// The build in hand to be stood, and what was last said of it.
    standing: Option<Standing>,
    stands: Option<Stands>,
    /// The parts of it that wait for a file, and where the changes stood
    /// before it, while the world is standing it.
    landing: Option<(Seat, Vec<Part>, u64)>,
    /// The build that landed and is not kept yet, and what was last said.
    trial: Option<Trial>,
    tried: Option<Tried>,
    /// What of the builds kept still waits for its files.
    waiting: Vec<Waiting>,
    /// What stands alone as it came from its file.
    stood: Option<Stood>,
    /// All that stands alone, gathered to be saved, and where the changes
    /// stood then.
    whole: Option<(Copied, u64)>,
    /// Where the changes stood when what is seen alone was last saved, and
    /// whether any was not, as last said. `None` in a world.
    saved: Option<u64>,
    unsaved: Option<Unsaved>,
    /// How the next flight of stairs is made, and the one ahead of the body.
    stairs: Stairs,
    flight: Option<Flight>,
    /// Whether the world is doing what was asked as several ops: a raze, or
    /// a flight of stairs.
    asked: bool,
    /// Whether that is a raze.
    razing: bool,
    /// The clock at the last turn, seconds.
    now_s: f64,
    /// Whether a volume stood under the body, as last said.
    over: bool,
    /// How many cells the stroke being drawn covered each way, as last said.
    drawn: Option<[u32; 3]>,
    /// Whether there was a change to take back and one to put back, as last
    /// said.
    history: (bool, bool),
}

impl Default for Build {
    fn default() -> Self {
        Build {
            tool: None,
            last_tool: Tool::Platform,
            paint: 0,
            finish: Finish::Matte,
            edge: Edge::None,
            platform_bits: 4,
            aim: None,
            stroke: None,
            using: false,
            turning: false,
            turned: 0,
            laying: None,
            survey: None,
            lays: None,
            reach: REACHES[1],
            reaching: false,
            counting: None,
            within: None,
            outlining: false,
            cutting: None,
            cuts: None,
            copying: None,
            copied: None,
            standing: None,
            stands: None,
            landing: None,
            trial: None,
            tried: None,
            waiting: Vec::new(),
            asked: false,
            razing: false,
            stairs: Stairs::default(),
            stood: None,
            whole: None,
            saved: None,
            unsaved: None,
            flight: None,
            now_s: 0.0,
            over: false,
            drawn: None,
            history: (false, false),
        }
    }
}

/// The plugin as a shell plugs it in.
pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Build::default())
}

impl Build {
    /// The side of the platform that is laid next, in cells.
    fn platform(&self) -> u32 {
        1 << self.platform_bits
    }

    /// Picks the side of the platform that is laid next: the one on offer
    /// nearest to `side` cells.
    fn set_platform(&mut self, side: u32) {
        let nearest = PLATFORMS.into_iter().min_by_key(|on| on.abs_diff(side));
        self.platform_bits = nearest.unwrap_or(PLATFORMS[0]).trailing_zeros();
    }

    fn set_paint(&mut self, paint: u8) {
        self.paint = paint.min(PAINTS - 1);
    }

    /// The paint a stroke lays, and a platform is made of: the colour in
    /// hand, in its finish, with its edge.
    fn made_of(&self) -> u8 {
        let paint = voxel::Paint {
            color: self.paint,
            finish: self.finish,
            edge: self.edge,
        };
        paint.byte()
    }

    /// Takes a tool or puts it down. A stroke half drawn is dropped. With a
    /// tool in hand the pointer is this plugin's, and the body flies through
    /// what it builds.
    fn take(&mut self, tool: Option<Tool>, host: &mut Host<'_>) {
        if tool.is_some() && !host.may_change() {
            return refuse(host, Refusal::Level);
        }
        self.tool = tool;
        if let Some(tool) = tool {
            self.last_tool = tool;
        }
        self.stroke = None;
        self.flight = None;
        self.turned = 0;
        self.aim = None;
        host.point(tool.is_some());
        host.pass(tool.is_some());
        if tool.is_none() {
            host.preview(None);
            host.guide(&[]);
            self.survey = None;
            self.lays = None;
        }
        // The box of a copy and a volume to open are the volume tool's to
        // show.
        if tool != Some(Tool::Volume) {
            self.reaching = false;
            self.outlining = false;
            self.set_cut(None, host);
        }
        self.say_hand(host);
    }

    /// Drops the stroke being drawn, if there is one. True when there was.
    fn cancel(&mut self) -> bool {
        self.turned = 0;
        self.stroke.take().is_some()
    }

    fn undo(&mut self, host: &mut Host<'_>) {
        self.stroke = None;
        // Undone as it is tried, it is back in hand, as any adjusting is.
        if self.adjusts(host) {
            if let Err(refusal) = self.adjust(host) {
                refuse(host, refusal);
            }
            return self.say_trying(host);
        }
        if let Err(refusal) = host.take_back() {
            refuse(host, refusal.into());
        }
        self.say_history(host);
    }

    fn redo(&mut self, host: &mut Host<'_>) {
        self.stroke = None;
        if self.standing.is_some() {
            return;
        }
        if let Err(refusal) = host.put_back() {
            refuse(host, refusal.into());
        }
        self.say_history(host);
    }

    fn say_hand(&self, host: &mut Host<'_>) {
        host.emit(
            HAND,
            &Hand {
                tool: self.tool,
                paint: self.paint,
                finish: self.finish,
                edge: self.edge,
                platform: self.platform(),
                stairs: self.stairs,
            },
        );
    }

    /// Whether a volume stands under the body.
    fn is_over(host: &Host<'_>) -> bool {
        let feet = host.feet();
        host.cells().covers(feet.seat, feet.point)
    }

    /// Says whether a volume stands under the body, when that changed.
    fn say_over(&mut self, host: &mut Host<'_>) {
        let volume = Build::is_over(host);
        if volume != self.over {
            self.over = volume;
            host.emit(OVER, &Over { volume });
        }
    }

    /// Says how many cells the stroke being drawn covers, when that changed.
    fn say_stroke(&mut self, host: &mut Host<'_>) {
        let size = self.stroke.map(|stroke| stroke.span().size());
        if size != self.drawn {
            self.drawn = size;
            host.emit(STROKE, &Drawn { size });
        }
    }

    /// Stands the flight of stairs shown ahead of the body.
    fn climb(&mut self, solid: bool, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        if self.asked || self.landing.is_some() {
            return Err(Refusal::Busy);
        }
        let flight = self.flight.as_ref().ok_or(Refusal::Steps)?;
        let build = flight.build(host, self.made_of(), solid)?;
        // A body where the flight passes stands on it.
        let floor_m = flight.floor_m(host.feet());
        host.bring(flight.seat(), build)?;
        self.asked = true;
        if let Some(floor_m) = floor_m {
            host.lift(floor_m);
        }
        Ok(())
    }

    /// Deletes what stands within reach of the body: the cells, the parts, or
    /// both.
    fn raze(&mut self, cells: bool, parts: bool, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        if self.asked || self.landing.is_some() {
            return Err(Refusal::Busy);
        }
        let feet = host.feet();
        let (seat, span) = (feet.seat, copy::around(feet, self.reach));
        if !host.cells().come() || host.cells().wanting(seat, span) {
            return Err(Refusal::Far);
        }
        let stands =
            raze::any_cell(seat, span, host) || host.cells().empties(seat, span).next().is_some();
        let cells = (cells && stands).then_some(span);
        let parts: Vec<PartId> = raze::parts_over(seat, span, host)
            .filter(|_| parts)
            .map(|(id, _)| id)
            .collect();
        if cells.is_none() && parts.is_empty() {
            return Err(Refusal::Empty);
        }
        // What was half done there goes with it.
        self.cancel();
        self.laying = None;
        host.raze(seat, cells, &parts)?;
        (self.asked, self.razing) = (true, true);
        Ok(())
    }

    /// Opens the volume of the plot the body is over, with nothing built in
    /// it: room to build in, where a stroke starts on the ground.
    fn open(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        let feet = host.feet();
        Ok(host.open(feet.seat, feet.point)?)
    }

    /// Shows where cells are while a tool is in hand: the volume the body is
    /// in, as room to build in, and with the platform tool the slab one
    /// would lay where the body stands, in the colour in hand, wherever
    /// laying it would make a cell. The ground under the slab is read `rows`
    /// rows a turn, and the slab shows once all of it is.
    fn guide(&mut self, host: &mut Host<'_>, rows: usize) {
        if self.tool.is_none() || self.standing.is_some() {
            return;
        }
        if self.cutting.is_some() {
            return self.show_cut(host);
        }
        let feet = host.feet();
        let seat = feet.seat;
        let stands = host.cells().bounds_over(seat, feet.point);
        let room = stands.or_else(|| self.outlined(feet, host));
        let room = room.map(|span| Guide {
            seat,
            span,
            paint: None,
        });
        // What a copy would take is shown in place of the volume.
        if self.reaching {
            let span = copy::shown(feet, self.reach);
            let paint = None;
            return host.guide(&[Guide { seat, span, paint }]);
        }
        let slab = match self.tool {
            Some(Tool::Platform) => self.slab(feet, host, rows),
            _ if self.outlining => None,
            _ => {
                self.survey = None;
                None
            }
        };
        let slab = slab.map(|span| Guide {
            seat,
            span,
            paint: Some(self.paint),
        });
        let steps = self.flight.iter().flat_map(|flight| {
            let seat = flight.seat();
            let paint = Some(self.paint);
            let treads = flight.treads().iter();
            treads.map(move |&span| Guide { seat, span, paint })
        });
        let guides: Vec<Guide> = room.into_iter().chain(slab).chain(steps).collect();
        host.guide(&guides);
    }

    /// The volume that would open under the body, while it is shown.
    fn outlined(&mut self, feet: Feet, host: &Host<'_>) -> Option<Span> {
        if !self.outlining {
            return None;
        }
        // The square of a plot is read once, and held while the body is in it.
        if !matches!(&self.survey, Some(held) if held.is_under(feet, client::PLOT_BITS)) {
            self.survey = Some(Survey::under(feet, client::PLOT_BITS, host));
        }
        self.survey.as_ref()?.room
    }

    /// The slab of the platform a body would be given where it stands, once
    /// the ground under it is read, `rows` more rows of it now, when laying
    /// it would make a cell.
    fn slab(&mut self, feet: Feet, host: &Host<'_>, rows: usize) -> Option<Span> {
        let bits = self.platform_bits;
        if !matches!(&self.survey, Some(held) if held.is_under(feet, bits)) {
            self.survey = Some(Survey::under(feet, bits, host));
        }
        let survey = self.survey.as_mut()?;
        let room = survey.room?;
        // A platform being laid has the turn's reading of the ground.
        if !survey.read() && (self.laying.is_some() || !survey.more(host, rows)) {
            return None;
        }
        let feet = level(feet);
        if feet > room.max[2] + 1 {
            return None;
        }
        let slab = survey.platform(feet).slab();
        let (cells, seat) = (host.cells(), survey.seat);
        let revision = cells.revision();
        let lays = match self.lays {
            Some((span, at, lays)) if span == slab && at == revision => lays,
            _ => slab.cells().any(|cell| cells.cell(seat, cell).is_air()),
        };
        self.lays = Some((slab, revision, lays));
        lays.then_some(slab)
    }

    /// Shows what a copy would take, `reach` blocks each way of the body,
    /// or shows it no more.
    fn set_reach(&mut self, reach: Option<u32>) {
        self.reaching = reach.is_some();
        if let Some(reach) = reach {
            let nearest = REACHES.into_iter().min_by_key(|on| on.abs_diff(reach));
            self.reach = nearest.unwrap_or(REACHES[0]);
        }
    }

    /// Counts what stands within the reach shown, up to so many chunks now,
    /// and says it when that changed.
    fn say_within(&mut self, host: &mut Host<'_>, chunks: Option<usize>) {
        let shown = self.reaching && self.tool.is_some() && self.standing.is_none();
        let within = shown.then(|| {
            let feet = host.feet();
            let span = copy::around(feet, self.reach);
            raze::count(&mut self.counting, feet.seat, span, host, chunks)
        });
        if within.is_none() {
            self.counting = None;
        }
        if within != self.within {
            self.within = within;
            host.emit(WITHIN, &Reached { now: within });
        }
    }

    /// Copies what stands within reach of the body, with its parts or without.
    fn copy(&mut self, parts: bool, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        self.copying = Some(Copying::of(host.feet(), self.reach, parts, host)?);
        Ok(())
    }

    /// Reads up to `columns` more columns of the ground under what is being
    /// copied, and says what was copied once all of it is read.
    fn read_copy(&mut self, host: &mut Host<'_>, columns: usize) {
        let copying = self.copying.as_mut();
        let Some(copied) = copying.and_then(|copying| copying.more(host, columns)) else {
            return;
        };
        self.copying = None;
        self.take_copied(copied, Vec::new(), host);
    }

    /// Keeps what was copied, and says what it is.
    fn take_copied(&mut self, copied: Copied, inside: Vec<[u64; 2]>, host: &mut Host<'_>) {
        let parts = copied.build.carried().count();
        host.emit(COPIED, &Taken::of(&copied, parts, inside));
        self.copied = Some(copied);
    }

    /// Reads a build from the first bytes of a file, as what was copied.
    fn read(&mut self, head: &[u8], length: u64, host: &mut Host<'_>) -> Result<(), Refusal> {
        let bytes = buildfile::needs(head)?;
        if head.len() < bytes && (head.len() as u64) < length {
            host.emit(NEEDS, &Needs { bytes });
            return Ok(());
        }
        let opened = buildfile::open(head, length)?;
        if opened.build.is_empty() {
            return Err(Refusal::Nothing);
        }
        let inside = |name: &String| {
            let held = opened.files.iter().find(|held| held.name == *name);
            held.map(|held| [held.bytes.start, held.bytes.end - held.bytes.start])
        };
        let files = opened.build.files();
        let inside: Option<Vec<[u64; 2]>> = files.iter().map(inside).collect();
        let inside = inside.ok_or(Refusal::Damaged)?;
        let copied = Copied {
            build: opened.build,
            cut: false,
            brings: files.into_iter().collect(),
        };
        self.copying = None;
        self.take_copied(copied, inside, host);
        Ok(())
    }

    /// Takes what was copied in hand, to stand it.
    fn bring(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        if self.landing.is_some() {
            return Err(Refusal::Busy);
        }
        let copied = self.copied.as_ref().ok_or(Refusal::Nothing)?;
        let build = copied.build.to_carry();
        if build.is_empty() {
            return Err(Refusal::Nothing);
        }
        let brings = copied.brings.clone();
        // One still tried is kept: there is one in hand, or one tried.
        self.keep(host);
        self.standing = Some(Standing::of(build, brings));
        self.cancel();
        self.reaching = false;
        self.set_cut(None, host);
        host.preview(None);
        host.point(false);
        Ok(())
    }

    /// Shows what was copied alone, in place of what was before.
    fn see_alone(&mut self, stays: bool, host: &mut Host<'_>) -> Result<(), Refusal> {
        let feet = host.alone_over().ok_or(Refusal::World)?;
        let copied = self.copied.as_ref().ok_or(Refusal::Nothing)?;
        let [x, y] = [feet.point.u, feet.point.v].map(|n| n.floor() as i32);
        let over = (feet.seat, [x, y, level(feet)]);
        let before = stays.then(|| {
            let stood = self.stood.as_ref();
            stood.map_or_else(|| copy::under(feet), |stood| stood.at)
        });
        let (build, span, stood) = Standing::stood(copied.build.clone(), host, over, before)?;
        let tool = self.tool.filter(|_| stays && host.has_body());
        self.rest(host);
        self.waiting.clear();
        self.stood = Some(stood);
        host.see_alone(build, span, stays);
        if tool.is_some() {
            self.take(tool, host);
        }
        self.saved = Some(host.history_mark());
        // Said again, though it be the same: another build stands there.
        self.unsaved = None;
        self.say_unsaved(host);
        host.emit(STOOD, &Empty {});
        Ok(())
    }

    /// Sets a cut across what is seen alone, or none.
    fn cut(&mut self, height: Option<i32>, host: &mut Host<'_>) -> Result<(), Refusal> {
        if height.is_some() && !host.may_change() {
            return Err(Refusal::Level);
        }
        if height.is_some() && !host.is_alone() {
            return Err(Refusal::World);
        }
        if height.is_none() || self.tool == Some(Tool::Volume) {
            self.set_cut(height, host);
        }
        Ok(())
    }

    fn set_cut(&mut self, height: Option<i32>, host: &mut Host<'_>) {
        match (&mut self.cutting, height) {
            (Some(cutting), Some(height)) => cutting.set(height),
            (None, Some(height)) => {
                self.reaching = false;
                self.cutting = Cutting::at(height, host);
            }
            (_, None) => {
                if self.cutting.take().is_some() {
                    host.preview(None);
                    host.guide(&[]);
                }
            }
        }
        self.say_cuts(host);
    }

    /// Takes away what stands under the cut set, which is then none.
    fn cut_off(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        let under = self.cutting.as_ref().and_then(Cutting::under);
        let under = under.ok_or(Refusal::Nothing)?;
        self.set_cut(None, host);
        Ok(host.cut(under)?)
    }

    /// Counts what stands again once it changed, and shows what would leave.
    fn show_cut(&mut self, host: &mut Host<'_>) {
        let Some(cutting) = &mut self.cutting else {
            return;
        };
        if cutting.stale(host) {
            self.cutting = Cutting::at(cutting.height(), host);
            self.say_cuts(host);
        }
        if let Some(cutting) = &self.cutting {
            cutting.show(host);
        }
    }

    /// Says what the cut set would take, when that changed.
    fn say_cuts(&mut self, host: &mut Host<'_>) {
        let cuts = self.cutting.as_ref().map(Cutting::cuts);
        if cuts != self.cuts {
            self.cuts = cuts;
            host.emit(CUTS, &CutSet { now: cuts });
        }
    }

    /// Gathers all that stands alone, to be saved, and says what it is.
    fn gather(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        let home = host.alone_over().ok_or(Refusal::World)?;
        let mut copying = Copying::whole(home, self.stood.clone(), host)?;
        let copied = copying.more(host, usize::MAX).ok_or(Refusal::Busy)?;
        let parts = copied.build.parts().len();
        host.emit(GATHERED, &Taken::of(&copied, parts, Vec::new()));
        self.whole = Some((copied, host.history_mark()));
        Ok(())
    }

    /// Says whether anything seen alone was changed since it was saved, and
    /// at which change it stands, when either changed.
    fn say_unsaved(&mut self, host: &mut Host<'_>) {
        if !host.is_alone() {
            return;
        }
        let at = host.history_mark();
        let on = *self.saved.get_or_insert(at) != at;
        let unsaved = Some(Unsaved { on, at });
        if unsaved != self.unsaved {
            self.unsaved = unsaved;
            host.emit(UNSAVED, &unsaved);
        }
    }

    /// Does something to the build in hand, unless the world is standing it.
    fn on_standing(&mut self, host: &mut Host<'_>, act: impl FnOnce(&mut Standing, &Host<'_>)) {
        match &mut self.standing {
            _ if self.landing.is_some() => refuse(host, Refusal::Busy),
            Some(standing) => act(standing, host),
            None => refuse(host, Refusal::Nothing),
        }
    }

    /// Puts the build in hand down.
    fn put_down(&mut self, host: &mut Host<'_>) {
        if self.standing.take().is_some() {
            self.show_none(host);
        }
        self.say_standing(host);
    }

    /// Shows no build in hand.
    fn show_none(&mut self, host: &mut Host<'_>) {
        host.show_build(None);
        host.guide(&[]);
        host.point(self.tool.is_some());
        self.say_standing(host);
    }

    /// Whether the build being tried may be taken back in hand.
    fn adjusts(&self, host: &Host<'_>) -> bool {
        let trial = self.trial.as_ref();
        trial.is_some_and(|trial| trial.state(host).adjusts)
    }

    /// Takes the build being tried back in hand, where it stood.
    fn adjust(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !self.adjusts(host) {
            return Err(Refusal::Nothing);
        }
        if self.trial.as_ref().is_some_and(Trial::landed) {
            host.take_back()?;
        }
        self.standing = self.trial.take().map(|trial| trial.standing);
        self.cancel();
        host.preview(None);
        host.point(false);
        if let Some(standing) = &self.standing {
            host.show_build(standing.shown());
        }
        self.say_standing(host);
        self.say_history(host);
        Ok(())
    }

    /// Keeps the build being tried, if one is: what of it waits for a file
    /// lands as the files come.
    fn keep(&mut self, host: &mut Host<'_>) {
        if let Some(trial) = self.trial.take() {
            self.waiting.push(trial.waiting);
        }
        self.say_trying(host);
    }

    /// Lands what waited for a file that came, and lets go of what waits for
    /// a build that was undone.
    fn land_waiting(&mut self, host: &mut Host<'_>) {
        let kept = self.waiting.len();
        self.waiting.retain(|waiting| waiting.stands(host));
        if self.waiting.len() < kept {
            self.say_waits(host);
        }
        for waiting in &mut self.waiting {
            waiting.land(host);
        }
        self.waiting.retain(|waiting| !waiting.is_empty());
    }

    fn say_waits(&self, host: &mut Host<'_>) {
        let files = self.waiting.iter().flat_map(Waiting::files).collect();
        host.emit(WAITS, &Waits { files });
    }

    /// Says whether a build is being tried, when that changed.
    fn say_trying(&mut self, host: &mut Host<'_>) {
        let now = self.trial.as_ref().map(|trial| trial.state(host));
        if now != self.tried {
            self.tried = now;
            host.emit(TRYING, &Trying { now });
        }
    }

    /// Works out where the build in hand would stand, `columns` columns of
    /// ground a turn, shows it there, and lands it once it is asked for.
    fn stand(&mut self, host: &mut Host<'_>, dt_s: f64, columns: usize) {
        if self.asked
            && let Some(ended) = host.take_brought()
        {
            self.asked = false;
            match (core::mem::take(&mut self.razing), ended) {
                (true, Ok(())) => host.emit(RAZED, &Empty {}),
                (false, Ok(())) => {}
                // One change is kept to be taken back up to a weight.
                (true, Err(code)) if code == "size" => refuse(host, Refusal::Much),
                (_, Err(code)) => refuse(host, refused_by(&code)),
            }
        }
        if self.landing.is_some()
            && let Some(ended) = host.take_brought()
            && let Some((seat, parts, before)) = self.landing.take()
        {
            match ended {
                Ok(()) => {
                    self.trial = self.standing.take().map(|standing| Trial {
                        standing,
                        waiting: Waiting::of(seat, parts, before, host),
                    });
                    self.show_none(host);
                    host.emit(STOOD, &Empty {});
                }
                Err(code) => refuse(host, refused_by(&code)),
            }
        }
        let landing = self.landing.is_some();
        let Some(standing) = self.standing.as_mut().filter(|_| !landing) else {
            return;
        };
        if standing.turn_over(host, dt_s, columns) {
            host.show_build(standing.shown());
        }
        // Until it is shown whole, the box it stands in.
        let boxed = standing.shown().is_none().then(|| standing.around(host));
        let boxed = boxed.map(|(seat, span)| Guide {
            seat,
            span,
            paint: None,
        });
        host.guide(boxed.as_slice());
        match standing.take_wanted() {
            Some(Ok(Landing {
                seat,
                build,
                waiting,
            })) => {
                let before = host.history_mark();
                match host.bring(seat, build) {
                    Ok(()) => self.landing = Some((seat, waiting, before)),
                    Err(refusal) => refuse(host, refusal.into()),
                }
            }
            Some(Err(refusal)) => refuse(host, refusal),
            None => {}
        }
        self.say_standing(host);
    }

    /// Says how the build in hand is, when that changed.
    fn say_standing(&mut self, host: &mut Host<'_>) {
        let now = self.standing.as_ref().map(Standing::state);
        if now != self.stands {
            self.stands = now;
            host.emit(BROUGHT, &InHand { now });
        }
    }

    /// Writes what was copied to a file, or all that was gathered, but the
    /// bytes of the files it shows, which are `lengths` long. What was
    /// gathered is saved then.
    fn write(&mut self, lengths: &[u64], whole: bool, host: &mut Host<'_>) {
        let (written, mark) = match (whole, &self.whole, &self.copied) {
            (true, Some((all, mark)), _) => (all.build.write(lengths), Some(*mark)),
            (false, _, Some(copied)) => (copied.build.to_carry().write(lengths), None),
            _ => return refuse(host, Refusal::Nothing),
        };
        match written {
            Ok(head) => {
                if mark.is_some() {
                    self.saved = mark;
                    self.whole = None;
                }
                let head = copy::base64(&head);
                host.emit(WRITTEN, &Written { head, at: mark });
            }
            Err(buildfile::Refusal::Size) => refuse(host, Refusal::Size),
            Err(_) => host.reject("a length for each file of the copy".to_owned()),
        }
    }

    /// Says whether there is a change to take back or to put back, when that
    /// changed.
    /// Whether there is a change to take back, and one to put back: what is
    /// in hand again is not put back beside itself.
    fn changes(&self, host: &Host<'_>) -> (bool, bool) {
        let (undo, redo) = host.history();
        (undo, redo && self.standing.is_none())
    }

    fn say_history(&mut self, host: &mut Host<'_>) {
        let history = self.changes(host);
        if history != self.history {
            self.history = history;
            let (undo, redo) = history;
            host.emit(HISTORY, &History { undo, redo });
        }
    }

    /// Asks for a platform where the body stands.
    fn lay(&mut self, base: Base, host: &mut Host<'_>) -> Result<(), Refusal> {
        self.lay_at(host.feet(), base, host)
    }

    /// Asks for a platform where a body's feet are, opening the volume of
    /// its plot if none stands there: a slab of the side picked, in the
    /// paint in hand, on `base` down to the ground. Its top is the higher of
    /// the highest ground under it and the feet: feet on the ground, the
    /// ground decides, as it does on a slope; a body in the air, or standing
    /// on what is built, is given the slab where it stands. The ground under
    /// it is read a few rows a turn and the platform lands when all of it is
    /// read, one change like any other, taken back as one. A platform asked
    /// for while another is being read takes its place.
    fn lay_at(&mut self, feet: Feet, base: Base, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        host.open(feet.seat, feet.point)?;
        // A slab is the cell under its top, and a volume ends where it ends.
        let ceiling = host
            .cells()
            .bounds_over(feet.seat, feet.point)
            .map_or(i32::MAX, |held| held.max[2] + 1);
        if level(feet) > ceiling {
            return Err(Refusal::High);
        }
        // The ground the slab was shown by is read already, or partly.
        let bits = self.platform_bits;
        let survey = match &self.survey {
            Some(held) if held.is_under(feet, bits) => held.clone(),
            _ => Survey::under(feet, bits, host),
        };
        self.laying = Some(Laying {
            survey,
            base,
            paint: self.made_of(),
            feet: level(feet),
        });
        Ok(())
    }

    /// Reads up to `rows` more rows of the ground under the platform being
    /// laid, and lays it once every corner of every column is read: the
    /// gestures it comes to, as one change, and the body lifted onto its
    /// slab. The height of its top, in cells, when it landed.
    fn read_ground(&mut self, host: &mut Host<'_>, rows: usize) -> Option<i32> {
        if !self.laying.as_mut()?.survey.more(host, rows) {
            return None;
        }
        let Laying {
            survey,
            base,
            paint,
            feet,
        } = self.laying.take()?;
        let platform = survey.platform(feet);
        let gestures = platform.gestures(base.kind(), |x, y| survey.foot(x, y), paint);
        match host.apply(survey.seat, &gestures) {
            Ok(_) => host.lift(f64::from(platform.top) * BLOCK_M),
            Err(refusal) => refuse(host, refusal.into()),
        }
        Some(platform.top)
    }
}

fn refuse(host: &mut Host<'_>, reason: Refusal) {
    host.emit(REFUSED, &Refused { reason });
}

impl Plugin for Build {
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
            TAKE => {
                if let Some(Take { tool }) = read(body, host) {
                    self.take(tool, host);
                }
            }
            TOGGLE => self.key(key::BUILD, host),
            PAINT => {
                if let Some(Paint { paint }) = read(body, host) {
                    self.set_paint(paint);
                    self.say_hand(host);
                }
            }
            FINISH => {
                if let Some(Finished { finish }) = read(body, host) {
                    self.finish = finish;
                    self.say_hand(host);
                }
            }
            EDGE => {
                if let Some(Edged { edge }) = read(body, host) {
                    self.edge = edge;
                    self.say_hand(host);
                }
            }
            PLATFORM => {
                if let Some(Side { side }) = read(body, host) {
                    self.set_platform(side);
                    self.say_hand(host);
                }
            }
            STAIRS => {
                if let Some(stairs) = read::<Stairs>(body, host) {
                    self.stairs = stairs.on_offer();
                    self.say_hand(host);
                }
            }
            CLIMB => {
                if let Some(Climb { solid }) = read(body, host)
                    && let Err(reason) = self.climb(solid, host)
                {
                    refuse(host, reason);
                }
            }
            LAY => {
                if let Some(Lay { base }) = read(body, host)
                    && let Err(reason) = self.lay(base, host)
                {
                    refuse(host, reason);
                }
            }
            OPEN => {
                if let Err(reason) = self.open(host) {
                    refuse(host, reason);
                }
            }
            RAZE => {
                if let Some(Raze { cells, parts }) = read(body, host)
                    && let Err(reason) = self.raze(cells, parts, host)
                {
                    refuse(host, reason);
                }
            }
            OUTLINE => {
                if let Some(Outline { on }) = read(body, host) {
                    self.outlining = on && self.tool == Some(Tool::Volume);
                }
            }
            REACH => {
                if let Some(Reach { reach }) = read(body, host) {
                    if reach.is_some() {
                        self.set_cut(None, host);
                    }
                    self.set_reach(reach);
                }
            }
            ALONE => {
                if let Some(Seen { stays }) = read(body, host)
                    && let Err(reason) = self.see_alone(stays, host)
                {
                    refuse(host, reason);
                }
            }
            COPY => {
                if let Some(CopyOf { parts }) = read(body, host)
                    && let Err(reason) = self.copy(parts, host)
                {
                    refuse(host, reason);
                }
            }
            CUT => {
                if let Some(CutAt { height }) = read(body, host)
                    && let Err(reason) = self.cut(height, host)
                {
                    refuse(host, reason);
                }
            }
            CUT_OFF => {
                if let Err(reason) = self.cut_off(host) {
                    refuse(host, reason);
                }
            }
            GATHER => {
                if let Err(reason) = self.gather(host) {
                    refuse(host, reason);
                }
            }
            WRITE => {
                if let Some(Write { lengths, whole }) = read(body, host) {
                    self.write(&lengths, whole, host);
                }
            }
            READ => {
                if let Some(Read { head, length }) = read(body, host) {
                    let Some(head) = copy::from_base64(&head) else {
                        return host.reject("the first bytes of a file in base64".to_owned());
                    };
                    if let Err(reason) = self.read(&head, length, host) {
                        refuse(host, reason);
                    }
                }
            }
            BRING => {
                if let Err(reason) = self.bring(host) {
                    refuse(host, reason);
                }
            }
            TURN => {
                if let Some(Quarters { quarters }) = read(body, host) {
                    self.on_standing(host, |standing, _| standing.turn(quarters));
                }
            }
            SHIFT => {
                if let Some(Shift { by }) = read(body, host) {
                    self.on_standing(host, |standing, _| standing.shift(by));
                }
            }
            MEET => {
                if let Some(Meet { footing }) = read(body, host) {
                    self.on_standing(host, |standing, _| standing.meet(footing));
                }
            }
            HOLD => {
                if let Some(Hold { on }) = read(body, host) {
                    self.on_standing(host, |standing, host| standing.hold(on, host));
                }
            }
            ADJUST => {
                if let Err(reason) = self.adjust(host) {
                    refuse(host, reason);
                }
                self.say_trying(host);
            }
            KEEP => self.keep(host),
            ARRIVED => {
                if let Some(Arrived { file }) = read(body, host) {
                    for waiting in &mut self.waiting {
                        waiting.arrived(&file);
                    }
                    self.land_waiting(host);
                }
            }
            STAND => self.on_standing(host, |standing, host| standing.want(host)),
            DROP => match self.landing.is_some() {
                true => refuse(host, Refusal::Busy),
                false => self.put_down(host),
            },
            UNDO => self.undo(host),
            REDO => self.redo(host),
            STATE => {
                self.say_hand(host);
                self.over = Build::is_over(host);
                host.emit(OVER, &Over { volume: self.over });
                self.history = self.changes(host);
                let (undo, redo) = self.history;
                host.emit(HISTORY, &History { undo, redo });
                self.tried = self.trial.as_ref().map(|trial| trial.state(host));
                host.emit(TRYING, &Trying { now: self.tried });
                if host.is_alone() {
                    if let Some(unsaved) = &self.unsaved {
                        host.emit(UNSAVED, unsaved);
                    }
                    host.emit(CUTS, &CutSet { now: self.cuts });
                }
            }
            _ => host.reject(format!("`{kind}` is no command of build")),
        }
    }

    fn keys(&self) -> Vec<KeyAsk> {
        vec![
            KeyAsk::pressed(key::BUILD, "KeyB"),
            KeyAsk::pressed(key::CREATE, "Digit1"),
            KeyAsk::pressed(key::DELETE, "Digit2"),
            KeyAsk::pressed(key::PAINT, "Digit3"),
            KeyAsk::pressed(key::PLATFORM, "Digit4"),
            KeyAsk::pressed(key::STAIRS, "Digit5"),
            KeyAsk::pressed(key::VOLUME, "Digit6"),
            KeyAsk::pressed(key::CANCEL, "Escape"),
            KeyAsk::held(key::TURN, "AltLeft"),
            KeyAsk::held(key::TURN, "AltRight"),
        ]
    }

    fn key(&mut self, name: &str, host: &mut Host<'_>) {
        match name {
            key::BUILD => {
                let tool = match self.tool {
                    Some(_) => None,
                    None => Some(self.last_tool),
                };
                self.take(tool, host);
            }
            key::CREATE => self.take(Some(Tool::Create), host),
            key::DELETE => self.take(Some(Tool::Delete), host),
            key::PAINT => self.take(Some(Tool::Paint), host),
            key::PLATFORM => self.take(Some(Tool::Platform), host),
            key::STAIRS => self.take(Some(Tool::Stairs), host),
            key::VOLUME => self.take(Some(Tool::Volume), host),
            // A build in hand goes first, then a stroke half drawn, then the
            // tool itself.
            key::CANCEL if self.standing.is_some() => {
                if self.landing.is_none() {
                    self.put_down(host);
                }
            }
            key::CANCEL if !self.cancel() && self.tool.is_some() => self.take(None, host),
            _ => {}
        }
    }

    /// One turn of the tool: what the line of sight through the pointer
    /// meets, the stroke while the button is held, and the gesture when it
    /// is let go. Then a few more rows of the ground under a platform asked
    /// for, and where cells are, for a hand to see.
    fn turn(&mut self, turn: &Turn<'_>, host: &mut Host<'_>) {
        if turn.interrupted {
            self.cancel();
        }
        let dt_s = (turn.now_s - self.now_s).clamp(0.0, 0.1);
        self.now_s = turn.now_s;
        if self.standing.is_none() && self.cutting.is_none() {
            self.handle(turn, host);
        }
        self.say_stroke(host);
        self.stand(host, dt_s, GROUND_COLUMNS_PER_TURN);
        self.land_waiting(host);
        self.say_trying(host);
        self.read_ground(host, GROUND_ROWS_PER_TURN);
        self.read_copy(host, GROUND_COLUMNS_PER_TURN);
        self.guide(host, GROUND_ROWS_PER_TURN);
        self.say_within(host, None);
        if self.tool.is_some() {
            self.say_over(host);
        }
        self.say_history(host);
        self.say_unsaved(host);
    }

    fn busy(&self) -> bool {
        let reading = |survey: &Survey| survey.room.is_some() && !survey.read();
        let placing = self.standing.as_ref().is_some_and(Standing::working);
        placing
            || self.landing.is_some()
            || self.asked
            || self.laying.is_some()
            || self.copying.is_some()
            || self.counting.as_ref().is_some_and(Counting::working)
            || self.survey.as_ref().is_some_and(reading)
    }

    fn carries(&self) -> bool {
        self.standing.is_some()
    }

    fn settle(&mut self, host: &mut Host<'_>) {
        self.read_ground(host, usize::MAX);
        self.read_copy(host, usize::MAX);
        self.stand(host, f64::INFINITY, usize::MAX);
        self.guide(host, usize::MAX);
        self.say_within(host, Some(usize::MAX));
        self.say_history(host);
    }

    fn rest(&mut self, host: &mut Host<'_>) {
        self.laying = None;
        self.copying = None;
        self.landing = None;
        (self.asked, self.razing) = (false, false);
        self.put_down(host);
        // What waits for a file waits for a hand that may place it.
        self.keep(host);
        self.using = false;
        self.over = false;
        if self.tool.is_some() {
            self.take(None, host);
        }
    }

    /// The tool, the reach, the copy and the build in hand are the hand's
    /// own and stay; what the world was asked and what there was to take
    /// back went with the session.
    fn lost(&mut self, host: &mut Host<'_>) {
        self.laying = None;
        self.copying = None;
        self.landing = None;
        (self.asked, self.razing) = (false, false);
        self.using = false;
        self.over = false;
        self.cancel();
        self.flight = None;
        self.survey = None;
        self.lays = None;
        if let Some(standing) = &mut self.standing {
            standing.again();
        }
        self.say_history(host);
    }

    fn back(&mut self, host: &mut Host<'_>) {
        if !host.may_change() {
            return self.rest(host);
        }
        host.point(self.tool.is_some() || self.standing.is_some());
        host.pass(self.tool.is_some());
        self.say_hand(host);
    }

    fn granted(&mut self, host: &mut Host<'_>) {
        if !host.may_change() {
            self.rest(host);
        }
    }
}

#[cfg(test)]
mod tests;
