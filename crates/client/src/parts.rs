//! The parts of a world on the client: the placed things that are no cell,
//! seated on the planet and on the moon, and the models that draw them.
//!
//! A part knows no sphere (`part`). Here it is seated: its pose is said in
//! the flat frame of a point of its seat, and `seat::seated` puts it in the
//! world, rigid, so a part is moved in the world and its pose read back from
//! where it came to (`seat::reseat`). A part stands anywhere on its seat,
//! over a volume, between two, on nature: its place is an address with
//! fractional blocks, never a volume.
//!
//! The parts are a system of the core: anyone reads what they hold, and an
//! op alone changes it. A hand that places, moves and turns them is a
//! plugin's, and it speaks to them through its host (`crate::plugin`): pick,
//! place, set, remove.
//!
//! A part is drawn as a model: a mesh in its own space, a cube of one voxel
//! in one paint, placed by one matrix a frame. A cube's mesh is made once a
//! paint and shared by every cube in it. A model of a file, of voxels
//! (`Shape::Vox`) or a 3D model (`Shape::Glb`, `crate::model3d`), is asked
//! for over the asset seam when a part first names it, meshed once it
//! arrives, and shared by every part that names it; until it arrives the
//! part stands as a glass box, and its box holds a body up. A picture is
//! drawn apart, by `pictures`. A cabinet is a mesh of the engine's own
//! (`crate::cabinet`), one a paint; its skin is a picture, held by
//! `pictures` at the level it is seen at, and while a level of it is held
//! the cabinet is the one dressed body, showing it. Its game is drawn
//! apart, by `carts`.
//!
//! In a world, the world keeps the parts: a part placed here is placed at
//! once and asked of the world, which names it; what the world calls a part
//! is the link's business, and a hand knows a part by the name given here. A
//! set or a remove of a part the world has not named yet waits for the name.
//! What others change arrives as events, and the parts near the body are
//! asked for every second. With no world, a headless picture or a bench, the
//! parts are held here alone.
//!
//! A person's home and favourites in the chart are an account's in a world,
//! kept by the world and said with each chart; a visitor's, and alone, are
//! kept here, handed in by the front end and told back to it to keep.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use glam::{DAffine3, DVec3};
use part::{ContentId, Gap, Media, Met, Part, PartId, Portal, Pose, Shape};
use protocol::parts as wire;
use protocol::{Body, Message};
use scene::{
    Image, Lamp, ModelChange, ModelDraw, ModelId, ModelMesh, ModelPass, PaneDraw, PictureId,
    RunImage, TexturedMesh, VolumeVertex,
};
use seat::Seat;
use topology::{BLOCK_M, SurfacePoint};
use voxel::{Finish, Paint, Span};
use worldgen::Generator;

use crate::asks::Asker;
use crate::assets::{Purpose, Requests};
use crate::cabinet;
use crate::cells::{
    Ask, LAMP_FAR_M, LAMP_GAIN, LAMP_GROWS_M, LAMP_REACH_M, LAMP_SIDES, paint_look, paint_rgb,
};
use crate::collision::{BODY_HALF, Footing, STEP_M};
use crate::columns::Columns;
use crate::controls::Pad;
use crate::keeper::{Keeper, NO_VERSION};
use crate::marker::{Choice as MarkerChoice, Marked, Marker};
use crate::model3d::{self, ModelRefusal, PICTURE_SIDE};
use crate::pictures::Placed;
use crate::speakers::Speakers;

/// Seconds between two looks at what the world holds near the body.
const LOOK_S: f64 = 1.0;
/// How far a body goes from a part before its client lets it go, metres:
/// past where the world shows it (`world::parts::HOLD_M`) by the same
/// margin the cells keep for a volume seen afar (`seat::AFAR`). How far
/// one is drawn within that is the eye's own: `Effects::model_reach_m` a
/// block of its longest side, `Effects::picture_reach_m` for a picture.
const DROP_M: f64 = 8448.0;
/// What a part whose file is still on its way is drawn as: its box in white
/// glass with a white edge, and over it a white light turning once a
/// second, so the place it will fill is seen and seen to be waiting.
const LOADING_PAINT: u8 = Paint {
    color: 0,
    finish: Finish::Glass,
    edge: voxel::Edge::White,
}
.byte();
const WAITING_PAINT: u8 = Paint {
    color: 0,
    finish: Finish::Light,
    edge: voxel::Edge::None,
}
.byte();
/// The mark turning over a loading part: how long and how thick, metres,
/// how high over the box, and turns a second.
const WAITING_BAR_M: f64 = 0.5;
const WAITING_THICK_M: f64 = 0.06;
const WAITING_OVER_M: f64 = 0.25;
const WAITING_TURNS_HZ: f64 = 1.0;
/// Blocks along the side of a bucket of a seat's grid: a part is in every
/// bucket its box and a body's width reach, so a body's column asks the
/// parts of its own bucket and no other.
const BUCKET: f64 = 16.0;

/// The home's marker and a favourite's: the kind, which is the thing it is
/// too, a key of the page's words, and the glyph.
const HOME: (&str, &str) = ("home", "house");
const FAVOURITE: (&str, &str) = ("favourite", "star");
/// The verb by which a home's or a favourite's marker travels there.
const TRAVEL: &str = "travel";
/// Seconds between two sets of one part sent to the world: a drag sets a
/// part every frame, and the world hears the latest ten times a second.
const SET_S: f64 = 0.1;

/// How far from straight up or down a part's `+y` must lean for it to
/// point somewhere on the ground: the sine of a degree.
const FLAT_SIN: f64 = 0.017_452_406;

/// The way a body arriving at a part faces, in the world.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Facing {
    /// Along the ground, unit.
    pub along: DVec3,
    /// The ground's up at the part's anchor, unit.
    pub up: DVec3,
}

impl Facing {
    /// Degrees clockwise from north, as a place carries it.
    pub fn bearing_deg(&self) -> Option<f64> {
        topology::bearing_deg(self.up.to_array(), self.along.to_array())
    }
}

/// The size of a cube as a hand places it, in blocks: a metre.
pub const CUBE: [f64; 3] = [2.0, 2.0, 2.0];

/// The size of a model's voxel as a hand places it, in blocks: an eighth of
/// a cell, 6.25 cm, so a model of 32 voxels stands 2 m tall.
pub const VOXEL: f64 = 1.0 / 8.0;

/// Why the parts refuse what was asked of them. A plugin says it at the
/// seam under its own name, and a front end in its own words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PartRefusal {
    /// Placing is a builder's and an admin's, and the world named this
    /// session a lower level, has not spoken, or does not answer.
    Level,
    /// The pose is no pose: not finite, not a turn, or flat.
    Pose,
    /// No part of that name stands.
    Gone,
    /// A build is being stood by this hand: nothing else changes until it
    /// has.
    Busy,
}

/// The models of the core's own shapes have ids under this; a model of a
/// file is named by the hash of its content, over it.
const SHAPES: u64 = 1 << 24;
/// The shape numbers of the rings: one a width of rim, over the others'.
const RINGS: u64 = 1 << 8;
/// The shape number of a cabinet in its paint, one model a paint.
const CABINET: u64 = 2;
/// The model of a cabinet dressed in its skin: one for every skin, each
/// draw naming the picture it shows.
const DRESSED: ModelId = ModelId(3 << 8);
/// The cabinet played here is bare of its stations' moving controls, drawn
/// apart: its body in a paint, one model a paint, its dressed body, and
/// the stick and the button each station's are drawn of.
const BARE: u64 = 4;
const BARE_DRESSED: ModelId = ModelId(5 << 8);
const STICK: ModelId = ModelId(6 << 8);
const BUTTON: ModelId = ModelId(7 << 8);
/// The bit that marks the model of a file, and the one that marks a 3D
/// model's among them.
const FILE: u64 = 1 << 63;
const GLB: u64 = 1 << 62;

/// A model's file as a part names it: the hash of its content and what it
/// is read as. One hash named as two kinds is two files, each refused or
/// drawn on its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum FileKey {
    Vox([u8; 32]),
    Glb([u8; 32]),
}

impl FileKey {
    fn of(shape: Shape) -> Option<FileKey> {
        match shape {
            Shape::Vox(hash) => Some(FileKey::Vox(hash)),
            Shape::Glb(hash) => Some(FileKey::Glb(hash)),
            _ => None,
        }
    }
}

/// A model's file, from when it is first asked for.
enum File {
    /// On its way.
    Asked,
    /// A model of voxels: a body stands on its own voxels.
    Vox(vox::Grid),
    /// A 3D model: its size in blocks, whether its materials give a light
    /// of their own, and its mesh while its pictures are decoded.
    Glb {
        size: [f64; 3],
        emits: bool,
        outline: Outline,
        decoding: Option<Box<Decoding>>,
    },
    /// Never drawn, and why: its box stays glass, with no mark over it.
    Refused(ModelRefusal),
}

/// The shape of a 3D model a body meets, read only for a part met by it:
/// most models are met by their box or by nothing, and reading costs.
enum Outline {
    /// No part has asked for it.
    Unread,
    /// Asked for: its file on its way again, or its mesh waiting its turn.
    Waiting,
    /// Read. `None` with too much in it to be told apart: its box is met.
    Read(Option<Columns>),
}

/// A mesh whose shape waits to be read.
struct Unread {
    hash: [u8; 32],
    at: Vec<glam::Vec3>,
    triangles: Vec<u32>,
    size: [f64; 3],
}

impl Unread {
    fn of(hash: [u8; 32], laid: &model3d::Laid) -> Self {
        let vertices = laid.mesh.vertices.iter();
        Self {
            hash,
            at: vertices.map(|vertex| vertex.position.into()).collect(),
            triangles: laid.mesh.indices.clone(),
            size: laid.size,
        }
    }
}

/// A 3D model's mesh waiting for its pictures. Every picture answers,
/// decoded or failed, before the mesh is announced, so a model is never
/// seen bare and then dressed.
struct Decoding {
    mesh: TexturedMesh,
    images: Vec<Option<Image>>,
    /// The pictures that have not answered.
    left: usize,
}

/// A set or a remove asked before the world named the part.
enum Deferred {
    /// Boxed: a part is a good deal larger than nothing.
    Set(Box<(Seat, Part)>),
    Remove,
}

/// A change made here with no world, as what takes it back and puts it
/// back. In a world the world keeps these.
enum Change {
    Placed(PartId),
    /// A part set: as it was before.
    Set(PartId, Seat, Part),
    /// A part removed: as it was.
    Removed(PartId, Seat, Part),
    /// Parts of a build placed together, in order. `joins`: with those of
    /// the change before it, which is another.
    PlacedAll {
        joins: bool,
        ids: Vec<PartId>,
    },
    /// Parts taken back or removed together, as they were.
    RemovedAll {
        joins: bool,
        parts: Vec<(PartId, Option<(Seat, Part)>)>,
    },
}

/// The parts as a world keeps them, from where this client stands.
#[derive(Default)]
struct Link {
    /// This client's own session: a part placed under that number is one
    /// it placed.
    me: u32,
    /// The chart asked on arriving is awaited: its answer says the home.
    homing: bool,
    /// The last number given to an op.
    asked: u32,
    asks: Vec<Ask>,
    /// Places asked that the world has not named, the first first: the
    /// first `placed` of this session's own is the first of them.
    placing: Vec<(u32, PartId)>,
    /// Sets and removes asked, by number, each of which part by the
    /// world's name: refused, what the world holds of it is asked for
    /// again.
    waiting: HashMap<u32, u64>,
    /// The version the world last said of each part, by its world name.
    versions: HashMap<u64, u64>,
    /// What was asked of a part before the world named it, in order.
    deferred: Vec<(PartId, Deferred)>,
    /// The latest set of each part since the last cadence, waiting to go.
    dirty: BTreeMap<PartId, (Seat, Part)>,
    since_look_s: f64,
    since_set_s: f64,
}

/// What a world calls the parts held here. They outlast the link: a part it
/// named is the same part when the world is back.
#[derive(Default)]
struct Names {
    /// What the world calls each part, and back.
    world_of: HashMap<PartId, u64>,
    local_of: HashMap<u64, PartId>,
    /// Who placed each part and who set it last, by its world name.
    by: HashMap<u64, By>,
}

impl Names {
    fn give(&mut self, local: PartId, record: &wire::Record) {
        self.world_of.insert(local, record.id);
        self.local_of.insert(record.id, local);
        self.by.insert(record.id, By::of(record));
    }

    /// Forgets a part by its name here: what the world called it.
    fn forget(&mut self, local: PartId) -> Option<u64> {
        let id = self.world_of.remove(&local)?;
        self.local_of.remove(&id);
        self.by.remove(&id);
        Some(id)
    }
}

/// Who placed a part and who set it last, as the world knew them then:
/// each `None` where it does not know, `set` for a part never set.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct By {
    pub placed: Option<Someone>,
    pub set: Option<Someone>,
}

/// Someone who changed a part: the name they had in the world then, and
/// whether they came as a visitor, with a name anyone could have taken.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Someone {
    pub name: String,
    pub visitor: bool,
}

impl By {
    fn of(record: &wire::Record) -> By {
        let someone = |by: &wire::By| Someone {
            name: by.name.clone(),
            visitor: by.visitor,
        };
        By {
            placed: record.placed_by.as_ref().map(someone),
            set: record.set_by.as_ref().map(someone),
        }
    }
}

impl Link {
    /// Queues an op for the world, under the next number.
    fn ask<M: Message>(&mut self, kind: &'static str, op: &M) -> u32 {
        self.asked = Asker::Parts.after(self.asked);
        let id = self.asked;
        self.asks.push(Ask {
            kind,
            payload: op.encode_to_vec(),
            id,
        });
        id
    }
}

/// How long before the chart is asked again for a landmark not held here,
/// seconds.
const CHART_AGAIN_S: f64 = 2.0;

/// A landmark as the chart says it: under the name the world gives it, or
/// the name here with no world, where it stands and how far from the body.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Landmarked {
    pub id: u64,
    pub seat: Seat,
    pub part: Part,
    /// From the body, metres; infinite from another body.
    pub away_m: f64,
    /// The asker's home: where its body is born when a page opens with no
    /// place.
    pub home: bool,
    pub favourite: bool,
}

/// What a person chose of the chart: a home, and favourites, each a
/// landmark by the name the world gave it, or the name here with no world.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Choices {
    pub home: Option<u64>,
    pub favourites: BTreeSet<u64>,
}

impl Choices {
    /// Where a landmark stands in the chart: the home first, then the
    /// favourites, then the rest.
    fn rank(&self, id: u64) -> u8 {
        match id {
            _ if self.home == Some(id) => 0,
            _ if self.favourites.contains(&id) => 1,
            _ => 2,
        }
    }
}

/// The chart's answer as it came: the landmarks of the world by their
/// names in it.
struct Charted {
    landmarks: Vec<(u64, Seat, Part)>,
}

/// Every part held, by its name, and what draws them.
#[derive(Default)]
pub struct Parts {
    held: BTreeMap<PartId, (Seat, Part)>,
    /// The chart's answer since last taken.
    charted: Option<Charted>,
    /// The choices kept here: a visitor's and alone. An account's in a
    /// world are the world's.
    choices: Choices,
    /// The choices kept here changed since the front end was last told.
    rechosen: bool,
    /// An account's choices as the world last said them, with the chart.
    said: Choices,
    /// Counts the changes to what the home and favourites mark: the
    /// choices, the landmarks known or held, the moon under one of them.
    revision: u64,
    /// Counts every part held, changed or let go ([`Parts::changed`]).
    changed: u64,
    /// The home as the first chart in a world said it, until taken: where
    /// a body is born. `Some(None)` with no home.
    home_said: Option<Option<(Seat, Part)>>,
    /// The landmarks of the world as last charted, by name: where a portal
    /// leads when its star is not held here.
    known: BTreeMap<u64, (Seat, Part)>,
    /// When the chart was last asked for a landmark not held here, seconds
    /// of the clock.
    asked_s: Option<f64>,
    /// The next name given here: a hand knows a part by it, in a world or
    /// alone.
    next: u64,
    keeper: Keeper<Link>,
    names: Names,
    /// The session is an account's, in a world or one away: the world keeps
    /// its choices.
    account: bool,
    /// With no world: the changes made here to take back and put back.
    done: Vec<Change>,
    undone: Vec<Change>,
    /// Every part by the buckets of its seat's grid its box reaches, and
    /// which buckets each is in, to take it out again.
    buckets: HashMap<(Seat, [i32; 2]), Vec<PartId>>,
    bucketed: HashMap<PartId, Vec<(Seat, [i32; 2])>>,
    /// Every part's frame and ball, by its name: what a line of the world
    /// is asked against before a part's own box.
    bounds: BTreeMap<PartId, Bound>,
    /// The parts that are pictures, by their names: what a line asks
    /// first when it looks for one.
    pictures: BTreeSet<PartId>,
    /// The parts whose box reaches past the edge of their sector: a body on
    /// the next sector may stand on them, so every column of their body
    /// asks them.
    edges: Vec<PartId>,
    /// The models announced, by id.
    meshed: Vec<ModelId>,
    changes: Vec<ModelChange>,
    /// Every model's file asked for, by what it is, so none is asked for
    /// twice: on its way, arrived or refused.
    files: HashMap<FileKey, File>,
    /// The files to ask for, since last asked.
    wanted: Vec<Shape>,
    /// The 3D models whose files to ask for again, since last asked, for
    /// their shape: their mesh went to be drawn.
    wanted_again: Vec<[u8; 32]>,
    /// The meshes whose shape is still to be read, one a frame.
    unread: VecDeque<Unread>,
    /// Where the moon is now, from the planet's centre.
    moon: DVec3,
    /// The world's clock now, seconds: where what moves by itself is.
    clock_s: f64,
    /// The part a hand here is dragging: it stays where it was placed.
    resting: Option<PartId>,
    /// The marks a hand shows over the world this frame: cubes in a paint,
    /// each where its transform puts it, drawn over everything.
    marks: Vec<ModelDraw>,
}

/// Where a part stands, kept as it is held: the flat frame of its anchor,
/// and the ball its box stays within. A line of the world asks a part's box
/// only where it passes through its ball, and the frame, which the seat's
/// curve makes dear, is made once.
#[derive(Clone, Copy, Debug)]
struct Bound {
    body: Body,
    /// The world, from the centre of the part's body, from the flat frame
    /// of its anchor ([`seat::frame`]): the ball's centre is its
    /// translation.
    frame: DAffine3,
    /// How far a corner of the box ever reaches from the anchor, metres:
    /// the ball's radius.
    reach_m: f64,
    /// How much nearer than its anchor its motion may bring it, metres.
    strays_m: f64,
    /// Whether its box hides what is behind it: drawn whole
    /// ([`Shape::fills_box`]), and not of glass.
    hides: bool,
}

impl Bound {
    fn of(generator: &Generator, seat: Seat, part: &Part) -> Self {
        Self {
            body: seat.body(),
            frame: seat::frame(seat.sphere(generator), seat.sector(), part.pose.at),
            reach_m: part.roams() * BLOCK_M,
            strays_m: strays_m(part),
            hides: part.shape.fills_box() && !glass(part),
        }
    }

    /// Whether the part's anchor is within `reach_m` of a body, on the
    /// body it stands on: as [`within`] measures it.
    fn within(&self, body: (Body, DVec3), reach_m: f64) -> bool {
        self.body == body.0 && self.frame.translation.distance(body.1) - self.strays_m <= reach_m
    }
}

/// The cells the box of a part reaches into, along its seat.
pub fn part_box(part: &Part) -> Span {
    let stands = part.placed();
    let corners = (0..8).map(|n| {
        let side = |bit: u32| f64::from(n >> bit & 1);
        stands.transform_point3(DVec3::new(side(0) - 0.5, side(1) - 0.5, side(2)))
    });
    let (low, high) = corners.fold(
        (DVec3::INFINITY, DVec3::NEG_INFINITY),
        |(low, high), corner| (low.min(corner), high.max(corner)),
    );
    let low = low.floor().as_ivec3();
    Span {
        min: low.to_array(),
        max: (high.ceil().as_ivec3() - 1).max(low).to_array(),
    }
}

/// Whether a part is drawn see-through: a cube or a voxel model in a
/// paint of glass. A landmark, a portal, a 3D model and a cabinet are
/// solid to the eye whatever their paint says, and a picture shows its
/// picture.
fn glass(part: &Part) -> bool {
    matches!(part.shape, Shape::Cube | Shape::Vox(_))
        && Paint::of(part.paint).finish == Finish::Glass
}

/// A mark a hand shows over the world: a unit cube in a paint, placed by a
/// world transform from the planet's centre, drawn over everything and
/// cast by nothing. The handles of a gizmo are marks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark {
    pub paint: u8,
    pub transform: DAffine3,
}

impl Parts {
    /// The world's clock is at `clock_s`.
    pub(crate) fn tell_time(&mut self, clock_s: f64) {
        self.clock_s = clock_s;
    }

    /// Has a part stay where it was placed, on this client alone, and lets
    /// go of the one that did.
    pub(crate) fn rest(&mut self, id: Option<PartId>) {
        self.resting = id;
    }

    /// Where its motion has taken a part now, as [`Part::moved`] says it.
    fn moved(&self, id: PartId, part: &Part) -> Option<DAffine3> {
        match self.resting == Some(id) {
            true => None,
            false => part.moved(self.clock_s),
        }
    }

    /// Where a part is in the world now: its box's frame, as it is seen.
    fn stands(&self, generator: &Generator, id: PartId, seat: Seat, part: &Part) -> DAffine3 {
        let placed = self.place_of(generator, seat, &part.pose);
        match self.moved(id, part) {
            Some(moved) => placed * moved,
            None => placed,
        }
    }

    /// The moon is somewhere else: what is seated on it goes with it.
    pub(crate) fn orbit(&mut self, moon: DVec3) {
        if moon != self.moon && self.chosen_on(Body::Moon) {
            self.revision += 1;
        }
        self.moon = moon;
    }

    /// Holds a part under a name, in its buckets: the one it replaces, if any.
    fn hold(
        &mut self,
        generator: &Generator,
        id: PartId,
        seat: Seat,
        part: Part,
    ) -> Option<(Seat, Part)> {
        let before = self.let_go(id);
        self.revision += u64::from(matches!(part.shape, Shape::Landmark(_)));
        self.changed += 1;
        self.held.insert(id, (seat, part));
        let side = f64::from(seat.sphere(generator).blocks().side());
        let reach = part.reach() + BODY_HALF;
        let [u, v, _] = part.pose.at;
        if u - reach < 0.0 || v - reach < 0.0 || u + reach > side || v + reach > side {
            self.edges.push(id);
        }
        let bucket = |n: f64| (n / BUCKET).floor() as i32;
        let (lo, hi) = (
            [bucket(u - reach), bucket(v - reach)],
            [bucket(u + reach), bucket(v + reach)],
        );
        let mut cells = Vec::new();
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                self.buckets.entry((seat, [x, y])).or_default().push(id);
                cells.push((seat, [x, y]));
            }
        }
        self.bucketed.insert(id, cells);
        self.bounds.insert(id, Bound::of(generator, seat, &part));
        if matches!(part.shape, Shape::Image(_)) {
            self.pictures.insert(id);
        }
        self.want_outline(&part);
        before
    }

    /// Lets go of a part by its name, out of its buckets: what it was.
    fn let_go(&mut self, id: PartId) -> Option<(Seat, Part)> {
        let was = self.held.remove(&id)?;
        self.revision += u64::from(matches!(was.1.shape, Shape::Landmark(_)));
        self.changed += 1;
        for cell in self.bucketed.remove(&id).unwrap_or_default() {
            if let Some(bucket) = self.buckets.get_mut(&cell) {
                bucket.retain(|held| *held != id);
                if bucket.is_empty() {
                    self.buckets.remove(&cell);
                }
            }
        }
        self.edges.retain(|held| *held != id);
        self.bounds.remove(&id);
        self.pictures.remove(&id);
        Some(was)
    }

    /// Holds every part again on the spheres `generator` makes: a recipe
    /// of another size seats each on a body of another radius, and what
    /// is kept of it from its sphere, the edge it stands by and its
    /// frame, is the new one's.
    pub(crate) fn hold_again(&mut self, generator: &Generator) {
        let held: Vec<(PartId, Seat, Part)> = (self.held.iter())
            .map(|(&id, &(seat, part))| (id, seat, part))
            .collect();
        for (id, seat, part) in held {
            self.hold(generator, id, seat, part);
        }
    }

    /// Lets go of every part, out of every index kept of them.
    fn let_go_all(&mut self) {
        self.changed += 1;
        self.held.clear();
        self.buckets.clear();
        self.bucketed.clear();
        self.edges.clear();
        self.bounds.clear();
        self.pictures.clear();
    }

    /// A world keeps the parts from here on, and what it holds near the body
    /// is asked for at once, with the chart, whose answer says the home. An
    /// account's choices are the world's from here on. What was held alone
    /// is forgotten; what was held of the world while it was away stands, at
    /// no version, until the world says what stands now. A part it never
    /// named goes: if it was placed, it comes back under the world's name.
    pub(crate) fn link(&mut self, me: u32, account: bool) {
        if self.keeper.is_away() {
            let unnamed: Vec<PartId> = (self.held.keys().copied())
                .filter(|id| !self.names.world_of.contains_key(id))
                .collect();
            for id in unnamed {
                self.let_go(id);
            }
        } else {
            self.clear();
        }
        self.revision += 1;
        self.account = account;
        let held = self.names.local_of.keys();
        self.keeper = Keeper::World(Link {
            me,
            homing: true,
            since_look_s: LOOK_S,
            versions: held.map(|&id| (id, NO_VERSION)).collect(),
            ..Link::default()
        });
        self.chart();
    }

    /// The world stopped answering: what was held of it stands as it is.
    /// With no world there was none to lose, and the parts are let go.
    pub(crate) fn unlink(&mut self) {
        match self.keeper {
            Keeper::Alone => self.clear(),
            Keeper::World(_) | Keeper::Away => self.keeper = Keeper::Away,
        }
    }

    /// Lets go of every part, a world's among them: one that was away is not
    /// waited for any more.
    pub(crate) fn clear(&mut self) {
        self.let_go_all();
        self.revision += 1;
        self.done.clear();
        self.undone.clear();
        self.names = Names::default();
        self.account = false;
        self.keeper = Keeper::Alone;
    }

    /// The number the last op was asked of the world under. `None` with no
    /// world, or when nothing went out.
    pub(crate) fn last_ask(&self) -> Option<u32> {
        self.keeper
            .world()
            .and_then(|link| link.asks.last().map(|ask| ask.id))
    }

    /// Takes back the last change made here, or puts back the last taken
    /// back. In a world, the world is asked to, and says what the parts are
    /// then; alone, the stacks here say.
    pub(crate) fn restore(&mut self, generator: &Generator, back: bool) {
        if let Some(link) = self.keeper.world_mut() {
            let asked = match back {
                true => link.ask(wire::TAKE_BACK, &wire::TakeBack {}),
                false => link.ask(wire::PUT_BACK, &wire::PutBack {}),
            };
            link.waiting.insert(asked, 0);
            return;
        }
        if self.keeper.is_away() {
            return;
        }
        let change = match back {
            true => self.done.pop(),
            false => self.undone.pop(),
        };
        let Some(change) = change else {
            return;
        };
        let inverse = match change {
            Change::Placed(id) => self
                .let_go(id)
                .map(|(seat, part)| Change::Removed(id, seat, part)),
            Change::Removed(id, seat, part) => {
                self.hold(generator, id, seat, part);
                self.mesh(&part);
                Some(Change::Placed(id))
            }
            Change::Set(id, seat, part) => {
                let before = self.hold(generator, id, seat, part);
                self.mesh(&part);
                before.map(|(seat, part)| Change::Set(id, seat, part))
            }
            Change::PlacedAll { joins, ids } => {
                let parts = ids.into_iter().map(|id| (id, self.let_go(id))).collect();
                Some(Change::RemovedAll { joins, parts })
            }
            Change::RemovedAll { joins, parts } => {
                let ids = parts.iter().map(|(id, _)| *id).collect();
                for (id, was) in parts {
                    if let Some((seat, part)) = was {
                        self.hold(generator, id, seat, part);
                        self.mesh(&part);
                    }
                }
                Some(Change::PlacedAll { joins, ids })
            }
        };
        if let Some(inverse) = inverse {
            match back {
                true => self.undone.push(inverse),
                false => self.done.push(inverse),
            }
        }
    }

    /// Asks the world for its landmarks, wherever they stand; alone, the
    /// ones held here are the answer at once, and with the world away, the
    /// ones it last said. What comes is taken with
    /// [`Parts::take_charted`].
    pub(crate) fn chart(&mut self) {
        if let Some(link) = self.keeper.world_mut() {
            link.ask(wire::CHART, &wire::Chart {});
            return;
        }
        if self.keeper.is_away() {
            let known = self.known.iter();
            let landmarks = known.map(|(&id, &(seat, part))| (id, seat, part)).collect();
            self.charted = Some(Charted { landmarks });
            return;
        }
        let landmarks: Vec<(u64, Seat, Part)> = self
            .all()
            .filter(|(_, _, part)| matches!(part.shape, Shape::Landmark(_)))
            .map(|(id, seat, part)| (id.0, seat, *part))
            .collect();
        self.know(&landmarks);
        self.charted = Some(Charted { landmarks });
    }

    /// Whether the world keeps the choices: an account's, in a world.
    fn world_chooses(&self) -> bool {
        self.account
    }

    /// The choices a front end kept for this person, handed back: a
    /// visitor's and alone, the ones that stand; an account's in a world
    /// are the world's, and these are not.
    pub(crate) fn kept(&mut self, choices: Choices) {
        self.revision += u64::from(self.choices != choices);
        self.choices = choices;
    }

    /// The choices kept here, once each time they change: what the front
    /// end keeps for a visitor.
    pub(crate) fn take_rechosen(&mut self) -> Option<Choices> {
        core::mem::take(&mut self.rechosen).then(|| self.choices.clone())
    }

    /// Makes a landmark one of the person's favourites, or no longer one:
    /// asked of the world for an account, kept here otherwise. The next
    /// chart says it.
    pub(crate) fn favour(&mut self, id: u64, on: bool) {
        if self.account {
            if let Some(link) = self.keeper.world_mut() {
                link.ask(wire::FAVOUR, &wire::Favour { id, on });
            }
            return;
        }
        let changed = match on {
            true => self.choices.favourites.insert(id),
            false => self.choices.favourites.remove(&id),
        };
        self.rechosen |= changed;
        self.revision += u64::from(changed);
    }

    /// Makes a landmark the person's home, in the place of the last, or
    /// clears it: asked of the world for an account, kept here otherwise.
    pub(crate) fn home(&mut self, id: Option<u64>) {
        if self.account {
            if let Some(link) = self.keeper.world_mut() {
                let id = id.unwrap_or(0);
                link.ask(wire::HOME, &wire::Home { id });
            }
            return;
        }
        let changed = self.choices.home != id;
        self.rechosen |= changed;
        self.revision += u64::from(changed);
        self.choices.home = id;
    }

    /// The home as the first chart in a world said it, once: `Some(None)`
    /// with no home, `None` until the chart answers and once taken.
    pub(crate) fn take_home(&mut self) -> Option<Option<(Seat, Part)>> {
        self.home_said.take()
    }

    /// Asks for the chart for a landmark not held here, at most once every
    /// [`CHART_AGAIN_S`]: what a portal near the body leads to.
    pub(crate) fn chart_for(&mut self, clock_s: f64) {
        if self
            .asked_s
            .is_none_or(|asked_s| clock_s - asked_s >= CHART_AGAIN_S)
        {
            self.asked_s = Some(clock_s);
            self.chart();
        }
    }

    fn know(&mut self, landmarks: &[(u64, Seat, Part)]) {
        let known: BTreeMap<u64, (Seat, Part)> = landmarks
            .iter()
            .map(|&(id, seat, part)| (id, (seat, part)))
            .collect();
        self.revision += u64::from(known != self.known);
        self.known = known;
    }

    /// The choices that stand: an account's as the world said them in a
    /// world, else those kept here.
    fn chosen(&self) -> &Choices {
        match self.world_chooses() {
            true => &self.said,
            false => &self.choices,
        }
    }

    /// Whether the home or a favourite stands on a body.
    fn chosen_on(&self, body: Body) -> bool {
        let chosen = self.chosen();
        chosen.home.iter().chain(&chosen.favourites).any(|&id| {
            self.landmark(PartId(id))
                .is_some_and(|(seat, _)| seat.body() == body)
        })
    }

    /// Counts the changes to what [`Parts::marked`] says: when it is the
    /// same, so are the markers.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// The person's home and favourites as markers, one a landmark by its
    /// name, at its star's top, where its label hangs: the home first,
    /// kind `home`, then each favourite, kind `favourite`; a favourite
    /// that is the home is marked as the home. Pressed, each travels
    /// there. A landmark not known is not marked.
    pub(crate) fn marked(&self, generator: &Generator) -> Vec<Marker> {
        let chosen = self.chosen();
        let home = chosen.home.map(|id| (id, HOME));
        let favourites = (chosen.favourites.iter())
            .filter(|&&id| chosen.home != Some(id))
            .map(|&id| (id, FAVOURITE));
        home.into_iter()
            .chain(favourites)
            .filter_map(|(id, (kind, glyph))| {
                let (seat, part) = self.landmark(PartId(id))?;
                let Shape::Landmark(name) = part.shape else {
                    return None;
                };
                let top = self
                    .place_of(generator, seat, &part.pose)
                    .transform_point3(DVec3::new(0.0, 0.0, 1.0));
                let place = self.place_at(generator, seat, &part.pose);
                Some(Marker {
                    id,
                    on: Marked::Point(top),
                    kind,
                    thing: kind,
                    label: name.to_string(),
                    glyph,
                    note: None,
                    choices: vec![MarkerChoice {
                        verb: TRAVEL,
                        command: serde_json::json!({ "type": "travel", "place": place }),
                        confirm: None,
                    }],
                })
            })
            .collect()
    }

    /// A landmark by its name: held here, else as the chart last said it.
    pub fn landmark(&self, id: PartId) -> Option<(Seat, Part)> {
        match self.get(id) {
            Some((seat, part)) if matches!(part.shape, Shape::Landmark(_)) => Some((seat, *part)),
            _ => self.known.get(&id.0).copied(),
        }
    }

    /// The way a body arriving at a part faces: its box's `+y` laid on the
    /// ground at its anchor, the ground's up taken out, and that up, both
    /// in the world. `None` where its `+y` stands within a degree of
    /// straight up or down: it points nowhere on the ground, and nothing
    /// turns. What a place at the part carries, and what a hand shows.
    pub(crate) fn facing(&self, generator: &Generator, seat: Seat, pose: &Pose) -> Option<Facing> {
        let sphere = seat.sphere(generator);
        let up = seat::frame(sphere, seat.sector(), pose.at)
            .matrix3
            .z_axis
            .normalize();
        let world = self.place_of(generator, seat, pose);
        let forward = world.matrix3.y_axis.normalize_or_zero();
        let along = forward - up * up.dot(forward);
        (along.length() > FLAT_SIN).then(|| Facing {
            along: along.normalize(),
            up,
        })
    }

    /// A part's anchor as a place: the code `GoTo` takes to stand there,
    /// facing as [`Parts::facing`] says, when it says. On the ground the
    /// height is left out, as a stance's is; over it by more than a step, a
    /// tower's top, it is kept, so arriving there arrives flying, onto the
    /// floor.
    pub(crate) fn place_at(&self, generator: &Generator, seat: Seat, pose: &Pose) -> String {
        let grid = generator.sphere().blocks();
        let at = pose.at;
        let point = SurfacePoint::new(seat.sector(), at[0], at[1]);
        let over = at[2] - crate::cells::ground(generator, seat, point) > STEP_M / BLOCK_M;
        // Every body is parametrised on the planet's sector grid: a place on
        // the moon is the column of it the moon's radial passes through, as
        // a body standing there reads its own.
        let direction = seat.sphere(generator).blocks().direction(point);
        let column = grid.column_of(grid.surface_point(direction));
        let bearing_deg = self
            .facing(generator, seat, pose)
            .and_then(|facing| facing.bearing_deg());
        let place = crate::place::Pose {
            on_moon: seat.body() == Body::Moon,
            column,
            h: over.then(|| at[2] as i16),
            bearing_deg,
            // A bearing with no pitch would be half an aim: level, then.
            pitch_deg: bearing_deg.map(|_| 0.0),
            // How far back the one who goes there watches from stays theirs.
            boom_m: None,
            chars: topology::CODE_MAX,
        };
        place.text(grid)
    }

    /// Where a landmark stands in the world: its star's frame.
    pub(crate) fn landmark_transform(&self, generator: &Generator, id: PartId) -> Option<DAffine3> {
        let (seat, part) = self.landmark(id)?;
        Some(self.place_of(generator, seat, &part.pose))
    }

    /// The panes of the portals in reach: the disc inside each ring, placed
    /// as a picture's quad is, facing the ring's front. `seen` says how
    /// much the world is seen through each, by name; none is a lens.
    pub fn panes(
        &self,
        generator: &Generator,
        body: (Body, DVec3),
        reach_per_block_m: f64,
        seen: &BTreeMap<PartId, f32>,
    ) -> Vec<PaneDraw> {
        // The quad's `x` along the box's, its `y` up the box, its front out
        // of the box's front (`-y`), the disc as wide as the rim leaves.
        let quad_in_box = |portal: Portal| {
            let across = f64::from(1.0 - 2.0 * portal.rim_of_width());
            DAffine3::from_cols(
                DVec3::new(across, 0.0, 0.0),
                DVec3::new(0.0, 0.0, across),
                DVec3::new(0.0, -1.0, 0.0),
                DVec3::new(0.0, 0.0, 0.5),
            )
        };
        self.all()
            .filter_map(|(id, seat, part)| match part.shape {
                Shape::Portal(portal) => Some((id, seat, part, portal)),
                _ => None,
            })
            .filter(|(_, seat, part, _)| {
                away_m(generator, *seat, &part.pose, body)
                    <= reach_of(reach_per_block_m, &part.pose)
            })
            .map(|(id, seat, part, portal)| PaneDraw {
                transform: self.place_of(generator, seat, &part.pose) * quad_in_box(portal),
                seen: seen.get(&id).copied().unwrap_or(0.0),
            })
            .collect()
    }

    /// The chart's answer, once: the landmarks, the nearest the body first,
    /// those on another body last. `body` is the body the client's own
    /// stands on and where, from its centre.
    pub(crate) fn take_charted(
        &mut self,
        generator: &Generator,
        body: (Body, DVec3),
    ) -> Option<Vec<Landmarked>> {
        let Charted { landmarks } = self.charted.take()?;
        let choices = self.chosen();
        let mut landmarks: Vec<Landmarked> = landmarks
            .into_iter()
            .map(|(id, seat, part)| Landmarked {
                id,
                seat,
                part,
                away_m: away_m(generator, seat, &part.pose, body),
                home: choices.home == Some(id),
                favourite: choices.favourites.contains(&id),
            })
            .collect();
        landmarks.sort_by(|a, b| {
            (choices.rank(a.id).cmp(&choices.rank(b.id)))
                .then(a.away_m.total_cmp(&b.away_m))
                .then(a.id.cmp(&b.id))
        });
        Some(landmarks)
    }

    /// What to ask the world since the last call, in order.
    pub(crate) fn drain_asks(&mut self) -> Vec<Ask> {
        self.keeper
            .world_mut()
            .map(|link| core::mem::take(&mut link.asks))
            .unwrap_or_default()
    }

    /// Sends the world the sets that waited for the cadence, and once a
    /// second lets go of the parts far behind the body and asks the world
    /// for the parts near it this client lacks or holds stale. `body` is
    /// the body the client's own stands on and where, from its centre.
    pub(crate) fn look(&mut self, generator: &Generator, body: (Body, DVec3), dt: f64) {
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        link.since_set_s += dt;
        if link.since_set_s >= SET_S {
            self.send_sets();
        }
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        link.since_look_s += dt;
        if link.since_look_s < LOOK_S {
            return;
        }
        link.since_look_s = 0.0;
        // A part far behind the body is let go, and asked for again when
        // the body comes back.
        let far: Vec<PartId> = self
            .held
            .iter()
            .filter(|(_, (seat, part))| path_m(generator, *seat, part, body) > DROP_M)
            .map(|(&id, _)| id)
            .collect();
        for local in far {
            self.forget(local);
        }
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        let held = link
            .versions
            .iter()
            .map(|(&id, &version)| wire::Held { id, version })
            .collect();
        link.ask(wire::LOOK, &wire::Look { held });
    }

    /// Sends the world the sets that waited for the cadence.
    pub(crate) fn send_sets(&mut self) {
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        link.since_set_s = 0.0;
        for (local, (seat, part)) in core::mem::take(&mut link.dirty) {
            self.send(local, Deferred::Set(Box::new((seat, part))));
        }
    }

    /// An event of the world's parts.
    pub(crate) fn receive(&mut self, generator: &Generator, kind: &str, payload: &[u8]) {
        let Some(me) = self.keeper.world().map(|link| link.me) else {
            return;
        };
        match kind {
            wire::PLACED => {
                let Ok(placed) = wire::Placed::decode(payload) else {
                    return;
                };
                let Some(record) = &placed.record else {
                    return;
                };
                if placed.session == me {
                    // The first place of this session's own that the world
                    // has not named: this is its name.
                    let link = self.keeper.world_mut().expect("linked");
                    if !link.placing.is_empty() {
                        let (_, local) = link.placing.remove(0);
                        self.name(local, record);
                        return;
                    }
                }
                self.arrived(generator, record);
            }
            wire::CHANGED => {
                let Ok(changed) = wire::Changed::decode(payload) else {
                    return;
                };
                let Some(record) = &changed.record else {
                    return;
                };
                // A change of this session's own is held already while a
                // set of it is on its way; otherwise it is the world moving
                // the part, a change taken back, and it lands.
                let link = self.keeper.world_mut().expect("linked");
                let on_its_way = self.names.local_of.get(&record.id).is_some_and(|local| {
                    link.dirty.contains_key(local)
                        || link.waiting.values().any(|id| id == &record.id)
                });
                match changed.session == me && on_its_way {
                    true => {
                        link.versions.insert(record.id, record.version);
                        self.names.by.insert(record.id, By::of(record));
                    }
                    false => self.arrived(generator, record),
                }
            }
            wire::REMOVED => {
                if let Ok(removed) = wire::Removed::decode(payload) {
                    self.gone(removed.id);
                }
            }
            wire::SEEN => {
                let Ok(seen) = wire::Seen::decode(payload) else {
                    return;
                };
                for record in &seen.records {
                    self.arrived(generator, record);
                }
                for id in seen.gone {
                    self.gone(id);
                }
            }
            wire::CHARTED => {
                let Ok(charted) = wire::Charted::decode(payload) else {
                    return;
                };
                let landmarks: Vec<(u64, Seat, Part)> = charted
                    .records
                    .iter()
                    .filter_map(|record| {
                        let (seat, part) = seat::part_from_wire(record.part.as_ref()?)?;
                        Some((record.id, seat, part))
                    })
                    .collect();
                let said = Choices {
                    home: (charted.home != 0).then_some(charted.home),
                    favourites: charted.favourites.into_iter().collect(),
                };
                self.know(&landmarks);
                // The first chart in a world says where a body is born.
                if let Some(link) = self.keeper.world_mut().filter(|link| link.homing) {
                    link.homing = false;
                    let home = match self.account {
                        true => said.home,
                        false => self.choices.home,
                    };
                    let star = landmarks.iter().find(|(id, _, _)| Some(*id) == home);
                    self.home_said = Some(star.map(|&(_, seat, part)| (seat, part)));
                }
                self.revision += u64::from(said != self.said);
                self.said = said;
                self.charted = Some(Charted { landmarks });
            }
            _ => {}
        }
    }

    /// The world named a part placed here: what was asked of it meanwhile
    /// goes out under that name.
    fn name(&mut self, local: PartId, record: &wire::Record) {
        let link = self.keeper.world_mut().expect("linked");
        link.versions.insert(record.id, record.version);
        self.names.give(local, record);
        let deferred: Vec<Deferred> = {
            let (mine, rest): (Vec<_>, Vec<_>) = core::mem::take(&mut link.deferred)
                .into_iter()
                .partition(|(id, _)| *id == local);
            link.deferred = rest;
            mine.into_iter().map(|(_, deferred)| deferred).collect()
        };
        for deferred in deferred {
            self.send(local, deferred);
        }
    }

    /// Asks the world for a set or a remove of a part it has named, or
    /// keeps it for when it has.
    fn send(&mut self, local: PartId, deferred: Deferred) {
        let Some(link) = self.keeper.world_mut() else {
            return;
        };
        let Some(&id) = self.names.world_of.get(&local) else {
            link.deferred.push((local, deferred));
            return;
        };
        let asked = match deferred {
            Deferred::Set(set) => link.ask(
                wire::SET,
                &wire::Set {
                    id,
                    part: Some(seat::part_wire(set.0, &set.1)),
                },
            ),
            Deferred::Remove => link.ask(wire::REMOVE, &wire::Remove { id }),
        };
        link.waiting.insert(asked, id);
    }

    /// A part as the world holds it: held here under the name it has here,
    /// or a new one.
    fn arrived(&mut self, generator: &Generator, record: &wire::Record) {
        let Some((seat, part)) = record.part.as_ref().and_then(seat::part_from_wire) else {
            return;
        };
        let link = self.keeper.world_mut().expect("linked");
        let stale = link.versions.get(&record.id) != Some(&record.version);
        link.versions.insert(record.id, record.version);
        let held = self.names.local_of.get(&record.id).copied();
        let local = held.unwrap_or_else(|| {
            self.next += 1;
            PartId(self.next)
        });
        self.names.give(local, record);
        // The same part, at the version held or back with its world as it
        // was: nothing of it is made again.
        if !stale || self.held.get(&local) == Some(&(seat, part)) {
            return;
        }
        self.hold(generator, local, seat, part);
        self.mesh(&part);
    }

    /// Lets go of a part held here, by its name here: what the world calls
    /// it is forgotten too, so a look brings it again when it is near.
    fn forget(&mut self, local: PartId) {
        self.let_go(local);
        let id = self.names.forget(local);
        if let Some(link) = self.keeper.world_mut() {
            link.dirty.remove(&local);
            link.deferred.retain(|(part, _)| *part != local);
            if let Some(id) = id {
                link.versions.remove(&id);
            }
        }
    }

    /// A part the world no longer holds.
    fn gone(&mut self, id: u64) {
        if let Some(link) = self.keeper.world_mut() {
            link.versions.remove(&id);
        }
        self.names.by.remove(&id);
        if let Some(&local) = self.names.local_of.get(&id) {
            self.forget(local);
        }
    }

    /// The world answered an op of the parts: landed, with no code, or
    /// refused with one. A place refused takes the part back; a set or a
    /// remove refused asks for what is held again. False for a number that
    /// is none of the parts'.
    pub(crate) fn answered(&mut self, id: u32, code: &str) -> bool {
        let Some(link) = self.keeper.world_mut() else {
            return false;
        };
        if let Some(at) = link.placing.iter().position(|(asked, _)| *asked == id) {
            let (_, local) = link.placing.remove(at);
            if !code.is_empty() {
                link.deferred.retain(|(part, _)| *part != local);
                self.let_go(local);
            }
            return true;
        }
        if let Some(world) = link.waiting.remove(&id) {
            // Refused: what is held of it is stale by the world's word, so
            // the next look brings the part as the world has it.
            if !code.is_empty() {
                link.versions.remove(&world);
                link.since_look_s = LOOK_S;
            }
            return true;
        }
        false
    }

    fn centre(&self, body: Body) -> DVec3 {
        match body {
            Body::Moon => self.moon,
            Body::Planet => DVec3::ZERO,
        }
    }

    /// The seat and pose a part standing in the world has: the world
    /// transform from the planet's centre read back onto a body
    /// (`seat::reseat`). `None` for a transform that is no pose.
    pub fn reseat(
        &self,
        generator: &Generator,
        body: Body,
        world: &DAffine3,
    ) -> Option<(Seat, Pose)> {
        let on_body = DAffine3::from_translation(-self.centre(body)) * *world;
        let (sector, pose) = seat::reseat(seat::sphere_of(generator, body), &on_body)?;
        Some((Seat::on(body, sector), pose))
    }

    /// A pose said on a seat, on the sector its anchor stands over: as said
    /// while that is its own, else read back onto the next through the
    /// world, where the seat's frame carries on past its edge.
    pub(crate) fn settle(
        &self,
        generator: &Generator,
        seat: Seat,
        pose: &Pose,
    ) -> Option<(Seat, Pose)> {
        match seat::inside(seat.sphere(generator), pose) {
            true => Some((seat, *pose)),
            false => self.reseat(
                generator,
                seat.body(),
                &self.place_of(generator, seat, pose),
            ),
        }
    }

    /// Shows marks over the world, in place of those shown before, and none
    /// with none to show.
    pub(crate) fn mark(&mut self, marks: &[Mark]) {
        self.marks = marks
            .iter()
            .map(|mark| ModelDraw {
                mesh: self
                    .ensure(Shape::Cube, mark.paint)
                    .expect("a cube is a model"),
                transform: mark.transform,
                pass: ModelPass::Over,
                picture: None,
                emission: 0.0,
            })
            .collect();
    }

    /// A part by its name, and the seat it stands on.
    pub fn get(&self, id: PartId) -> Option<(Seat, &Part)> {
        self.held.get(&id).map(|(seat, part)| (*seat, part))
    }

    /// Who placed a part and who set it last, as the world last said:
    /// `None` with no world, and for a part the world has not named yet.
    pub fn by(&self, id: PartId) -> Option<&By> {
        self.names.by.get(self.names.world_of.get(&id)?)
    }

    /// Counts every part held, changed or let go: the same count, the
    /// same parts, so what is read off them is read again only once it
    /// moves.
    pub fn changed(&self) -> u64 {
        self.changed
    }

    /// Every part held, with its name and seat.
    pub fn all(&self) -> impl Iterator<Item = (PartId, Seat, &Part)> {
        self.held
            .iter()
            .map(|(id, (seat, part))| (*id, *seat, part))
    }

    /// The parts that may stand within `reach_m` of a column of a seat,
    /// along the ground, and those over a seam of its sector: read off the
    /// buckets they are kept in, so the parts far off cost nothing. A
    /// caller measures each it is given.
    pub fn near(
        &self,
        seat: Seat,
        point: SurfacePoint,
        reach_m: f64,
    ) -> impl Iterator<Item = (PartId, Seat, &Part)> {
        let reach = reach_m / BLOCK_M;
        let bucket = |n: f64| (n / BUCKET).floor() as i32;
        let (lo, hi) = (
            [bucket(point.u - reach), bucket(point.v - reach)],
            [bucket(point.u + reach), bucket(point.v + reach)],
        );
        let mut ids: Vec<PartId> = (lo[1]..=hi[1])
            .flat_map(|y| (lo[0]..=hi[0]).map(move |x| (seat, [x, y])))
            .filter_map(|cell| self.buckets.get(&cell))
            .flatten()
            .chain(&self.edges)
            .copied()
            .collect();
        // A part reaching over two buckets is in both.
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .filter_map(|id| self.held.get(&id).map(|(seat, part)| (id, *seat, part)))
    }

    /// Whether any part stands on a body.
    pub fn stands_on(&self, body: Body) -> bool {
        self.held.values().any(|(seat, _)| seat.body() == body)
    }

    /// Places a part on a seat and names it. In a world, the world is asked
    /// to place it too, and names it in its own way.
    pub(crate) fn place(&mut self, generator: &Generator, seat: Seat, part: Part) -> PartId {
        self.next += 1;
        let id = PartId(self.next);
        self.hold(generator, id, seat, part);
        self.mesh(&part);
        match &mut self.keeper {
            Keeper::World(link) => {
                let place = wire::Place {
                    part: Some(seat::part_wire(seat, &part)),
                };
                let asked = link.ask(wire::PLACE, &place);
                link.placing.push((asked, id));
            }
            Keeper::Away => {}
            Keeper::Alone => {
                self.undone.clear();
                self.done.push(Change::Placed(id));
            }
        }
        id
    }

    /// Places the parts of a build on a seat as one change, `joins` with the
    /// one before: a portal leads to the place of its landmark among them
    /// all, counted from 1. In a world the world places and names them, and
    /// says so: the number it was asked under. Alone, they stand at once.
    pub(crate) fn place_all(
        &mut self,
        generator: &Generator,
        seat: Seat,
        parts: &[Part],
        joins: bool,
    ) -> Option<u32> {
        if let Some(link) = self.keeper.world_mut() {
            let place = wire::PlaceAll {
                parts: parts
                    .iter()
                    .map(|part| seat::part_wire(seat, part))
                    .collect(),
                joins,
            };
            let asked = link.ask(wire::PLACE_ALL, &place);
            // It is of no part held: refused, there is nothing to ask again.
            link.waiting.insert(asked, 0);
            return Some(asked);
        }
        if self.keeper.is_away() {
            return None;
        }
        let mut before = Vec::new();
        for change in self.done.iter().rev().take_while(|_| joins) {
            let Change::PlacedAll { joins, ids } = change else {
                break;
            };
            before.splice(0..0, ids.iter().copied());
            if !joins {
                break;
            }
        }
        let first = self.next + 1;
        self.next += parts.len() as u64;
        let ids: Vec<PartId> = (first..=self.next).map(PartId).collect();
        let names: Vec<PartId> = before.into_iter().chain(ids.iter().copied()).collect();
        for (&id, part) in ids.iter().zip(parts) {
            let mut part = *part;
            if let Shape::Portal(portal) = &mut part.shape {
                let place = portal.to.and_then(|PartId(place)| place.checked_sub(1));
                portal.to = place.and_then(|at| names.get(at as usize)).copied();
            }
            self.hold(generator, id, seat, part);
            self.mesh(&part);
        }
        self.undone.clear();
        self.done.push(Change::PlacedAll { joins, ids });
        None
    }

    /// Replaces a part, kept by its name: moved, turned, stretched,
    /// repainted or made solid or not. False for a name nothing holds.
    pub(crate) fn set(
        &mut self,
        generator: &Generator,
        id: PartId,
        seat: Seat,
        part: Part,
    ) -> bool {
        if !self.held.contains_key(&id) {
            return false;
        }
        let before = self.hold(generator, id, seat, part).expect("held");
        self.mesh(&part);
        // The latest set of a part goes at the cadence: a drag sets it every
        // frame. Alone, sets of one part in a row are one change.
        match &mut self.keeper {
            Keeper::World(link) => {
                link.dirty.insert(id, (seat, part));
            }
            Keeper::Away => {}
            Keeper::Alone => {
                self.undone.clear();
                let same = matches!(self.done.last(), Some(Change::Set(last, _, _)) if *last == id);
                if !same {
                    self.done.push(Change::Set(id, before.0, before.1));
                }
            }
        }
        true
    }

    /// Removes several parts as one change, one that `joins` the change
    /// before it, which was another. In a world they go once it says so.
    /// The number it was asked under, or `None` alone.
    pub(crate) fn remove_all(&mut self, ids: &[PartId], joins: bool) -> Option<u32> {
        if let Some(link) = self.keeper.world_mut() {
            let named = ids.iter().filter_map(|id| self.names.world_of.get(id));
            let ids = named.copied().collect();
            let asked = link.ask(wire::REMOVE_ALL, &wire::RemoveAll { ids, joins });
            link.waiting.insert(asked, 0);
            return Some(asked);
        }
        if self.keeper.is_away() {
            return None;
        }
        let parts = ids.iter().map(|&id| (id, self.let_go(id))).collect();
        self.undone.clear();
        self.done.push(Change::RemovedAll { joins, parts });
        None
    }

    /// Removes a part by its name. False for a name nothing holds.
    pub(crate) fn remove(&mut self, id: PartId) -> bool {
        let Some((seat, part)) = self.let_go(id) else {
            return false;
        };
        match &mut self.keeper {
            Keeper::World(link) => {
                link.dirty.remove(&id);
                self.send(id, Deferred::Remove);
            }
            Keeper::Away => {}
            Keeper::Alone => {
                self.undone.clear();
                self.done.push(Change::Removed(id, seat, part));
            }
        }
        true
    }

    /// The world from a part's own space, with the centre of its body in it:
    /// where it is now.
    pub fn transform(&self, generator: &Generator, id: PartId) -> Option<DAffine3> {
        let (seat, part) = self.get(id)?;
        Some(self.stands(generator, id, seat, part))
    }

    /// The same where it was placed, whatever its motion.
    pub fn placed(&self, generator: &Generator, id: PartId) -> Option<DAffine3> {
        let (seat, part) = self.get(id)?;
        Some(self.place_of(generator, seat, &part.pose))
    }

    /// Where a part in a pose on a seat stands in the world: its box's frame.
    pub(crate) fn place_of(&self, generator: &Generator, seat: Seat, pose: &Pose) -> DAffine3 {
        DAffine3::from_translation(self.centre(seat.body()))
            * seat::seated(seat.sphere(generator), seat.sector(), pose)
    }

    /// Whether a part is a picture drawn for a body: within `reach_m` of
    /// it, the eye's reach for pictures, as [`Parts::pictures`] draws them.
    #[cfg(test)]
    pub(crate) fn picture_drawn(&self, id: PartId, body: (Body, DVec3), reach_m: f64) -> bool {
        self.pictures.contains(&id)
            && self
                .bounds
                .get(&id)
                .is_some_and(|bound| bound.within(body, reach_m))
    }

    /// The nearest part a line from `from` toward `toward`, unit, meets,
    /// and how far along, metres.
    pub fn pick(&self, from: DVec3, toward: DVec3) -> Option<(PartId, f64)> {
        self.hit(from, toward)
            .map(|(id, away_m, _, _)| (id, away_m))
    }

    /// The nearest part a line of sight meets of those whose box hides
    /// what is behind it ([`Shape::fills_box`]), and how far along,
    /// metres: a sound, drawn as nothing, a model, drawn as less than its
    /// box, and a cube of glass are seen through.
    pub fn seen(&self, from: DVec3, toward: DVec3) -> Option<(PartId, f64)> {
        self.bounds
            .iter()
            .filter(|(_, bound)| bound.hides)
            .filter_map(|(&id, bound)| {
                let (away_m, ..) = self.meets(id, bound, from, toward, f64::INFINITY)?;
                Some((id, away_m))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The first part a line of the world meets: which, how far along the
    /// line in metres, which way the side it meets faces in the world, and
    /// which side of the part's own box that is (`+z` its top).
    pub fn hit(&self, from: DVec3, toward: DVec3) -> Option<(PartId, f64, DVec3, DVec3)> {
        self.bounds
            .iter()
            .filter_map(|(&id, bound)| {
                let (away_m, outward, side) = self.meets(id, bound, from, toward, f64::INFINITY)?;
                Some((id, away_m, outward, side))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The picture drawn for a body that a line of sight meets first, as
    /// [`Parts::seen`] meets parts, and how far along, metres: drawn within
    /// `reach_m` of it, as [`Parts::pictures`] draws them. The pictures are
    /// asked first, and the other parts only short of the nearest one met,
    /// so a line that meets no picture drawn asks nothing else.
    pub fn pick_picture(
        &self,
        from: DVec3,
        toward: DVec3,
        body: (Body, DVec3),
        reach_m: f64,
    ) -> Option<(PartId, f64)> {
        let (picture, away_m) = self
            .pictures
            .iter()
            .filter_map(|&id| {
                let bound = self.bounds.get(&id)?;
                if !bound.within(body, reach_m) {
                    return None;
                }
                let (away_m, ..) = self.meets(id, bound, from, toward, f64::INFINITY)?;
                Some((id, away_m))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let hidden = self.bounds.iter().any(|(&id, bound)| {
            id != picture
                && bound.hides
                && self
                    .meets(id, bound, from, toward, away_m)
                    .is_some_and(|(before_m, ..)| before_m < away_m)
        });
        (!hidden).then_some((picture, away_m))
    }

    /// Where a line of the world meets one part's box, no further than
    /// `reach_m` along it: how far, metres, which way the side it meets
    /// faces in the world, and which side of the part's own box it is.
    /// What does not pass through the part's ball is not asked further.
    fn meets(
        &self,
        id: PartId,
        bound: &Bound,
        from: DVec3,
        toward: DVec3,
        reach_m: f64,
    ) -> Option<(f64, DVec3, DVec3)> {
        let centre = self.centre(bound.body);
        let to = bound.frame.translation + centre - from;
        let along = to.dot(toward);
        let r = bound.reach_m;
        if along < -r || along - r > reach_m || to.length_squared() - along * along > r * r {
            return None;
        }
        let (_, part) = self.held.get(&id)?;
        // The line in the flat frame of the part's anchor, in blocks.
        let inward = bound.frame.inverse();
        let flat_from = inward.transform_point3(from - centre) + DVec3::from(part.pose.at);
        let flat_toward = inward.transform_vector3(toward).normalize();
        // Met where it is seen.
        let inward = match self.moved(id, part) {
            Some(moved) => moved.inverse() * part.pose.inward(),
            None => part.pose.inward(),
        };
        let (blocks, side) = part::side_met(&inward, flat_from, flat_toward)?;
        let outward = bound
            .frame
            .transform_vector3(inward.inverse().transform_vector3(side))
            .normalize();
        Some((blocks * BLOCK_M, outward, side))
    }

    /// What a body with its feet `feet_m` over the datum, standing in a
    /// column of a seat, has under and over it of the solid parts on that
    /// body. Asked in the world, up the body's own radial, so a part whose
    /// box reaches over a seam holds a body on the next sector all the
    /// same. `None` with none near.
    pub fn footing(
        &self,
        generator: &Generator,
        seat: Seat,
        point: SurfacePoint,
        feet_m: f64,
    ) -> Option<Footing> {
        self.footings(generator, seat, point, feet_m)
            .reduce(Footing::with)
    }

    /// [`Parts::footing`] part by part: what each solid part near the body
    /// is under and over its feet. Its feet in a part, the floor is the
    /// part's top, over [`STEP_M`] above them.
    pub fn footings<'a>(
        &'a self,
        generator: &'a Generator,
        seat: Seat,
        point: SurfacePoint,
        feet_m: f64,
    ) -> impl Iterator<Item = Footing> + 'a {
        let body = seat.body();
        let sphere = seat::sphere_of(generator, body);
        let foot = DVec3::from(sphere.position(point, feet_m));
        let tangents = sphere.blocks().tangents(point);
        let up = DVec3::from(tangents.up);
        let half_m = BODY_HALF * BLOCK_M;
        let (du, dv) = (
            DVec3::from(tangents.du).normalize() * half_m,
            DVec3::from(tangents.dv).normalize() * half_m,
        );
        // The parts of the column's bucket, and those over a seam of this
        // body, whichever sector they are seated on.
        let bucket = [
            (point.u / BUCKET).floor() as i32,
            (point.v / BUCKET).floor() as i32,
        ];
        let near = self.buckets.get(&(seat, bucket)).into_iter().flatten();
        near.chain(self.edges.iter())
            .filter_map(|id| self.held.get(id))
            .filter(move |(on, part)| on.body() == body && part.solid)
            .filter_map(move |(on, part)| {
                // Near enough to be over the body at all: its farthest
                // corner, and the body's width, from the body's column.
                let placed = seat::seated(sphere, on.sector(), &part.pose);
                let to = placed.translation - foot;
                let across = (to - up * to.dot(up)).length();
                if across > part.reach() * BLOCK_M + half_m {
                    return None;
                }
                self.gap_of(part, &placed.inverse(), foot, up, [du, dv])
            })
            .map(move |gap| Footing {
                floor_m: gap.floor.map(|t| feet_m + t),
                ceiling_m: gap.ceiling.map(|t| feet_m + t),
            })
    }

    /// Every part drawn as a model, placed in the world this frame, and the
    /// marks over them. A part further than `reach_m` from `body` is not
    /// drawn: the body of the world drawn from, and where from its centre.
    /// `skins`: the picture each skin shows this
    /// frame, by its original's id, as `Pictures::dress` answered.
    /// `played`: the cabinet played here and what each of its stations
    /// holds, whose sticks lean and whose buttons sink with it.
    pub fn drawn(
        &self,
        generator: &Generator,
        body: (Body, DVec3),
        reach_per_block_m: f64,
        skins: &HashMap<ContentId, PictureId>,
        played: Option<(PartId, [Pad; arcade::PADS])>,
    ) -> Vec<ModelDraw> {
        let mut drawn = Vec::new();
        for (id, seat, part) in self.all() {
            if path_m(generator, seat, part, body) > reach_of(reach_per_block_m, &part.pose) {
                continue;
            }
            let transform = self.stands(generator, id, seat, part);
            // A model whose file is still on its way: its box in glass, and
            // a mark turning over it. One refused keeps the glass box alone.
            if let Some(key) = FileKey::of(part.shape)
                && let Some(waiting) = self.waiting(key)
            {
                let Some(mesh) = model_id(Shape::Cube, LOADING_PAINT) else {
                    continue;
                };
                drawn.push(ModelDraw {
                    mesh,
                    transform,
                    pass: ModelPass::Glass,
                    picture: None,
                    emission: 0.0,
                });
                if waiting && let Some(mesh) = model_id(Shape::Cube, WAITING_PAINT) {
                    drawn.push(ModelDraw {
                        mesh,
                        transform: waiting_mark(&transform, self.clock_s),
                        pass: ModelPass::Over,
                        picture: None,
                        emission: 0.0,
                    });
                }
                continue;
            }
            // A cabinet whose skin shows a level is the dressed body; until
            // one is held, its paint's.
            let skin = match part.shape {
                Shape::Cabinet(cabinet) => cabinet.skin.and_then(|skin| skins.get(&skin.full)),
                _ => None,
            };
            let pads = played.and_then(|(cabinet, pads)| (cabinet == id).then_some(pads));
            let mesh = match (skin, pads) {
                (Some(_), None) => Some(DRESSED),
                (Some(_), Some(_)) => Some(BARE_DRESSED),
                (None, None) => model_of(part),
                (None, Some(_)) => Some(ModelId((BARE << 8) | u64::from(part.paint))),
            };
            let Some(mesh) = mesh else {
                continue;
            };
            for (station, pad) in pads.into_iter().flatten().enumerate() {
                drawn.extend(cabinet::pieces(station, pad).map(|(piece, at)| ModelDraw {
                    mesh: match piece {
                        cabinet::Piece::Stick => STICK,
                        cabinet::Piece::Button => BUTTON,
                    },
                    transform: transform * at,
                    pass: ModelPass::Solid,
                    picture: None,
                    emission: 0.0,
                }));
            }
            drawn.push(ModelDraw {
                mesh,
                transform,
                pass: match glass(part) {
                    true => ModelPass::Glass,
                    false => ModelPass::Solid,
                },
                picture: skin.copied(),
                emission: part.shine,
            });
        }
        drawn.extend(self.marks.iter().copied());
        drawn
    }

    /// Every cabinet dressed in a skin and drawn this frame, as `drawn`
    /// reaches: its skin, and where its box stands in the world.
    pub(crate) fn skins<'a>(
        &'a self,
        generator: &'a Generator,
        body: (Body, DVec3),
        reach_per_block_m: f64,
    ) -> impl Iterator<Item = (Media, DAffine3)> + 'a {
        self.all().filter_map(move |(_, seat, part)| {
            let Shape::Cabinet(part::Cabinet {
                skin: Some(skin), ..
            }) = part.shape
            else {
                return None;
            };
            if away_m(generator, seat, &part.pose, body) > reach_of(reach_per_block_m, &part.pose) {
                return None;
            }
            Some((skin, self.place_of(generator, seat, &part.pose)))
        })
    }

    /// Every part that is a picture within `reach_m` of the body, and where
    /// it stands in the world this frame. A picture in a light finish is a
    /// screen, shining with its own colour; any other is lit as a print.
    /// The one `eye_on` names is the one the eye is held on.
    pub(crate) fn pictures<'a>(
        &'a self,
        generator: &'a Generator,
        body: (Body, DVec3),
        reach_m: f64,
        eye_on: Option<PartId>,
    ) -> impl Iterator<Item = (Media, Placed)> + 'a {
        self.all().filter_map(move |(id, seat, part)| {
            let Shape::Image(media) = part.shape else {
                return None;
            };
            if !within(generator, seat, part, body, reach_m) {
                return None;
            }
            let world_from_quad = self.stands(generator, id, seat, part) * part::IMAGE_QUAD;
            // As the part says; a picture in the light finish with no
            // shine said is a screen.
            let screen_like = Paint::of(part.paint).finish == Finish::Light;
            let shine = match (part.shine > 0.0, screen_like) {
                (true, _) => part.shine,
                (false, true) => 1.0,
                (false, false) => 0.0,
            };
            let placed = Placed {
                world_from_quad,
                shine,
                reach_m: part.reach_m,
                both_sides: true,
                volume: part.loudness(),
                eye_on: eye_on == Some(id),
            };
            Some((media, placed))
        })
    }

    /// Every cabinet within `reach_m` of the body that holds a game: its
    /// names, this client's and everyone's ([`Parts::known_as`]), the
    /// cartridge, and where its screen stands in the world this frame. A
    /// cabinet the world has not named yet runs nothing: its game starts
    /// from its name, the same on every client.
    pub(crate) fn games<'a>(
        &'a self,
        generator: &'a Generator,
        body: (Body, DVec3),
        reach_m: f64,
    ) -> impl Iterator<Item = ((u64, u64), ContentId, DAffine3)> + 'a {
        self.all().filter_map(move |(id, seat, part)| {
            let Shape::Cabinet(cabinet) = part.shape else {
                return None;
            };
            let cart = cabinet.cart?;
            if away_m(generator, seat, &part.pose, body) > reach_m {
                return None;
            }
            let world_from_quad = self.place_of(generator, seat, &part.pose) * cabinet::screen();
            Some(((id.0, self.known_as(id)?), cart, world_from_quad))
        })
    }

    /// The name a part is known by to everyone: in a world, the world's,
    /// `None` until it gives one; alone, this client's own. A part's name
    /// here is this client's alone.
    pub fn known_as(&self, id: PartId) -> Option<u64> {
        match self.keeper.is_alone() {
            true => Some(id.0),
            false => self.names.world_of.get(&id).copied(),
        }
    }

    /// The part held here that everyone knows as `name`: its name here.
    pub fn known_here(&self, name: u64) -> Option<PartId> {
        match self.keeper.is_alone() {
            true => Some(PartId(name)),
            false => self.names.local_of.get(&name).copied(),
        }
    }

    /// Every sound part, where it stands, told to `speakers` against where
    /// the eye is: what is within reach plays.
    pub(crate) fn speakers(&self, generator: &Generator, eye: DVec3, speakers: &mut Speakers) {
        for (id, seat, part) in self.all() {
            let Shape::Sound(clip) = part.shape else {
                continue;
            };
            let at = self.place_of(generator, seat, &part.pose).translation;
            speakers.hear(id, &clip, at, part.reach_m, part.loudness(), eye);
        }
    }

    /// The lamps among the parts: a cube in the light finish and a landmark
    /// light what is near, as a cell of that finish does, by their colour,
    /// as many sides as their box has and as much as they shine. A model
    /// has its own colours and a picture its own image, so neither is a
    /// lamp.
    pub fn lamps(&self, generator: &Generator) -> Vec<Lamp> {
        self.all()
            .filter(|(_, _, part)| is_lamp(part))
            .map(|(id, seat, part)| {
                let placed = self.stands(generator, id, seat, part);
                let [sx, sy, sz] = part.pose.scale.map(|n| n as f32);
                // The sides of its box, in a cell's sides.
                let sides = 2.0 * (sx * sy + sy * sz + sz * sx);
                let many = sides.min(LAMP_SIDES).sqrt();
                let shine = if part.shine > 0.0 { part.shine } else { 1.0 };
                let color = glam::Vec3::from(
                    paint_rgb(part.paint).map(|c| (f32::from(c) / 255.0).powf(2.2)),
                );
                let reach_m = match part.reach_m > 0.0 {
                    true => part.reach_m,
                    false => (LAMP_REACH_M + LAMP_GROWS_M * (many - 1.0)).min(LAMP_FAR_M),
                };
                Lamp {
                    position: placed.transform_point3(DVec3::new(0.0, 0.0, 0.5)),
                    color: color * LAMP_GAIN * many * shine,
                    reach_m,
                    // Half its mean side: nearer than that it is a patch, not
                    // a point, and its light fades gently.
                    size_m: (sx * sy * sz).cbrt() * BLOCK_M as f32 / 2.0,
                    beam: None,
                }
            })
            .collect()
    }

    pub(crate) fn drain_changes(&mut self) -> Vec<ModelChange> {
        core::mem::take(&mut self.changes)
    }

    /// Announces the model of a part, once. A file's is asked for instead,
    /// and announced when it arrives.
    fn mesh(&mut self, part: &Part) {
        self.ensure(part.shape, part.paint);
    }

    /// The model of a shape in a paint, announced the first time it is
    /// asked for. A file's is asked for instead, and announced when it
    /// arrives. `None` for a shape drawn another way, a picture.
    fn ensure(&mut self, shape: Shape, paint: u8) -> Option<ModelId> {
        let id = model_id(shape, paint)?;
        if !self.meshed.contains(&id) {
            match shape {
                Shape::Cube => {
                    self.meshed.push(id);
                    self.changes.push(ModelChange::Add(id, cube(paint)));
                }
                Shape::Landmark(_) => {
                    self.meshed.push(id);
                    self.changes.push(ModelChange::Add(id, star(paint)));
                }
                Shape::Portal(portal) => {
                    self.meshed.push(id);
                    self.changes
                        .push(ModelChange::Add(id, ring(paint, portal.rim_of_width())));
                }
                Shape::Vox(_) | Shape::Glb(_) => {
                    // Until the file arrives, its place is a glass box with
                    // a mark turning over it.
                    self.ensure(Shape::Cube, LOADING_PAINT);
                    self.ensure(Shape::Cube, WAITING_PAINT);
                    self.want(shape);
                }
                // A cabinet stands in its paint until a level of its skin
                // is held, then is the dressed body every skin shares.
                // Each body comes with its bare twin, for whichever is
                // played here.
                Shape::Cabinet(_) => {
                    use cabinet::{Dress, Piece, Pieces};
                    let bare = ModelId((BARE << 8) | u64::from(paint));
                    let mut bodies = vec![
                        (
                            id,
                            cabinet::body(Dress::Paint(paint_rgb(paint)), Pieces::AtRest),
                        ),
                        (
                            bare,
                            cabinet::body(Dress::Paint(paint_rgb(paint)), Pieces::Apart),
                        ),
                    ];
                    if !self.meshed.contains(&DRESSED) {
                        bodies.extend([
                            (DRESSED, cabinet::body(Dress::Skin, Pieces::AtRest)),
                            (BARE_DRESSED, cabinet::body(Dress::Skin, Pieces::Apart)),
                            (STICK, cabinet::piece(Piece::Stick)),
                            (BUTTON, cabinet::piece(Piece::Button)),
                        ]);
                    }
                    for (id, mesh) in bodies {
                        self.meshed.push(id);
                        self.changes.push(ModelChange::Textured(id, mesh));
                    }
                }
                // A picture is no model: drawn by `pictures`. A sound is
                // nothing to the eye.
                Shape::Image(_) | Shape::Sound(_) => {}
            }
        }
        Some(id)
    }

    /// Asks for a model's file, once: what a hand wants before it places
    /// the model, to know its size. Any other shape names no file.
    pub(crate) fn want(&mut self, shape: Shape) {
        let Some(key) = FileKey::of(shape) else {
            return;
        };
        if self.files.contains_key(&key) {
            return;
        }
        self.files.insert(key, File::Asked);
        self.wanted.push(shape);
    }

    /// Whether a model's file is owed an asking for, or a shape its reading.
    pub(crate) fn wants(&self) -> bool {
        !(self.wanted.is_empty() && self.wanted_again.is_empty() && self.unread.is_empty())
    }

    /// The files asked for since last taken.
    pub(crate) fn wanted(&mut self) -> Vec<Shape> {
        core::mem::take(&mut self.wanted)
    }

    /// Asks for the file of a 3D model again when a part is met by its shape
    /// and nobody has read it. One still on its way is read as it arrives.
    fn want_outline(&mut self, part: &Part) {
        let Shape::Glb(hash) = part.shape else {
            return;
        };
        if by_shape(part)
            && let Some(File::Glb { outline, .. }) = self.files.get_mut(&FileKey::Glb(hash))
            && matches!(outline, Outline::Unread)
        {
            *outline = Outline::Waiting;
            self.wanted_again.push(hash);
        }
    }

    /// The 3D models whose files are asked for again since last taken.
    pub(crate) fn wanted_again(&mut self) -> Vec<[u8; 32]> {
        core::mem::take(&mut self.wanted_again)
    }

    /// The file of a 3D model came again, for its shape, or did not: then the
    /// next part set to be met by it asks anew.
    pub(crate) fn came_again(
        &mut self,
        hash: [u8; 32],
        bytes: Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        let laid =
            bytes.and_then(|bytes| model3d::read(&bytes).map_err(|why| why.code().to_string()));
        match laid {
            Ok(laid) => {
                self.unread.push_back(Unread::of(hash, &laid));
                Ok(())
            }
            Err(message) => {
                self.outlined(hash, Outline::Unread);
                Err(message)
            }
        }
    }

    fn outlined(&mut self, hash: [u8; 32], read: Outline) {
        if let Some(File::Glb { outline, .. }) = self.files.get_mut(&FileKey::Glb(hash)) {
            *outline = read;
        }
    }

    /// Reads the shape of one 3D model that waits for it: one a frame, since
    /// the largest takes about two.
    pub(crate) fn read_outline(&mut self) {
        if let Some(next) = self.unread.pop_front() {
            let read = Columns::read(&next.at, &next.triangles, next.size);
            self.outlined(next.hash, Outline::Read(read));
        }
    }

    /// A model's file arrived. Unread or over the budget, it is refused, and
    /// why is said for the log.
    pub(crate) fn file_arrived(
        &mut self,
        shape: Shape,
        bytes: &[u8],
        requests: &mut Requests,
    ) -> Result<(), String> {
        match shape {
            Shape::Vox(hash) => match vox::parse(bytes) {
                Ok(model) => {
                    self.vox_arrived(hash, model);
                    Ok(())
                }
                Err(error) => {
                    self.files
                        .insert(FileKey::Vox(hash), File::Refused(ModelRefusal::Broken));
                    Err(format!("{error:?}"))
                }
            },
            Shape::Glb(hash) => self
                .glb_arrived(hash, bytes, requests)
                .map_err(|why| why.code().to_string()),
            _ => Ok(()),
        }
    }

    /// A model of voxels arrived: its grid is kept and its mesh announced,
    /// the voxels filling the unit box.
    pub(crate) fn vox_arrived(&mut self, hash: [u8; 32], model: vox::Model) {
        let key = FileKey::Vox(hash);
        let id = model_of_file(key);
        if !self.meshed.contains(&id) {
            self.meshed.push(id);
            self.changes
                .push(ModelChange::Add(id, boxed(&model.grid, &model.palette)));
        }
        self.files.insert(key, File::Vox(model.grid));
    }

    /// A 3D model of this shape and size stands for a file, as one read.
    #[cfg(test)]
    pub(crate) fn shape_arrived(&mut self, hash: [u8; 32], (columns, size): (Columns, [f64; 3])) {
        self.files.insert(
            FileKey::Glb(hash),
            File::Glb {
                size,
                emits: false,
                outline: Outline::Read(Some(columns)),
                decoding: None,
            },
        );
    }

    /// A 3D model's file arrived: read within the budget, its size kept and
    /// each of its pictures asked to be decoded. Its mesh is announced once
    /// they all answered.
    fn glb_arrived(
        &mut self,
        hash: [u8; 32],
        bytes: &[u8],
        requests: &mut Requests,
    ) -> Result<(), ModelRefusal> {
        let key = FileKey::Glb(hash);
        let laid = model3d::read(bytes).inspect_err(|&why| {
            self.files.insert(key, File::Refused(why));
        })?;
        self.glb_laid(hash, laid, requests);
        Ok(())
    }

    fn glb_laid(&mut self, hash: [u8; 32], laid: model3d::Laid, requests: &mut Requests) {
        let key = FileKey::Glb(hash);
        let name = Shape::Glb(hash).asset().unwrap_or_default();
        for (index, bytes) in laid.pictures.iter().enumerate() {
            let purpose = Purpose::ModelPicture(hash, index);
            requests.ask_embedded(name.clone(), purpose, bytes.clone(), PICTURE_SIDE);
        }
        let met = |(_, part): &(Seat, Part)| part.shape == Shape::Glb(hash) && by_shape(part);
        let outline = match self.held.values().any(met) {
            true => {
                self.unread.push_back(Unread::of(hash, &laid));
                Outline::Waiting
            }
            false => Outline::Unread,
        };
        let emits = laid.mesh.runs.iter().any(|run| run.emission != [0.0; 3]);
        let decoding = Decoding {
            mesh: laid.mesh,
            images: laid.pictures.iter().map(|_| None).collect(),
            left: laid.pictures.len(),
        };
        self.files.insert(
            key,
            File::Glb {
                size: laid.size,
                emits,
                outline,
                decoding: Some(Box::new(decoding)),
            },
        );
        self.dress(hash);
    }

    /// A picture of a 3D model answered: its pixels, or `None` when it
    /// could not be decoded, and the triangles that show it are drawn in
    /// their corners' colour alone.
    pub(crate) fn picture_decoded(&mut self, hash: [u8; 32], index: usize, image: Option<Image>) {
        let Some(File::Glb {
            decoding: Some(decoding),
            ..
        }) = self.files.get_mut(&FileKey::Glb(hash))
        else {
            return;
        };
        if let Some(slot) = decoding.images.get_mut(index) {
            *slot = image;
            decoding.left = decoding.left.saturating_sub(1);
        }
        self.dress(hash);
    }

    /// Announces a 3D model's mesh once every picture answered, with those
    /// that decoded.
    fn dress(&mut self, hash: [u8; 32]) {
        let key = FileKey::Glb(hash);
        let Some(File::Glb { decoding, .. }) = self.files.get_mut(&key) else {
            return;
        };
        if decoding.as_ref().is_none_or(|decoding| decoding.left > 0) {
            return;
        }
        let Some(decoding) = decoding.take() else {
            return;
        };
        let Decoding {
            mut mesh, images, ..
        } = *decoding;
        let mut place = Vec::with_capacity(images.len());
        for image in images {
            place.push(image.map(|image| {
                mesh.images.push(image);
                mesh.images.len() - 1
            }));
        }
        for run in &mut mesh.runs {
            if let RunImage::Own(image) = run.image {
                run.image = place
                    .get(image)
                    .copied()
                    .flatten()
                    .map_or(RunImage::Plain, RunImage::Own);
            }
        }
        let id = model_of_file(key);
        if !self.meshed.contains(&id) {
            self.meshed.push(id);
        }
        self.changes.push(ModelChange::Textured(id, mesh));
    }

    /// Whether a model of a file is drawn as its box: `Some(true)` while it
    /// is on its way, `Some(false)` refused, `None` once its mesh is
    /// announced.
    fn waiting(&self, key: FileKey) -> Option<bool> {
        match self.files.get(&key) {
            Some(File::Vox(_) | File::Glb { decoding: None, .. }) => None,
            Some(File::Refused(_)) => Some(false),
            Some(File::Asked | File::Glb { .. }) | None => Some(true),
        }
    }

    /// A model of a file's size as a hand places it, in blocks: a voxel of
    /// a model of voxels is [`VOXEL`], a 3D model's own metre two blocks.
    /// `None` while it is on its way.
    pub fn size_of(&self, shape: Shape) -> Option<Result<[f64; 3], ModelRefusal>> {
        match self.files.get(&FileKey::of(shape)?)? {
            File::Asked => None,
            File::Vox(grid) => Some(Ok(grid.size.map(|n| f64::from(n) * VOXEL))),
            File::Glb { size, .. } => Some(Ok(*size)),
            File::Refused(why) => Some(Err(*why)),
        }
    }

    /// Whether a model of a file gives a light of its own, by its part's
    /// shine: false while it is on its way.
    pub fn emits(&self, shape: Shape) -> bool {
        FileKey::of(shape)
            .is_some_and(|key| matches!(self.files.get(&key), Some(File::Glb { emits: true, .. })))
    }

    /// Whether a 3D model has too much in it for its shape to be told apart,
    /// so a part met by it is met by its box: false while it is on its way.
    pub fn is_shapeless(&self, shape: Shape) -> bool {
        FileKey::of(shape).is_some_and(|key| {
            let file = self.files.get(&key);
            matches!(
                file,
                Some(File::Glb {
                    outline: Outline::Read(None),
                    ..
                })
            )
        })
    }

    /// What a body standing at `foot` in the world has under and over it of
    /// one part, along `up`, as `part::gap_along` says it: its box, and for
    /// a model whose file arrived, its own voxels, or its shape when it is
    /// met by it. `inward` is the part's own space from the world, and `du`
    /// and `dv` half the body's width along each axis.
    fn gap_of(
        &self,
        part: &Part,
        inward: &DAffine3,
        foot: DVec3,
        up: DVec3,
        [du, dv]: [DVec3; 2],
    ) -> Option<Gap> {
        let feet = [DVec3::ZERO, -du - dv, du - dv, -du + dv, du + dv];
        let file = FileKey::of(part.shape).and_then(|key| self.files.get(&key));
        match file {
            Some(File::Vox(grid)) => {
                let solid = |a, b, runs: &mut _| in_grid(grid, a, b, runs);
                gap_within(solid, inward, foot, up, feet.into_iter(), STEP_M)
            }
            Some(File::Glb {
                outline: Outline::Read(Some(columns)),
                ..
            }) if part.met == Met::Shape => {
                columns.gap(part.pose.scale, inward, foot, up, [du, dv], STEP_M)
            }
            // Its shape still to come, the box stops who is outside it. Who is
            // inside, arrived under a dome or had one placed over them, stays
            // there and is not put on its roof.
            None
            | Some(
                File::Asked
                | File::Glb {
                    outline: Outline::Unread | Outline::Waiting,
                    ..
                },
            ) if by_shape(part) && in_box(inward.transform_point3(foot)) => None,
            _ => part::gap_along(inward, foot, up, &feet, STEP_M),
        }
    }
}

/// The mark over a loading part: a bar over the middle of the top of its
/// box, turning about the part's own up with the clock. `world` is the
/// world from the part's own space.
fn waiting_mark(world: &DAffine3, clock_s: f64) -> DAffine3 {
    let up = world.z_axis.normalize();
    let top = world.transform_point3(DVec3::new(0.0, 0.0, 1.0)) + up * WAITING_OVER_M;
    let turn =
        glam::DQuat::from_axis_angle(up, clock_s * WAITING_TURNS_HZ * core::f64::consts::TAU);
    let x = turn * world.x_axis.normalize();
    let y = up.cross(x);
    let frame = glam::DMat3::from_cols(x, y, up);
    // The bar lies along x, centred on the top: the unit box rises from
    // its anchor, so it is lowered by half its thickness.
    DAffine3::from_mat3_translation(frame, top - up * (WAITING_THICK_M / 2.0))
        * DAffine3::from_translation(DVec3::new(0.0, 0.0, 0.0))
        * DAffine3::from_scale(DVec3::new(WAITING_BAR_M, WAITING_THICK_M, WAITING_THICK_M))
}

/// How far a body at `body`, from the centre of the body it is on, is from
/// a part's anchor, metres: infinite from another body.
/// How far a part of this pose is drawn, metres: the reach a block of its
/// longest side gets, times that side. A cube is seen from near, a giant
/// sculpture from space.
fn reach_of(reach_per_block_m: f64, pose: &Pose) -> f64 {
    let [x, y, z] = pose.scale;
    reach_per_block_m * x.max(y).max(z).max(1.0)
}

/// Whether a part stands within `reach_m` of a body: what is drawn of it.
fn within(
    generator: &Generator,
    seat: Seat,
    part: &Part,
    body: (Body, DVec3),
    reach_m: f64,
) -> bool {
    path_m(generator, seat, part, body) <= reach_m
}

/// How far a body is from the nearest a part's motion brings it, metres, as
/// [`away_m`] measures it: a part is drawn over the whole of its way or over
/// none of it.
fn path_m(generator: &Generator, seat: Seat, part: &Part, body: (Body, DVec3)) -> f64 {
    away_m(generator, seat, &part.pose, body) - strays_m(part)
}

/// How much further than its box at rest a part's motion takes it, metres.
fn strays_m(part: &Part) -> f64 {
    match part.moves() {
        true => (part.roams() - part.reach()) * BLOCK_M,
        false => 0.0,
    }
}

pub(crate) fn away_m(generator: &Generator, seat: Seat, pose: &Pose, body: (Body, DVec3)) -> f64 {
    if seat.body() != body.0 {
        return f64::INFINITY;
    }
    let anchor = seat::seated(seat.sphere(generator), seat.sector(), pose).translation;
    anchor.distance(body.1)
}

/// Whether a part is a 3D model a body meets by its shape.
fn by_shape(part: &Part) -> bool {
    part.solid && part.met == Met::Shape && matches!(part.shape, Shape::Glb(_))
}

/// Whether a place in a part's own space is inside its box, under its top.
fn in_box(at: DVec3) -> bool {
    at.x.abs() < 0.5 && at.y.abs() < 0.5 && (0.0..1.0 - 1e-6).contains(&at.z)
}

/// Whether a part is a lamp, lighting what is near: a cube in the light
/// finish, and a landmark and a portal's rim whatever their finish, since
/// they are lit with their own light to be seen at night. A model has its
/// own colours and a picture its own image.
pub fn is_lamp(part: &Part) -> bool {
    match part.shape {
        Shape::Cube => Paint::of(part.paint).finish == Finish::Light,
        Shape::Landmark(_) => true,
        // A portal with no rim has nothing to shine.
        Shape::Portal(portal) => portal.rim > 0,
        Shape::Vox(_) | Shape::Glb(_) | Shape::Image(_) | Shape::Sound(_) | Shape::Cabinet(_) => {
            false
        }
    }
}

/// The model a part is drawn as. `None` for a shape drawn another way, a
/// picture.
fn model_of(part: &Part) -> Option<ModelId> {
    model_id(part.shape, part.paint)
}

/// The model of one of the core's shapes in a paint, or of a file by its
/// hash.
fn model_id(shape: Shape, paint: u8) -> Option<ModelId> {
    // A landmark's name and a portal's destination are not in their
    // models: every landmark in a paint shares one star, every portal with
    // a rim of one width one ring. A portal with no rim has no model: its
    // pane is drawn on its own.
    let shape = match shape {
        Shape::Cube => 0,
        Shape::Landmark(_) => 1,
        Shape::Portal(Portal { rim: 0, .. }) => return None,
        Shape::Portal(portal) => RINGS | u64::from(portal.rim),
        Shape::Vox(_) | Shape::Glb(_) => return FileKey::of(shape).map(model_of_file),
        // Dressed in its skin, it is `DRESSED`.
        Shape::Cabinet(_) => CABINET,
        Shape::Image(_) | Shape::Sound(_) => return None,
    };
    debug_assert!(shape < SHAPES >> 8);
    Some(ModelId((shape << 8) | u64::from(paint)))
}

/// The model of a file: the head of its hash, marked a file and marked by
/// what it is read as.
fn model_of_file(key: FileKey) -> ModelId {
    let (hash, glb) = match key {
        FileKey::Vox(hash) => (hash, 0),
        FileKey::Glb(hash) => (hash, GLB),
    };
    let head: [u8; 8] = hash[..8].try_into().expect("eight of thirty two");
    ModelId(u64::from_be_bytes(head) & !(FILE | GLB) | FILE | glb)
}

/// What a body standing at `foot` has under its feet and over its head of
/// what is solid in a part's box, along `up`, read through the part's pose:
/// up each foot's line through the box, the stretches `solid` says are solid
/// between two places of the unit box, as shares of the way, each put in the
/// list it is handed. Solid at the height of the step is a wall whose top is
/// the floor offered, below it a floor, above it a roof, as a box answers
/// (`part::gap_along`), in the same frame and units.
pub(crate) fn gap_within(
    solid: impl Fn(DVec3, DVec3, &mut Vec<(f64, f64)>),
    inward: &DAffine3,
    foot: DVec3,
    up: DVec3,
    feet: impl Iterator<Item = DVec3>,
    reach: f64,
) -> Option<Gap> {
    let up_in = inward.transform_vector3(up);
    let (mut floor, mut ceiling): (Option<f64>, Option<f64>) = (None, None);
    let mut runs = Vec::new();
    for at in feet {
        let foot_in = inward.transform_point3(foot + at);
        let Some((low, high)) = part::through(foot_in, up_in) else {
            continue;
        };
        solid(foot_in + up_in * low, foot_in + up_in * high, &mut runs);
        for &(a, b) in &runs {
            let (h0, h1) = (low + a * (high - low), low + b * (high - low));
            if h0 <= reach && reach <= h1 || h1 <= reach {
                floor = pick(floor, Some(h1), f64::max);
            } else {
                ceiling = pick(ceiling, Some(h0), f64::min);
            }
        }
    }
    (floor.is_some() || ceiling.is_some()).then_some(Gap { floor, ceiling })
}

/// The voxels of a model that are solid between two places of its unit box.
fn in_grid(grid: &vox::Grid, a: DVec3, b: DVec3, runs: &mut Vec<(f64, f64)>) {
    let size = grid.size.map(f64::from);
    let to_grid = |p: DVec3| [(p.x + 0.5) * size[0], (p.y + 0.5) * size[1], p.z * size[2]];
    *runs = grid.solid_runs(to_grid(a), to_grid(b));
}

fn pick(a: Option<f64>, b: Option<f64>, f: fn(f64, f64) -> f64) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(f(a, b)),
        (a, b) => a.or(b),
    }
}

/// A model's voxels meshed into the unit box: each axis divided by how many
/// voxels it has. Every colour is the file's own.
fn boxed(grid: &vox::Grid, palette: &vox::Palette) -> ModelMesh {
    let size = grid.size.map(|n| n as f32);
    voxel_sides(grid, palette, |p| [0, 1, 2].map(|i| p[i] / size[i]))
}

/// A grid of voxels meshed as cubes are drawn: `vox` meshes them in voxels
/// from the middle of the footprint, and `place` moves each corner into the
/// mesh's own space. Colours are the palette's, and no side has an edge
/// drawn.
pub(crate) fn voxel_sides(
    grid: &vox::Grid,
    palette: &vox::Palette,
    place: impl Fn([f32; 3]) -> [f32; 3],
) -> ModelMesh {
    let mesh = vox::mesh(grid, palette);
    let across = [[0, 0], [u8::MAX, 0], [u8::MAX, u8::MAX], [0, u8::MAX]];
    let vertices = mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(k, v)| {
            let [u, w] = across[k % 4];
            VolumeVertex {
                position: place(v.position),
                normal: v.normal,
                color: [v.color[0], v.color[1], v.color[2], 0],
                side: [v.sky, u, w, 0],
            }
        })
        .collect();
    ModelMesh {
        vertices,
        indices: mesh.indices,
    }
}

/// A cube of one voxel in a paint: the unit box, its sides wound counter
/// clockwise seen from outside, every corner open to the sky.
fn cube(paint: u8) -> ModelMesh {
    let (color, edge) = paint_look(paint);
    let mut mesh = ModelMesh {
        vertices: Vec::with_capacity(24),
        indices: Vec::with_capacity(36),
    };
    block(&mut mesh, [-0.5, -0.5, 0.0], [0.5, 0.5, 1.0], color, edge);
    mesh
}

/// Adds a block between two corners to a mesh: six sides wound counter
/// clockwise seen from outside, every corner open to the sky.
fn block(mesh: &mut ModelMesh, min: [f32; 3], max: [f32; 3], color: [u8; 4], edge: u8) {
    // Each side from its first corner: across, then up, then back, each
    // corner as which end of the box it is on, along each axis.
    let sides: [([f32; 3], [[usize; 3]; 4]); 6] = [
        (
            [0.0, 0.0, 1.0],
            [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
        ),
        (
            [0.0, 0.0, -1.0],
            [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]],
        ),
        (
            [1.0, 0.0, 0.0],
            [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
        ),
        (
            [0.0, 1.0, 0.0],
            [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]],
        ),
        (
            [0.0, -1.0, 0.0],
            [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
        ),
    ];
    let ends = [min, max];
    let across = [[0, 0], [u8::MAX, 0], [u8::MAX, u8::MAX], [0, u8::MAX]];
    for (normal, corners) in sides {
        let base = mesh.vertices.len() as u32;
        for (corner, [u, v]) in corners.into_iter().zip(across) {
            let position = [0, 1, 2].map(|axis| ends[corner[axis]][axis]);
            mesh.vertices.push(VolumeVertex {
                position,
                normal,
                color,
                side: [u8::MAX, u, v, edge],
            });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
}

/// How many segments a portal's ring is drawn in. The pane inside it is
/// the renderer's ([`Parts::panes`]): a window on the world seen through
/// the portal.
const RING_SEGMENTS: usize = 32;

/// A portal's ring in a paint: a rim `rim` of the box's width wide and as
/// thick as the box along `y`, round the circle that fills the box along
/// `x` and `z`. Each face of the rim is a quad a segment, flat, wound
/// counter clockwise seen from where it faces. The rim shines with its own
/// light whatever the paint's finish, so a portal is seen at night.
fn ring(paint: u8, rim: f32) -> ModelMesh {
    let (mut color, edge) = paint_look(paint);
    color[3] = u8::MAX;
    let mut mesh = ModelMesh {
        vertices: Vec::with_capacity(RING_SEGMENTS * 16),
        indices: Vec::with_capacity(RING_SEGMENTS * 24),
    };
    let centre = [0.0, 0.5];
    let (outer, inner) = (0.5, 0.5 - rim);
    let round = |k: usize, radius: f32| -> [f32; 2] {
        let angle = k as f32 * core::f32::consts::TAU / RING_SEGMENTS as f32;
        [
            centre[0] + radius * angle.cos(),
            centre[1] + radius * angle.sin(),
        ]
    };
    let across = [[0, 0], [u8::MAX, 0], [u8::MAX, u8::MAX], [0, u8::MAX]];
    let mut quad = |corners: [[f32; 3]; 4], normal: [f32; 3], color: [u8; 4], edge: u8| {
        let base = mesh.vertices.len() as u32;
        for (position, [u, v]) in corners.into_iter().zip(across) {
            mesh.vertices.push(VolumeVertex {
                position,
                normal,
                color,
                side: [u8::MAX, u, v, edge],
            });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    };
    for k in 0..RING_SEGMENTS {
        let (a, b) = (round(k, outer), round(k + 1, outer));
        let (c, d) = (round(k, inner), round(k + 1, inner));
        let at = |[x, z]: [f32; 2], y: f32| [x, y, z];
        // The front, facing `-y`, and the back: a quad of the annulus each.
        quad(
            [at(a, -0.5), at(b, -0.5), at(d, -0.5), at(c, -0.5)],
            [0.0, -1.0, 0.0],
            color,
            edge,
        );
        quad(
            [at(a, 0.5), at(c, 0.5), at(d, 0.5), at(b, 0.5)],
            [0.0, 1.0, 0.0],
            color,
            edge,
        );
        // The outside and the inside of the rim, their normals radial, flat
        // over the segment.
        let mid = round(k, outer);
        let next = round(k + 1, outer);
        let radial = [
            (mid[0] + next[0]) / 2.0 - centre[0],
            (mid[1] + next[1]) / 2.0 - centre[1],
        ];
        let length = (radial[0] * radial[0] + radial[1] * radial[1]).sqrt();
        let out = [radial[0] / length, 0.0, radial[1] / length];
        quad(
            [at(a, -0.5), at(a, 0.5), at(b, 0.5), at(b, -0.5)],
            out,
            color,
            edge,
        );
        quad(
            [at(c, -0.5), at(d, -0.5), at(d, 0.5), at(c, 0.5)],
            [-out[0], 0.0, -out[2]],
            color,
            edge,
        );
    }
    mesh
}

/// How many points a landmark's star has, and how far in its inner corners
/// stand, of the box's half width.
const STAR_POINTS: usize = 5;
const STAR_INNER: f32 = 0.38;

/// A landmark's star in a paint: a prism of a five pointed star filling the
/// unit box, a point toward `+y`, its top and bottom fans and a side a rim
/// edge, wound counter clockwise seen from outside, every corner open to
/// the sky. It shines with its own light whatever the paint's finish.
fn star(paint: u8) -> ModelMesh {
    let (mut color, _) = paint_look(paint);
    color[3] = u8::MAX;
    let rim: Vec<[f32; 2]> = (0..STAR_POINTS * 2)
        .map(|k| {
            let angle = core::f32::consts::FRAC_PI_2
                + k as f32 * core::f32::consts::PI / STAR_POINTS as f32;
            let radius = if k % 2 == 0 { 0.5 } else { 0.5 * STAR_INNER };
            [radius * angle.cos(), radius * angle.sin()]
        })
        .collect();
    let mut vertices = Vec::with_capacity(2 * (rim.len() + 1) + 4 * rim.len());
    let mut indices = Vec::with_capacity(6 * rim.len() + 6 * rim.len());
    let vertex = |position: [f32; 3], normal: [f32; 3], across: [u8; 2]| VolumeVertex {
        position,
        normal,
        color,
        side: [u8::MAX, across[0], across[1], 0],
    };
    // The top and the bottom: a fan from the middle round the rim, the top
    // seen from above and the bottom from below.
    for (z, normal, forward) in [(1.0, [0.0, 0.0, 1.0], true), (0.0, [0.0, 0.0, -1.0], false)] {
        let base = vertices.len() as u32;
        vertices.push(vertex([0.0, 0.0, z], normal, [0, 0]));
        for &[x, y] in &rim {
            vertices.push(vertex([x, y, z], normal, [u8::MAX, u8::MAX]));
        }
        let n = rim.len() as u32;
        for k in 0..n {
            let (a, b) = (base + 1 + k, base + 1 + (k + 1) % n);
            match forward {
                true => indices.extend([base, a, b]),
                false => indices.extend([base, b, a]),
            }
        }
    }
    // The sides: a quad an edge of the rim, facing out of it.
    let across = [[0, 0], [u8::MAX, 0], [u8::MAX, u8::MAX], [0, u8::MAX]];
    for k in 0..rim.len() {
        let (a, b) = (rim[k], rim[(k + 1) % rim.len()]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let normal = [d[1] / length, -d[0] / length, 0.0];
        let base = vertices.len() as u32;
        let corners = [
            [a[0], a[1], 0.0],
            [b[0], b[1], 0.0],
            [b[0], b[1], 1.0],
            [a[0], a[1], 1.0],
        ];
        for (position, uv) in corners.into_iter().zip(across) {
            vertices.push(vertex(position, normal, uv));
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
    ModelMesh { vertices, indices }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn a_cube_is_six_sides_wound_outward() {
        let mesh = cube(5);
        assert_eq!((mesh.vertices.len(), mesh.indices.len()), (24, 36));
        for side in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.vertices[side[i] as usize].position));
            let normal = Vec3::from(mesh.vertices[side[0] as usize].normal);
            let wound = (b - a).cross(c - a);
            assert!(wound.dot(normal) > 0.0, "{side:?} winds against its normal");
            // Every corner is on the side its normal names.
            let centre = Vec3::new(0.0, 0.0, 0.5);
            assert!(((a - centre).dot(normal) - 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn a_star_is_wound_outward_and_shines_whatever_its_paint() {
        let mesh = star(5);
        assert_eq!((mesh.vertices.len(), mesh.indices.len()), (62, 120));
        for side in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.vertices[side[i] as usize].position));
            let normal = Vec3::from(mesh.vertices[side[0] as usize].normal);
            let wound = (b - a).cross(c - a);
            assert!(wound.dot(normal) > 0.0, "{side:?} winds against its normal");
            // Every corner is in the unit box, and a side's corners are on
            // the plane its normal names.
            for p in [a, b, c] {
                assert!(p.x.abs() <= 0.5 + 1e-6 && p.y.abs() <= 0.5 + 1e-6);
                assert!((0.0..=1.0).contains(&p.z));
                assert!(((p - a).dot(normal)).abs() < 1e-6);
            }
        }
        assert!(mesh.vertices.iter().all(|v| v.color[3] == u8::MAX));
        // A point toward +y reaches the box's side.
        assert!(
            mesh.vertices
                .iter()
                .any(|v| (v.position[1] - 0.5).abs() < 1e-6)
        );
        let name = part::Name::new("here").unwrap();
        assert_eq!(
            model_id(Shape::Landmark(name), 5),
            model_id(Shape::Landmark(part::Name::new("there").unwrap()), 5),
            "every landmark in a paint shares one star"
        );
        assert_ne!(model_id(Shape::Landmark(name), 5), model_id(Shape::Cube, 5));
    }

    #[test]
    fn a_ring_is_a_rim_round_an_open_pane() {
        let rim = 0.06;
        let mesh = ring(5, rim);
        let n = RING_SEGMENTS;
        assert_eq!((mesh.vertices.len(), mesh.indices.len()), (16 * n, 24 * n));
        for side in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.vertices[side[i] as usize].position));
            let normal = Vec3::from(mesh.vertices[side[0] as usize].normal);
            let wound = (b - a).cross(c - a);
            assert!(wound.dot(normal) > 0.0, "{side:?} winds against its normal");
            for p in [a, b, c] {
                assert!(p.x.abs() <= 0.5 + 1e-6 && p.y.abs() <= 0.5 + 1e-6);
                assert!((-1e-6..=1.0 + 1e-6).contains(&p.z));
                assert!(((p - a).dot(normal)).abs() < 1e-5);
            }
        }
        // The rim fills the box: a corner reaches each of its sides.
        for (axis, end) in [(0, -0.5), (0, 0.5), (2, 0.0), (2, 1.0)] {
            assert!(
                mesh.vertices
                    .iter()
                    .any(|v| (v.position[axis] - end).abs() < 1e-6)
            );
        }
        // The rim is the paint's and leaves the pane open inside it.
        assert!(mesh.vertices.iter().all(|v| {
            let [x, _, z] = v.position;
            (x * x + (z - 0.5) * (z - 0.5)).sqrt() >= 0.5 - rim - 1e-6
        }));
        assert!(
            mesh.vertices.iter().all(|v| v.color[3] == u8::MAX),
            "the rim shines whatever its paint"
        );
        let portal = |to: Option<PartId>, rim: u8| Shape::Portal(Portal { to, rim });
        assert_eq!(
            model_id(portal(Some(PartId(1)), 12), 5),
            model_id(portal(None, 12), 5),
            "every portal in a paint with a rim of one width shares one ring"
        );
        assert_ne!(model_id(portal(None, 12), 5), model_id(portal(None, 13), 5));
        assert_ne!(model_id(portal(None, 12), 5), model_id(Shape::Cube, 5));
        assert_eq!(model_id(portal(None, 0), 5), None, "no rim, no ring");
        assert!(!is_lamp(&Part {
            shape: portal(None, 0),
            pose: Pose::upright([0.0; 3], [4.0, 0.1, 4.0]),
            paint: 5,
            solid: false,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        }));
        // The cube is still the unit box.
        let cube = cube(5);
        assert_eq!((cube.vertices.len(), cube.indices.len()), (24, 36));
        assert!(cube.vertices.iter().all(|v| {
            let [x, y, z] = v.position;
            x.abs() == 0.5 && y.abs() == 0.5 && (z == 0.0 || z == 1.0)
        }));
    }

    #[test]
    fn a_part_over_a_seam_holds_a_body_on_the_next_sector() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let sphere = generator.sphere();
        let side = f64::from(sphere.blocks().side());
        let mut parts = Parts::default();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        // Anchored half a block inside the edge, four blocks wide: its box
        // reaches a block and a half over the seam.
        let part = Part {
            shape: Shape::Cube,
            pose: Pose::upright([side - 0.5, side / 2.0, 20.0], [4.0, 4.0, 2.0]),
            paint: 0,
            solid: true,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        parts.place(&generator, seat, part);
        // A body a block past the seam, on the next sector, at the top.
        let placed = seat::seated(sphere, seat.sector(), &part.pose);
        let over = placed.transform_point3(DVec3::new(0.375, 0.0, 1.0));
        let point = sphere.blocks().surface_point(over.to_array());
        assert_ne!(point.sector, seat.sector(), "the body is over the seam");
        let feet_m = over.length() - sphere.radius_m();
        let footing = parts
            .footing(&generator, Seat::Sector(point.sector), point, feet_m)
            .unwrap();
        assert!(
            (footing.floor_m.unwrap() - feet_m).abs() < 1e-3,
            "{footing:?} vs {feet_m}"
        );
    }

    proptest::proptest! {
        /// Among cubes, sounds and pictures turned every way, a line asked
        /// for the picture it meets first is answered as asking every part
        /// the eye sees answers: the first such part the line meets, when
        /// that is a picture drawn. A sound is never in the way.
        #[test]
        fn the_picture_picked_first_is_the_first_part_seen(
            placed in proptest::collection::vec(
                (
                    0u8..3,
                    proptest::array::uniform3(-24.0f64..24.0),
                    proptest::array::uniform3(0.1f64..8.0),
                    proptest::array::uniform3(-1.0f64..1.0),
                    0.0f64..6.3,
                ),
                1..24,
            ),
            aim in 0usize..24,
            off in proptest::array::uniform3(-0.04f64..0.04),
            reach_m in 4.0f64..24.0,
        ) {
            let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
            let sphere = Seat::Sector(topology::Sector::new(0).unwrap()).sphere(&generator);
            let seat = Seat::Sector(topology::Sector::new(0).unwrap());
            let mut parts = Parts::default();
            let base = [1000.0, 1000.0, 10.0];
            let mut centres = Vec::new();
            for &(shape, at, scale, axis, angle) in &placed {
                let shape = match shape {
                    0 => Shape::Image(Media {
                        width: 4,
                        height: 3,
                        millis: 0,
                        thumb: ContentId([1; 32]),
                        low: ContentId([2; 32]),
                        full: ContentId([3; 32]),
                        kind: part::ImageKind::Jpg,
                    }),
                    1 => Shape::Sound(part::Clip {
                        file: ContentId([4; 32]),
                        kind: part::ClipKind::Mp3,
                        millis: 1000,
                    }),
                    _ => Shape::Cube,
                };
                let axis = DVec3::from(axis).try_normalize().unwrap_or(DVec3::Z);
                let pose = Pose {
                    at: [base[0] + at[0], base[1] + at[1], base[2] + at[2]],
                    rotation: glam::DQuat::from_axis_angle(axis, angle),
                    scale,
                };
                let part = Part {
                    shape,
                    pose,
                    paint: 0,
                    solid: true,
                    met: part::Met::Own,
                    motion: None,
                    shine: 0.0,
                    reach_m: 0.0,
                    name: None,
                    muted: false,
                    volume: 0.0,
                };
                parts.place(&generator, seat, part);
                let world = seat::seated(sphere, seat.sector(), &pose);
                centres.push(world.transform_point3(DVec3::new(0.0, 0.0, 0.5)));
            }
            let from = seat::frame(sphere, seat.sector(), [base[0], base[1], base[2] + 4.0]).translation;
            let body = (Body::Planet, from);
            // Toward one of them, a little aside: lines that meet parts,
            // their edges and the gaps between them.
            let toward = (centres[aim % centres.len()] - from).normalize() + DVec3::from(off);
            let toward = toward.try_normalize().unwrap_or(DVec3::X);
            let seen = parts.seen(from, toward);
            let shape = |id: PartId| parts.get(id).map(|(_, part)| part.shape);
            proptest::prop_assert!(!matches!(seen.and_then(|(id, _)| shape(id)), Some(Shape::Sound(_))));
            let every = seen.filter(|&(id, _)| parts.picture_drawn(id, body, reach_m));
            proptest::prop_assert_eq!(parts.pick_picture(from, toward, body, reach_m), every);
        }
    }

    #[test]
    fn a_line_of_sight_sees_through_a_cube_of_glass_and_never_a_picture() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        let sphere = seat.sphere(&generator);
        let glass = Paint {
            color: 3,
            finish: Finish::Glass,
            edge: voxel::Edge::None,
        }
        .byte();
        let media = Media {
            width: 4,
            height: 3,
            millis: 0,
            thumb: ContentId([1; 32]),
            low: ContentId([2; 32]),
            full: ContentId([3; 32]),
            kind: part::ImageKind::Jpg,
        };
        let part = |shape, v: f64, paint| Part {
            shape,
            pose: Pose::upright([1000.0, v, 10.0], [2.0, 2.0, 2.0]),
            paint,
            solid: true,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        let world = |at: [f64; 3]| seat::frame(sphere, seat.sector(), at).translation;
        let from = world([1000.0, 1010.0, 11.0]);
        let toward = (world([1000.0, 1000.0, 11.0]) - from).normalize();
        let body = (Body::Planet, from);
        let first = |parts: &Parts| {
            let seen = parts.seen(from, toward).map(|(id, _)| id);
            (
                seen,
                parts
                    .pick_picture(from, toward, body, 24.0)
                    .map(|(id, _)| id),
            )
        };
        // A picture behind a cube of glass: seen through it, and pointed at.
        let mut parts = Parts::default();
        let picture = parts.place(&generator, seat, part(Shape::Image(media), 1000.0, 0));
        let cube = parts.place(&generator, seat, part(Shape::Cube, 1004.0, glass));
        assert_eq!(first(&parts), (Some(picture), Some(picture)));
        // A cube of another paint hides it.
        parts.remove(cube);
        let cube = parts.place(&generator, seat, part(Shape::Cube, 1004.0, 0));
        assert_eq!(first(&parts), (Some(cube), None));
        // A picture in a paint of glass is a picture all the same.
        parts.remove(cube);
        let before = parts.place(&generator, seat, part(Shape::Image(media), 1004.0, glass));
        assert_eq!(first(&parts), (Some(before), Some(before)));
    }

    #[test]
    fn the_parts_near_a_column_are_read_off_their_buckets_once_each() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let mut parts = Parts::default();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        let cube = |u: f64, v: f64| Part {
            shape: Shape::Cube,
            pose: Pose::upright([u, v, 10.0], CUBE),
            paint: 0,
            solid: true,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        // One over a bucket's border, one a few metres off, one far.
        let border = parts.place(&generator, seat, cube(1023.9, 1000.0));
        let aside = parts.place(&generator, seat, cube(1030.0, 1000.0));
        let far = parts.place(&generator, seat, cube(3000.0, 3000.0));
        let point = SurfacePoint::new(seat.sector(), 1024.0, 1000.0);
        let near = |parts: &Parts, reach_m| {
            parts
                .near(seat, point, reach_m)
                .map(|(id, _, _)| id)
                .collect::<Vec<_>>()
        };
        assert_eq!(near(&parts, 8.0), [border, aside]);
        assert!(!near(&parts, 1.0).contains(&far));
        parts.remove(border);
        assert_eq!(near(&parts, 8.0), [aside]);
    }

    #[test]
    fn a_body_stands_on_a_solid_cube_and_not_on_an_open_one() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let mut parts = Parts::default();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        let at = [1000.0, 1000.0, 10.0];
        let part = Part {
            shape: Shape::Cube,
            pose: Pose::upright(at, CUBE),
            paint: 0,
            solid: true,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        let id = parts.place(&generator, seat, part);
        let point = SurfacePoint::new(seat.sector(), 1000.3, 999.8);
        let top_m = 12.0 * BLOCK_M;
        let footing = parts.footing(&generator, seat, point, top_m).unwrap();
        assert!(
            (footing.floor_m.unwrap() - top_m).abs() < 1e-4,
            "{footing:?}"
        );
        // Under it, a roof.
        let under = parts.footing(&generator, seat, point, 0.0).unwrap();
        assert!(
            (under.ceiling_m.unwrap() - 10.0 * BLOCK_M).abs() < 1e-4,
            "{under:?}"
        );
        // A step away, nothing.
        let aside = SurfacePoint::new(seat.sector(), 1003.0, 1000.0);
        assert!(parts.footing(&generator, seat, aside, top_m).is_none());
        // Made open, nothing to stand on.
        parts.set(
            &generator,
            id,
            seat,
            Part {
                solid: false,
                ..part
            },
        );
        assert!(parts.footing(&generator, seat, point, top_m).is_none());
        // Aimed at from above in the world, it is met at its top.
        let world = parts.transform(&generator, id).unwrap();
        let top = world.transform_point3(DVec3::new(0.0, 0.0, 1.0));
        let up = top.normalize();
        let (hit, away_m) = parts.pick(top + up * 3.0, -up).unwrap();
        assert_eq!(hit, id);
        assert!((away_m - 3.0).abs() < 1e-6, "{away_m}");
        // One model for every cube in a paint.
        parts.place(&generator, seat, part);
        assert_eq!(parts.drain_changes().len(), 1);
    }

    #[test]
    fn a_cabinet_in_a_world_runs_its_game_once_the_world_named_it() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        let cabinet = Part {
            shape: Shape::Cabinet(part::Cabinet {
                cart: Some(part::ContentId([3; 32])),
                skin: None,
            }),
            pose: Pose::upright([1000.0, 1000.0, 10.0], [0.8, 0.7, 1.8]),
            paint: 0,
            solid: true,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        let body = (Body::Planet, DVec3::ZERO);
        let names = |parts: &Parts| -> Vec<(u64, u64)> {
            let games = parts.games(&generator, body, f64::INFINITY);
            games.map(|(names, _, _)| names).collect()
        };
        // Alone, its own name is everyone's.
        let mut parts = Parts::default();
        let id = parts.place(&generator, seat, cabinet);
        assert_eq!(names(&parts), [(id.0, id.0)]);
        // In a world, nothing runs until the world names it, so the placing
        // client never runs a game from a seed the others will not.
        let mut parts = Parts::default();
        parts.link(1, true);
        let id = parts.place(&generator, seat, cabinet);
        assert!(names(&parts).is_empty());
        parts.name(
            id,
            &wire::Record {
                id: 77,
                ..Default::default()
            },
        );
        assert_eq!(names(&parts), [(id.0, 77)]);
    }

    #[test]
    fn a_model_is_asked_for_once_and_stood_on_by_its_own_voxels() {
        // A shelter of four voxels across and four up: a pillar at one end
        // and a roof over air wide and high enough for a body.
        let grid = vox::Grid {
            size: [4, 1, 4],
            voxels: vec![1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1],
        };
        let model = vox::Model {
            grid,
            palette: vox::default_palette(),
        };
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let hash = [7; 32];
        let mut parts = Parts::default();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        // A block a voxel: the box is 4 by 1 by 4 blocks, from 998 to 1002
        // across and 10 to 14 up.
        let part = Part {
            shape: Shape::Vox(hash),
            pose: Pose::upright([1000.0, 1000.0, 10.0], [4.0, 1.0, 4.0]),
            paint: 0,
            solid: true,
            met: part::Met::Own,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        parts.place(&generator, seat, part);
        parts.place(&generator, seat, part);
        assert_eq!(parts.wanted(), vec![Shape::Vox(hash)]);
        assert!(parts.wanted().is_empty());
        // Before the file comes, the place it will fill is drawn: a glass
        // box and the mark turning over it, one mesh each.
        assert_eq!(parts.drain_changes().len(), 2);
        // Until it comes, the box holds a body up: on top of it.
        let near = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-4);
        let under_arch = SurfacePoint::new(seat.sector(), 1000.6, 1000.0);
        let boxed = parts
            .footing(&generator, seat, under_arch, 14.0 * BLOCK_M)
            .unwrap();
        assert!(near(boxed.floor_m, 14.0 * BLOCK_M), "{boxed:?}");

        parts.drain_changes();
        parts.vox_arrived(hash, model);
        assert_eq!(parts.size_of(Shape::Vox(hash)), Some(Ok([0.5, 0.125, 0.5])));
        // Its mesh; the glass box and the mark of its loading were
        // announced before.
        let changes = parts.drain_changes();
        assert_eq!(changes.len(), 1);
        let mesh = changes
            .iter()
            .find_map(|change| match change {
                ModelChange::Add(id, mesh) if *id == model_of_file(FileKey::Vox(hash)) => {
                    Some(mesh)
                }
                _ => None,
            })
            .expect("the model's mesh is added");
        // Seven voxels, of which some sides touch: fewer than 42 sides, all
        // inside the unit box.
        assert!(mesh.vertices.len() < 42 * 4 && !mesh.vertices.is_empty());
        for v in &mesh.vertices {
            assert!(v.position[0].abs() <= 0.5 && v.position[1].abs() <= 0.5);
            assert!((0.0..=1.0).contains(&v.position[2]));
        }
        // Standing on top: the top of the roof, four blocks up.
        let on_top = parts
            .footing(&generator, seat, under_arch, 14.0 * BLOCK_M)
            .unwrap();
        assert!(near(on_top.floor_m, 14.0 * BLOCK_M), "{on_top:?}");
        // Under the roof, where the box said floor, the voxels say a roof
        // three blocks over the anchor and no floor of the part.
        let feet_m = 10.0 * BLOCK_M;
        let under = parts.footing(&generator, seat, under_arch, feet_m).unwrap();
        assert_eq!(under.floor_m, None, "{under:?}");
        assert!(near(under.ceiling_m, 13.0 * BLOCK_M), "{under:?}");
        // Over the pillar, feet at the anchor: a wall, whose top is the
        // floor offered.
        let pillar = SurfacePoint::new(seat.sector(), 998.5, 1000.0);
        let wall = parts.footing(&generator, seat, pillar, feet_m).unwrap();
        assert!(near(wall.floor_m, 14.0 * BLOCK_M), "{wall:?}");
    }

    /// A 3D model stands by its box, by nothing and by its shape: the file is
    /// read for the last alone, a frame after it came, and until then it does
    /// not lift who is inside it.
    #[test]
    fn the_shape_of_a_3d_model_is_read_for_who_is_met_by_it() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        let part = |met, solid| Part {
            shape: Shape::Glb([5; 32]),
            pose: Pose::upright([1000.0, 1000.0, 10.0], [8.0, 8.0, 4.0]),
            paint: 0,
            solid,
            met,
            motion: None,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        let corner = |x, y, z| scene::TexturedVertex {
            position: [x, y, z],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0; 2],
            color: [255; 4],
        };
        // A roof over the whole of it, and nothing under.
        let roof = || model3d::Laid {
            size: [8.0, 8.0, 4.0],
            mesh: TexturedMesh {
                vertices: vec![
                    corner(-0.5, -0.5, 1.0),
                    corner(0.5, -0.5, 1.0),
                    corner(0.5, 0.5, 1.0),
                    corner(-0.5, 0.5, 1.0),
                ],
                indices: vec![0, 1, 2, 0, 2, 3],
                runs: Vec::new(),
                images: Vec::new(),
            },
            pictures: Vec::new(),
        };
        let point = SurfacePoint::new(seat.sector(), 1000.0, 1000.0);
        let inside_m = 10.5 * BLOCK_M;
        for (met, solid, read) in [
            (Met::Own, true, false),
            (Met::Shape, false, false),
            (Met::Shape, true, true),
        ] {
            let mut parts = Parts::default();
            parts.place(&generator, seat, part(met, solid));
            let under = |parts: &Parts| parts.footing(&generator, seat, point, inside_m);
            let lifted = under(&parts).is_some_and(|held| held.floor_m.is_some());
            assert_eq!(lifted, met == Met::Own, "until its file comes");
            parts.glb_laid([5; 32], roof(), &mut Requests::default());
            assert!(parts.wants(), "the mesh is asked for");
            parts.wanted();
            assert_eq!(parts.wants(), read);
            assert_eq!(parts.unread.len(), usize::from(read));
            parts.read_outline();
            assert!(!parts.wants());
            if read {
                let under = under(&parts).unwrap();
                assert_eq!(under.floor_m, None);
                assert!((under.ceiling_m.unwrap() - 14.0 * BLOCK_M).abs() < 1e-3);
            }
        }
    }

    /// A part that comes near only at the far end of its way is drawn from
    /// there, and all along it: it never comes out of nothing.
    #[test]
    fn a_part_that_moves_is_drawn_over_the_whole_of_its_way() {
        let generator = Generator::new(worldgen::Recipe::new(1)).unwrap();
        let seat = Seat::Sector(topology::Sector::new(0).unwrap());
        let part = |motion| Part {
            shape: Shape::Cube,
            pose: Pose::upright([1000.0, 1000.0, 10.0], [1.0; 3]),
            paint: 0,
            solid: true,
            met: Met::Own,
            motion,
            shine: 0.0,
            reach_m: 0.0,
            name: None,
            muted: false,
            volume: 0.0,
        };
        let travels = part::Motion {
            travel: [200.0, 0.0, 0.0],
            period_s: 10.0,
            ..part::Motion::default()
        };
        for (motion, drawn) in [(None, 0), (Some(travels), 1)] {
            let mut parts = Parts::default();
            parts.place(&generator, seat, part(motion));
            let at = parts.place_of(&generator, seat, &part(None).pose);
            // 210 m along its way, which brings it a hundred nearer.
            let eye = at.translation + at.x_axis.normalize() * 210.0;
            for clock_s in [0.0, 2.5, 5.0] {
                parts.tell_time(clock_s);
                let seen =
                    parts.drawn(&generator, (seat.body(), eye), 128.0, &HashMap::new(), None);
                assert_eq!(seen.len(), drawn, "{clock_s} s");
            }
        }
    }
}
