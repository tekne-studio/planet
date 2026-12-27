//! The build plugin's client half: how a hand arrives at gestures. A tool in
//! hand, a stroke from a click and a drag, a platform where the body stands
//! or a volume opened with nothing in it, the key that turns a stroke and
//! the chord that takes one back. It builds on the planet and on the moon
//! alike: wherever the body stands is a seat. What it lays is a paint: a
//! colour in hand, in a finish, with an edge or none. While it builds it shows where cells are: the
//! volume the body is in, and with the volume tool the slab one would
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
//! {"type":"build.lay","base":"deck"}
//! {"type":"build.open"}
//! {"type":"build.close"}
//! {"type":"build.undo"}
//! {"type":"build.redo"}
//! {"type":"build.reach","reach":128}
//! {"type":"build.copy"}
//! {"type":"build.write","lengths":[10240]}
//! {"type":"build.state"}
//! ```
//!
//! And what it hears:
//!
//! ```json
//! {"type":"build.hand","tool":"create","paint":4,"finish":"glass","edge":"black","platform":32}
//! {"type":"build.over","volume":true}
//! {"type":"build.stroke","size":[12,1,5]}
//! {"type":"build.refused","reason":"sea"}
//! {"type":"build.history","undo":true,"redo":false}
//! {"type":"build.copied","cells":9120,"parts":3,"astray":0,"cut":false,"files":["<sha256>.webp"]}
//! {"type":"build.written","head":"iUJMRA0K..."}
//! ```

mod copy;
mod stroke;

use build_world::Platform;
use client::{Aim, Feet, Guide, Host, KeyAsk, Plugin, Seat, Turn};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use topology::{BLOCK_M, SurfacePoint};
use voxel::Span;
/// How what is laid takes the light, and the line drawn around each of its
/// sides: a cell's own words, said at the seam as the cells say them.
pub use voxel::{Edge, Finish};

use copy::{Copied, Copying, REACHES};
use stroke::Stroke;

/// The plugin's name, its version and the sides a platform can have are said
/// once, by its world half.
pub use build_world::{NAME, PLATFORMS, VERSION};

/// What a hand does while building. Three make a stroke in a volume: fill
/// air with the paint, from what is built, its ground or its sides, empty
/// cells, or repaint what is solid, and one drag is one stroke, however many
/// cells it covers. The fourth works with the volume where the body stands:
/// it opens it, closes it, or shows the slab a platform would lay there
/// until a base is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Create,
    Delete,
    Paint,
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
    /// Building is a builder's and an admin's, and the world named this
    /// session a lower level.
    Level,
    /// No volume stands under the body: there is none to close.
    Empty,
    /// Nothing built stands within reach of the body.
    Nothing,
    /// What stands within reach has not all come from the world yet.
    Far,
    /// More stands within reach than a file holds.
    Size,
}

impl From<client::Refusal> for Refusal {
    fn from(refusal: client::Refusal) -> Refusal {
        match refusal {
            client::Refusal::Level => Refusal::Level,
            client::Refusal::Sea => Refusal::Sea,
            client::Refusal::Seam => Refusal::Seam,
        }
    }
}

/// `build.take`: build with a tool, or stop building with `null`. It builds
/// nothing: a stroke starts in a volume, on what is built or on its ground,
/// and a platform or `build.open` opens one.
pub const TAKE: &str = "take";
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
/// `build.lay`: lays a platform where the body stands, opening the volume of
/// its plot where none stands: a slab as high as the higher of the highest
/// ground under it and the feet, on a base. A deck when the base is left out.
pub const LAY: &str = "lay";
/// `build.open`: opens the volume of the plot the body is over, where none
/// stands, with nothing built in it: room to build in from the ground up.
pub const OPEN: &str = "open";
/// `build.close`: closes the volume the body is over. What was built in it
/// goes with it and its plot is nature again: one change, taken back as one.
pub const CLOSE: &str = "close";
/// `build.undo`: takes back the last change that landed.
pub const UNDO: &str = "undo";
/// `build.redo`: puts back the last change taken back.
pub const REDO: &str = "redo";
/// `build.reach`: shows what a copy would take around the body, this many
/// blocks each way along the ground, or with `null` shows it no more. The
/// reach on offer nearest to it is taken, and the copy uses it.
pub const REACH: &str = "reach";
/// `build.copy`: copies every cell and part within reach of the body,
/// answered with [`COPIED`] once the ground under them is read. It changes
/// nothing in the world. A builder's and an admin's, whoever built what
/// stands there.
pub const COPY: &str = "copy";
/// `build.write`: writes what was copied to a file, given how long each
/// file it shows is, in the order [`COPIED`] named them. Answered with
/// [`WRITTEN`].
pub const WRITE: &str = "write";
/// `build.state`: asks what is in hand, what the body is over and what there
/// is to take back. It changes nothing, and is answered with [`HAND`],
/// [`OVER`] and [`HISTORY`].
pub const STATE: &str = "state";

/// `build.hand`: the tool in hand, `null` when not building, the colour it
/// lays, in which finish and with which edge, and the side of the platform
/// laid next, whenever one changes.
pub const HAND: &str = "hand";
/// `build.over`: whether a volume stands under the body, whenever that
/// changes while building.
pub const OVER: &str = "over";
/// `build.stroke`: how many cells the stroke being drawn covers each way of
/// its seat, across, along and up, and `null` when none is drawn: what a hand
/// counts by. Whenever that changes.
pub const STROKE: &str = "stroke";
/// `build.refused`: a tool, a platform, or the opening or closing of a
/// volume was asked for and not given.
pub const REFUSED: &str = "refused";
/// `build.history`: whether there is a change to take back and one to put
/// back, whenever that changes.
pub const HISTORY: &str = "history";
/// `build.copied`: what was copied: how many cells and parts, how many
/// portals lead to a landmark that is not among them, whether something
/// built goes on past the reach and is cut there, and the files the parts
/// show, by name.
pub const COPIED: &str = "copied";
/// `build.written`: the first bytes of the file of what was copied, in
/// base64: the bytes of each file it shows follow them, in order.
pub const WRITTEN: &str = "written";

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
struct Reach {
    reach: Option<u32>,
}

#[derive(Deserialize)]
struct Write {
    lengths: Vec<u64>,
}

#[derive(Serialize)]
struct Taken {
    cells: usize,
    parts: usize,
    astray: usize,
    cut: bool,
    files: Vec<String>,
}

#[derive(Serialize)]
struct Written {
    head: String,
}

#[derive(Serialize)]
struct Hand {
    tool: Option<Tool>,
    paint: u8,
    finish: Finish,
    edge: Edge,
    platform: u32,
}

#[derive(Serialize)]
struct Over {
    volume: bool,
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
    /// feet.
    fn platform(&self, feet: i32) -> Platform {
        let highest = self.corners.iter().copied().fold(f64::MIN, f64::max);
        Platform {
            top: (highest.ceil() as i32).max(feet),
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
    /// volume tool is in hand: what the slab of the next one is shown by.
    survey: Option<Survey>,
    /// Whether laying a slab would make a cell, as last worked out: the
    /// slab, and the count of the cells' changes it was read at.
    lays: Option<(Span, u64, bool)>,
    /// How far around the body a copy takes, in blocks.
    reach: u32,
    /// Whether what a copy would take is shown.
    reaching: bool,
    /// The copy asked for whose ground is still being read.
    copying: Option<Copying>,
    /// What was copied last.
    copied: Option<Copied>,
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
            last_tool: Tool::Volume,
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
            copying: None,
            copied: None,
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
        self.turned = 0;
        self.aim = None;
        host.point(tool.is_some());
        host.pass(tool.is_some());
        if tool.is_none() {
            host.preview(None);
            host.guide(&[]);
            self.survey = None;
            self.lays = None;
            self.reaching = false;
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
        if let Err(refusal) = host.take_back() {
            refuse(host, refusal.into());
        }
        self.say_history(host);
    }

    fn redo(&mut self, host: &mut Host<'_>) {
        self.stroke = None;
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

    /// Closes the volume the body is over.
    fn close(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        let feet = host.feet();
        // What was half done in it goes with it.
        self.cancel();
        self.laying = None;
        match host.close(feet.seat, feet.point)? {
            true => Ok(()),
            false => Err(Refusal::Empty),
        }
    }

    /// Opens the volume of the plot the body is over, with nothing built in
    /// it: room to build in, where a stroke starts on the ground.
    fn open(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        let feet = host.feet();
        Ok(host.open(feet.seat, feet.point)?)
    }

    /// Shows where cells are while a tool is in hand: the volume the body is
    /// in, as room to build in, and with the volume tool the slab one
    /// would lay where the body stands, in the colour in hand, wherever
    /// laying it would make a cell. The ground under the slab is read `rows`
    /// rows a turn, and the slab shows once all of it is.
    fn guide(&mut self, host: &mut Host<'_>, rows: usize) {
        if self.tool.is_none() {
            return;
        }
        let feet = host.feet();
        let seat = feet.seat;
        let room = host
            .cells()
            .bounds_over(seat, feet.point)
            .map(|span| Guide {
                seat,
                span,
                paint: None,
            });
        // What a copy would take is shown in place of what a platform would
        // lay: one thing asked of the ground at a time.
        if self.reaching {
            let span = copy::shown(feet, self.reach);
            let paint = None;
            return host.guide(&[Guide { seat, span, paint }]);
        }
        let slab = match self.tool {
            Some(Tool::Volume) => self.slab(feet, host, rows),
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
        let guides: Vec<Guide> = room.into_iter().chain(slab).collect();
        host.guide(&guides);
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

    /// Copies what stands within reach of the body.
    fn copy(&mut self, host: &mut Host<'_>) -> Result<(), Refusal> {
        if !host.may_change() {
            return Err(Refusal::Level);
        }
        self.copying = Some(Copying::of(host.feet(), self.reach, host)?);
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
        let build = &copied.build;
        let taken = Taken {
            cells: build.solid(),
            parts: build.parts().len(),
            astray: copied.astray,
            cut: copied.cut,
            files: build.files(),
        };
        host.emit(COPIED, &taken);
        self.copied = Some(copied);
    }

    /// Writes what was copied to a file, all but the bytes of the files it
    /// shows, which are `lengths` long.
    fn write(&self, lengths: &[u64], host: &mut Host<'_>) {
        let Some(copied) = &self.copied else {
            return refuse(host, Refusal::Nothing);
        };
        match copied.build.write(lengths) {
            Ok(head) => {
                let head = copy::base64(&head);
                host.emit(WRITTEN, &Written { head });
            }
            Err(buildfile::Refusal::Size) => refuse(host, Refusal::Size),
            Err(_) => host.reject("a length for each file of the copy".to_owned()),
        }
    }

    /// Says whether there is a change to take back or to put back, when that
    /// changed.
    fn say_history(&mut self, host: &mut Host<'_>) {
        let history = host.history();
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
            CLOSE => {
                if let Err(reason) = self.close(host) {
                    refuse(host, reason);
                }
            }
            REACH => {
                if let Some(Reach { reach }) = read(body, host) {
                    self.set_reach(reach);
                }
            }
            COPY => {
                if let Err(reason) = self.copy(host) {
                    refuse(host, reason);
                }
            }
            WRITE => {
                if let Some(Write { lengths }) = read(body, host) {
                    self.write(&lengths, host);
                }
            }
            UNDO => self.undo(host),
            REDO => self.redo(host),
            STATE => {
                self.say_hand(host);
                self.over = Build::is_over(host);
                host.emit(OVER, &Over { volume: self.over });
                let (undo, redo) = host.history();
                self.history = (undo, redo);
                host.emit(HISTORY, &History { undo, redo });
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
            KeyAsk::pressed(key::VOLUME, "Digit4"),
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
            key::VOLUME => self.take(Some(Tool::Volume), host),
            // A stroke half drawn goes first, then the tool itself.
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
        self.handle(turn, host);
        self.say_stroke(host);
        self.read_ground(host, GROUND_ROWS_PER_TURN);
        self.read_copy(host, GROUND_COLUMNS_PER_TURN);
        self.guide(host, GROUND_ROWS_PER_TURN);
        if self.tool.is_some() {
            self.say_over(host);
        }
        self.say_history(host);
    }

    fn busy(&self) -> bool {
        let reading = |survey: &Survey| survey.room.is_some() && !survey.read();
        self.laying.is_some() || self.copying.is_some() || self.survey.as_ref().is_some_and(reading)
    }

    fn settle(&mut self, host: &mut Host<'_>) {
        self.read_ground(host, usize::MAX);
        self.read_copy(host, usize::MAX);
        self.guide(host, usize::MAX);
        self.say_history(host);
    }

    fn rest(&mut self, host: &mut Host<'_>) {
        self.laying = None;
        self.copying = None;
        self.using = false;
        self.over = false;
        if self.tool.is_some() {
            self.take(None, host);
        }
    }
}

#[cfg(test)]
mod tests;
