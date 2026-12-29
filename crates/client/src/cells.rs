//! The cells of a world on the client: volumes seated on the planet and on
//! the moon, what changes them, and the meshes that draw them.
//!
//! A volume knows no sphere (`voxel`). Here it is seated, and the address
//! cuts it: a sector's columns are cut into plots of [`PLOT_BITS`], a volume
//! stands over one plot, and its cell `(x, y, z)` is the address `(u, v, h)`
//! of that sector. So a cube is exactly a block of the world, neighbours
//! meet with nothing between them, and a body walks on them in address space
//! the way it walks on the ground: simulated flat, rendered spherical. Each
//! corner of each side is bent onto its body on its own, which is why the
//! sides are never merged.
//!
//! A seat of the moon is counted on the moon's own grid, from the moon's
//! centre: what is built there is meshed around that centre, and whoever
//! draws it, aims at it or lights with it adds where the moon is now.
//!
//! The ground under a volume stays as nature made it: a build stands on a
//! platform of cells laid over it.
//!
//! Past holding distance a volume is held as it is seen from afar
//! (`voxel::afar`), a step further for every step of distance
//! (`seat::AFAR`): a cell for every few each way, drawn as cubes as wide,
//! with no edge, no lamp and nothing to stand on or aim at. A volume left
//! behind is made so here from what was held of it, a step further, and one
//! never held comes so from the world. Whichever way a body goes, the copy
//! it held is drawn until the next one is.
//!
//! The cells are a system of the core: anyone reads what they hold, and a
//! gesture alone changes it. How a hand arrives at gestures, a tool, a
//! stroke, a platform, is a plugin's, and it speaks to the cells through its
//! host (`crate::plugin`): aim, preview, apply, take back.
//!
//! In a world, the world keeps the cells. A change is made here at once and
//! asked of the world, which answers that it landed or why not; what others
//! near change arrives as events, and a volume the body comes near is asked
//! for whole. Until the world answers, a change is pending: what others
//! changed meanwhile goes under it, and a refusal takes it away. With no
//! world, a headless picture or a bench, the cells are held here alone.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::keeper::{Keeper, NO_VERSION};
use glam::{DVec3, Vec3};
use protocol::cells as wire;
use protocol::{Body, Message};
use scene::{
    GuideMesh, GuideVertex, Lamp, VolumeChange, VolumeDraw, VolumeMesh, VolumeMeshId, VolumeVertex,
};
use seat::{DROP_M, PLOT_BITS, Stand, Unseated, plot_of};
use topology::{BLOCK_M, QuadSphere, Sector, SurfacePoint};
use voxel::{
    AFAR, CHUNK, Cell, Columns, Edge, Face, Finish, Gesture, Hit, Paint, Quad, Span, Volumes,
    crossing, pack, unpack,
};
use worldgen::Generator;

pub use seat::Seat;
pub(crate) use seat::ground;

use crate::asks::Asker;
use crate::bring::Brought;
use crate::collision::{self, Footing, STEP_M};
use crate::showing::Showing;
use crate::terrain::Touched;

/// Metres between the points of a line of sight where the ground is asked
/// whether it hides what the pointer is over.
const GROUND_STEP_M: f64 = 1.0;
/// How far a pointer reaches into the world to build, metres.
pub const REACH_M: f64 = 80.0;
/// How far, in cells, the straight pieces of a line of sight bent into a
/// volume's cells may stray from it: a line of the world is a curve among
/// the cells of a sphere, bent as the sphere is, and each piece walked
/// cell by cell is a chord of it.
const SIGHT_STRAY: f64 = 0.01;
/// Times the stretch of a line of sight that crosses the ground is halved
/// to find where: to a sixteenth of a cell.
const GROUND_HALVINGS: usize = 5;
/// How far the ghost of a gesture stands off the cubes it covers, metres.
const GHOST_LIFT_M: f32 = 0.012;
/// The ghost's id, which no chunk of any volume has.
const GHOST: VolumeMeshId = VolumeMeshId(u64::MAX);
/// The first guide's id: the next ones count down from it.
const GUIDES: u64 = u64::MAX - 1;
/// The first id of the meshes of a build shown where it would stand, under
/// those of the guides: the next ones count down from it.
const SHOWN: u64 = GUIDES - (1 << 16);
/// The floor of a build seen alone, under the ids of a build shown.
const FLOOR: VolumeMeshId = VolumeMeshId(SHOWN - (1 << 16));
/// What it is drawn in, and how much it shines: not at all.
const FLOOR_COLOR: [u8; 4] = [92, 95, 99, 0];
/// Blocks along a tile of it: a tile is flat, and its middle is a fraction of
/// a millimetre under the ground's own curve.
const TILE: usize = 8;
/// What marks the mesh of a chunk's glass, beside the mesh of its cubes.
const GLASS: u64 = 1 << 62;
/// Cells along a side of the quads a guide is made of, at most: few enough
/// that its sides bend with the planet as the cells they show do.
const GUIDE_STEP: i32 = 8;
/// How far a guide stands off the box it shows, in cells: clear of the cubes
/// that fill the box to its sides.
const GUIDE_LIFT: f64 = 0.04;
/// What a guide in no paint is drawn in: room to build in, barely there
/// between its lines. A pale line with a dark rim each side of it, so it
/// shows over grass and over the pale ground of the moon, by day and by
/// night.
const ROOM_COLOR: [u8; 3] = [255, 255, 255];
const ROOM_FILL: u8 = 3;
const ROOM_INK: u8 = 56;
const ROOM_RIM: [u8; 4] = [0, 0, 0, 64];
/// What a guide in a paint is drawn in: a frame of light, the ground and the
/// body seen through it. A breath of the paint between the cells, a thin line
/// between each two, and bars of light along the edges of the box and, finer,
/// between the bays of its top.
const FRAME_COLOR: [u8; 3] = [64, 224, 255];
const FRAME_FILL: u8 = 14;
const FRAME_INK: u8 = 90;
const FRAME_BAR: u8 = 235;
/// Half as wide as a bar is, in cells: along an edge, and between two bays.
const EDGE_BAR: f64 = 0.06;
const BAY_BAR: f64 = 0.03;
/// Cells across a bay, as the lines between them are drawn.
const BAY: i32 = 8;
/// How much shows of what a hand would make, of 255, between its lines and
/// on them: plain to see, and the world still seen through it.
const GHOST_FILL: u8 = 105;
const GHOST_INK: u8 = 170;
/// How brightly a lamp of one side shines on what faces it from a metre
/// away, as a share of its colour: a lamp of more sides shines by the root
/// of how many, up to [`LAMP_SIDES`].
pub(crate) const LAMP_GAIN: f32 = 0.7;
pub(crate) const LAMP_SIDES: f32 = 64.0;
/// How far a lamp of one side reaches, metres, how much further for the root
/// of each side more, and the furthest any does.
pub(crate) const LAMP_REACH_M: f32 = 8.0;
pub(crate) const LAMP_GROWS_M: f32 = 3.0;
pub(crate) const LAMP_FAR_M: f32 = 32.0;
/// How wide a lamp of cells is to its light, metres: a patch, not a point.
const LAMP_SIZE_M: f32 = 2.0;
/// Changes kept to take back.
const HISTORY: usize = 100;
/// Seconds between two looks at what the world holds near the body.
const LOOK_S: f64 = 1.0;
/// The longest a client waits on the world to say it lacks nothing near,
/// seconds: past it, what is near is taken as come, whether or not it all
/// arrived.
const COME_S: f64 = 5.0;
/// Cells in a chunk.
const CHUNK_CELLS: usize = (CHUNK * CHUNK * CHUNK) as usize;
/// Chunks meshed in one update, the nearest the eye first. A change to more
/// is drawn over as many updates as it takes, each chunk keeping the mesh it
/// had until its new one is made, so no frame pays for a platform whole.
const MESHES_PER_UPDATE: usize = 8;

/// The paints a cell can take, as sRGB: whites and greys, earth, green, water
/// and a few loud ones.
pub const PALETTE: [[u8; 3]; 16] = [
    [242, 240, 235],
    [184, 184, 179],
    [92, 92, 90],
    [30, 30, 31],
    [156, 59, 46],
    [200, 105, 63],
    [217, 192, 140],
    [122, 82, 48],
    [95, 122, 58],
    [63, 143, 74],
    [47, 140, 140],
    [90, 167, 224],
    [42, 63, 122],
    [124, 82, 184],
    [232, 122, 168],
    [240, 201, 58],
];

/// What a gesture that deletes shows over what it takes away.
const DELETE_COLOR: [u8; 3] = [230, 70, 60];

/// Why the cells refuse what was asked of them. A plugin says it at the
/// seam under its own name, and a front end in its own words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// Changing the cells is a builder's and an admin's, and the world named
    /// this session a lower level, has not spoken, or does not answer.
    Level,
    /// The ground here is under the sea.
    Sea,
    /// The plot is on the edge of a sector: a volume stays inside one.
    Seam,
    /// A build is being stood by this hand: nothing else changes until it
    /// has.
    Busy,
    /// It is more than one change may be.
    Large,
}

/// Where a volume over the plot a column of a seat is on starts and ends,
/// as the world seats it from the same ground, or why none can stand there.
fn survey(generator: &Generator, seat: Seat, point: SurfacePoint) -> Result<Stand, Refusal> {
    seat::survey(generator, seat, point).map_err(|why| match why {
        Unseated::Sea => Refusal::Sea,
        Unseated::Seam => Refusal::Seam,
    })
}

/// A box of a seat's cells shown as a faint grid, a line between each cell
/// and the next: where cells are, before any is laid. In a paint, what a
/// hand would lay there. In none, room to build in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guide {
    pub seat: Seat,
    pub span: Span,
    pub paint: Option<u8>,
}

/// The volumes of one seat: a cell is the address it has there. Every place
/// it speaks of is counted from the centre of the body the seat is on.
struct Seated {
    seat: Seat,
    /// The body the seat is on: the grid its cells are cut by, and the
    /// radius that turns them into metres.
    sphere: QuadSphere,
    /// Cells of the seat along each side of a cell of these volumes: 1, the
    /// cells themselves, or a step afar (`seat::AFAR`), the volumes as they
    /// are seen from there.
    scale: i32,
    volumes: Volumes,
    /// A ball around each volume, by its plot: what a line of sight asks
    /// before it is bent into cells.
    balls: BTreeMap<[i32; 2], (DVec3, f64)>,
}

impl Seated {
    /// Where a lattice point of these volumes' cells is.
    fn corner(&self, p: [i32; 3]) -> DVec3 {
        self.at(p.map(|n| f64::from(n * self.scale)))
    }

    /// Whether these are the volumes as they are seen from afar.
    fn afar(&self) -> bool {
        self.scale != 1
    }

    /// Where a point of these volumes' cells is: the seat's cells, `scale`
    /// of them along each side of one.
    fn cell_at(&self, p: [f64; 3]) -> DVec3 {
        self.at(p.map(|n| n * f64::from(self.scale)))
    }

    /// Where a point of the seat's cells is.
    fn at(&self, p: [f64; 3]) -> DVec3 {
        let point = SurfacePoint::new(self.seat.sector(), p[0], p[1]);
        DVec3::from(self.sphere.position(point, p[2] * BLOCK_M))
    }

    /// A place in this seat's cells, when it is over its sector.
    fn cells_of(&self, p: DVec3) -> Option<[f64; 3]> {
        let point = self.sphere.blocks().surface_point(p.to_array());
        (point.sector == self.seat.sector()).then(|| {
            [
                point.u,
                point.v,
                (p.length() - self.sphere.radius_m()) / BLOCK_M,
            ]
        })
    }

    /// Opens the volume of a plot, holding the blocks from `low` to `height`
    /// over it.
    fn open(&mut self, plot: [i32; 2], low: i32, height: u32) {
        if self.volumes.open(plot, low, height) {
            self.measure(plot);
        }
    }

    /// Gives the volume of a plot another floor.
    fn reseat(&mut self, plot: [i32; 2], low: i32, height: u32) {
        self.volumes.reseat(plot, low, height);
        self.measure(plot);
    }

    /// Finds the ball a line of sight looks for the volume of a plot in.
    fn measure(&mut self, plot: [i32; 2]) {
        let Some(bounds) = self.volumes.bounds(plot) else {
            return;
        };
        let size = bounds.size().map(|n| n as i32);
        let half = [0, 1, 2].map(|i| bounds.min[i] + size[i] / 2);
        let middle = self.corner(half);
        let radius_m = self.corner(bounds.min).distance(middle) * 1.5;
        self.balls.insert(plot, (middle, radius_m));
    }

    /// A line of sight from `from` along `toward` (unit), as a path in
    /// these volumes' cells, a point a cell: the stretch of it, up to
    /// `reach_m` along it, from the first volume it could reach to the
    /// last, and how far along the line it ends.
    fn sight(&self, from: DVec3, toward: DVec3, reach_m: f64) -> (f64, Vec<[f64; 3]>) {
        let stretches = self.stretches(from, toward, reach_m);
        let (Some(&(near, _)), Some(&(_, far))) = (stretches.first(), stretches.last()) else {
            return (0.0, Vec::new());
        };
        (far, self.path(from, toward, near, far))
    }

    /// The stretches of a line of sight from `from` along `toward` (unit),
    /// up to `reach_m` along it, that pass through the ball of a volume,
    /// the nearest first, those that overlap joined: where a march could
    /// meet a cell, and nowhere else.
    fn stretches(&self, from: DVec3, toward: DVec3, reach_m: f64) -> Vec<(f64, f64)> {
        let mut stretches: Vec<(f64, f64)> = (self.balls.values())
            .filter_map(|&(middle, radius_m)| {
                let along = (middle - from).dot(toward);
                let miss2 = (middle - from).length_squared() - along * along;
                let inside2 = radius_m * radius_m - miss2;
                let (near, far) = (along - inside2.sqrt(), along + inside2.sqrt());
                (inside2 >= 0.0 && far >= 0.0 && near <= reach_m)
                    .then(|| (near.max(0.0), far.min(reach_m)))
            })
            .collect();
        stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::with_capacity(stretches.len());
        for (near, far) in stretches {
            match joined.last_mut() {
                Some(last) if near <= last.1 => last.1 = last.1.max(far),
                _ => joined.push((near, far)),
            }
        }
        joined
    }

    /// A line of sight from `near` to `far` metres along it, as a path in
    /// these volumes' cells: its points as far apart as keeps each chord
    /// between them within [`SIGHT_STRAY`] of a cell of the curve, whole
    /// cells near or coarser ones afar, and never under a cell apart. A
    /// chord of `c` metres on a sphere of radius `r` strays `c² / 8r`.
    fn path(&self, from: DVec3, toward: DVec3, near: f64, far: f64) -> Vec<[f64; 3]> {
        let scale = f64::from(self.scale);
        let cell_m = BLOCK_M * scale;
        let step_m = (8.0 * self.sphere.radius_m() * SIGHT_STRAY * cell_m)
            .sqrt()
            .max(cell_m);
        let steps = ((far - near) / step_m).ceil().max(0.0) as usize;
        (0..=steps)
            .filter_map(|i| {
                let t = (near + i as f64 * step_m).min(far);
                Some(self.cells_of(from + toward * t)?.map(|n| n / scale))
            })
            .collect()
    }

    /// Where the middle of the side a line came in through is.
    fn side(&self, hit: Hit) -> DVec3 {
        let axis = hit.face.axis;
        let mut middle = hit.cell.map(|n| f64::from(n) + 0.5);
        middle[axis] = f64::from(hit.cell[axis] + i32::from(hit.face.positive));
        self.at(middle)
    }

    /// The cell that holds the ground under a place, when the place is over
    /// this seat's sector and a volume holds that cell.
    fn ground_cell(&self, generator: &Generator, p: DVec3) -> Option<[i32; 3]> {
        let [u, v, _] = self.cells_of(p)?;
        let point = SurfacePoint::new(self.seat.sector(), u, v);
        let cell = [u, v, ground(generator, self.seat, point)].map(|at| at.floor() as i32);
        self.volumes.holds(cell).then_some(cell)
    }

    /// The cell over the floor of a build seen alone, where a volume holds it.
    fn floor_cell(&self, p: DVec3, slab: Span) -> Option<[i32; 3]> {
        let [u, v, _] = self.cells_of(p)?;
        let [x, y] = [u, v].map(|at| at.floor() as i32);
        let cell = [x, y, slab.max[2] + 1];
        self.volumes.holds(cell).then_some(cell)
    }

    /// The mesh of a chunk, named by the address of its lowest corner.
    fn mesh_id(&self, chunk: [i32; 3]) -> VolumeMeshId {
        let [u, v, h] = chunk;
        // A chunk starts every chunk, or every plot where a plot is narrower.
        let grain = self.volumes.side().min(CHUNK).trailing_zeros();
        let across = |n: i32| u64::from(n as u32 >> grain);
        // Heights run either side of the datum: 20 bits hold 262 km each way.
        let up = u64::from((h + (1 << 19)) as u32 & 0xf_ffff);
        // Which step: 0 for the cells themselves, then 1, 2 afar.
        let step = u64::from(self.scale.trailing_zeros() / AFAR.trailing_zeros());
        VolumeMeshId(
            step << 57 | u64::from(self.seat.key()) << 52 | across(u) << 36 | across(v) << 20 | up,
        )
    }
}

/// What a line of sight meets, in the cells of a seat, and a side of a cell
/// there: one that is built, or the edge of the room there is to build in,
/// where the first cell of a build stands against it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Aim {
    pub seat: Seat,
    /// The cell met, and the side the line came in through. On an edge of
    /// the room the cell is the one past it, so the cell before the side is
    /// the one a build starts in.
    pub hit: Hit,
    pub met: Met,
}

/// What a line of sight meets in the cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Met {
    /// A cell that is built.
    Cell,
    /// The ground of a volume: the cell before the side met holds it.
    Ground,
    /// A side of the room a hand builds in, seen from inside it: where the
    /// line leaves that box of cells.
    Side,
}

/// A line of sight bent into the cells of every seat built on, and what it
/// meets first.
pub struct Sight {
    paths: Vec<(Seat, Vec<[f64; 3]>)>,
    aim: Option<Aim>,
}

impl Sight {
    /// The nearest cell it meets, over any seat, unless the ground stands
    /// between it and where it starts: a cell a hill hides is not in sight.
    pub fn aim(&self) -> Option<Aim> {
        self.aim
    }

    /// Where it crosses the layer of a seat's cells across `axis` at `at`,
    /// whatever is behind, and over as many volumes as it reaches.
    pub fn crossing(&self, seat: impl Into<Seat>, axis: usize, at: f64) -> Option<[f64; 3]> {
        let seat = seat.into();
        let (_, path) = self.paths.iter().find(|(on, _)| *on == seat)?;
        crossing(path, axis, at)
    }
}

/// A change that landed, as what takes it back and puts it back.
enum Change {
    /// Cells changed: those of its box before and after.
    Cells {
        site: usize,
        span: Span,
        before: Vec<Cell>,
        after: Vec<Cell>,
    },
    /// Chunks of a build were laid, or what stood was razed: the cells of
    /// each before and after, the volumes opened for them, and those left
    /// with nothing in them and closed.
    Laid {
        seat: Seat,
        chunks: Vec<LaidChunk>,
        opened: Vec<([i32; 2], Stand)>,
        closed: Vec<([i32; 2], Stand)>,
        /// The volumes given another floor for them, as each stood before
        /// and after.
        reseated: Vec<([i32; 2], [Stand; 2])>,
    },
    /// What stood under a height was cut away: the cells of each chunk it
    /// reached before and after, and how high the floor lay then, and lies.
    Cut {
        seat: Seat,
        chunks: Vec<LaidChunk>,
        floor: [i32; 2],
    },
}

/// A chunk that a build was laid in, or a raze or a cut reached, by its
/// lowest corner.
struct LaidChunk {
    at: [i32; 3],
    before: Vec<Cell>,
    after: Vec<Cell>,
}

/// A change made here and asked of the world, which has not answered: its
/// gestures, and the cells of its box as they were before it.
struct Pending {
    id: u32,
    site: usize,
    gestures: Vec<Gesture>,
    span: Span,
    before: Vec<Cell>,
}

/// A volume the world is showing, put together aside until all of it came:
/// what is held of it stands meanwhile.
struct Gathering {
    seat: Seat,
    plot: [i32; 2],
    stand: Stand,
    version: u64,
    volumes: Volumes,
}

/// What else was asked of the world and waits for its answer.
enum Waiting {
    Open(Seat, [i32; 2]),
    /// Chunks laid or razed: the world says what the cells are then.
    Chunks,
    TakeBack,
    PutBack,
}

/// An op to ask of the world's cells, in the envelope under their name.
pub(crate) struct Ask {
    pub kind: &'static str,
    pub payload: Vec<u8>,
    /// The number the world answers it by.
    pub id: u32,
}

/// The cells as a world keeps them, from where this client stands.
#[derive(Default)]
struct Link {
    gathering: Option<Gathering>,
    /// This client's own session: a change it hears of under that number
    /// is one it made.
    me: u32,
    /// The last number given to an op.
    asked: u32,
    /// What to ask the world, in order.
    asks: Vec<Ask>,
    /// Changes made here that the world has not answered, the first first.
    pending: Vec<Pending>,
    waiting: HashMap<u32, Waiting>,
    /// The volumes held, each at the version the world last said of it.
    versions: BTreeMap<(Seat, [i32; 2]), u64>,
    /// The volumes held as they are seen from afar, each by its step, at the
    /// version it was seen at.
    afar: BTreeMap<(Seat, [i32; 2], i32), u64>,
    /// How many of this session's changes the world can take back, and put
    /// back.
    history: (usize, usize),
    since_look_s: f64,
    /// Whether the world said it has shown everything near the body, and
    /// how long since the client began to wait on it.
    come: bool,
    waited_s: f64,
}

impl Link {
    /// Queues an op for the world, under the next number.
    fn ask<M: Message>(&mut self, kind: &'static str, op: &M, waiting: Option<Waiting>) -> u32 {
        self.asked = Asker::Cells.after(self.asked);
        let id = self.asked;
        self.asks.push(Ask {
            kind,
            payload: op.encode_to_vec(),
            id,
        });
        if let Some(waiting) = waiting {
            self.waiting.insert(id, waiting);
        }
        id
    }
}

/// How high the top of a floor is over the datum, metres.
fn floor_m(slab: Span) -> f64 {
    f64::from(slab.max[2] + 1) * BLOCK_M
}

/// Every volume of a world, what is drawn of them and what was changed.
#[derive(Default)]
pub struct Cells {
    /// The seats a volume stands on, in the order the first one opened.
    sites: Vec<Seated>,
    /// Where the centre of the moon is now, from the centre of the planet:
    /// what a place of a seat of the moon is counted from.
    moon: DVec3,
    /// What the ghost shows now: it is meshed again only when that changes.
    ghost: Option<(Seat, Gesture)>,
    /// The guides shown now, each under the id its place in the list gives.
    guides: Vec<Guide>,
    /// The floor under a build seen alone, while one is: a body stands on it.
    floor: Option<(Seat, Span)>,
    /// The build shown where it would stand, while one is.
    showing: Option<Showing>,
    /// One more for every change to what the cells hold.
    revision: u64,
    /// The meshes of cubes drawn, each with the seat it is of.
    drawn: BTreeMap<VolumeMeshId, Seat>,
    /// The meshes of glass drawn, each beside the cubes of its chunk.
    glazed: BTreeMap<VolumeMeshId, Seat>,
    /// The light of each chunk that holds sides that shine, by its mesh,
    /// from the centre of the body its seat is on.
    lamps: BTreeMap<VolumeMeshId, (Seat, Lamp)>,
    /// Chunks owed a mesh since their cells changed, by site.
    stale: BTreeSet<(usize, [i32; 3])>,
    /// Copies afar of volumes come nearer, each by its step, drawn until the
    /// nearer copy is drawn.
    retiring: BTreeSet<(Seat, [i32; 2], i32)>,
    /// Copies of volumes left behind, each by its step, drawn until the copy
    /// a step further is drawn.
    leaving: BTreeSet<(Seat, [i32; 2], i32)>,
    /// Whether a change of many gestures landed since the last update.
    landed: bool,
    changes: Vec<VolumeChange>,
    /// What is drawn of the planet's cells, at whatever step, by site: what
    /// grows gives way to it, and to nothing before it is drawn.
    shown: HashMap<(usize, [i32; 3]), Box<Columns>>,
    /// Where that changed since it was last asked.
    touched: Vec<Touched>,
    /// Changes to take back, the last one last, and those taken back, while
    /// the cells are held here alone.
    done: Vec<Change>,
    undone: Vec<Change>,
    keeper: Keeper<Link>,
}

impl crate::terrain::Covers for Cells {
    fn covered(&self, sector: Sector, column: [f64; 2], heights: [f64; 2]) -> bool {
        self.covered(sector, column, heights)
    }

    /// Whether a volume stands on a plot that near, over a seam as well.
    fn about(&self, sector: Sector, [u, v]: [f64; 2], blocks: i32) -> bool {
        let on_planet = |site: &&Seated| site.seat.body() == Body::Planet;
        if self.shown.is_empty() {
            return false;
        }
        let Some(site) = self.sites.iter().find(on_planet) else {
            return false;
        };
        let (grid, by) = (site.sphere.blocks(), f64::from(blocks));
        let corners = [[-by, -by], [by, -by], [-by, by], [by, by]];
        corners.into_iter().any(|[du, dv]| {
            let at = grid.wrapped(SurfacePoint::new(sector, u + du, v + dv));
            let (seat, plot) = (Seat::Sector(at.sector), plot_of(at));
            (self.sites.iter()).any(|site| site.seat == seat && site.volumes.is_open(plot))
        })
    }
}

impl Cells {
    /// The volumes of a seat, when something is built on it.
    fn site(&self, seat: Seat) -> Option<usize> {
        self.site_at(seat, 1)
    }

    /// The volumes of a seat held at a step: 1, whole, or a step afar.
    fn site_at(&self, seat: Seat, scale: i32) -> Option<usize> {
        let at = |site: &Seated| site.seat == seat && site.scale == scale;
        self.sites.iter().position(at)
    }

    /// Whether the volume over a plot of a seat is held at a step.
    fn held_at(&self, seat: Seat, plot: [i32; 2], scale: i32) -> bool {
        self.site_at(seat, scale)
            .is_some_and(|site| self.sites[site].volumes.is_open(plot))
    }

    /// Where a body's centre is now, from the planet's.
    pub(crate) fn centre(&self, body: Body) -> DVec3 {
        match body {
            Body::Moon => self.moon,
            Body::Planet => DVec3::ZERO,
        }
    }

    /// The body a point of the world is on, and where from its centre: the
    /// moon within its reach, else the planet.
    pub(crate) fn body_of(&self, point: DVec3) -> (Body, DVec3) {
        match (point - self.moon).length() < crate::plugin::MOON_REACH_M {
            true => (Body::Moon, point - self.moon),
            false => (Body::Planet, point),
        }
    }

    /// The moon is somewhere else: what is seated on it goes with it.
    pub(crate) fn orbit(&mut self, moon: DVec3) {
        self.moon = moon;
    }

    /// A world keeps the cells from here on, and what it holds near the body
    /// is asked for at once. What was held alone is forgotten; what was held
    /// of the world while it was away stands, at no version, until the world
    /// says what stands now.
    pub(crate) fn link(&mut self, me: u32) {
        let mut link = Link {
            me,
            since_look_s: LOOK_S,
            ..Link::default()
        };
        if self.keeper.is_away() {
            for site in &self.sites {
                for plot in site.volumes.plots() {
                    match site.scale {
                        1 => link.versions.insert((site.seat, plot), NO_VERSION),
                        afar => link.afar.insert((site.seat, plot, afar), NO_VERSION),
                    };
                }
            }
            // What lives near was placed knowing what is built.
            link.come = true;
        } else {
            self.clear();
        }
        self.keeper = Keeper::World(link);
    }

    /// The world stopped answering: what was held of it stands as it is.
    /// With no world there was none to lose, and the cells are cleared.
    pub(crate) fn unlink(&mut self) {
        match self.keeper {
            Keeper::Alone => self.clear(),
            Keeper::World(_) | Keeper::Away => self.keeper = Keeper::Away,
        }
    }

    /// Whether what is held is a world's that does not answer.
    pub(crate) fn away(&self) -> bool {
        self.keeper.is_away()
    }

    /// What to ask the world since the last call, in order.
    pub(crate) fn drain_asks(&mut self) -> Vec<Ask> {
        self.keeper
            .world_mut()
            .map(|link| core::mem::take(&mut link.asks))
            .unwrap_or_default()
    }

    /// How many times what the cells hold has changed: a volume opened,
    /// closed or given another floor, one held as it is seen from afar come or
    /// gone, a cell made, emptied or repainted. What was read of them at
    /// one count stands until the next.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether a volume stands anywhere on a body.
    pub fn stands_on(&self, body: Body) -> bool {
        let whole = |site: &Seated| site.seat.body() == body && !site.afar();
        self.sites.iter().any(whole) || self.floor.is_some_and(|(seat, _)| seat.body() == body)
    }

    /// Whether a volume stands on a column of a seat.
    pub fn covers(&self, seat: Seat, point: SurfacePoint) -> bool {
        self.site(seat)
            .is_some_and(|site| self.sites[site].volumes.is_open(plot_of(point)))
    }

    /// The plots of the planet whose volume holds a cell, of every copy
    /// held, whole or afar: no fauna is in them. A cell afar holds something
    /// when any cell it is seen from does, so every copy of a volume answers
    /// alike.
    pub fn occupied(&self) -> impl Iterator<Item = (Sector, [i32; 2])> + '_ {
        let planet = self
            .sites
            .iter()
            .filter(|site| site.seat.body() == Body::Planet);
        planet.flat_map(|site| {
            let volumes = &site.volumes;
            let held = volumes
                .plots()
                .filter(|&plot| volumes.is_empty(plot) == Some(false));
            held.map(|plot| (site.seat.sector(), plot))
        })
    }

    /// The nearest step the volume over a column of a seat is held at as it
    /// is seen from afar: cells of it along each side of a cell held so.
    pub fn afar_over(&self, seat: Seat, point: SurfacePoint) -> Option<i32> {
        let plot = plot_of(point);
        let steps = seat::AFAR.iter().map(|step| step.scale);
        steps
            .into_iter()
            .find(|&scale| self.held_at(seat, plot, scale))
    }

    /// The cells the volume over a column of a seat holds.
    pub fn bounds_over(&self, seat: Seat, point: SurfacePoint) -> Option<Span> {
        self.sites[self.site(seat)?].volumes.bounds(plot_of(point))
    }

    /// Whether a volume holds a cell of a seat, air or not: where a gesture
    /// can land.
    pub fn holds(&self, seat: impl Into<Seat>, cell: [i32; 3]) -> bool {
        self.site(seat.into())
            .is_some_and(|site| self.sites[site].volumes.holds(cell))
    }

    /// What a cell of a seat is. Air where no volume holds it.
    pub fn cell(&self, seat: impl Into<Seat>, at: [i32; 3]) -> Cell {
        self.site(seat.into())
            .map_or_else(Cell::default, |site| self.sites[site].volumes.get(at))
    }

    /// Every chunk of a seat's cells that holds something in a box: the part
    /// of it in the box, and its cells in [`Span::cells`] order.
    pub fn stored(&self, seat: Seat, span: Span) -> impl Iterator<Item = (Span, Vec<Cell>)> {
        let chunks = self.stored_in(seat, span);
        chunks.map(move |held| (held, self.read(seat, held)))
    }

    /// The same boxes, with no cell read.
    pub fn stored_in(&self, seat: Seat, span: Span) -> impl Iterator<Item = Span> {
        let volumes = self.site(seat).map(|site| &self.sites[site].volumes);
        let chunks = volumes.into_iter().flat_map(move |volumes| {
            let within = Cells::reached(volumes, span);
            within.flat_map(|plot| volumes.stored(plot))
        });
        chunks.filter_map(move |chunk| Volumes::chunk_span(chunk).meet(span))
    }

    /// The cells of a box of a seat, in [`Span::cells`] order.
    pub fn read(&self, seat: Seat, span: Span) -> Vec<Cell> {
        let volumes = self.site(seat).map(|site| &self.sites[site].volumes);
        volumes.map_or_else(Vec::new, |volumes| volumes.cells(span))
    }

    /// The plots of the volumes that have some of a box.
    fn reached(volumes: &Volumes, span: Span) -> impl Iterator<Item = [i32; 2]> {
        volumes.plots().filter(move |&plot| {
            let bounds = volumes.bounds(plot);
            bounds.is_some_and(|bounds| bounds.meet(span).is_some())
        })
    }

    /// The volumes that have some of a box of a seat and hold nothing, each by
    /// what of the box it has: a raze of the box closes them. None of those
    /// over the floor of what is seen alone, which is room to build in.
    pub fn empties(&self, seat: Seat, span: Span) -> impl Iterator<Item = Span> {
        let site = self.site(seat).filter(|_| self.floor.is_none());
        let volumes = site.map(|site| &self.sites[site].volumes);
        volumes.into_iter().flat_map(move |volumes| {
            let reached = Cells::reached(volumes, span);
            let empty = reached.filter(|&plot| volumes.is_empty(plot) == Some(true));
            empty.filter_map(move |plot| volumes.bounds(plot)?.meet(span))
        })
    }

    /// The box of all that is built on a seat. `None` with nothing there.
    pub fn filled(&self, seat: Seat) -> Option<Span> {
        let volumes = &self.sites[self.site(seat)?].volumes;
        let chunks = volumes.plots().flat_map(|plot| volumes.stored(plot));
        let spans = chunks.map(Volumes::chunk_span);
        spans
            .filter_map(|span| span.filled(&volumes.cells(span)))
            .reduce(Span::joined)
    }

    /// Whether a volume over a box of a seat is held as it is seen from
    /// afar and not whole: some of what stands there is yet to come.
    pub fn wanting(&self, seat: Seat, span: Span) -> bool {
        let plots = |axis: usize| span.min[axis] >> PLOT_BITS..=span.max[axis] >> PLOT_BITS;
        plots(1)
            .flat_map(|y| plots(0).map(move |x| [x, y]))
            .any(|plot| {
                let afar = seat::AFAR
                    .iter()
                    .any(|step| self.held_at(seat, plot, step.scale));
                afar && !self.held_at(seat, plot, 1)
            })
    }

    /// The cells the volume of the plot a column of a seat is on holds once a
    /// build is laid there, opened for it or taken down to the floor a new
    /// one has: the room there is to stand it in. Why none can stand there,
    /// where none can.
    pub fn room(
        &self,
        generator: &Generator,
        seat: Seat,
        point: SurfacePoint,
    ) -> Result<Span, Refusal> {
        let held = self.bounds_over(seat, point);
        let stand = match (held, survey(generator, seat, point)) {
            (Some(held), Ok(new)) => stand_of(held).deepened(new.low),
            (Some(held), Err(_)) => return Ok(held),
            (None, new) => new?,
        };
        let plot = plot_of(point);
        let mut opened = Volumes::new(PLOT_BITS);
        opened.open(plot, stand.low, stand.height);
        opened.bounds(plot).ok_or(Refusal::Seam)
    }

    /// Opens the volume of the plot a column of a seat is on, where none
    /// stands. The ground stays as it is, and the volume holds the blocks
    /// from the lowest of it to a height over the highest (`seat::survey`).
    /// In a world, the world is asked for it, and seats it by the same rule.
    pub(crate) fn open(
        &mut self,
        generator: &Generator,
        seat: Seat,
        point: SurfacePoint,
    ) -> Result<(), Refusal> {
        let stand = survey(generator, seat, point)?;
        if self.covers(seat, point) {
            return Ok(());
        }
        let plot = plot_of(point);
        self.stand(generator, seat, plot, stand);
        if let Some(link) = self.keeper.world_mut() {
            let open = wire::Open {
                seat: Some(seat.wire()),
                u: point.u,
                v: point.v,
            };
            link.ask(wire::OPEN, &open, Some(Waiting::Open(seat, plot)));
            link.versions.insert((seat, plot), 0);
        }
        Ok(())
    }

    /// Opens the volumes of some plots of a seat, wherever one can stand.
    pub(crate) fn open_all(&mut self, generator: &Generator, seat: Seat, over: &[SurfacePoint]) {
        for &point in over {
            // Where none can stand, there is nothing to build in.
            let _ = self.open(generator, seat, point);
        }
    }

    /// Stands a volume over a plot of a seat. Returns the seat's site.
    fn stand(&mut self, generator: &Generator, seat: Seat, plot: [i32; 2], stand: Stand) -> usize {
        let site = match self.site(seat) {
            Some(site) => site,
            None => {
                self.sites.push(Seated {
                    seat,
                    sphere: seat.sphere(generator),
                    scale: 1,
                    volumes: Volumes::new(PLOT_BITS),
                    balls: BTreeMap::new(),
                });
                self.sites.len() - 1
            }
        };
        self.sites[site].open(plot, stand.low, stand.height);
        self.revision += 1;
        site
    }

    /// Gives the volume over a plot of a seat another floor. What stands in
    /// it, and what is drawn of it, stays as it is: over a floor there is air
    /// alone, and so there is under it.
    fn reseat(&mut self, seat: Seat, plot: [i32; 2], stand: Stand) {
        if let Some(site) = self.site(seat) {
            self.sites[site].reseat(plot, stand.low, stand.height);
            self.revision += 1;
        }
    }

    /// Lays whole chunks of a build, each by its lowest corner: what is
    /// solid in them over what stands, in the volumes of their plots, opened
    /// where none stands. In a world the world lays them, and says what the
    /// cells are then: the number it was asked under. Alone, they are laid
    /// at once, as one change.
    pub(crate) fn lay(
        &mut self,
        generator: &Generator,
        seat: Seat,
        chunks: Vec<([i32; 3], Vec<Cell>)>,
        joins: bool,
    ) -> Option<u32> {
        if let Some(link) = self.keeper.world_mut() {
            let chunks = chunks.iter().map(|&([x, y, z], ref cells)| wire::Chunk {
                x,
                y,
                z,
                cells: pack(cells),
            });
            let lay = wire::Lay {
                seat: Some(seat.wire()),
                chunks: chunks.collect(),
                joins,
            };
            return Some(link.ask(wire::LAY, &lay, Some(Waiting::Chunks)));
        }
        if self.keeper.is_away() {
            return None;
        }
        let (mut opened, mut reseated) = (Vec::new(), Vec::new());
        for &([x, y, z], _) in &chunks {
            let middle = |n: i32| f64::from(n) + f64::from(CHUNK) / 2.0;
            let point = SurfacePoint::new(seat.sector(), middle(x), middle(y));
            let (plot, held) = (plot_of(point), self.bounds_over(seat, point));
            if held.is_some_and(|held| held.min[2] <= z) {
                continue;
            }
            let Ok(new) = survey(generator, seat, point) else {
                continue;
            };
            let Some(was) = held.map(stand_of) else {
                self.stand(generator, seat, plot, new);
                opened.push((plot, new));
                continue;
            };
            let now = was.deepened(new.low);
            if now != was {
                self.reseat(seat, plot, now);
                reseated.push((plot, [was, now]));
            }
        }
        let site = self.site(seat)?;
        let mut laid = Vec::with_capacity(chunks.len());
        for (at, cells) in chunks {
            let span = Volumes::chunk_span(at);
            let before = self.sites[site].volumes.cells(span);
            let over = before.iter().zip(&cells);
            let after: Vec<Cell> = over
                .map(|(&stood, &cell)| if cell.is_air() { stood } else { cell })
                .collect();
            self.put(site, span, &after);
            laid.push(LaidChunk { at, before, after });
        }
        self.landed = true;
        self.done.push(Change::Laid {
            seat,
            chunks: laid,
            opened,
            closed: Vec::new(),
            reseated,
        });
        if self.done.len() > HISTORY {
            self.done.remove(0);
        }
        self.undone.clear();
        None
    }

    /// Empties every cell of a box of a seat's columns, at any height, as one
    /// change, and closes the volumes that leaves with nothing in them, but
    /// those over the floor of what is seen alone. In a world the world does
    /// it, and says what the cells are then: the number it was asked under.
    /// One that `joins` is one change with the ask just before it.
    pub(crate) fn raze(&mut self, seat: Seat, span: Span, joins: bool) -> Option<u32> {
        if let Some(link) = self.keeper.world_mut() {
            let raze = wire::Raze {
                seat: Some(seat.wire()),
                x0: span.min[0],
                y0: span.min[1],
                x1: span.max[0],
                y1: span.max[1],
                joins,
            };
            return Some(link.ask(wire::RAZE, &raze, Some(Waiting::Chunks)));
        }
        if self.keeper.is_away() {
            return None;
        }
        let site = self.site(seat)?;
        let span = Span {
            min: [span.min[0], span.min[1], i32::MIN / 2],
            max: [span.max[0], span.max[1], i32::MAX / 2],
        };
        let mut chunks = Vec::new();
        for held in self.stored_in(seat, span).collect::<Vec<_>>() {
            let at = self.sites[site].volumes.chunk_of(held.min);
            let whole = Volumes::chunk_span(at);
            let before = self.sites[site].volumes.cells(whole);
            let stays = |(at, &cell): ([i32; 3], &Cell)| match held.contains(at) {
                true => Cell::default(),
                false => cell,
            };
            let after: Vec<Cell> = whole.cells().zip(&before).map(stays).collect();
            if after != before {
                self.put(site, whole, &after);
                chunks.push(LaidChunk { at, before, after });
            }
        }
        let volumes = &self.sites[site].volumes;
        let closed: Vec<([i32; 2], Stand)> = Cells::reached(volumes, span)
            .filter(|&plot| self.floor.is_none() && volumes.is_empty(plot) == Some(true))
            .filter_map(|plot| Some((plot, stand_of(volumes.bounds(plot)?))))
            .collect();
        for &(plot, _) in &closed {
            self.remove(seat, plot);
        }
        self.landed = true;
        self.done.push(Change::Laid {
            seat,
            chunks,
            opened: Vec::new(),
            closed,
            reseated: Vec::new(),
        });
        if self.done.len() > HISTORY {
            self.done.remove(0);
        }
        self.undone.clear();
        None
    }

    /// Takes away every cell of a seat under a height, as one change, and
    /// raises the floor of what is seen alone to the lowest of what is left:
    /// of the cells, and of `others`, the lowest of what else stands there.
    pub(crate) fn cut(
        &mut self,
        generator: &Generator,
        seat: Seat,
        under: i32,
        others: Option<i32>,
    ) {
        let Some((_, slab)) = self.floor else {
            return;
        };
        let mut chunks = Vec::new();
        if let Some(site) = self.site(seat) {
            let volumes = &self.sites[site].volumes;
            let stored: Vec<[i32; 3]> = volumes
                .plots()
                .flat_map(|plot| volumes.stored(plot))
                .filter(|chunk| chunk[2] < under)
                .collect();
            for at in stored {
                let span = Volumes::chunk_span(at);
                let before = self.sites[site].volumes.cells(span);
                let kept = |([.., z], &cell): ([i32; 3], &Cell)| match z < under {
                    true => Cell::default(),
                    false => cell,
                };
                let after: Vec<Cell> = span.cells().zip(&before).map(kept).collect();
                if after != before {
                    self.put(site, span, &after);
                    chunks.push(LaidChunk { at, before, after });
                }
            }
        }
        let lowest = self.filled(seat).map(|span| span.min[2]);
        let lowest = lowest.into_iter().chain(others).min();
        let floor = [slab.min[2], lowest.map_or(slab.min[2], |z| z - 1)];
        self.set_floor(generator, floor[1]);
        self.done.push(Change::Cut {
            seat,
            chunks,
            floor,
        });
        if self.done.len() > HISTORY {
            self.done.remove(0);
        }
        self.undone.clear();
    }

    /// Takes away the volume over a plot, cells, picture and all.
    fn remove(&mut self, seat: Seat, plot: [i32; 2]) {
        self.leaving.remove(&(seat, plot, 1));
        let Some(site) = self.site(seat) else {
            return;
        };
        let Some(bounds) = self.sites[site].volumes.bounds(plot) else {
            return;
        };
        for chunk in self.sites[site].volumes.chunks_in(bounds) {
            self.undraw(site, chunk);
            self.show(site, chunk, None);
            self.stale.remove(&(site, chunk));
        }
        let seated = &mut self.sites[site];
        seated.volumes.close(plot);
        seated.balls.remove(&plot);
        // What stood against it shows the sides it hid.
        for chunk in seated.volumes.chunks_in(bounds.grown(1)) {
            self.stale.insert((site, chunk));
        }
        if let Some(link) = self.keeper.world_mut() {
            link.versions.remove(&(seat, plot));
        }
        // The ghost showed what the cells were.
        if self.ghost.take().is_some() {
            self.changes.push(VolumeChange::Remove(GHOST));
        }
        self.revision += 1;
    }

    /// Takes the picture of a chunk away: its cubes, its glass and its lamp.
    fn undraw(&mut self, site: usize, chunk: [i32; 3]) {
        let id = self.sites[site].mesh_id(chunk);
        let glass = VolumeMeshId(id.0 | GLASS);
        if self.drawn.remove(&id).is_some() {
            self.changes.push(VolumeChange::Remove(id));
        }
        if self.glazed.remove(&glass).is_some() {
            self.changes.push(VolumeChange::Remove(glass));
        }
        self.lamps.remove(&id);
    }

    /// Keeps which cells of a chunk are drawn now, none where none is, for
    /// what grows on the planet to give way to: it hears of the box round
    /// those that were not, and those that are no more.
    fn show(&mut self, site: usize, chunk: [i32; 3], now: Option<Box<Columns>>) {
        let seated = &self.sites[site];
        if seated.seat.body() != Body::Planet {
            return;
        }
        let key = (site, chunk);
        let before = match &now {
            Some(now) => self.shown.insert(key, now.clone()),
            None => self.shown.remove(&key),
        };
        let bits = |columns: &Option<Box<Columns>>, k: usize| columns.as_ref().map_or(0, |c| c[k]);
        let mut changed: Option<Span> = None;
        for k in 0..(CHUNK * CHUNK) as usize {
            let other = bits(&before, k) ^ bits(&now, k);
            if other != 0 {
                let at = |z: u32| {
                    let [x, y] = [k as i32 % CHUNK as i32, k as i32 / CHUNK as i32];
                    [chunk[0] + x, chunk[1] + y, chunk[2] + z as i32]
                };
                let span = Span::between(
                    at(other.trailing_zeros()),
                    at(u16::BITS - 1 - other.leading_zeros()),
                );
                changed = Some(changed.map_or(span, |all| all.with(span.min).with(span.max)));
            }
        }
        let Some(Span { min, max }) = changed else {
            return;
        };
        let ends = |i: usize| [min[i], max[i] + 1].map(|n| f64::from(n * seated.scale));
        let own = Touched {
            sector: seated.seat.sector(),
            columns: [ends(0), ends(1)],
            heights_m: ends(2).map(|n| n * BLOCK_M),
        };
        // Chunks one over the other are one box to what grows under them.
        let under =
            |other: &&mut Touched| (other.sector, other.columns) == (own.sector, own.columns);
        match self.touched.iter_mut().find(under) {
            Some(other) => {
                other.heights_m = [
                    other.heights_m[0].min(own.heights_m[0]),
                    other.heights_m[1].max(own.heights_m[1]),
                ];
            }
            None => self.touched.push(own),
        }
    }

    /// Forgets every volume: another world. One that was away is not waited
    /// for any more.
    pub(crate) fn clear(&mut self) {
        let drawn = core::mem::take(&mut self.drawn);
        for (id, _) in drawn.into_iter().chain(core::mem::take(&mut self.glazed)) {
            self.changes.push(VolumeChange::Remove(id));
        }
        self.lamps.clear();
        for (site, chunk) in self.shown.keys().copied().collect::<Vec<_>>() {
            self.show(site, chunk, None);
        }
        if self.ghost.take().is_some() {
            self.changes.push(VolumeChange::Remove(GHOST));
        }
        for slot in 0..core::mem::take(&mut self.guides).len() {
            self.changes.push(VolumeChange::Remove(guide_id(slot)));
        }
        if let Some(shown) = self.showing.take() {
            shown.clear(&mut self.changes);
        }
        self.revision += 1;
        self.sites.clear();
        self.stale.clear();
        self.retiring.clear();
        self.leaving.clear();
        self.landed = false;
        self.done.clear();
        self.undone.clear();
        match &mut self.keeper {
            Keeper::World(link) => {
                *link = Link {
                    me: link.me,
                    asked: link.asked,
                    since_look_s: LOOK_S,
                    ..Link::default()
                };
            }
            Keeper::Alone | Keeper::Away => self.keeper = Keeper::Alone,
        }
    }

    /// The number the last change made here was asked of the world under,
    /// while it waits for the answer. `None` with no world.
    pub(crate) fn last_ask(&self) -> Option<u32> {
        self.keeper
            .world()
            .and_then(|link| link.pending.last().map(|made| made.id))
    }

    /// Whether there is a change to take back, and one to put back. In a
    /// world, a change of this session's that the world can.
    pub fn history(&self) -> (bool, bool) {
        match &self.keeper {
            Keeper::World(link) => (link.history.0 > 0, link.history.1 > 0),
            Keeper::Away => (false, false),
            Keeper::Alone => (!self.done.is_empty(), !self.undone.is_empty()),
        }
    }

    /// Takes back the last change that landed. In a world, the world is
    /// asked to, and says what the cells are then.
    pub(crate) fn take_back(&mut self, generator: &Generator) {
        if let Some(link) = self.keeper.world_mut() {
            if link.history.0 > 0 {
                link.ask(wire::TAKE_BACK, &wire::TakeBack {}, Some(Waiting::TakeBack));
            }
            return;
        }
        if let Some(change) = self.done.pop() {
            match &change {
                Change::Cells {
                    site, span, before, ..
                } => self.put(*site, *span, before),
                Change::Laid {
                    seat,
                    chunks,
                    opened,
                    closed,
                    reseated,
                } => {
                    for &(plot, stand) in closed {
                        self.stand(generator, *seat, plot, stand);
                    }
                    self.put_laid(*seat, chunks, |laid| &laid.before);
                    for (plot, _) in opened {
                        self.remove(*seat, *plot);
                    }
                    for &(plot, [was, _]) in reseated {
                        self.reseat(*seat, plot, was);
                    }
                }
                Change::Cut {
                    seat,
                    chunks,
                    floor,
                } => {
                    self.put_laid(*seat, chunks, |cut| &cut.before);
                    self.set_floor(generator, floor[0]);
                }
            }
            self.undone.push(change);
        }
    }

    /// Makes the cells of a box what they were at another time, and draws
    /// what that changed.
    fn put(&mut self, site: usize, span: Span, cells: &[Cell]) {
        if let Some(changed) = self.sites[site].volumes.restore(span, cells) {
            self.redraw(site, changed);
        }
    }

    /// Makes chunks of a build laid what they were at another time.
    fn put_laid(&mut self, seat: Seat, chunks: &[LaidChunk], at: impl Fn(&LaidChunk) -> &[Cell]) {
        if let Some(site) = self.site(seat) {
            for laid in chunks {
                self.put(site, Volumes::chunk_span(laid.at), at(laid));
            }
        }
    }

    /// Puts back the last change taken back.
    pub(crate) fn put_back(&mut self, generator: &Generator) {
        if let Some(link) = self.keeper.world_mut() {
            if link.history.1 > 0 {
                link.ask(wire::PUT_BACK, &wire::PutBack {}, Some(Waiting::PutBack));
            }
            return;
        }
        if let Some(change) = self.undone.pop() {
            match &change {
                Change::Cells {
                    site, span, after, ..
                } => self.put(*site, *span, after),
                Change::Laid {
                    seat,
                    chunks,
                    opened,
                    closed,
                    reseated,
                } => {
                    for &(plot, stand) in opened {
                        self.stand(generator, *seat, plot, stand);
                    }
                    for &(plot, [_, now]) in reseated {
                        self.reseat(*seat, plot, now);
                    }
                    self.put_laid(*seat, chunks, |laid| &laid.after);
                    for (plot, _) in closed {
                        self.remove(*seat, *plot);
                    }
                }
                Change::Cut {
                    seat,
                    chunks,
                    floor,
                } => {
                    self.put_laid(*seat, chunks, |cut| &cut.after);
                    self.set_floor(generator, floor[1]);
                }
            }
            self.done.push(change);
        }
    }

    /// One frame of the picture: meshes a few of the chunks owed one, the
    /// nearest the eye first. A change of many gestures is the work of the
    /// update it landed in, and its meshes start with the next.
    pub(crate) fn update(&mut self, eye: DVec3) {
        if !core::mem::take(&mut self.landed) {
            self.mesh_owed(eye, MESHES_PER_UPDATE);
        }
        self.retire();
    }

    /// Whether the volumes near the body have come: with no world, or one
    /// away, at once; in one, once the world says the client lacks none of
    /// them, or after [`COME_S`] whatever it said. What lives near waits on it, so it is
    /// first placed knowing what is built.
    pub fn come(&self) -> bool {
        self.keeper
            .world()
            .is_none_or(|link| link.come || link.waited_s >= COME_S)
    }

    /// The body landed far from where it was: what is near is a new place,
    /// so it waits on the world again, [`COME_S`] at most, and looks at
    /// once.
    pub fn arrived(&mut self) {
        if let Some(link) = self.keeper.world_mut() {
            (link.come, link.waited_s, link.since_look_s) = (false, 0.0, LOOK_S);
        }
    }

    /// Whether every chunk that changed is drawn as it is now.
    pub fn settled(&self) -> bool {
        self.stale.is_empty() && self.showing.as_ref().is_none_or(Showing::whole)
    }

    /// Meshes every chunk owed one: for a picture that must show all of it.
    pub(crate) fn settle(&mut self, eye: DVec3) {
        self.landed = false;
        self.mesh_owed(eye, usize::MAX);
        self.retire();
    }

    /// A line of sight from a point of the world along a direction, unit,
    /// and what it meets first: a cell, the ground of a volume, or a side of
    /// `room`, a box of a seat's cells, where the line leaves it. Ground no
    /// volume stands on hides what is behind it.
    pub fn sight(
        &self,
        generator: &Generator,
        from: DVec3,
        toward: DVec3,
        room: Option<(Seat, Span)>,
    ) -> Sight {
        // What is seen from afar is drawn, and nothing to aim at.
        let whole: Vec<&Seated> = self.sites.iter().filter(|site| !site.afar()).collect();
        let sights: Vec<(f64, Vec<[f64; 3]>)> = whole
            .iter()
            .map(|site| site.sight(from - self.centre(site.seat.body()), toward, REACH_M))
            .collect();
        let met = [Body::Planet, Body::Moon].into_iter().filter_map(|body| {
            let on = |site: &&Seated| site.seat.body() == body;
            let sites = whole
                .iter()
                .copied()
                .zip(&sights)
                .filter(|(site, _)| on(site));
            // How far the line could still reach a volume of this body.
            let far_m = sites
                .clone()
                .filter(|(_, (_, path))| !path.is_empty())
                .map(|(_, (far_m, _))| *far_m)
                .reduce(f64::max)?;
            let from = from - self.centre(body);
            // A cell built, and where the line leaves the room, whichever
            // comes first, over every seat.
            let met = sites
                .flat_map(|(site, (_, path))| {
                    let cell = site.volumes.trace(path).map(|hit| (hit, Met::Cell));
                    let side = room
                        .filter(|&(seat, _)| seat == site.seat)
                        .and_then(|(_, span)| voxel::leaves(span, path))
                        .map(|hit| (hit, Met::Side));
                    cell.into_iter().chain(side).map(|(hit, met)| {
                        let aim = Aim {
                            seat: site.seat,
                            hit,
                            met,
                        };
                        ((site.side(hit) - from).dot(toward), aim)
                    })
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            // The ground comes first where it is nearer than the side met,
            // which may itself stand in the ground.
            let clear_m = met.map_or(far_m, |(away_m, _)| away_m - BLOCK_M / 2.0);
            match self.ground_met(generator, body, from, toward, clear_m) {
                Some(ground) => ground,
                None => met,
            }
        });
        let aim = met.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, aim)| aim);
        let seats = whole.iter().map(|site| site.seat);
        Sight {
            paths: seats
                .zip(sights.into_iter().map(|(_, path)| path))
                .collect(),
            aim,
        }
    }

    /// How far along a line of sight the first cell that hides what is
    /// behind it is, metres, to the side of it the line meets, within
    /// `reach_m` along it: over every seat's volumes as they are drawn,
    /// whole near and in their coarser cells afar, marched only through
    /// the balls of the volumes it passes; glass is seen through. `None`
    /// when it meets none.
    pub fn hides_m(&self, from: DVec3, toward: DVec3, reach_m: f64) -> Option<f64> {
        self.sites
            .iter()
            .filter_map(|site| {
                let from = from - self.centre(site.seat.body());
                let stretches = site.stretches(from, toward, reach_m);
                stretches.into_iter().find_map(|(near, far)| {
                    let path = site.path(from, toward, near, far);
                    let hit = site.volumes.seen(&path)?;
                    let axis = hit.face.axis;
                    let side = f64::from(hit.cell[axis] + i32::from(hit.face.positive));
                    Some((site.cell_at(crossing(&path, axis, side)?) - from).dot(toward))
                })
            })
            .reduce(f64::min)
    }

    /// Whether a point, from the centre of a body, is in the ground there:
    /// the generator's, or the floor alone under a build seen alone.
    pub(crate) fn in_ground(&self, generator: &Generator, body: Body, at: DVec3) -> bool {
        let sphere = seat::sphere_of(generator, body);
        let high_m = at.length() - sphere.radius_m();
        let Some((seat, slab)) = self.floor else {
            let direction = at.normalize_or(DVec3::Y).to_array();
            return high_m < seat::ground_m(generator, body, direction);
        };
        if seat.body() != body || high_m >= floor_m(slab) {
            return false;
        }
        let point = sphere.blocks().surface_point(at.to_array());
        let [x, y] = [point.u, point.v].map(|n| n.floor() as i32);
        point.sector == seat.sector() && slab.contains([x, y, slab.max[2]])
    }

    /// Whether an eye is under the floor of a build seen alone, where a line
    /// of sight meets no ground.
    pub(crate) fn under_floor(&self, generator: &Generator, body: Body, from: DVec3) -> bool {
        let high_m = from.length() - seat::sphere_of(generator, body).radius_m();
        self.floor.is_some_and(|(_, slab)| high_m < floor_m(slab))
    }

    /// Where a line of sight goes into the ground of a body within
    /// `clear_m` of where it starts, both said from the body's centre:
    /// `None` when it does not. Where it does, how far along, and the
    /// ground of a volume as what is aimed at; with no volume there, the
    /// ground hides what is behind it, and nothing is aimed at.
    fn ground_met(
        &self,
        generator: &Generator,
        body: Body,
        from: DVec3,
        toward: DVec3,
        clear_m: f64,
    ) -> Option<Option<(f64, Aim)>> {
        if self.under_floor(generator, body, from) {
            return None;
        }
        let under = |along_m: f64| self.in_ground(generator, body, from + toward * along_m);
        let steps = (clear_m / GROUND_STEP_M).floor().max(0.0) as usize;
        let step = (1..=steps).find(|&i| under(i as f64 * GROUND_STEP_M))?;
        let (mut over_m, mut under_m) = (
            (step - 1) as f64 * GROUND_STEP_M,
            step as f64 * GROUND_STEP_M,
        );
        for _ in 0..GROUND_HALVINGS {
            let middle_m = (over_m + under_m) / 2.0;
            match under(middle_m) {
                true => under_m = middle_m,
                false => over_m = middle_m,
            }
        }
        let at = from + toward * under_m;
        let sites = self.sites.iter().filter(|site| site.seat.body() == body);
        let aim = sites.filter_map(|site| {
            let cell = match self.floor {
                Some((_, slab)) => site.floor_cell(at, slab)?,
                None => site.ground_cell(generator, at)?,
            };
            let hit = Hit {
                cell: [cell[0], cell[1], cell[2] - 1],
                face: Face::UP,
            };
            Some(Aim {
                seat: site.seat,
                hit,
                met: Met::Ground,
            })
        });
        Some(aim.map(|aim| (under_m, aim)).next())
    }

    /// Where a lattice point of a seat's cells is in the world.
    pub fn corner(&self, generator: &Generator, seat: impl Into<Seat>, p: [i32; 3]) -> DVec3 {
        let seat = seat.into();
        let point = SurfacePoint::new(seat.sector(), f64::from(p[0]), f64::from(p[1]));
        let from_centre = seat
            .sphere(generator)
            .position(point, f64::from(p[2]) * BLOCK_M);
        self.centre(seat.body()) + DVec3::from(from_centre)
    }

    /// Whether gestures are more than one change of a seat's cells may be, or
    /// over more detail than the world could bring back.
    pub(crate) fn is_too_large(&self, seat: impl Into<Seat>, gestures: &[Gesture]) -> bool {
        let Some(site) = self.site(seat.into()) else {
            return false;
        };
        let volumes = &self.sites[site].volumes;
        let spans = gestures.iter().map(|gesture| gesture.span());
        let reach = spans.reduce(|a, b| a.with(b.min).with(b.max));
        seat::is_too_large(volumes, gestures)
            || reach
                .and_then(|reach| volumes.held(reach))
                .is_some_and(|span| seat::is_too_detailed(&volumes.cells(span)))
    }

    /// Applies gestures to the cells of a seat as one change, taken back as
    /// one, and draws what it changed. False when no cell changed. In a
    /// world the change is asked of the world too, and pending until it
    /// answers.
    pub(crate) fn apply(&mut self, seat: impl Into<Seat>, gestures: &[Gesture]) -> bool {
        let seat = seat.into();
        let Some(site) = self.site(seat) else {
            return false;
        };
        let reach = gestures
            .iter()
            .map(|gesture| gesture.span())
            .reduce(|a, b| a.with(b.min).with(b.max));
        let volumes = &mut self.sites[site].volumes;
        // What is kept is what volumes hold of the change, however far it ran.
        let Some(span) = reach.and_then(|reach| volumes.held(reach)) else {
            return false;
        };
        // What the world would not take is not made here either.
        if seat::is_too_large(volumes, gestures) {
            return false;
        }
        let before = volumes.cells(span);
        let changed = gestures
            .iter()
            .filter_map(|&gesture| volumes.apply(gesture))
            .reduce(|a, b| a.with(b.min).with(b.max));
        let Some(changed) = changed else {
            return false;
        };
        match &mut self.keeper {
            Keeper::World(link) => {
                let change = wire::Change {
                    seat: Some(seat.wire()),
                    gestures: gestures
                        .iter()
                        .map(|&made| seat::gesture_wire(made))
                        .collect(),
                };
                let id = link.ask(wire::CHANGE, &change, None);
                link.pending.push(Pending {
                    id,
                    site,
                    gestures: gestures.to_vec(),
                    span,
                    before,
                });
            }
            Keeper::Away => {}
            Keeper::Alone => {
                let after = volumes.cells(span);
                self.done.push(Change::Cells {
                    site,
                    span,
                    before,
                    after,
                });
                if self.done.len() > HISTORY {
                    self.done.remove(0);
                }
                self.undone.clear();
            }
        }
        self.landed |= gestures.len() > 1;
        self.redraw(site, changed);
        true
    }

    /// Owes a mesh to every chunk whose sides a change to some cells could
    /// have changed: the cells, and one more all round, which is as far as a
    /// side or a corner looks.
    fn redraw(&mut self, site: usize, changed: Span) {
        self.revision += 1;
        // The ghost showed what the cells were: it is meshed again from what
        // they are now.
        if self.ghost.take().is_some() {
            self.changes.push(VolumeChange::Remove(GHOST));
        }
        for chunk in self.sites[site].volumes.chunks_in(changed.grown(1)) {
            self.stale.insert((site, chunk));
        }
    }

    /// Meshes up to `budget` of the chunks owed one, the nearest to `eye`
    /// first: its cubes, its glass apart from them, and the lamp its sides
    /// that shine come to. A chunk that holds nothing costs no mesh, and
    /// none of the budget.
    fn mesh_owed(&mut self, eye: DVec3, budget: usize) {
        if self.stale.is_empty() {
            return;
        }
        let half = CHUNK as i32 / 2;
        let mut owed: Vec<(f64, (usize, [i32; 3]))> = self
            .stale
            .iter()
            .map(|&(site, chunk)| {
                let seated = &self.sites[site];
                let middle = seated.corner(chunk.map(|n| n + half));
                let eye = eye - self.centre(seated.seat.body());
                (middle.distance_squared(eye), (site, chunk))
            })
            .collect();
        owed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut left = budget;
        for (_, owed) in owed {
            if left == 0 {
                break;
            }
            self.stale.remove(&owed);
            let (site, chunk) = owed;
            if self.mesh_chunk(site, chunk) {
                left -= 1;
            }
        }
    }

    /// Meshes a chunk of a site: its cubes, its glass apart from them, and
    /// the lamp its sides that shine come to. False for a chunk that holds
    /// nothing, whose meshes go.
    fn mesh_chunk(&mut self, site: usize, chunk: [i32; 3]) -> bool {
        let id = self.sites[site].mesh_id(chunk);
        let quads = self.sites[site].volumes.faces(chunk);
        let columns = self.sites[site].volumes.columns(chunk);
        self.show(site, chunk, columns);
        if quads.is_empty() {
            self.undraw(site, chunk);
            return false;
        }
        {
            let seated = &self.sites[site];
            let (seat, sphere, scale) = (seated.seat, seated.sphere, seated.scale);
            let sector = seat.sector();
            let glass = |quad: &Quad| Paint::of(quad.paint).finish == Finish::Glass;
            let (panes, cubes): (Vec<Quad>, Vec<Quad>) = quads.into_iter().partition(glass);
            // Afar, a light glows and lights nothing, and no side has an edge.
            let lit = match seated.afar() {
                true => None,
                false => lamp(sector, sphere, &cubes),
            };
            match lit {
                Some(lamp) => self.lamps.insert(id, (seat, lamp)),
                None => self.lamps.remove(&id),
            };
            let look = |paint: u8| {
                let (color, edge) = paint_look(paint);
                (color, if scale == 1 { edge } else { 0 })
            };
            let meshes = [
                (id, cubes, &mut self.drawn),
                (VolumeMeshId(id.0 | GLASS), panes, &mut self.glazed),
            ];
            for (id, quads, drawn) in meshes {
                if quads.is_empty() {
                    if drawn.remove(&id).is_some() {
                        self.changes.push(VolumeChange::Remove(id));
                    }
                    continue;
                }
                let mesh = mesh(sector, sphere, scale, &quads, look, 0.0);
                drawn.insert(id, seat);
                self.changes.push(VolumeChange::Add(id, mesh));
            }
        }
        true
    }

    /// Shows the ghost of a gesture, or of none: exactly the cells it would
    /// change, see-through, with a line between each cell and the next, so a
    /// hand sees what it will do and counts it. It is meshed again only when
    /// what it shows is another gesture, or the cells under it changed.
    pub(crate) fn preview(&mut self, gesture: Option<(Seat, Gesture)>) {
        let wanted = gesture.filter(|&(seat, _)| self.site(seat).is_some());
        if wanted == self.ghost {
            return;
        }
        self.ghost = wanted;
        let seated = wanted.and_then(|(seat, gesture)| Some((self.site(seat)?, gesture)));
        let Some((site, gesture)) = seated else {
            self.changes.push(VolumeChange::Remove(GHOST));
            return;
        };
        let seated = &self.sites[site];
        let rgb = |_| match gesture {
            Gesture::Create { paint, .. } | Gesture::Paint { paint, .. } => paint_rgb(paint),
            Gesture::Delete { .. } => DELETE_COLOR,
        };
        let quads = seated.volumes.ghost(gesture);
        let mesh = ghost_mesh(seated.seat.sector(), seated.sphere, &quads, rgb);
        self.changes.push(VolumeChange::Guide(GHOST, mesh));
    }

    /// Shows guides over the world, in place of those shown before: none,
    /// with none to show. A guide is meshed again only when it is another.
    pub(crate) fn guide(&mut self, generator: &Generator, wanted: &[Guide]) {
        if wanted == self.guides {
            return;
        }
        for slot in 0..wanted.len().max(self.guides.len()) {
            let id = guide_id(slot);
            match (wanted.get(slot), self.guides.get(slot)) {
                (Some(guide), shown) if shown != Some(guide) => {
                    let mesh = guide_mesh(guide.seat.sphere(generator), *guide);
                    self.changes.push(VolumeChange::Guide(id, mesh));
                }
                (None, Some(_)) => self.changes.push(VolumeChange::Remove(id)),
                _ => {}
            }
        }
        self.guides = wanted.to_vec();
    }

    /// What holds up a body standing at a column of a seat with its feet at
    /// `feet_m`, as far as the volumes go: `None` away from every volume.
    ///
    /// A body is as wide as [`collision::BODY_HALF`] each way, so it stands
    /// on the highest cell under any part of it, over whichever volumes it
    /// straddles, and stops short of a wall.
    pub fn footing(&self, seat: Seat, point: SurfacePoint, feet_m: f64) -> Option<Footing> {
        self.footings(seat, point, feet_m).reduce(Footing::with)
    }

    /// [`Cells::footing`] column by column: what each column the body's
    /// width spans holds under and over its feet. Its feet in a wall, a
    /// column's floor is the wall's top, over [`STEP_M`] above them.
    pub fn footings(
        &self,
        seat: Seat,
        point: SurfacePoint,
        feet_m: f64,
    ) -> impl Iterator<Item = Footing> + '_ {
        let site = self.site(seat).map(|site| &self.sites[site]);
        let reach = (feet_m + STEP_M) / BLOCK_M;
        let metres = |cells: i32| f64::from(cells) * BLOCK_M;
        let floor = self.floor.filter(|(on, _)| *on == seat);
        let floor = floor.into_iter().flat_map(move |(_, slab)| {
            let under = move |[x, y]: &[i32; 2]| slab.contains([*x, *y, slab.min[2]]);
            collision::columns(point).filter(under).map(move |_| {
                let [bottom, top] = [slab.min[2], slab.max[2] + 1].map(metres);
                match top <= feet_m + STEP_M {
                    true => Footing::solid(top),
                    false => Footing {
                        floor_m: None,
                        ceiling_m: Some(bottom),
                    },
                }
            })
        });
        let built = site.into_iter().flat_map(move |site| {
            collision::columns(point)
                .filter_map(move |[x, y]| site.volumes.gap(x, y, reach))
                .map(move |gap| Footing {
                    floor_m: gap.floor.map(metres),
                    ceiling_m: gap.ceiling.map(metres),
                })
        });
        built.chain(floor)
    }

    /// The highest floor a body with its feet `feet_m` over the datum
    /// rests on within a step at a point of a seat, of the cells under its
    /// width, if it is higher than `over_m`: metres over the datum, as
    /// [`Cells::footings`] finds the floors, read down to `over_m` and no
    /// further. `None` with none.
    pub fn floor_over(
        &self,
        seat: Seat,
        point: SurfacePoint,
        feet_m: f64,
        over_m: f64,
    ) -> Option<f64> {
        let site = &self.sites[self.site(seat)?];
        let [reach, over] = [feet_m + STEP_M, over_m].map(|metres| metres / BLOCK_M);
        (collision::columns(point))
            .filter_map(|[x, y]| site.volumes.floor_over(x, y, reach, over))
            .max()
            .map(|floor| f64::from(floor) * BLOCK_M)
    }

    /// Whether a cell drawn, near or as it is seen from afar, stands in the
    /// way of something rooted at a column of a sector of the planet, `u` and
    /// `v` in blocks, between two heights in metres.
    pub fn covered(&self, sector: Sector, column: [f64; 2], heights: [f64; 2]) -> bool {
        let on = |(_, site): &(usize, &Seated)| site.seat == Seat::Sector(sector);
        self.sites.iter().enumerate().filter(on).any(|(k, site)| {
            let [x, y] = column.map(|at| (at.floor() as i32).div_euclid(site.scale));
            let [from, to] = heights
                .map(|m| (m / BLOCK_M).floor() as i32)
                .map(|z| z.div_euclid(site.scale));
            let (up, lowest) = (CHUNK as i32, site.volumes.chunk_of([x, y, from]));
            (lowest[2]..=to).step_by(CHUNK as usize).any(|low| {
                let chunk = [lowest[0], lowest[1], low];
                self.shown.get(&(k, chunk)).is_some_and(|columns| {
                    let column = columns[((y - chunk[1]) * up + x - chunk[0]) as usize];
                    let [from, to] = [from.max(low) - low, to.min(low + up - 1) - low];
                    let between = (u32::from(u16::MAX) >> (up - 1 - to)) & (u32::MAX << from);
                    u32::from(column) & between != 0
                })
            })
        })
    }

    /// Mesh uploads and removals since the last call, in order.
    pub(crate) fn drain_changes(&mut self) -> Vec<VolumeChange> {
        core::mem::take(&mut self.changes)
    }

    /// Where what is drawn of the planet's cells changed since the last
    /// call.
    pub(crate) fn drain_touched(&mut self) -> Vec<Touched> {
        core::mem::take(&mut self.touched)
    }

    /// A mesh of a seat's cells as it is drawn now: around where the centre
    /// of the seat's body is.
    fn draw(&self, id: VolumeMeshId, seat: Seat) -> VolumeDraw {
        VolumeDraw {
            id,
            body_center: self.centre(seat.body()),
        }
    }

    /// Every mesh of cubes to draw.
    pub fn drawn(&self) -> Vec<VolumeDraw> {
        let drawn = self.drawn.iter();
        drawn.map(|(&id, &seat)| self.draw(id, seat)).collect()
    }

    /// Every mesh of glass to draw, over the cubes.
    pub fn glazed(&self) -> Vec<VolumeDraw> {
        let glazed = self.glazed.iter();
        glazed.map(|(&id, &seat)| self.draw(id, seat)).collect()
    }

    /// The lights among the cells held, each where it is in the world now.
    pub fn lamps(&self) -> Vec<Lamp> {
        let lamps = self.lamps.values().map(|&(seat, lamp)| Lamp {
            position: self.centre(seat.body()) + lamp.position,
            ..lamp
        });
        lamps.collect()
    }

    /// The ghost of the gesture a hand would make, while there is one.
    pub fn ghost(&self) -> Option<VolumeDraw> {
        self.ghost.map(|(seat, _)| self.draw(GHOST, seat))
    }

    /// Shows a build where it would stand, in place of the one shown before,
    /// and none with none to show.
    pub(crate) fn show_build(&mut self, build: Option<(Seat, &Brought)>) {
        if let Some(shown) = self.showing.take() {
            shown.clear(&mut self.changes);
        }
        self.showing = build.map(|(seat, build)| Showing::of(seat, build, SHOWN));
    }

    /// The box of the build shown on a seat.
    pub(crate) fn shown_on(&self, seat: Seat) -> Option<Span> {
        let shown = self.showing.as_ref().filter(|shown| shown.seat() == seat);
        shown?.span()
    }

    /// Meshes some more of the build shown, or with `whole` all of it.
    pub(crate) fn update_shown(&mut self, generator: &Generator, whole: bool) {
        while let Some(showing) = self.showing.as_mut().filter(|showing| !showing.whole()) {
            showing.update(generator, &mut self.changes);
            if !whole {
                break;
            }
        }
    }

    /// Lays the floor under a build seen alone, in place of the floor before.
    pub(crate) fn lay_floor(&mut self, seat: Seat, generator: &Generator, slab: Span) {
        self.floor = Some((seat, slab));
        let floor = slab_mesh(seat.sector(), seat.sphere(generator), slab);
        self.changes.push(VolumeChange::Add(FLOOR, floor));
    }

    /// Lays that floor at another height, its slab one block thick.
    fn set_floor(&mut self, generator: &Generator, z: i32) {
        if let Some((seat, slab)) = self.floor
            && slab.min[2] != z
        {
            self.lay_floor(seat, generator, slab.moved([0, 0, z - slab.min[2]]));
        }
    }

    /// The cell just over that floor, in height. `None` in a world.
    pub(crate) fn over_floor(&self) -> Option<i32> {
        self.floor.map(|(_, slab)| slab.max[2] + 1)
    }

    /// Where a body that left that floor stands on it, at its nearest edge:
    /// the point, and how high, metres.
    pub(crate) fn back_on_floor(&self, from: SurfacePoint) -> Option<(SurfacePoint, f64)> {
        let (seat, slab) = self.floor?;
        let on = |axis: usize, at: f64| {
            at.clamp(f64::from(slab.min[axis] + 1), f64::from(slab.max[axis]))
        };
        let point = SurfacePoint::new(seat.sector(), on(0, from.u), on(1, from.v));
        Some((point, f64::from(slab.max[2] + 1) * BLOCK_M))
    }

    /// That floor, to draw.
    pub(crate) fn floor_drawn(&self, seat: Seat) -> VolumeDraw {
        self.draw(FLOOR, seat)
    }

    /// The guides shown now.
    pub fn guides(&self) -> &[Guide] {
        &self.guides
    }

    /// The mesh of every guide to draw.
    pub fn guides_drawn(&self) -> Vec<VolumeDraw> {
        let guides = self.guides.iter().enumerate();
        let shown = self.showing.iter().flat_map(|build| {
            let draws = build.drawn().iter();
            draws.map(|&id| self.draw(id, build.seat()))
        });
        guides
            .map(|(slot, guide)| self.draw(guide_id(slot), guide.seat))
            .chain(shown)
            .collect()
    }
}

/// The cells as a world keeps them: what it says, and what it answers.
impl Cells {
    /// One frame of keeping in step with the world: once in a while, holds
    /// the volumes the body left behind as they are seen from afar, lets go
    /// of those it went far from, and asks the world what it holds near the
    /// body that this client lacks. `body` is the body of the world this
    /// client's own stands on or flies by, and where it is from the centre of
    /// it: what is seated on another body is far.
    pub(crate) fn look(
        &mut self,
        generator: &Generator,
        body: (Body, DVec3),
        eye: Option<(Body, DVec3)>,
        dt: f64,
    ) {
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        link.since_look_s += dt;
        link.waited_s += dt;
        if link.since_look_s < LOOK_S {
            return;
        }
        link.since_look_s = 0.0;
        // Where the body stands, and where its eye past a portal does: a
        // volume is near if near either.
        let froms: Vec<(Body, [f64; 3])> = core::iter::once(body)
            .chain(eye)
            .map(|(on, from)| (on, from.to_array()))
            .collect();
        // How far the nearer of the two is from each volume held, at each
        // step.
        let away: Vec<(i32, Seat, [i32; 2], f64)> = self
            .sites
            .iter()
            .flat_map(|site| {
                let froms = &froms;
                site.volumes.plots().filter_map(move |plot| {
                    let held = site.volumes.bounds(plot)?;
                    let [low, high] = [held.min[2], held.max[2] + 1].map(|n| n * site.scale);
                    let stand = Stand {
                        low,
                        height: (high - low) as u32,
                    };
                    let sector = site.seat.sector();
                    let away_m = froms
                        .iter()
                        .filter(|(on, _)| *on == site.seat.body())
                        .map(|&(_, from)| seat::away_m(site.sphere, sector, plot, stand, from))
                        .fold(f64::INFINITY, f64::min);
                    Some((site.scale, site.seat, plot, away_m))
                })
            })
            .collect();
        for (scale, seat, plot, away_m) in away {
            let drop_m = match scale {
                1 => DROP_M,
                _ => seat::AFAR
                    .iter()
                    .find(|step| step.scale == scale)
                    .map_or(f64::INFINITY, |step| step.drop_m),
            };
            let further = seat::AFAR.iter().find(|step| step.scale == scale * AFAR);
            let leaving = self.leaving.contains(&(seat, plot, scale));
            if away_m > drop_m {
                match further {
                    Some(step) if away_m <= step.drop_m => {
                        if !leaving {
                            self.leave(generator, seat, plot, scale);
                        }
                    }
                    _ => self.remove_at(seat, plot, scale),
                }
            } else if leaving {
                // Come back before it was drawn further off: it stays as it is.
                self.leaving.remove(&(seat, plot, scale));
                self.remove_afar(seat, plot, scale * AFAR);
            }
        }
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        let whole = link.versions.iter();
        let whole = whole.map(|(&(seat, plot), &version)| (seat, plot, version, 0));
        let afar = link.afar.iter();
        let afar = afar.map(|(&(seat, plot, scale), &version)| (seat, plot, version, scale as u32));
        let held = whole
            .chain(afar)
            .map(|(seat, plot, version, afar)| wire::Held {
                seat: Some(seat.wire()),
                plot_x: plot[0],
                plot_y: plot[1],
                version,
                afar,
            });
        let look = wire::Look {
            waiting: !link.come,
            held: held.collect(),
            eye: eye.map(|(body, from)| {
                let sphere = seat::sphere_of(generator, body);
                let point = sphere.blocks().surface_point(from.to_array());
                wire::Eye {
                    seat: Some(Seat::on(body, point.sector).wire()),
                    u: point.u as f32,
                    v: point.v as f32,
                    height_m: (from.length() - sphere.radius_m()) as f32,
                }
            }),
        };
        link.ask(wire::LOOK, &look, None);
    }

    /// An event of the world's cells.
    pub(crate) fn receive(&mut self, generator: &Generator, kind: &str, payload: &[u8]) {
        let Some(me) = self.keeper.world().map(|link| link.me) else {
            return;
        };
        match kind {
            wire::OPENED => {
                if let Ok(opened) = wire::Opened::decode(payload) {
                    self.opened(generator, &opened);
                }
            }
            wire::CHANGED => {
                if let Ok(changed) = wire::Changed::decode(payload) {
                    self.changed(&changed, me);
                }
            }
            wire::LAID => {
                if let Ok(laid) = wire::Laid::decode(payload) {
                    self.laid(&laid);
                }
            }
            wire::RESEATED => {
                if let Ok(reseated) = wire::Reseated::decode(payload) {
                    self.reseated(&reseated);
                }
            }
            wire::RESTORED => {
                if let Ok(restored) = wire::Restored::decode(payload) {
                    self.restored(&restored);
                }
            }
            wire::SEEN => {
                if let Ok(seen) = wire::Seen::decode(payload) {
                    if let Some(link) = self.keeper.world_mut() {
                        link.come |= seen.complete;
                    }
                    self.seen(generator, seen);
                }
            }
            _ => {}
        }
    }

    /// Someone opened a volume near: it stands here too.
    fn opened(&mut self, generator: &Generator, opened: &wire::Opened) {
        let seat = Seat::from_wire(opened.seat.as_ref());
        let (Some(seat), Some(stood)) = (seat, &opened.stood) else {
            return;
        };
        let plot = [stood.plot_x, stood.plot_y];
        let stand = Stand {
            low: stood.low,
            height: stood.height,
        };
        self.stand(generator, seat, plot, stand);
        if let Some(link) = self.keeper.world_mut() {
            link.versions.entry((seat, plot)).or_insert(stood.version);
        }
    }

    /// Gestures landed. Someone else's are made here, under what this client
    /// made and the world has not answered; its own are here already.
    fn changed(&mut self, changed: &wire::Changed, me: u32) {
        let Some(seat) = Seat::from_wire(changed.seat.as_ref()) else {
            return;
        };
        let gestures: Option<Vec<Gesture>> = changed
            .gestures
            .iter()
            .map(seat::gesture_from_wire)
            .collect();
        if let (Some(site), Some(gestures), true) =
            (self.site(seat), gestures, changed.session != me)
        {
            self.rebase(site, None, |volumes| {
                let made = gestures.iter().filter_map(|&made| volumes.apply(made));
                made.reduce(|a, b| a.with(b.min).with(b.max))
            });
        }
        self.counted(seat, &changed.stood);
    }

    /// Volumes were given another floor. One held whole at the version before
    /// is given it here too; any other is asked for again.
    fn reseated(&mut self, reseated: &wire::Reseated) {
        let Some(seat) = Seat::from_wire(reseated.seat.as_ref()) else {
            return;
        };
        for stood in &reseated.stood {
            let plot = [stood.plot_x, stood.plot_y];
            let link = self.keeper.world();
            let held = link.and_then(|link| link.versions.get(&(seat, plot)));
            if held.is_some_and(|held| held.checked_add(1) == Some(stood.version)) {
                let stand = Stand {
                    low: stood.low,
                    height: stood.height,
                };
                self.reseat(seat, plot, stand);
            }
        }
        self.counted(seat, &reseated.stood);
    }

    /// Chunks of a build landed, or were taken back or put back: they are as
    /// the world says, under what this client made and the world has not
    /// answered.
    fn laid(&mut self, laid: &wire::Laid) {
        let Some(seat) = Seat::from_wire(laid.seat.as_ref()) else {
            return;
        };
        if let Some(site) = self.site(seat) {
            self.rebase(site, None, |volumes| restore_chunks(volumes, &laid.chunks));
            self.landed = true;
        }
        self.counted(seat, &laid.stood);
    }

    /// A change was taken back or put back: the cells of its box are as the
    /// world says, under what this client made and the world has not
    /// answered.
    fn restored(&mut self, restored: &wire::Restored) {
        let Some(seat) = Seat::from_wire(restored.seat.as_ref()) else {
            return;
        };
        let span = Span::between(
            [restored.x0, restored.y0, restored.z0],
            [restored.x1, restored.y1, restored.z1],
        );
        // A box no volume here could hold is no box of this world's.
        let count: u64 = span.size().iter().map(|&n| u64::from(n)).product();
        let cells = (count <= 1 << 24).then(|| unpack(&restored.cells, count as usize));
        if let (Some(site), Some(Some(cells))) = (self.site(seat), cells) {
            self.rebase(site, None, |volumes| volumes.restore(span, &cells));
        }
        self.counted(seat, &restored.stood);
    }

    /// The world's answer to a look: volumes whole, and those that are gone.
    fn seen(&mut self, generator: &Generator, seen: wire::Seen) {
        for volume in seen.volumes {
            let seat = Seat::from_wire(volume.seat.as_ref());
            let (Some(seat), Some(stood)) = (seat, volume.stood) else {
                continue;
            };
            let plot = [stood.plot_x, stood.plot_y];
            let stand = Stand {
                low: stood.low,
                height: stood.height,
            };
            let scale = match volume.afar {
                0 => 1,
                afar => afar as i32,
            };
            if scale != 1 && !seat::AFAR.iter().any(|step| step.scale == scale) {
                continue;
            }
            // Nearer copies are of another version, or of a volume left
            // behind: they go once this one is drawn. Further ones are drawn
            // until this one is.
            for step in seat::AFAR.iter().filter(|step| step.scale < scale) {
                self.outdo(seat, plot, step.scale, scale);
            }
            for step in seat::AFAR.iter().filter(|step| step.scale > scale) {
                if self.held_at(seat, plot, step.scale) {
                    self.retiring.insert((seat, plot, step.scale));
                }
            }
            if scale != 1 {
                let side = (CHUNK as i32 / scale) as usize;
                let chunks: Vec<([i32; 3], Vec<Cell>)> = volume
                    .chunks
                    .iter()
                    .filter_map(|chunk| {
                        let cells = unpack(&chunk.cells, side * side * side)?;
                        Some(([chunk.x, chunk.y, chunk.z], cells))
                    })
                    .collect();
                self.outdo(seat, plot, 1, scale);
                self.stand_afar(generator, seat, plot, stand, scale, &chunks);
                if let Some(link) = self.keeper.world_mut() {
                    link.afar.insert((seat, plot, scale), stood.version);
                }
                continue;
            }
            if let Some(last) = volume.last {
                self.gather(generator, seat, stood, &volume.chunks, last);
                continue;
            }
            // A world that does not say which part is the last. Held at the
            // version shown, this is more of the same volume. At another, or
            // not at all, it is the volume anew.
            let held = self
                .keeper
                .world()
                .and_then(|link| link.versions.get(&(seat, plot)));
            if held != Some(&stood.version) {
                self.remove(seat, plot);
            }
            let site = self.stand(generator, seat, plot, stand);
            let Some(bounds) = self.sites[site].volumes.bounds(plot) else {
                continue;
            };
            if let Some(link) = self.keeper.world_mut() {
                link.versions.insert((seat, plot), stood.version);
            }
            // What is drawn again is what the chunks shown changed: a volume
            // is mostly air, and air owes no mesh.
            self.rebase(site, Some(bounds), |volumes| {
                restore_chunks(volumes, &volume.chunks)
            });
        }
        for gone in seen.gone {
            if let Some(seat) = Seat::from_wire(gone.seat.as_ref()) {
                self.remove(seat, [gone.plot_x, gone.plot_y]);
                self.remove_afar_all(seat, [gone.plot_x, gone.plot_y]);
            }
        }
    }

    /// Lets a copy held at `scale` go for one held `further`: once that is
    /// drawn where it is the next step, and at once past it.
    fn outdo(&mut self, seat: Seat, plot: [i32; 2], scale: i32, further: i32) {
        match scale * AFAR == further && self.held_at(seat, plot, scale) {
            true => drop(self.leaving.insert((seat, plot, scale))),
            false => self.remove_at(seat, plot, scale),
        }
    }

    /// A part of a volume the world shows whole: put with those before it,
    /// and with the last of them the volume stands as the world has it.
    fn gather(
        &mut self,
        generator: &Generator,
        seat: Seat,
        stood: wire::Stood,
        chunks: &[wire::Chunk],
        last: bool,
    ) {
        let plot = [stood.plot_x, stood.plot_y];
        let stand = Stand {
            low: stood.low,
            height: stood.height,
        };
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        let begun = link
            .gathering
            .take()
            .filter(|begun| (begun.seat, begun.plot, begun.version) == (seat, plot, stood.version));
        let mut gathering = begun.unwrap_or_else(|| {
            let mut volumes = Volumes::new(PLOT_BITS);
            volumes.open(plot, stand.low, stand.height);
            Gathering {
                seat,
                plot,
                stand,
                version: stood.version,
                volumes,
            }
        });
        restore_chunks(&mut gathering.volumes, chunks);
        match last {
            true => self.gathered(generator, &gathering),
            false => link.gathering = Some(gathering),
        }
    }

    /// Makes a volume what the world showed: opened where none like it
    /// stands, and only what differs of one that does is changed and drawn
    /// again.
    fn gathered(&mut self, generator: &Generator, shown: &Gathering) {
        let (seat, plot) = (shown.seat, shown.plot);
        let Some(bounds) = shown.volumes.bounds(plot) else {
            return;
        };
        let alike = self
            .site(seat)
            .filter(|&site| self.sites[site].volumes.bounds(plot) == Some(bounds));
        let site = alike.unwrap_or_else(|| {
            self.remove(seat, plot);
            self.stand(generator, seat, plot, shown.stand)
        });
        self.leaving.remove(&(seat, plot, 1));
        if let Some(link) = self.keeper.world_mut() {
            link.versions.insert((seat, plot), shown.version);
        }
        self.rebase(site, Some(bounds), |volumes| {
            let mut chunks = volumes.stored(plot);
            chunks.extend(shown.volumes.stored(plot));
            chunks.sort_unstable();
            chunks.dedup();
            let made = chunks.into_iter().filter_map(|chunk| {
                let span = Volumes::chunk_span(chunk);
                volumes.restore(span, &shown.volumes.cells(span))
            });
            made.collect::<Vec<Span>>()
        });
    }

    /// Stands the volume over a plot of a seat as it is seen from a step
    /// afar, anew: each block of cells afar by the lowest corner, in the
    /// seat's own cells, of the cells it is seen from. What was drawn of it
    /// stays until it is drawn again.
    fn stand_afar(
        &mut self,
        generator: &Generator,
        seat: Seat,
        plot: [i32; 2],
        stand: Stand,
        scale: i32,
        blocks: &[([i32; 3], Vec<Cell>)],
    ) -> usize {
        self.revision += 1;
        let site = match self.site_at(seat, scale) {
            Some(site) => site,
            None => {
                self.sites.push(Seated {
                    seat,
                    sphere: seat.sphere(generator),
                    scale,
                    volumes: Volumes::new(PLOT_BITS - scale.trailing_zeros()),
                    balls: BTreeMap::new(),
                });
                self.sites.len() - 1
            }
        };
        let volumes = &mut self.sites[site].volumes;
        let was = volumes.bounds(plot);
        let read = |volumes: &Volumes, bounds: Span| -> Vec<([i32; 3], Vec<Cell>)> {
            let chunks = volumes.chunks_in(bounds).into_iter();
            chunks
                .map(|chunk| (chunk, volumes.cells(Volumes::chunk_span(chunk))))
                .collect()
        };
        let before = was.map_or_else(Vec::new, |bounds| read(volumes, bounds));
        volumes.close(plot);
        let low = stand.low.div_euclid(scale);
        let top = (stand.low + stand.height as i32 + scale - 1).div_euclid(scale);
        volumes.open(plot, low, (top - low) as u32);
        for (corner, cells) in blocks {
            let side = (cells.len() as f64).cbrt().round() as i32;
            let at = corner.map(|n| n.div_euclid(scale));
            volumes.restore(Span::between(at, at.map(|n| n + side - 1)), cells);
        }
        let Some(bounds) = volumes.bounds(plot) else {
            return site;
        };
        let now = read(volumes, bounds);
        if was == Some(bounds) {
            // A side looks one cell round, into the chunks beside.
            let differs = before
                .iter()
                .zip(&now)
                .filter(|(before, now)| before != now);
            let around = differs
                .filter_map(|((chunk, _), _)| Volumes::chunk_span(*chunk).grown(1).meet(bounds));
            let owed: Vec<[i32; 3]> = around.flat_map(|span| volumes.chunks_in(span)).collect();
            self.stale
                .extend(owed.into_iter().map(|chunk| (site, chunk)));
        } else {
            let all = before.into_iter().chain(now);
            self.stale.extend(all.map(|(chunk, _)| (site, chunk)));
        }
        site
    }

    /// Holds a volume the body left behind as it is seen from a step
    /// further, made from what is held of it at `scale`. That copy is drawn
    /// until the further one is, a few chunks an update, so letting it go
    /// costs no frame more than drawing any other change.
    fn leave(&mut self, generator: &Generator, seat: Seat, plot: [i32; 2], scale: i32) {
        let Some(site) = self.site_at(seat, scale) else {
            return;
        };
        let volumes = &self.sites[site].volumes;
        let Some(bounds) = volumes.bounds(plot) else {
            return;
        };
        let blocks: Vec<([i32; 3], Vec<Cell>)> = volumes
            .stored(plot)
            .into_iter()
            .map(|chunk| {
                let cells = volumes.cells(Volumes::chunk_span(chunk));
                (
                    chunk.map(|n| n * scale),
                    voxel::afar(&cells, CHUNK as usize),
                )
            })
            .collect();
        let stand = Stand {
            low: bounds.min[2] * scale,
            height: bounds.size()[2] * scale as u32,
        };
        let further = scale * AFAR;
        self.stand_afar(generator, seat, plot, stand, further, &blocks);
        self.leaving.insert((seat, plot, scale));
        if let Some(link) = self.keeper.world_mut() {
            let version = match scale {
                1 => link.versions.get(&(seat, plot)),
                _ => link.afar.get(&(seat, plot, scale)),
            };
            if let Some(&version) = version {
                link.afar.insert((seat, plot, further), version);
            }
        }
    }

    /// Takes away the volume over a plot at a step: whole, or afar.
    fn remove_at(&mut self, seat: Seat, plot: [i32; 2], scale: i32) {
        match scale {
            1 => self.remove(seat, plot),
            _ => self.remove_afar(seat, plot, scale),
        }
    }

    /// Takes away a volume held as it is seen from a step afar, and its
    /// picture.
    fn remove_afar(&mut self, seat: Seat, plot: [i32; 2], scale: i32) {
        self.retiring.remove(&(seat, plot, scale));
        self.leaving.remove(&(seat, plot, scale));
        if let Some(link) = self.keeper.world_mut() {
            link.afar.remove(&(seat, plot, scale));
        }
        let Some(site) = self.site_at(seat, scale) else {
            return;
        };
        let Some(bounds) = self.sites[site].volumes.bounds(plot) else {
            return;
        };
        for chunk in self.sites[site].volumes.chunks_in(bounds) {
            self.undraw(site, chunk);
            self.show(site, chunk, None);
            self.stale.remove(&(site, chunk));
        }
        self.sites[site].volumes.close(plot);
        self.revision += 1;
    }

    /// Takes away every copy afar of the volume over a plot.
    fn remove_afar_all(&mut self, seat: Seat, plot: [i32; 2]) {
        for step in seat::AFAR {
            self.remove_afar(seat, plot, step.scale);
        }
    }

    /// Whether the volume over a plot is drawn at a step as it is held there:
    /// no chunk of it owes a mesh.
    fn drawn_at(&self, seat: Seat, plot: [i32; 2], scale: i32) -> bool {
        let Some(site) = self.site_at(seat, scale) else {
            return false;
        };
        let volumes = &self.sites[site].volumes;
        let owed = |&&(at, chunk): &&(usize, [i32; 3])| {
            at == site && volumes.plot_of(chunk[0], chunk[1]) == plot
        };
        volumes.is_open(plot) && !self.stale.iter().any(|owed_one| owed(&owed_one))
    }

    /// Lets go of a copy afar once the nearest copy held nearer is drawn,
    /// and of a copy left behind once the copy a step further is drawn.
    fn retire(&mut self) {
        let steps: Vec<i32> = core::iter::once(1)
            .chain(seat::AFAR.iter().map(|step| step.scale))
            .collect();
        let retiring: Vec<(Seat, [i32; 2], i32)> = self.retiring.iter().copied().collect();
        for (seat, plot, scale) in retiring {
            let nearer = steps.iter().copied().filter(|&at| at < scale);
            match nearer.into_iter().find(|&at| self.held_at(seat, plot, at)) {
                Some(at) if self.drawn_at(seat, plot, at) => self.remove_afar(seat, plot, scale),
                Some(_) => {}
                // Nothing nearer is held: this copy is the best there is.
                None => {
                    self.retiring.remove(&(seat, plot, scale));
                }
            }
        }
        let leaving: Vec<(Seat, [i32; 2], i32)> = self.leaving.iter().copied().collect();
        for (seat, plot, scale) in leaving {
            let further = scale * AFAR;
            if !self.held_at(seat, plot, further) {
                self.leaving.remove(&(seat, plot, scale));
            } else if self.drawn_at(seat, plot, further) {
                self.leaving.remove(&(seat, plot, scale));
                self.remove_at(seat, plot, scale);
            }
        }
    }

    /// Counts a change in the volumes it landed in. A volume that missed one
    /// stays at the version it had, and the next look brings it whole.
    fn counted(&mut self, seat: Seat, stood: &[wire::Stood]) {
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        for stood in stood {
            if let Some(held) = link.versions.get_mut(&(seat, [stood.plot_x, stood.plot_y]))
                && held.checked_add(1) == Some(stood.version)
            {
                *held = stood.version;
            }
        }
    }

    /// Changes the cells of a site as the world says, under what this client
    /// made and the world has not answered: its pending changes come off,
    /// the world's change is made, and they go back on, each over what is
    /// there now. With `fresh`, the box of a volume the world just showed
    /// whole, there is nothing of the pending under it to take off.
    fn rebase<Made: IntoIterator<Item = Span>>(
        &mut self,
        site: usize,
        fresh: Option<Span>,
        change: impl FnOnce(&mut Volumes) -> Made,
    ) {
        let mut pending = match self.keeper.world_mut() {
            Some(link) => core::mem::take(&mut link.pending),
            None => Vec::new(),
        };
        let volumes = &mut self.sites[site].volumes;
        let mut changed: Vec<Span> = Vec::new();
        if fresh.is_none() {
            for made in pending.iter().rev().filter(|made| made.site == site) {
                changed.extend(volumes.restore(made.span, &made.before));
            }
        }
        changed.extend(change(volumes));
        for made in pending.iter_mut().filter(|made| made.site == site) {
            made.before = volumes.cells(made.span);
            for &gesture in &made.gestures {
                changed.extend(volumes.apply(gesture));
            }
        }
        if let Some(link) = self.keeper.world_mut() {
            link.pending = pending;
        }
        for changed in changed {
            self.redraw(site, changed);
        }
    }

    /// Takes a refused change off from under what was made after it: those
    /// come off first, it comes off, and they go back on.
    fn unmake(&mut self, refused: Pending) {
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        // What was made before it stays as it is: only what came after it
        // may stand on what it made.
        let later = link
            .pending
            .iter()
            .position(|made| made.id.wrapping_sub(refused.id) < u32::MAX / 2)
            .unwrap_or(link.pending.len());
        let earlier: Vec<Pending> = link.pending.drain(..later).collect();
        self.rebase(refused.site, None, |volumes| {
            volumes.restore(refused.span, &refused.before)
        });
        if let Some(link) = self.keeper.world_mut() {
            link.pending.splice(0..0, earlier);
        }
    }

    /// The world's answer to an op of the cells: it landed, with an empty
    /// code, or the code of why it was refused. False for an answer to
    /// nothing the cells asked.
    pub(crate) fn answered(&mut self, id: u32, code: &str) -> bool {
        let Some(link) = self.keeper.world_mut() else {
            return false;
        };
        let landed = code.is_empty();
        if let Some(at) = link.pending.iter().position(|made| made.id == id) {
            if landed {
                link.pending.remove(at);
                link.history = (link.history.0 + 1, 0);
                return true;
            }
            // Refused: it comes off from under what was made after it.
            let refused = link.pending.remove(at);
            self.unmake(refused);
            return true;
        }
        match link.waiting.remove(&id) {
            Some(Waiting::Open(seat, plot)) => {
                if !landed {
                    self.remove(seat, plot);
                }
            }
            Some(Waiting::Chunks) => {
                if landed {
                    link.history = (link.history.0 + 1, 0);
                }
            }
            // Refused for its size, the change is let go; for any other why,
            // there is none.
            Some(Waiting::TakeBack) => {
                let (done, undone) = link.history;
                link.history = match code {
                    "" => (done.saturating_sub(1), undone + 1),
                    "size" => (done.saturating_sub(1), undone),
                    _ => (0, undone),
                };
            }
            Some(Waiting::PutBack) => {
                let (done, undone) = link.history;
                link.history = match code {
                    "" => (done + 1, undone.saturating_sub(1)),
                    "size" => (done, undone.saturating_sub(1)),
                    _ => (done, 0),
                };
            }
            None => return false,
        }
        true
    }
}

/// How a volume stands that holds a box of cells.
fn stand_of(held: Span) -> Stand {
    Stand {
        low: held.min[2],
        height: held.size()[2],
    }
}

/// Makes chunks what the world says they are. The box around every cell that
/// changed.
fn restore_chunks(volumes: &mut Volumes, chunks: &[wire::Chunk]) -> Option<Span> {
    let made = chunks.iter().filter_map(|chunk| {
        let cells = unpack(&chunk.cells, CHUNK_CELLS)?;
        volumes.restore(Volumes::chunk_span([chunk.x, chunk.y, chunk.z]), &cells)
    });
    made.reduce(|a, b| a.with(b.min).with(b.max))
}

/// A colour of the palette for each a paint can be.
const _: () = assert!(PALETTE.len() == Paint::COLORS as usize);

/// The colour of a paint.
pub(crate) fn paint_rgb(paint: u8) -> [u8; 3] {
    PALETTE[usize::from(Paint::of(paint).color)]
}

/// How the sides of a paint are drawn: its colour and how much it shines
/// with it, then its edge. A part in a paint is drawn so too.
pub(crate) fn paint_look(paint: u8) -> ([u8; 4], u8) {
    let [r, g, b] = paint_rgb(paint);
    let paint = Paint::of(paint);
    let shine = match paint.finish {
        Finish::Light => u8::MAX,
        Finish::Matte | Finish::Glass => 0,
    };
    let edge = match paint.edge {
        Edge::None => 0,
        Edge::Black => 1,
        Edge::White => 2,
    };
    ([r, g, b, shine], edge)
}

/// How what a hand would make is drawn in a colour: the colour between the
/// lines, and lines that stand out of it, black over a pale colour and
/// white over a dark one.
fn ghost_look([r, g, b]: [u8; 3]) -> ([u8; 4], [u8; 4]) {
    let pale = u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1400;
    let ink = if pale { 0 } else { u8::MAX };
    ([r, g, b, GHOST_FILL], [ink, ink, ink, GHOST_INK])
}

/// The lamp the sides that shine among some come to: where their middle is,
/// their colour, and brighter and further reaching the more they are.
fn lamp(sector: Sector, sphere: QuadSphere, quads: &[Quad]) -> Option<Lamp> {
    let (mut sides, mut middle, mut color) = (0.0_f32, DVec3::ZERO, Vec3::ZERO);
    for quad in quads {
        if Paint::of(quad.paint).finish != Finish::Light {
            continue;
        }
        sides += 1.0;
        let [p, _, q, _] = quad.corners();
        middle += (DVec3::from(p.map(f64::from)) + DVec3::from(q.map(f64::from))) / 2.0;
        color += Vec3::from(paint_rgb(quad.paint).map(|c| (f32::from(c) / 255.0).powf(2.2)));
    }
    if sides == 0.0 {
        return None;
    }
    let middle = middle / f64::from(sides);
    let point = SurfacePoint::new(sector, middle.x, middle.y);
    let many = sides.min(LAMP_SIDES).sqrt();
    Some(Lamp {
        position: DVec3::from(sphere.position(point, middle.z * BLOCK_M)),
        color: color / sides * LAMP_GAIN * many,
        reach_m: (LAMP_REACH_M + LAMP_GROWS_M * (many - 1.0)).min(LAMP_FAR_M),
        size_m: LAMP_SIZE_M,
        beam: None,
    })
}

/// Sides of cells as what a hand would make is drawn, each in the colour of
/// its paint, a line between each cell and the next.
pub(crate) fn ghost_mesh(
    sector: Sector,
    sphere: QuadSphere,
    quads: &[Quad],
    rgb: impl Fn(u8) -> [u8; 3],
) -> GuideMesh {
    let rim = [0; 4];
    let sides = mesh(sector, sphere, 1, quads, paint_look, GHOST_LIFT_M);
    // Each corner says where it is on its side, counted from a corner of
    // the frame every plot has, as the lines of a guide are.
    let plot = (1 << PLOT_BITS) - 1;
    let lattice = quads.iter().flat_map(|quad| {
        let (color, ink) = ghost_look(rgb(quad.paint));
        let (b, c) = ((quad.face.axis + 1) % 3, (quad.face.axis + 2) % 3);
        let from = [quad.cell[b] & !plot, quad.cell[c] & !plot];
        quad.corners().map(|p| {
            let lattice = [(p[b] - from[0]) as f32, (p[c] - from[1]) as f32];
            (lattice, color, ink)
        })
    });
    let corners = lattice.zip(&sides.vertices);
    let vertices = corners.map(|((lattice, color, ink), corner)| GuideVertex {
        position: corner.position,
        lattice,
        color,
        ink,
        rim,
    });
    GuideMesh {
        origin: sides.origin,
        vertices: vertices.collect(),
        indices: sides.indices,
    }
}

/// Boxes of the world, each by its eight corners, `x` first, then `y`, then
/// `z`: see-through and pale, a line along each edge.
pub(crate) fn boxes_mesh(boxes: &[[DVec3; 8]]) -> GuideMesh {
    // The corners of each side, counter clockwise from out of the box.
    const SIDES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut mesh = GuideMesh {
        origin: boxes.first().map_or(DVec3::ZERO, |corners| corners[0]),
        vertices: Vec::with_capacity(boxes.len() * 24),
        indices: Vec::with_capacity(boxes.len() * 36),
    };
    let (color, ink) = ghost_look(ROOM_COLOR);
    for corners in boxes {
        for side in SIDES {
            let base = mesh.vertices.len() as u32;
            let round = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let vertices = side
                .into_iter()
                .zip(round)
                .map(|(corner, lattice)| GuideVertex {
                    position: (corners[corner] - mesh.origin).as_vec3().to_array(),
                    lattice,
                    color,
                    ink,
                    rim: [0; 4],
                });
            let vertices: Vec<GuideVertex> = vertices.collect();
            mesh.vertices.extend(vertices);
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|n| base + n));
        }
    }
    mesh
}

fn guide_id(slot: usize) -> VolumeMeshId {
    VolumeMeshId(GUIDES - slot as u64)
}

/// The sides of a guide's box, bent onto the body its seat is on as the
/// cells are and standing a little off it, each corner saying where it is on
/// its side.
fn guide_mesh(sphere: QuadSphere, guide: Guide) -> GuideMesh {
    let (low, high) = (guide.span.min, guide.span.max.map(|n| n + 1));
    let mut mesh = GuideMesh {
        origin: DVec3::ZERO,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let sector = guide.seat.sector();
    let (color, ink, rim) = match guide.paint {
        Some(paint) => {
            let ([r, g, b], [ir, ig, ib]) = (paint_rgb(paint), FRAME_COLOR);
            ([r, g, b, FRAME_FILL], [ir, ig, ib, FRAME_INK], [0; 4])
        }
        None => {
            let [r, g, b] = ROOM_COLOR;
            ([r, g, b, ROOM_FILL], [r, g, b, ROOM_INK], ROOM_RIM)
        }
    };
    let at = |p: [f64; 3]| {
        let point = SurfacePoint::new(sector, p[0], p[1]);
        DVec3::from(sphere.position(point, p[2] * BLOCK_M))
    };
    mesh.origin = at(low.map(f64::from));
    // Lines are counted from a corner of the frame every plot has: those of
    // two guides side by side meet.
    let from = |n: i32| (n.rem_euclid(1 << PLOT_BITS)) as f32;
    // Where the quads of a side are cut along an axis: every few cells
    // along the ground, which curves, and nowhere up, which is straight.
    let cuts = |axis: usize| -> Vec<i32> {
        let step = match axis {
            2 => usize::MAX,
            _ => GUIDE_STEP as usize,
        };
        let mut cuts: Vec<i32> = (low[axis]..high[axis]).step_by(step).collect();
        cuts.push(high[axis]);
        cuts
    };
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let (along_a, along_b) = (cuts(a), cuts(b));
        for (level, out) in [(low[axis], -GUIDE_LIFT), (high[axis], GUIDE_LIFT)] {
            for across_a in along_a.windows(2) {
                for across_b in along_b.windows(2) {
                    let base = mesh.vertices.len() as u32;
                    let corners = [
                        (across_a[0], across_b[0]),
                        (across_a[1], across_b[0]),
                        (across_a[1], across_b[1]),
                        (across_a[0], across_b[1]),
                    ];
                    for (pa, pb) in corners {
                        let mut p = [0.0; 3];
                        p[axis] = f64::from(level) + out;
                        p[a] = f64::from(pa);
                        p[b] = f64::from(pb);
                        mesh.vertices.push(GuideVertex {
                            position: (at(p) - mesh.origin).as_vec3().to_array(),
                            lattice: [
                                from(low[a]) + (pa - low[a]) as f32,
                                from(low[b]) + (pb - low[b]) as f32,
                            ],
                            color,
                            ink,
                            rim,
                        });
                    }
                    mesh.indices
                        .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
                }
            }
        }
    }
    if guide.paint.is_some() {
        for (from, to, half) in bars(low, high) {
            bar(&mut mesh, from, to, half, at);
        }
    }
    mesh
}

/// The bars of light of a box, each from one end to the other and half as
/// wide as said: its twelve edges, and the lines between the bays of its top.
fn bars(low: [i32; 3], high: [i32; 3]) -> Vec<([i32; 3], [i32; 3], f64)> {
    let mut bars = Vec::new();
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for (pa, pb) in [
            (low[a], low[b]),
            (high[a], low[b]),
            (low[a], high[b]),
            (high[a], high[b]),
        ] {
            let (mut from, mut to) = (low, high);
            (from[a], to[a]) = (pa, pa);
            (from[b], to[b]) = (pb, pb);
            bars.push((from, to, EDGE_BAR));
        }
    }
    for axis in 0..2 {
        let across = 1 - axis;
        let bays = (low[across] + 1..high[across]).filter(|n| n.rem_euclid(BAY) == 0);
        for n in bays {
            let (mut from, mut to) = (low, high);
            (from[across], to[across]) = (n, n);
            from[2] = high[2];
            bars.push((from, to, BAY_BAR));
        }
    }
    bars
}

/// One bar along an axis, four sides of it, cut as a guide's sides are so it
/// bends with them.
fn bar(
    mesh: &mut GuideMesh,
    from: [i32; 3],
    to: [i32; 3],
    half: f64,
    at: impl Fn([f64; 3]) -> DVec3,
) {
    let axis = (0..3).find(|&axis| from[axis] != to[axis]).unwrap_or(0);
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let [red, green, blue] = FRAME_COLOR;
    let color = [red, green, blue, FRAME_BAR];
    // Past its ends by its own width, so bars meet in a whole corner.
    let (start, end) = (f64::from(from[axis]) - half, f64::from(to[axis]) + half);
    let mut cuts = vec![start];
    if axis != 2 {
        let inner = (from[axis] + 1..to[axis]).filter(|n| (n - from[axis]) % GUIDE_STEP == 0);
        cuts.extend(inner.map(f64::from));
    }
    cuts.push(end);
    let round = [[-half, -half], [half, -half], [half, half], [-half, half]];
    for piece in cuts.windows(2) {
        for side in 0..4 {
            let base = mesh.vertices.len() as u32;
            let (one, next) = (round[side], round[(side + 1) % 4]);
            for (along, off) in [
                (piece[0], one),
                (piece[1], one),
                (piece[1], next),
                (piece[0], next),
            ] {
                let mut p = from.map(f64::from);
                p[axis] = along;
                p[a] += off[0];
                p[b] += off[1];
                mesh.vertices.push(GuideVertex {
                    position: (at(p) - mesh.origin).as_vec3().to_array(),
                    // The middle of a cell: no line runs through a bar.
                    lattice: [0.5; 2],
                    color,
                    ink: color,
                    rim: [0; 4],
                });
            }
            mesh.indices
                .extend([0, 1, 2, 0, 2, 3].map(|corner| base + corner));
        }
    }
}

/// A slab of a sector's cells as one plain sheet bent onto the planet: its top
/// and the four sides round it, in one colour and with no edge. Nothing of its
/// cells shows, so it is cut every [`TILE`] of them and not at each: a slab
/// under something hundreds of metres long is still a small mesh. Its
/// underside is left out: the eye that turns about a build stays over it.
fn slab_mesh(sector: Sector, sphere: QuadSphere, slab: Span) -> VolumeMesh {
    let end = slab.max.map(|n| n + 1);
    let cuts = |axis: usize| -> Vec<i32> {
        let inner = (slab.min[axis]..end[axis]).step_by(TILE);
        inner.chain([end[axis]]).collect()
    };
    let at = |[x, y, z]: [i32; 3]| {
        let point = SurfacePoint::new(sector, f64::from(x), f64::from(y));
        let up = DVec3::from(sphere.blocks().direction(point));
        up * (sphere.radius_m() + f64::from(z) * BLOCK_M)
    };
    let origin = at([slab.min[0], slab.min[1], end[2]]);
    let mut mesh = VolumeMesh {
        origin,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    // A sheet from its corners in rows, each row as long and going the way
    // that keeps the sheet's face toward who sees it.
    let mut sheet = |rows: Vec<Vec<[i32; 3]>>| {
        let across = rows[0].len() as u32;
        let base = mesh.vertices.len() as u32;
        let corner = |row: usize, n: usize| (at(rows[row][n]) - origin).as_vec3();
        let normal = (corner(0, 1) - corner(0, 0))
            .cross(corner(1, 0) - corner(0, 0))
            .normalize_or(Vec3::Z)
            .to_array();
        mesh.vertices
            .extend(rows.iter().flatten().map(|&corner| VolumeVertex {
                position: (at(corner) - origin).as_vec3().to_array(),
                normal,
                color: FLOOR_COLOR,
                side: [u8::MAX, 0, 0, 0],
            }));
        for row in 0..rows.len() as u32 - 1 {
            for n in 0..across - 1 {
                let low = base + row * across + n;
                let high = low + across;
                mesh.indices
                    .extend([low, low + 1, high + 1, low, high + 1, high]);
            }
        }
    };
    let ([xs, ys], heights) = ([cuts(0), cuts(1)], [slab.min[2], end[2]]);
    let row = |y: i32| xs.iter().map(move |&x| [x, y, end[2]]).collect();
    sheet(ys.iter().map(|&y| row(y)).collect());
    let along_x = |y: i32, z: i32| xs.iter().map(move |&x| [x, y, z]);
    let along_y = |x: i32, z: i32| ys.iter().map(move |&y| [x, y, z]);
    sheet(heights.map(|z| along_x(slab.min[1], z).collect()).into());
    sheet(heights.map(|z| along_x(end[1], z).rev().collect()).into());
    sheet(heights.map(|z| along_y(end[0], z).collect()).into());
    sheet(
        heights
            .map(|z| along_y(slab.min[0], z).rev().collect())
            .into(),
    );
    mesh
}

/// Bends the sides of a sector's cells onto the planet: every corner goes
/// through the address it is, so neighbouring sides share their corners
/// exactly, across two volumes as within one, and a volume on a small world
/// curves with it. `lift_m` stands each side off along its own normal, and
/// `look` says how the sides of a paint are drawn: their colour and shine,
/// then their edge.
fn mesh(
    sector: Sector,
    sphere: QuadSphere,
    scale: i32,
    quads: &[Quad],
    look: impl Fn(u8) -> ([u8; 4], u8),
    lift_m: f32,
) -> VolumeMesh {
    let corners = |quad: &Quad| quad.corners().map(|p| p.map(|n| n * scale));
    let Some(first) = quads.first() else {
        return VolumeMesh {
            origin: DVec3::ZERO,
            vertices: Vec::new(),
            indices: Vec::new(),
        };
    };
    // The directions of every column corner the sides use, worked out once:
    // a direction costs two tangents, a height only a multiply.
    let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
    for corner in quads.iter().flat_map(corners) {
        for i in 0..2 {
            low[i] = low[i].min(corner[i]);
            high[i] = high[i].max(corner[i]);
        }
    }
    let width = (high[0] - low[0] + 1) as usize;
    let directions: Vec<DVec3> = (low[1]..=high[1])
        .flat_map(|y| (low[0]..=high[0]).map(move |x| (x, y)))
        .map(|(x, y)| {
            let point = SurfacePoint::new(sector, f64::from(x), f64::from(y));
            DVec3::from(sphere.blocks().direction(point))
        })
        .collect();
    let radius_m = sphere.radius_m();
    let at = |p: [i32; 3]| {
        let direction = directions[(p[1] - low[1]) as usize * width + (p[0] - low[0]) as usize];
        direction * (radius_m + f64::from(p[2]) * BLOCK_M)
    };
    let base_at = at(corners(first)[0]);

    let mut vertices = Vec::with_capacity(quads.len() * 4);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    for quad in quads {
        let corners = corners(quad).map(|p| (at(p) - base_at).as_vec3());
        // Each sector's frame is right handed (`u x v` is out), so a side
        // wound counter clockwise in cells is wound so in the world.
        let normal = (corners[1] - corners[0])
            .cross(corners[3] - corners[0])
            .normalize_or(Vec3::Z);
        let (color, edge) = look(quad.paint);
        let base = vertices.len() as u32;
        // Round the side from its first corner: across, then up, then back.
        let across = [[0, 0], [u8::MAX, 0], [u8::MAX, u8::MAX], [0, u8::MAX]];
        for ((corner, open), [u, v]) in corners.into_iter().zip(quad.open).zip(across) {
            vertices.push(VolumeVertex {
                position: (corner + normal * lift_m).to_array(),
                normal: normal.to_array(),
                color,
                side: [open * (u8::MAX / 3), u, v, edge],
            });
        }
        let order = if quad.flipped() {
            [1, 2, 3, 1, 3, 0]
        } else {
            [0, 1, 2, 0, 2, 3]
        };
        indices.extend(order.map(|k| base + k));
    }
    VolumeMesh {
        origin: base_at,
        vertices,
        indices,
    }
}

#[cfg(test)]
impl Cells {
    /// Opens the volume over a column and lays a floor across its plot, one
    /// cell thick, over the highest ground under it. Returns the first cell
    /// over the corner of the floor: tests speak in cells counted from there.
    pub(crate) fn floor(&mut self, generator: &Generator, point: SurfacePoint) -> [i32; 3] {
        self.open(generator, point.sector.into(), point)
            .expect("dry land");
        let [x, y] = plot_of(point).map(|n| n << PLOT_BITS);
        let side = 1 << PLOT_BITS;
        let highest = (0..=side)
            .flat_map(|dy| (0..=side).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| {
                let (u, v) = (f64::from(x + dx), f64::from(y + dy));
                ground(
                    generator,
                    point.sector.into(),
                    SurfacePoint::new(point.sector, u, v),
                )
            })
            .fold(f64::MIN, f64::max);
        let top = highest.ceil() as i32;
        let far = side - 1;
        let span = Span::between([x, y, top - 1], [x + far, y + far, top - 1]);
        self.apply(point.sector, &[Gesture::Create { span, paint: 0 }]);
        // The floor is there to stand on, not to take back.
        self.done.clear();
        self.changes.clear();
        [x, y, top]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plants::Rooting;
    use crate::terrain::{Body as Ground, Kind, Terrain, Viewpoint};
    use gaia::flora::Flora;
    use scene::{PatchId, PlantRecord, TerrainChange};
    use worldgen::Recipe;

    fn world() -> (Generator, SurfacePoint) {
        let generator = Generator::new(Recipe::new(1)).unwrap();
        let side = f64::from(generator.sphere().blocks().side());
        let sector = Sector::new(4).unwrap();
        (
            generator,
            SurfacePoint::new(sector, side * 0.41, side * 0.37),
        )
    }

    /// A world with a floor laid across the plot where [`world`] stands, and
    /// the first cell over its corner.
    fn opened() -> (Generator, Cells, [i32; 3]) {
        let (generator, point) = world();
        let mut cells = Cells::default();
        let origin = cells.floor(&generator, point);
        (generator, cells, origin)
    }

    /// A column `plots` plots along `u` from another.
    fn along(point: SurfacePoint, plots: i32) -> SurfacePoint {
        let blocks = f64::from(plots << PLOT_BITS);
        SurfacePoint::new(point.sector, point.u + blocks, point.v)
    }

    fn at(origin: [i32; 3], cell: [i32; 3]) -> [i32; 3] {
        [0, 1, 2].map(|i| origin[i] + cell[i])
    }

    fn create(a: [i32; 3], b: [i32; 3], paint: u8) -> Gesture {
        Gesture::Create {
            span: Span::between(a, b),
            paint,
        }
    }

    /// The middle of the top of a cell.
    fn top(cells: &Cells, cell: [i32; 3]) -> DVec3 {
        let site = &cells.sites[0];
        let low = site.corner([cell[0], cell[1], cell[2] + 1]);
        let high = site.corner([cell[0] + 1, cell[1] + 1, cell[2] + 1]);
        (low + high) / 2.0
    }

    /// Every cell over the floor that is not air, in the volume the tests
    /// open, counted from the first: as high as the tests build.
    fn laid(cells: &Cells, origin: [i32; 3]) -> Vec<[i32; 3]> {
        let volumes = &cells.sites[0].volumes;
        let plot = volumes.plot_of(origin[0], origin[1]);
        let mut over = volumes.bounds(plot).expect("an open volume");
        over.min[2] = origin[2];
        over.max[2] = over.max[2].min(origin[2] + 64);
        over.cells()
            .filter(|&cell| !volumes.get(cell).is_air())
            .map(|cell| [0, 1, 2].map(|i| cell[i] - origin[i]))
            .collect()
    }

    /// Blocks of cells, each by its lowest corner.
    type Blocks = Vec<([i32; 3], Vec<Cell>)>;

    /// A wood seen from one place, a frame at a time, as cells come and go in
    /// it.
    struct Wood {
        generator: Generator,
        flora: Flora,
        terrain: Terrain,
        eye: Viewpoint,
        cells: Cells,
        /// The plot built on, and every plant rooted in it: whether a tree,
        /// and what it asks of the cells.
        plot: [i32; 2],
        rooted: Vec<(bool, Rooting)>,
        origins: HashMap<PatchId, DVec3>,
        plants: HashMap<PatchId, Vec<PlantRecord>>,
        /// The cells of every chunk as they were when it was last drawn.
        drawn: Drawn,
    }

    #[derive(Default)]
    struct Drawn(HashMap<(usize, [i32; 3]), Chunk>);

    /// Its sector, its step and its cells.
    type Chunk = (Sector, i32, Vec<Cell>);

    impl crate::terrain::Covers for Drawn {
        fn covered(&self, sector: Sector, column: [f64; 2], heights: [f64; 2]) -> bool {
            self.0.iter().any(|((_, chunk), (on, scale, cells))| {
                let scale = f64::from(*scale);
                let [x, y] = column.map(|at| (at / scale).floor() as i32);
                let [low, high] = heights.map(|m| (m / BLOCK_M / scale).floor() as i32);
                let span = Volumes::chunk_span(*chunk);
                let mut way = span
                    .cells()
                    .zip(cells)
                    .filter(|&([u, v, z], _)| [u, v] == [x, y] && (low..=high).contains(&z));
                *on == sector && way.any(|(_, cell)| !cell.is_air())
            })
        }

        fn about(&self, _: Sector, _: [f64; 2], _: i32) -> bool {
            true
        }
    }

    impl Wood {
        /// From `away_m` over a plot of a wood, nothing built.
        fn seen_from(away_m: f64) -> Wood {
            let generator = Generator::new(Recipe::new(1)).unwrap();
            let (flora, grid) = (Flora::grow(&generator), generator.sphere().blocks());
            let place = topology::place(grid, "0-5N5F9BG").unwrap().column;
            let (sector, plot) = (place.sector, plot_of(SurfacePoint::center_of(place)));
            let corner = plot.map(|n| (n << PLOT_BITS) as u32);
            let rooted = (flora
                .wood(&generator, sector, corner, 1 << PLOT_BITS)
                .iter())
            .filter_map(|plant| {
                let root = plant.rooted(&generator)?;
                let asks = Rooting::of(plant, root, generator.sphere());
                Some((plant.is_tree(), asks))
            })
            .collect::<Vec<_>>();
            assert!(
                rooted.iter().filter(|(tree, _)| *tree).count() > 4,
                "a wood"
            );
            let up = DVec3::from(grid.column_direction(place));
            let back = up;
            let right = up.any_orthonormal_vector();
            let axes = glam::DMat3::from_cols(right, back.cross(right), back);
            let mut terrain = Terrain::new(Ground::new(Kind::Planet, generator.sphere()));
            terrain.set_reach(Some(4000.0));
            Wood {
                eye: Viewpoint {
                    camera: scene::Camera {
                        position: up * (generator.sphere().radius_m() + 60.0 + away_m),
                        rotation: glam::DQuat::from_mat3(&axes),
                        fov_y: 1.0,
                        near: 0.1,
                    },
                    coarseness: 1.0,
                },
                generator,
                flora,
                terrain,
                cells: Cells::default(),
                plot,
                rooted,
                origins: HashMap::new(),
                plants: HashMap::new(),
                drawn: Drawn::default(),
            }
        }

        fn seat(&self) -> Seat {
            Seat::Sector(self.rooted[0].1.root().sector)
        }

        /// A slab over half the plot, from under its ground to over it, as it
        /// is held at a step: its stand, and its blocks of cells.
        fn slab(&self, scale: i32) -> (Stand, Blocks) {
            let (seat, mut whole) = (self.seat(), Cells::default());
            let [x, y] = self.plot.map(|n| n << PLOT_BITS);
            let point = SurfacePoint::new(seat.sector(), f64::from(x) + 0.5, f64::from(y) + 0.5);
            let stand = survey(&self.generator, seat, point).unwrap();
            whole.stand(&self.generator, seat, self.plot, stand);
            let side = 1 << PLOT_BITS;
            let span = Span::between(
                [x, y, stand.low],
                [
                    x + side / 2 - 1,
                    y + side - 1,
                    // As high as one change goes over half a plot.
                    stand.low + 511,
                ],
            );
            whole.apply(seat, &[Gesture::Create { span, paint: 0 }]);
            let volumes = &whole.sites[0].volumes;
            let blocks = (volumes.stored(self.plot).into_iter())
                .map(|chunk| {
                    let cells = volumes.cells(Volumes::chunk_span(chunk));
                    (chunk, voxel::chunk_afar(&cells, scale))
                })
                .collect();
            (stand, blocks)
        }

        /// One frame. Every patch that carries plants has each plant of the
        /// plot there or not by whether a cell drawn stands in its way, no
        /// frame sooner and none later.
        fn frame(&mut self) {
            let grid = self.generator.sphere().blocks();
            let owed = self.cells.stale.clone();
            self.cells.update(self.eye.camera.position);
            let sites = &self.cells.sites;
            for key in owed.difference(&self.cells.stale) {
                let (site, chunk) = (&sites[key.0], key.1);
                let cells = site.volumes.cells(Volumes::chunk_span(chunk));
                let own = (site.seat.sector(), site.scale, cells);
                self.drawn.0.insert(*key, own);
            }
            (self.drawn.0).retain(|(site, chunk), _| sites[*site].volumes.holds(*chunk));
            let touched = self.cells.drain_touched();
            let (generator, flora) = (&self.generator, Some(&self.flora));
            (self.terrain).regrow(generator, flora, &self.cells, &touched);
            let (eyes, budget) = ([self.eye], &mut crate::terrain::Budget::frame(None));
            (self.terrain).update(generator, flora, &self.cells, &eyes, 1.6, budget);
            for change in self.terrain.drain_changes() {
                match change {
                    TerrainChange::Add(id, mesh) => {
                        self.origins.insert(id, mesh.origin);
                    }
                    TerrainChange::Grow(id, Some(plants)) => {
                        self.plants.insert(id, plants);
                    }
                    TerrainChange::Grow(id, None) | TerrainChange::Remove(id) => {
                        self.plants.remove(&id);
                    }
                    TerrainChange::Regrow { id, gone, come } => {
                        let plants = self.plants.get_mut(&id).expect("a patch with plants");
                        plants.retain(|plant| {
                            let same = |other: &PlantRecord| other.position == plant.position;
                            !gone.iter().any(same) && !come.iter().any(same)
                        });
                        plants.extend(come);
                    }
                    TerrainChange::Plants(_) => {}
                }
            }
            // A coarse patch draws a foot a little aside of its column.
            let up = |root| DVec3::from(grid.column_direction(root));
            let radius_m = self.generator.sphere().radius_m();
            for (id, plants) in &self.plants {
                let feet: Vec<DVec3> = (plants.iter())
                    .map(|plant| self.origins[id] + glam::Vec3::from(plant.position).as_dvec3())
                    .map(|foot| foot.normalize())
                    .collect();
                for &(tree, asks) in &self.rooted {
                    let root = asks.root();
                    if !self.terrain.carries(*id, root, tree) {
                        continue;
                    }
                    let aside_m = |foot: &&DVec3| foot.distance(up(root)) * radius_m;
                    let there = feet.iter().filter(|foot| aside_m(foot) < 0.6).count();
                    let grows = !self.in_the_way(asks);
                    assert_eq!(
                        there,
                        usize::from(grows),
                        "tree {tree} at {root:?} of {id:?}"
                    );
                }
            }
        }

        /// Whether a cell drawn is in the way of a plant.
        fn in_the_way(&self, plant: Rooting) -> bool {
            !plant.grows(&self.drawn)
        }

        /// How many trees of the plot give way now.
        fn cleared(&self) -> usize {
            let trees = self.rooted.iter().filter(|(tree, _)| *tree);
            trees.filter(|(_, asks)| self.in_the_way(*asks)).count()
        }

        /// The first frame, everything come.
        fn open(&mut self) {
            let (generator, flora) = (&self.generator, Some(&self.flora));
            (self.terrain).settle(generator, flora, &self.cells, &[self.eye], 1.6);
            self.settle();
        }

        /// Frames until nothing is owed, and a few more.
        fn settle(&mut self) {
            for frame in 0.. {
                self.frame();
                if self.cells.settled() && self.terrain.finished() {
                    break;
                }
                assert!(frame < 3000, "it never settles");
            }
            (0..3).for_each(|_| self.frame());
        }
    }

    /// In every frame a build is drawn in, near or as it is seen from afar, no
    /// plant stands in its way on any patch that carries it, and none is gone
    /// before: a build come late, brought near, left behind, cut and taken
    /// down.
    #[test]
    fn plants_give_way_to_a_build_in_the_frame_it_is_drawn() {
        for (away_m, scale) in [(900.0, AFAR), (2600.0, AFAR * AFAR)] {
            let mut wood = Wood::seen_from(away_m);
            wood.open();
            let (seat, plot) = (wood.seat(), wood.plot);
            assert_eq!(wood.cleared(), 0);
            // It comes late, as it is seen from there.
            let (stand, blocks) = wood.slab(scale);
            let generator = wood.generator.clone();
            (wood.cells).stand_afar(&generator, seat, plot, stand, scale, &blocks);
            wood.settle();
            let far = wood.cleared();
            assert!(far > 1, "{far} trees give way from {away_m} m");
            // Its own cells come, and that copy goes once they are drawn.
            let (stand, blocks) = wood.slab(1);
            let site = wood.cells.stand(&generator, seat, plot, stand);
            for (chunk, cells) in &blocks {
                wood.cells.put(site, Volumes::chunk_span(*chunk), cells);
            }
            wood.cells.retiring.insert((seat, plot, scale));
            wood.settle();
            assert!(!wood.cells.held_at(seat, plot, scale), "the far copy goes");
            let near = wood.cleared();
            assert!((2..=far).contains(&near), "{near} trees near, {far} afar");
            // Half of it is cut, then it is left behind.
            let [x, y] = plot.map(|n| n << PLOT_BITS);
            let half = Span::between([x, y, stand.low], [x + 31, y + 31, stand.low + 511]);
            assert!((wood.cells).apply(seat, &[Gesture::Delete { span: half }]));
            wood.settle();
            assert!(wood.cleared() < near, "some stand again where it was cut");
            wood.cells.leave(&generator, seat, plot, 1);
            wood.settle();
            assert!(!wood.cells.held_at(seat, plot, 1), "the near copy goes");
            // Taken down, the wood is whole.
            wood.cells.remove_afar_all(seat, plot);
            wood.settle();
            assert_eq!(wood.cleared(), 0);
        }
    }

    #[test]
    fn a_volume_opens_over_the_plot_under_the_body_and_leaves_the_ground() {
        let (generator, point) = world();
        let direction = generator.sphere().blocks().direction(point);
        let ground_m = generator.sample(direction).height_m;
        let mut cells = Cells::default();
        cells
            .open(&generator, point.sector.into(), point)
            .expect("dry land");
        assert!(cells.covers(point.sector.into(), point));
        assert!(!cells.covers(point.sector.into(), along(point, 1)));
        // The address cuts it, wherever on the plot the body stood, and it
        // holds the ground of the plot and the air over it.
        let held = cells.bounds_over(point.sector.into(), point).unwrap();
        assert_eq!(held.min[0] % 64, 0);
        assert_eq!(held.min[1] % 64, 0);
        assert_eq!(held.size()[0], 64);
        assert_eq!(held.min[2] % 16, 0);
        let feet = (ground_m / BLOCK_M) as i32;
        assert!(held.contains([point.u as i32, point.v as i32, feet]));
        assert!(held.max[2] >= feet + seat::HEIGHT);
        // Nature is as it was: no stamp, and nothing built.
        assert!(generator.stamps().is_empty());
        assert_eq!(generator.sample(direction).height_m, ground_m);
        assert!(cells.drain_changes().is_empty());
    }

    /// A plot is occupied while its volume holds a cell: open and empty,
    /// it is not; its first cell makes it so, and its last erased unmakes it.
    #[test]
    fn a_plot_is_occupied_while_its_volume_holds_a_cell() {
        let (generator, point) = world();
        let mut cells = Cells::default();
        cells
            .open(&generator, point.sector.into(), point)
            .expect("dry land");
        assert_eq!(cells.occupied().count(), 0, "open and empty");
        let held = cells.bounds_over(point.sector.into(), point).unwrap();
        let cell = [held.min[0] + 5, held.min[1] + 5, held.max[2] - 1];
        assert!(cells.apply(point.sector, &[create(cell, cell, 1)]));
        let occupied: Vec<_> = cells.occupied().collect();
        assert_eq!(occupied, [(point.sector, plot_of(point))]);
        let span = Span::between(cell, cell);
        assert!(cells.apply(point.sector, &[Gesture::Delete { span }]));
        assert_eq!(cells.occupied().count(), 0, "its last cell erased");
    }

    /// A part of a volume over the plot of `point`, as a world shows it:
    /// the chunks these cells are in.
    fn shown(
        generator: &Generator,
        point: SurfacePoint,
        version: u64,
        cells: &[[i32; 3]],
        last: Option<bool>,
    ) -> Vec<u8> {
        let seat = Seat::Sector(point.sector);
        let stand = survey(generator, seat, point).expect("dry land");
        let plot = plot_of(point);
        let mut volumes = Volumes::new(PLOT_BITS);
        volumes.open(plot, stand.low, stand.height);
        for &cell in cells {
            volumes.apply(create(cell, cell, 1));
        }
        let chunks = volumes.stored(plot).into_iter();
        let seen = wire::Seen {
            volumes: vec![wire::Volume {
                seat: Some(seat.wire()),
                stood: Some(wire::Stood {
                    plot_x: plot[0],
                    plot_y: plot[1],
                    low: stand.low,
                    height: stand.height,
                    version,
                }),
                chunks: chunks
                    .map(|at| wire::Chunk {
                        x: at[0],
                        y: at[1],
                        z: at[2],
                        cells: pack(&volumes.cells(Volumes::chunk_span(at))),
                    })
                    .collect(),
                afar: 0,
                last,
            }],
            ..wire::Seen::default()
        };
        seen.encode_to_vec()
    }

    /// Three places of a volume, each in a chunk no other's sides reach.
    fn apart(cells: &Cells, generator: &Generator, point: SurfacePoint) -> [[i32; 3]; 3] {
        let room = cells.room(generator, Seat::Sector(point.sector), point);
        let room = room.unwrap();
        let [x, y, z] = [room.min[0] + 8, room.min[1] + 8, room.max[2] - 8];
        [[x, y, z], [x + 32, y, z], [x, y + 32, z]]
    }

    /// A volume as it stood when they went less deep, and a chunk at the
    /// lowest of what one opened now has.
    fn shallow(generator: &Generator, point: SurfacePoint) -> (Stand, [i32; 3]) {
        let now = survey(generator, Seat::Sector(point.sector), point).unwrap();
        let [x, y] = plot_of(point).map(|n| n << PLOT_BITS);
        let chunk = CHUNK as i32;
        let was = Stand {
            low: (now.low.div_euclid(chunk) + 1) * chunk,
            height: now.height,
        };
        (was, [x, y, was.low - chunk])
    }

    /// Alone, a build laid under a volume's floor takes it down as part of
    /// that change, and what stood in it stays.
    #[test]
    fn a_build_laid_under_a_floor_takes_it_down_and_its_undo_brings_it_up() {
        let (generator, point) = world();
        let seat = Seat::Sector(point.sector);
        let mut cells = Cells::default();
        let (was, chunk) = shallow(&generator, point);
        cells.stand(&generator, seat, plot_of(point), was);
        let before = cells.bounds_over(seat, point).unwrap();
        let post = [chunk[0] + 3, chunk[1] + 3, before.min[2]];
        let made = Gesture::Create {
            span: Span::between(post, post),
            paint: 9,
        };
        assert!(cells.apply(seat, &[made]));
        let room = cells.room(&generator, seat, point).unwrap();
        assert_eq!(room.min[2], chunk[2], "a build has the room a new one has");
        assert_eq!(room.max, before.max);

        let deep = vec![(chunk, vec![Cell::solid(5); CHUNK_CELLS])];
        cells.lay(&generator, seat, deep, false);
        let holds = |cells: &Cells| {
            let bounds = cells.bounds_over(seat, point).unwrap();
            let solid = |at| !cells.cell(seat, at).is_air();
            (bounds, solid(chunk), solid(post))
        };
        assert_eq!(holds(&cells), (room, true, true));
        cells.take_back(&generator);
        assert_eq!(holds(&cells), (before, false, true));
        cells.put_back(&generator);
        assert_eq!(holds(&cells), (room, true, true));
    }

    /// A world says a volume goes down: it does here, with nothing drawn
    /// again, and one held at another version waits to be shown whole.
    #[test]
    fn a_floor_the_world_moves_moves_here_and_draws_nothing_again() {
        let (generator, point) = world();
        let seat = Seat::Sector(point.sector);
        let mut cells = Cells::default();
        cells.link(1);
        let near = apart(&cells, &generator, point)[0];
        let seen = shown(&generator, point, 3, &[near], Some(true));
        cells.receive(&generator, wire::SEEN, &seen);
        cells.settle(DVec3::ZERO);
        cells.drain_changes();
        let was = cells.bounds_over(seat, point).unwrap();
        let mut said = |version| {
            let [plot_x, plot_y] = plot_of(point);
            let reseated = wire::Reseated {
                seat: Some(seat.wire()),
                stood: vec![wire::Stood {
                    plot_x,
                    plot_y,
                    low: was.min[2] - CHUNK as i32,
                    height: was.size()[2] + CHUNK,
                    version,
                }],
            };
            cells.receive(&generator, wire::RESEATED, &reseated.encode_to_vec());
            cells.settle(DVec3::ZERO);
            assert!(cells.drain_changes().is_empty());
            assert!(!cells.cell(seat, near).is_air());
            cells.bounds_over(seat, point).unwrap().min[2] - was.min[2]
        };
        assert_eq!(said(5), 0, "one between was missed");
        assert_eq!(said(4), -(CHUNK as i32));
    }

    /// A volume shown in parts stands once the last of them came, and what
    /// was held of it stands until then. Only the chunks that differ are
    /// drawn again, and none when nothing does.
    #[test]
    fn a_volume_shown_again_changes_whole_and_only_where_it_differs() {
        let (generator, point) = world();
        let seat = Seat::Sector(point.sector);
        let mut cells = Cells::default();
        cells.link(1);
        let places = apart(&cells, &generator, point);
        let [near, far, more] = places;
        let stands = |cells: &Cells| places.map(|at| !cells.cell(seat, at).is_air());
        let see = |cells: &mut Cells, version, at, last| {
            let seen = shown(&generator, point, version, &[at], Some(last));
            cells.receive(&generator, wire::SEEN, &seen);
            cells.settle(DVec3::ZERO);
            cells.drain_changes().len()
        };
        assert_eq!(see(&mut cells, 3, near, false), 0);
        assert!(!cells.covers(seat, point), "not whole yet");
        assert_eq!(see(&mut cells, 3, far, true), 2);
        assert_eq!(stands(&cells), [true, true, false]);

        // The world went and came back as it was: nothing is drawn again.
        cells.unlink();
        cells.link(2);
        let revision = cells.revision();
        assert_eq!(see(&mut cells, 3, near, false), 0);
        assert_eq!(stands(&cells), [true, true, false]);
        assert_eq!(see(&mut cells, 3, far, true), 0);
        assert_eq!(cells.revision(), revision);

        // Changed meanwhile, what was held stands until all of it came;
        // then one chunk goes and another comes.
        cells.unlink();
        cells.link(3);
        assert_eq!(see(&mut cells, 1, near, false), 0);
        assert_eq!(stands(&cells), [true, true, false]);
        assert_eq!(see(&mut cells, 1, more, true), 2);
        assert_eq!(stands(&cells), [true, false, true]);

        // A part the link dropped on is no part of what the next one shows.
        see(&mut cells, 2, far, false);
        cells.unlink();
        cells.link(4);
        see(&mut cells, 2, near, true);
        assert_eq!(stands(&cells), [true, false, false]);
    }

    /// An older world says no part is the last: the first makes the volume
    /// anew, and each after it adds to it.
    #[test]
    fn a_volume_of_a_world_that_says_no_last_part_stands_as_it_comes() {
        let (generator, point) = world();
        let seat = Seat::Sector(point.sector);
        let mut cells = Cells::default();
        cells.link(1);
        let places = apart(&cells, &generator, point);
        let [near, far, _] = places;
        let stands = |cells: &Cells| places.map(|at| !cells.cell(seat, at).is_air());
        let see = |cells: &mut Cells, at| {
            let seen = shown(&generator, point, 3, &[at], None);
            cells.receive(&generator, wire::SEEN, &seen);
        };
        see(&mut cells, near);
        see(&mut cells, far);
        assert_eq!(stands(&cells), [true, true, false]);
        cells.unlink();
        cells.link(2);
        see(&mut cells, far);
        assert_eq!(stands(&cells), [false, true, false]);
    }

    /// With no world the volumes near have come at once. In one, they come
    /// when the world says nothing near is lacking, or once the client has
    /// waited long enough, whatever it said; landed far, they come again.
    #[test]
    fn the_volumes_near_come_when_the_world_says_so_or_after_a_while() {
        let (generator, point) = world();
        let body = (
            Body::Planet,
            DVec3::from(generator.sphere().blocks().direction(point)),
        );
        let mut cells = Cells::default();
        assert!(cells.come(), "no world");
        cells.link(1);
        cells.look(&generator, body, None, 1.0 / 60.0);
        assert!(!cells.come(), "just linked");
        let asked = cells.drain_asks();
        let look = asked
            .iter()
            .find(|ask| ask.kind == wire::LOOK)
            .expect("a look");
        assert!(wire::Look::decode(look.payload.as_slice()).unwrap().waiting);
        let complete = wire::Seen {
            complete: true,
            ..wire::Seen::default()
        };
        cells.receive(&generator, wire::SEEN, &complete.encode_to_vec());
        assert!(cells.come(), "the world said so");
        // Landed far, it waits again, and looks at once, waiting.
        cells.arrived();
        assert!(!cells.come(), "arrived far");
        cells.look(&generator, body, None, 1.0 / 60.0);
        let asked = cells.drain_asks();
        let look = asked.iter().find(|ask| ask.kind == wire::LOOK);
        let look = wire::Look::decode(look.expect("a look at once").payload.as_slice());
        assert!(look.unwrap().waiting);
        cells.receive(&generator, wire::SEEN, &complete.encode_to_vec());
        assert!(cells.come(), "the world said so there");
        cells.link(1);
        for _ in 0..(COME_S * 60.0) as usize + 1 {
            cells.look(&generator, body, None, 1.0 / 60.0);
        }
        assert!(cells.come(), "waited {COME_S} s");
    }

    #[test]
    fn a_plot_on_the_edge_of_a_sector_stays_nature() {
        let (generator, point) = world();
        let side = f64::from(generator.sphere().blocks().side());
        let mut cells = Cells::default();
        for (u, v) in [(10.0, point.v), (point.u, side - 10.0), (side - 1.0, 1.0)] {
            let edge = SurfacePoint::new(point.sector, u, v);
            assert_eq!(
                cells.open(&generator, edge.sector.into(), edge),
                Err(Refusal::Seam),
                "{u} {v}"
            );
        }
        // One plot in, the edge is no reason: the sea may be.
        let inside = SurfacePoint::new(point.sector, 70.0, side - 70.0);
        assert_ne!(
            cells.open(&generator, inside.sector.into(), inside),
            Err(Refusal::Seam)
        );
    }

    #[test]
    fn a_change_of_many_chunks_is_drawn_over_updates_the_nearest_first() {
        let (_, mut cells, origin) = opened();
        let sector = cells.sites[0].seat.sector();
        cells.settle(DVec3::ZERO);
        cells.drain_changes();
        // Two blocks the width of the plot, sixteen cells high.
        let blocks = [
            create(at(origin, [0, 0, 0]), at(origin, [63, 31, 15]), 1),
            create(at(origin, [0, 32, 0]), at(origin, [63, 63, 15]), 2),
        ];
        assert!(cells.apply(sector, &blocks));
        let owed = cells.stale.len();
        assert!(owed > MESHES_PER_UPDATE, "{owed}");
        let eye = top(&cells, at(origin, [20, 20, 20]));
        let half = CHUNK as i32 / 2;
        let far = |cells: &Cells, (site, chunk): (usize, [i32; 3])| {
            cells.sites[site]
                .corner(chunk.map(|n| n + half))
                .distance(eye)
        };
        let mut nearest: Vec<(usize, [i32; 3])> = cells.stale.iter().copied().collect();
        nearest.sort_by(|&a, &b| far(&cells, a).total_cmp(&far(&cells, b)));
        // The update it landed in meshes nothing of it.
        cells.update(eye);
        assert!(cells.drain_changes().is_empty());
        assert_eq!(cells.stale.len(), owed);
        // The next meshes the nearest of what is owed, and no more.
        cells.update(eye);
        assert!(cells.drain_changes().len() <= MESHES_PER_UPDATE);
        let left: BTreeSet<_> = nearest[MESHES_PER_UPDATE..].iter().copied().collect();
        assert_eq!(cells.stale, left);
        let mut updates = 1;
        while !cells.settled() {
            cells.update(eye);
            updates += 1;
        }
        assert_eq!(updates, owed.div_ceil(MESHES_PER_UPDATE));
        assert!(!cells.drawn.is_empty());
    }

    #[test]
    fn a_gesture_stands_over_two_neighbours_and_is_taken_back_as_one() {
        let (generator, mut cells, origin) = opened();
        let (_, point) = world();
        cells
            .open(&generator, point.sector.into(), along(point, 1))
            .unwrap();
        // From the floor out over the plot beside it, where there is none.
        let row = create(at(origin, [60, 20, 0]), at(origin, [67, 20, 0]), 4);
        assert!(cells.apply(point.sector, &[row]));
        for x in 60..=67 {
            let cell = cells.cell(point.sector, at(origin, [x, 20, 0]));
            assert_eq!(cell.paint(), Some(4), "{x}");
        }
        cells.take_back(&generator);
        for x in 60..=67 {
            assert!(cells.cell(point.sector, at(origin, [x, 20, 0])).is_air());
        }
    }

    #[test]
    fn a_gesture_stops_where_no_volume_stands() {
        let (_, mut cells, origin) = opened();
        let sector = cells.sites[0].seat.sector();
        let row = create(at(origin, [60, 20, 0]), at(origin, [67, 20, 0]), 0);
        assert!(cells.apply(sector, &[row]));
        let held: Vec<[i32; 3]> = (60..64).map(|x| [x, 20, 0]).collect();
        assert_eq!(laid(&cells, origin), held);
        assert!(cells.holds(sector, at(origin, [63, 20, 0])));
        assert!(!cells.holds(sector, at(origin, [64, 20, 0])));
        // A sector nothing is built on holds nothing, and takes nothing.
        let other = Sector::new(1).unwrap();
        assert!(!cells.apply(other, &[row]));
        assert!(cells.cell(other, at(origin, [60, 20, 0])).is_air());
    }

    #[test]
    fn a_body_stands_astride_two_volumes() {
        let (generator, mut cells, origin) = opened();
        let (_, point) = world();
        cells
            .open(&generator, point.sector.into(), along(point, 1))
            .unwrap();
        // One cube at the edge of the second volume, level with the floor of
        // the first, and a body half on it, its middle over the first.
        let cube = at(origin, [64, 20, -1]);
        cells.apply(point.sector, &[create(cube, cube, 0)]);
        let floor_m = f64::from(origin[2]) * BLOCK_M;
        let beside = |du: f64| {
            let (u, v) = (f64::from(cube[0]) + du, f64::from(cube[1]) + 0.5);
            cells.footing(
                point.sector.into(),
                SurfacePoint::new(point.sector, u, v),
                floor_m,
            )
        };
        assert_eq!(beside(-0.3).unwrap().floor_m, Some(floor_m));
        // Its middle over the cube, nothing else of it on anything built.
        assert_eq!(beside(0.7).unwrap().floor_m, Some(floor_m));
        // Past the cube the second volume holds nothing up.
        assert_eq!(beside(2.0).unwrap().floor_m, None);
        // And off every volume there is no footing to speak of.
        let off = SurfacePoint::new(point.sector, f64::from(origin[0]) - 5.0, point.v);
        assert_eq!(cells.footing(off.sector.into(), off, floor_m), None);
    }

    #[test]
    fn a_body_stands_on_what_is_laid() {
        let (_, mut cells, origin) = opened();
        let sector = cells.sites[0].seat.sector();
        let row = create(at(origin, [10, 20, 0]), at(origin, [14, 20, 0]), 4);
        cells.apply(sector, &[row]);
        // One gesture is drawn in the update it landed in.
        cells.update(top(&cells, at(origin, [12, 20, 8])));
        assert!(!cells.drawn.is_empty());
        let on = SurfacePoint::new(
            sector,
            f64::from(origin[0]) + 12.5,
            f64::from(origin[1]) + 20.5,
        );
        let footing = cells
            .footing(on.sector.into(), on, f64::from(origin[2]) * BLOCK_M)
            .unwrap();
        assert_eq!(footing.floor_m, Some(f64::from(origin[2] + 1) * BLOCK_M));
    }

    #[test]
    fn the_ground_of_a_volume_is_aimed_at_and_hides_the_cell_under_it() {
        let (generator, mut cells, origin) = opened();
        let (_, point) = world();
        // A cube sunk two metres into the ground, under an eye over it: the
        // eye meets the ground of the volume, where a cell would stand in
        // it, and never the cube.
        let (x, y) = (origin[0] + 70, origin[1] + 20);
        let column = SurfacePoint::new(point.sector, f64::from(x), f64::from(y));
        let under = ground(&generator, column.sector.into(), column).floor() as i32;
        let sunk = [x, y, under - 4];
        cells
            .open(&generator, point.sector.into(), along(point, 1))
            .unwrap();
        cells.apply(point.sector, &[create(sunk, sunk, 0)]);
        let over = top(&cells, [x, y, under + 20]);
        let down = (top(&cells, sunk) - over).normalize();
        let aim = cells
            .sight(&generator, over, down, None)
            .aim()
            .expect("the ground");
        assert_eq!(aim.met, Met::Ground);
        assert_eq!(aim.hit.before(), [x, y, under]);
        assert!(cells.cell(aim.seat, aim.hit.before()).is_air());
        // Where no volume stands the ground is nothing to aim at, and hides
        // what is behind it all the same.
        let seat = Seat::Sector(point.sector);
        let plot = plot_of(along(point, 1)).map(|n| n << PLOT_BITS);
        let whole = Span::between([plot[0], plot[1], 0], [plot[0] + 63, plot[1] + 63, 0]);
        cells.raze(seat, whole, false);
        assert_eq!(cells.sight(&generator, over, down, None).aim(), None);
        // The floor beside it is in plain sight.
        let seen = at(origin, [30, 20, -1]);
        let floor = top(&cells, seen);
        let over = floor + floor.normalize() * 5.0;
        let sight = cells.sight(&generator, over, -floor.normalize(), None);
        let aim = sight.aim().expect("the floor");
        assert_eq!((aim.seat, aim.hit.cell), (point.sector.into(), seen));
        assert_eq!(aim.met, Met::Cell);
        // The address says where a corner of a cell is, as its sides are drawn.
        let corner = cells.corner(&generator, aim.seat, seen);
        assert_eq!(corner, cells.sites[0].corner(seen));
    }

    #[test]
    fn a_line_of_sight_meets_a_cell_built_as_far_as_it_is_asked_to_reach() {
        let (generator, mut cells, origin) = opened();
        let (_, point) = world();
        // A wall five plots along, past where a hand reaches to build.
        let far = along(point, 5);
        let column = SurfacePoint::new(far.sector, far.u, far.v);
        let under = ground(&generator, column.sector.into(), column).floor() as i32;
        let (x, y) = (far.u.floor() as i32, far.v.floor() as i32);
        cells.open(&generator, point.sector.into(), far).unwrap();
        cells.apply(
            point.sector,
            &[create([x, y - 4, under], [x, y + 4, under + 8], 0)],
        );
        let eye = top(&cells, at(origin, [10, 20, 4]));
        let wall = top(&cells, [x, y, under + 4]);
        let toward = (wall - eye).normalize();
        let away_m = (wall - eye).length();
        assert!(away_m > REACH_M * 1.5, "{away_m}");
        let met = cells.hides_m(eye, toward, away_m * 2.0).expect("the wall");
        assert!((away_m - 2.0..=away_m).contains(&met), "{met} of {away_m}");
        // Asked short of it, the line meets nothing.
        assert_eq!(cells.hides_m(eye, toward, away_m / 2.0), None);
    }

    #[test]
    fn a_line_of_sight_sees_through_glass_cells() {
        let (_, mut cells, origin) = opened();
        let glass = voxel::Paint {
            color: 3,
            finish: voxel::Finish::Glass,
            edge: voxel::Edge::None,
        };
        let wall = |x, paint| create(at(origin, [x, 12, 1]), at(origin, [x, 28, 8]), paint);
        let sector = cells.sites[0].seat.sector();
        cells.apply(sector, &[wall(14, glass.byte())]);
        let eye = top(&cells, at(origin, [8, 20, 3]));
        let behind = top(&cells, at(origin, [20, 20, 3]));
        let toward = (behind - eye).normalize();
        assert_eq!(cells.hides_m(eye, toward, 20.0), None, "seen through");
        // A wall that is not glass, behind it, is met.
        cells.apply(sector, &[wall(18, 0)]);
        let met = cells.hides_m(eye, toward, 20.0).expect("the wall behind");
        assert!((4.0..6.0).contains(&met), "{met}");
    }

    #[test]
    fn the_ghost_shows_a_gesture_and_goes() {
        let (_, mut cells, origin) = opened();
        let sector = cells.sites[0].seat.sector();
        let cube = at(origin, [3, 3, 0]);
        cells.preview(Some((sector.into(), create(cube, cube, 0))));
        assert_eq!(cells.ghost().map(|draw| draw.id), Some(GHOST));
        cells.preview(None);
        assert_eq!(cells.ghost(), None);
        // Over a sector nothing is built on there is nothing to show.
        let other = Sector::new(1).unwrap();
        cells.preview(Some((other.into(), create(cube, cube, 0))));
        assert_eq!(cells.ghost(), None);
    }

    #[test]
    fn the_ghost_is_meshed_again_after_a_change_lands() {
        let (_, mut cells, origin) = opened();
        let sector = cells.sites[0].seat.sector();
        let cube = at(origin, [3, 3, 0]);
        cells.apply(sector, &[create(cube, cube, 0)]);
        let delete = Gesture::Delete {
            span: Span::cell(cube),
        };
        cells.preview(Some((sector.into(), delete)));
        cells.drain_changes();
        cells.apply(sector, &[delete]);
        cells.preview(Some((sector.into(), delete)));
        // Whatever the last frame shows over the hole, it is not the cube.
        let ghost = cells
            .drain_changes()
            .into_iter()
            .rev()
            .find_map(|change| match change {
                VolumeChange::Add(GHOST, mesh) => Some(Some(mesh)),
                VolumeChange::Remove(GHOST) => Some(None),
                _ => None,
            });
        assert!(ghost.is_some_and(|mesh| mesh.is_none_or(|mesh| mesh.indices.is_empty())));
    }

    #[test]
    fn a_change_is_taken_back_and_put_back() {
        let (generator, mut cells, origin) = opened();
        let sector = cells.sites[0].seat.sector();
        let row = create(at(origin, [5, 5, 0]), at(origin, [7, 5, 0]), 0);
        cells.apply(sector, &[row]);
        let middle = at(origin, [6, 5, 0]);
        assert_eq!(cells.history(), (true, false));
        cells.take_back(&generator);
        assert!(cells.cell(sector, middle).is_air());
        assert_eq!(cells.history(), (false, true));
        cells.put_back(&generator);
        assert!(!cells.cell(sector, middle).is_air());
        // A new change forgets what was taken back.
        cells.take_back(&generator);
        let cube = at(origin, [9, 9, 0]);
        cells.apply(sector, &[create(cube, cube, 0)]);
        assert_eq!(cells.history(), (true, false));
        // What changes nothing is no change to take back.
        cells.take_back(&generator);
        assert!(!cells.apply(sector, &[]));
        let air = Gesture::Delete {
            span: Span::cell(cube),
        };
        assert!(!cells.apply(sector, &[air]));
        assert_eq!(cells.history(), (false, true));
    }

    #[test]
    fn a_chunk_has_a_mesh_of_its_own_in_every_volume_and_seat() {
        let sphere = QuadSphere::new(16).unwrap();
        let seated = |seat: fn(Sector) -> Seat, sector: u8| Seated {
            seat: seat(Sector::new(sector).unwrap()),
            sphere,
            scale: 1,
            volumes: Volumes::new(PLOT_BITS),
            balls: BTreeMap::new(),
        };
        let chunks = [[64, 128, 32], [80, 128, 32], [64, 144, 32], [64, 128, -32]];
        let mut ids = BTreeSet::new();
        for seat in [Seat::Sector, Seat::Moon] {
            for sector in [0, 5] {
                for chunk in chunks {
                    ids.insert(seated(seat, sector).mesh_id(chunk));
                }
            }
        }
        assert_eq!(ids.len(), 16);
        assert!(!ids.contains(&GHOST));
        // The glass of a chunk is drawn beside its cubes, under an id of
        // its own.
        assert!(ids.iter().all(|id| id.0 & GLASS == 0));
    }

    #[test]
    fn sides_share_their_corners_across_cells() {
        let (_, cells, origin) = opened();
        let site = &cells.sites[0];
        let a = site.corner(at(origin, [3, 4, 2]));
        let quads = [
            Quad {
                cell: at(origin, [2, 3, 1]),
                face: voxel::Face::UP,
                paint: 0,
                open: [3; 4],
            },
            Quad {
                cell: at(origin, [3, 4, 1]),
                face: voxel::Face::UP,
                paint: 0,
                open: [3; 4],
            },
        ];
        let mesh = mesh(site.seat.sector(), site.sphere, 1, &quads, paint_look, 0.0);
        let shared: Vec<DVec3> = mesh
            .vertices
            .iter()
            .map(|v| mesh.origin + Vec3::from(v.position).as_dvec3())
            .filter(|p| p.distance(a) < 1e-3)
            .collect();
        assert_eq!(shared.len(), 2);
        // Up is out of the planet.
        let normal = Vec3::from(mesh.vertices[0].normal).as_dvec3();
        assert!(normal.dot(a.normalize()) > 0.99);
    }
}
