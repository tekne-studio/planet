//! Terrain streaming: a quadtree per sector, ground to orbit, for any body.
//!
//! Each node is a square of address space meshed as one patch of
//! `PATCH_GRID^2` quads. Near the camera nodes split, so triangles stay about
//! the same size on screen from the ground to orbit. Patches are generated a
//! few per frame, closest first; until its children are ready a node keeps
//! drawing itself, so there are never holes.
//!
//! This is the far field of the terrain layer: a heightfield of the
//! generator's ground, sea floor included, sampled with the generator's LOD
//! filter so a coarse patch is a smooth version of the fine one. Where a patch
//! dips under a sea it also carries a water surface. Nature is not editable,
//! and what is built over it leaves it as it is: only the grass and the
//! plants give way, and the patches that grow them are built again where
//! what stands over them changes (`Terrain::regrow`). The finest patches of
//! the planet and those over them out to where plants are drawn carry the
//! plants rooted in them, each stood on the patch's own ground (`plants`).
//! They are listed after the ground, a square of it at a time: a coarse
//! patch holds thousands. Until its own are, a patch that stands in for
//! others that carry theirs leaves them drawn.
//!
//! Everything here is relative to the centre of the body: the planet sits at
//! the world origin, the moon moves, and whoever draws a patch adds the body's
//! centre for that frame.

use std::collections::{HashMap, HashSet};

use gaia::flora::{Beds, Flora};
use glam::{DVec3, Vec3};
use scene::{
    Camera, Effects, PATCH_GRID, PATCH_VERTICES, PatchId, PlantRecord, TerrainChange, TerrainMesh,
    TerrainVertex, WaterVertex,
};
use topology::{Column, Grid, QuadSphere, Sector, SurfacePoint};
use worldgen::{Generator, MOON_RADIUS_M, Material, Sample};

use crate::plants::Stand;

/// A node splits when an eye is closer than this many node widths.
const SPLIT_DISTANCE: f64 = 2.4;

/// Times a line of sight that went into the ground halves the step it went
/// in by, to find where: a sixteenth of the ground's half spacing.
const HALVINGS: usize = 4;

/// An eye the terrain is streamed for: a camera, and how much coarser its
/// ground may be than the view's own: 1 for the view, 4 for a sight drawn
/// at a quarter of its height, the world seen through a portal. A node
/// splits for the nearest eye, each as far as its coarseness makes it.
#[derive(Clone, Copy, Debug)]
pub struct Viewpoint {
    pub camera: Camera,
    pub coarseness: f64,
}
/// Patches generated per frame, every body's together. Each costs about a
/// millisecond or two.
const BUILDS_PER_UPDATE: usize = 6;
/// Of those, patches built again because what stands over their grass
/// changed. Grass is cosmetic: it gives way a patch an update, first so a
/// walk never starves it, and never takes a frame from the ground.
const REGROWS_PER_UPDATE: usize = 1;
/// Squares of [`TILE_M`] whose plants are listed per frame, every body's
/// together, the nearest patch's first, where no timer tells how long they
/// take.
const TILES_PER_UPDATE: usize = 8;
/// Milliseconds a frame lists plants for where one does, once the world
/// stands: the woods far off come as fast as a machine can take them.
const LISTING_MS: f64 = 2.0;
/// And as it opens, when nobody minds a long frame and everybody the wait:
/// beside the ground being built, and once only plants are waited for.
const OPENING_MS: [f64; 2] = [12.0, 48.0];
/// How wide a square of a patch its plants are listed over at once, metres.
const TILE_M: f64 = 64.0;
/// Patches kept before the least recently used ones are dropped.
const CACHE_PATCHES: usize = 1400;

const G: i32 = PATCH_GRID as i32;

/// Patches left to build: in all, and of those, built again for their
/// grass; and squares of plants left to list. A frame's is shared by every
/// body's streamer, each taking what it builds.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    builds: usize,
    regrows: usize,
    tiles: usize,
    /// The machine's timer, milliseconds, where it lent one.
    timer: Option<fn() -> f64>,
}

impl Budget {
    /// What one frame builds, every body's together.
    pub fn frame(timer: Option<fn() -> f64>) -> Budget {
        Budget {
            timer,
            builds: BUILDS_PER_UPDATE,
            regrows: REGROWS_PER_UPDATE,
            tiles: TILES_PER_UPDATE,
        }
    }
}

/// The body a terrain streamer covers. Every body is a quad sphere meshed by
/// the same quadtree; they differ in size, in depth, and in having a sea.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Planet,
    Moon,
}

/// The body a terrain streamer covers: a kind, and the quad sphere it is
/// printed at. Every body is meshed by the same quadtree; they differ in size,
/// in depth, and in having a sea.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Body {
    kind: Kind,
    sphere: QuadSphere,
}

impl Body {
    pub fn new(kind: Kind, sphere: QuadSphere) -> Body {
        Body { kind, sphere }
    }

    /// The grid a body is parametrised on. Seams, neighbours and directions
    /// are pure arithmetic and belong to the grid, not to the metres.
    fn grid(self) -> Grid {
        self.sphere.blocks()
    }

    /// Metres of this body per metre of the reference body. Heights are
    /// written once in reference metres and printed at a world's own size
    /// (50), so anything this file measures in metres scales with it.
    fn scale(self) -> f64 {
        f64::from(self.grid().side()) / f64::from(1u32 << topology::MAX_BITS)
    }

    pub fn radius_m(self) -> f64 {
        match self.kind {
            Kind::Planet => self.sphere.radius_m(),
            Kind::Moon => MOON_RADIUS_M,
        }
    }

    /// Deepest quadtree level. The planet: patches of 32 blocks, one vertex
    /// per block, which is five bits under the sector side. The moon is
    /// smaller, so it gets as fine sooner. A body with no room for a whole
    /// patch stops at its root, which is what the saturating subtraction says.
    fn max_depth(self) -> u32 {
        match self.kind {
            Kind::Planet => self.sphere.bits().saturating_sub(5),
            Kind::Moon => 9,
        }
    }

    fn has_sea(self) -> bool {
        self.kind == Kind::Planet
    }

    /// Whether plants grow on it in a world with life: the moon is bare.
    fn has_plants(self) -> bool {
        self.kind == Kind::Planet
    }

    /// No ground lies deeper than this under the datum, whatever the recipe.
    fn deepest_m(self) -> f64 {
        match self.kind {
            Kind::Planet => 2000.0 * self.scale(),
            Kind::Moon => 1500.0,
        }
    }

    pub fn sample(self, generator: &Generator, direction: [f64; 3], footprint_m: f64) -> Sample {
        match self.kind {
            Kind::Planet => generator.sample_at(direction, footprint_m),
            Kind::Moon => generator.moon_sample_at(direction, footprint_m),
        }
    }
}

/// A quadtree node: a square of `SECTOR_SIDE >> depth` cells of one body.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Node {
    body: Body,
    sector: Sector,
    depth: u32,
    x: u32,
    y: u32,
}

impl Node {
    /// The node of a depth whose ground a point is on.
    fn over(body: Body, point: SurfacePoint, depth: u32) -> Node {
        let side = f64::from(body.grid().side());
        let cells = f64::from(1u32 << depth);
        let [x, y] =
            [point.u, point.v].map(|t| ((t / side).clamp(0.0, 1.0 - 1e-12) * cells) as u32);
        Node {
            body,
            sector: point.sector,
            depth,
            x,
            y,
        }
    }

    fn id(self) -> PatchId {
        let bits = u64::from(self.body.kind == Kind::Moon) << 63
            | (self.sector.index() as u64) << 59
            | u64::from(self.depth) << 52
            | u64::from(self.x) << 26
            | u64::from(self.y);
        PatchId(bits)
    }

    /// Share of a sector side this node spans.
    fn span(self) -> f64 {
        1.0 / f64::from(1u32 << self.depth)
    }

    /// Width on the ground, metres: a sector side is a quarter of a great circle.
    fn side_m(self) -> f64 {
        self.span() * self.body.radius_m() * core::f64::consts::FRAC_PI_2
    }

    fn children(self) -> [Node; 4] {
        let (depth, x, y) = (self.depth + 1, self.x * 2, self.y * 2);
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| Node {
            body: self.body,
            sector: self.sector,
            depth,
            x: x + i,
            y: y + j,
        })
    }

    /// Whether a point of the body lies in the node's square.
    fn holds(self, point: SurfacePoint) -> bool {
        let side = f64::from(self.body.grid().side() >> self.depth);
        let within = |t: f64, n: u32| (f64::from(n) * side..f64::from(n + 1) * side).contains(&t);
        point.sector == self.sector && within(point.u, self.x) && within(point.v, self.y)
    }

    /// The unit direction of a point of the node, `s` and `t` in `0..=1`.
    /// Values outside reach past the node, and past the sector: the projection
    /// stays continuous there, which is all the mesher needs for normals at
    /// the rim. Every body uses the planet's sector grid as its parametrisation.
    fn direction(self, s: f64, t: f64) -> [f64; 3] {
        let grid = self.body.grid();
        let side = f64::from(grid.side()) * self.span();
        let point = SurfacePoint::new(
            self.sector,
            (f64::from(self.x) + s) * side,
            (f64::from(self.y) + t) * side,
        );
        grid.direction(point)
    }
}

/// What stands over the ground, as what grows on it asks.
pub trait Covers {
    /// Whether anything covers a column of a sector, `u` and `v` in blocks,
    /// between two heights in metres over the datum.
    fn covered(&self, sector: Sector, column: [f64; 2], heights: [f64; 2]) -> bool;

    /// Whether anything may within this many blocks of the column: quick to
    /// answer, since most of a world is bare.
    fn about(&self, sector: Sector, column: [f64; 2], blocks: i32) -> bool;
}

pub type Cover<'a> = &'a dyn Covers;

/// A box where what covers the ground is drawn otherwise than it was.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Touched {
    pub sector: Sector,
    /// From where to where, in blocks: along `u`, then along `v`.
    pub columns: [[f64; 2]; 2],
    /// From where to where, metres over the datum.
    pub heights_m: [f64; 2],
}

impl Touched {
    /// The cap of the body it is in: its middle, unit, and its angle.
    fn cap(&self, body: Body) -> (DVec3, f64) {
        let at = |[u, v]: [f64; 2]| {
            DVec3::from(body.grid().direction(SurfacePoint::new(self.sector, u, v)))
        };
        let middle = at(self.columns.map(|[low, high]| (low + high) / 2.0));
        let far = [0, 1].map(|i| [0, 1].map(|j| at([self.columns[0][i], self.columns[1][j]])));
        let angle = (far.into_iter().flatten())
            .map(|corner| corner.distance(middle))
            .fold(0.0, f64::max);
        (middle, angle)
    }
}

/// Ground nothing is built on.
pub struct Bare;

impl Covers for Bare {
    fn covered(&self, _: Sector, _: [f64; 2], _: [f64; 2]) -> bool {
        false
    }

    fn about(&self, _: Sector, _: [f64; 2], _: i32) -> bool {
        false
    }
}

/// What the streamer remembers about a built patch.
struct Built {
    center: DVec3,
    /// Bounding sphere radius of its ground and sea around `center`, metres.
    radius_m: f64,
    /// The plants it was listed with are drawn: none for a patch that never
    /// carried any, which wears its wood's colour.
    planted: Option<Planted>,
    last_used: u64,
    /// The last update it was visited in, split or drawn: the ground drawn
    /// over a point is the deepest node visited by the last update.
    visited: u64,
    /// The height of its ground over the datum at each vertex of its grid,
    /// row by row, metres: what it draws, so a line of sight meets the
    /// ground the eye sees.
    heights: Box<[f32]>,
    /// How closed the wood is at each of them, as its plants keep it.
    dense: Box<[u8]>,
}

/// The plants a built patch is drawn with.
#[derive(Clone, Copy)]
struct Planted {
    /// Whether bushes are among them.
    bushes: bool,
    /// Whether what stands over them, or how they grow, has changed since.
    stale: bool,
}

/// The plants of a patch, as far as they are listed.
struct Planting {
    node: Node,
    /// Its ground at each vertex of its grid, from its origin.
    points: Vec<Vec3>,
    bushes: bool,
    /// Squares listed, of `across` a side.
    tile: u32,
    plants: Vec<PlantRecord>,
}

impl Planting {
    fn new(node: Node, built: &Built, bushes: bool) -> Planting {
        Planting {
            node,
            points: built.points(node),
            bushes,
            tile: 0,
            plants: Vec::new(),
        }
    }

    /// Whether the square a column is in is listed.
    fn listed(&self, column: Column) -> bool {
        let node = self.node;
        let side = node.body.grid().side() >> node.depth;
        let across = tiles(node);
        let [x, y] = [(column.u, node.x), (column.v, node.y)]
            .map(|(at, n)| (u32::from(at) - n * side) / (side / across));
        y * across + x < self.tile
    }

    /// Takes plants off those listed so far, and puts others among them.
    fn regrow(&mut self, gone: &[PlantRecord], come: Vec<PlantRecord>) {
        let moved = |one: &PlantRecord| {
            let same = |plant: &PlantRecord| plant.position == one.position;
            gone.iter().any(same) || come.iter().any(same)
        };
        self.plants.retain(|plant| !moved(plant));
        self.plants.extend(come);
    }

    /// Lists one square more; whether every one is.
    fn step(
        &mut self,
        dense: &[u8],
        sown: &mut super::plants::Sown,
        generator: &Generator,
        flora: &Flora,
        cover: Cover,
    ) -> bool {
        let node = self.node;
        let side = node.body.grid().side() >> node.depth;
        let corner = [node.x, node.y].map(|n| n * side);
        let across = tiles(node);
        let wide = side / across;
        let tile = [self.tile % across, self.tile / across];
        let tile = [0, 1].map(|k| corner[k] + tile[k] * wide);
        let ground = super::plants::Ground {
            sector: node.sector,
            corner,
            side,
            points: &self.points,
            dense,
        };
        let square = (tile, wide);
        let plants =
            super::plants::standing(sown, generator, flora, &ground, square, self.bushes, cover);
        self.plants.extend(plants);
        self.tile += 1;
        self.tile == across * across
    }
}

/// Squares a side a patch's plants are listed by.
fn tiles(node: Node) -> u32 {
    ((node.side_m() / TILE_M).round() as u32)
        .max(1)
        .next_power_of_two()
}

/// The most subdivisions short of the finest whose plants the world stands
/// with, a 64 m patch: those within some 300 m. Farther ones are drawn by
/// their pictures alone, which are taken only once it stands.
const STANDS_AFAR: u32 = 2;

/// Whether a node's plants are the far ones, which come once the world
/// stands.
fn far(node: Node) -> bool {
    node.depth + STANDS_AFAR < node.body.max_depth()
}

impl Built {
    /// What is kept of a patch once its mesh is built.
    fn of(body: Body, mesh: &TerrainMesh) -> Built {
        // The sea counts: over deep water the ground is far below the surface
        // that is actually in view.
        let seen = mesh.vertices.iter().map(|v| v.position);
        let sea = mesh.water.iter().flatten().map(|v| v.position);
        let radius_m = seen
            .chain(sea)
            .map(|position| Vec3::from(position).length())
            .fold(0.0, f32::max);
        let ground = &mesh.vertices[..((G + 1) * (G + 1)) as usize];
        let height = |vertex: &TerrainVertex| {
            let position = mesh.origin + Vec3::from(vertex.position).as_dvec3();
            (position.length() - body.radius_m()) as f32
        };
        Built {
            center: mesh.origin,
            radius_m: f64::from(radius_m),
            planted: None,
            last_used: 0,
            visited: 0,
            heights: ground.iter().map(height).collect(),
            dense: (ground.iter().map(|v| super::plants::dense(v.canopy))).collect(),
        }
    }

    /// Bounding sphere radius of all it draws, its plants too: what a view
    /// culls it by, metres.
    fn seen_m(&self) -> f64 {
        match self.planted {
            Some(_) => self.radius_m + f64::from(gaia::flora::TALLEST) * topology::BLOCK_M,
            None => self.radius_m,
        }
    }

    /// The plants it is drawn with.
    fn held(&self) -> Wanted {
        match self.planted {
            None => Wanted::Nothing,
            Some(Planted { bushes: false, .. }) => Wanted::Trees,
            Some(_) => Wanted::All,
        }
    }

    /// Whether it is drawn with all the plants it is to carry.
    fn holds(&self, wanted: Wanted) -> bool {
        self.held() >= wanted
    }

    /// The ground it draws at each vertex of its grid, from its centre.
    fn points(&self, node: Node) -> Vec<Vec3> {
        let radius_m = node.body.radius_m();
        let point = |(id, &height_m): (usize, &f32)| {
            let [i, j] = [id as i32 % (G + 1), id as i32 / (G + 1)];
            let [s, t] = [i, j].map(|n| f64::from(n) / f64::from(G));
            let up = DVec3::from(node.direction(s, t));
            (up * (radius_m + f64::from(height_m)) - self.center).as_vec3()
        };
        self.heights.iter().enumerate().map(point).collect()
    }

    /// The height of the ground it draws under a point of its node,
    /// metres over the datum: on the triangle that draws it.
    fn ground_m(&self, node: Node, point: SurfacePoint) -> f64 {
        let side = f64::from(node.body.grid().side() >> node.depth);
        let into = |t: f64, n: u32| ((t - f64::from(n) * side) / side * f64::from(G)) as f32;
        let (x, y) = (into(point.u, node.x), into(point.v, node.y));
        super::grass::triangle(x.clamp(0.0, G as f32), y.clamp(0.0, G as f32))
            .into_iter()
            .map(|(id, weight)| f64::from(self.heights[id] * weight))
            .sum()
    }
}

pub struct Terrain {
    body: Body,
    built: HashMap<Node, Built>,
    /// Built patches whose grass has changed: each keeps being drawn until
    /// the one that replaces it is built.
    stale: HashSet<Node>,
    changes: Vec<TerrainChange>,
    frame: u64,
    casters: Vec<PatchId>,
    /// Whether the last update found no ground to build, nor plants to list
    /// that stand near.
    settled: bool,
    /// Whether it found nothing at all to do.
    finished: bool,
    /// Whether the renderer has the meshes plants are drawn with.
    meshed: bool,
    /// The patch whose plants are being listed, of the near ones and of the
    /// [far](far).
    planting: [Option<Planting>; 2],
    sown: super::plants::Sown,
    /// How far plants are drawn, metres; none while no foliage is.
    reach_m: Option<f32>,
    /// The same, as the last update drew it: none with nothing alive.
    carried_m: Option<f32>,
    /// Whether the world has stood once since it was last emptied: the far
    /// plants wait for that.
    stood: bool,
}

impl Terrain {
    pub fn new(body: Body) -> Terrain {
        Terrain {
            body,
            built: HashMap::new(),
            stale: HashSet::new(),
            changes: Vec::new(),
            frame: 0,
            casters: Vec::new(),
            settled: false,
            finished: false,
            meshed: false,
            planting: [None, None],
            sown: super::plants::Sown::default(),
            reach_m: Some(Effects::default().plants_reach_m),
            carried_m: None,
            stood: false,
        }
    }

    pub fn shadow_patches(&self) -> &[PatchId] {
        &self.casters
    }

    /// Forgets everything: the recipe changed.
    pub fn clear(&mut self) {
        for node in self.built.keys() {
            self.changes.push(TerrainChange::Remove(node.id()));
        }
        self.built.clear();
        self.stale.clear();
        self.casters.clear();
        self.planting = [None, None];
        self.sown.forget();
        self.stood = false;
    }

    /// What covers the ground is drawn otherwise in some boxes: every patch
    /// that grows grass there is built again, nothing coming down first, so
    /// there is never a hole; and the plants in the way go, and those no
    /// longer in it come, now, off every patch that carries any there, so
    /// they and what is built change places in one frame.
    pub fn regrow(
        &mut self,
        generator: &Generator,
        flora: Option<&Flora>,
        cover: Cover,
        touched: &[Touched],
    ) {
        if touched.is_empty() {
            return;
        }
        let radius_m = self.body.radius_m();
        // A trunk stands in columns its root is not in.
        let trunk_m = f64::from(gaia::flora::TRUNK_REACH) * topology::BLOCK_M;
        let caps: Vec<_> = (touched.iter())
            .map(|own| (own.cap(self.body), own.heights_m[0]))
            .collect();
        let mut carrying: Vec<Node> = Vec::new();
        for (node, built) in &self.built {
            let up = built.center.normalize();
            let near = |(middle, angle): (DVec3, f64), more_m: f64| {
                let reach = angle + (built.radius_m + more_m) / radius_m;
                up.dot(middle) >= reach.min(core::f64::consts::PI).cos()
            };
            if !caps.iter().any(|&(cap, _)| near(cap, trunk_m)) {
                continue;
            }
            // Nothing built higher than a tuft is over the ground meets one.
            let highest = || built.heights.iter().copied().fold(f32::MIN, f32::max);
            if grows(*node) && caps.iter().any(|&(cap, _)| near(cap, 0.0)) {
                let tufts_m = f64::from(highest()) + super::grass::TUFT_M;
                if (caps.iter()).any(|&(cap, low_m)| near(cap, 0.0) && low_m <= tufts_m) {
                    self.stale.insert(*node);
                }
            }
            let listing =
                |begun: &Option<Planting>| begun.as_ref().is_some_and(|b| b.node == *node);
            if built.planted.is_some() || self.planting.iter().any(listing) {
                carrying.push(*node);
            }
        }
        let Some(flora) = flora.filter(|_| !carrying.is_empty()) else {
            return;
        };
        let bushes = carrying.iter().any(|node| {
            let begun = self.planting.iter().flatten().find(|b| b.node == *node);
            begun.is_some_and(|begun| begun.bushes) || self.built[node].held() == Wanted::All
        });
        let plants =
            super::plants::touched(&mut self.sown, generator, flora, touched, bushes, cover);
        for node in carrying {
            let side = node.body.grid().side() >> node.depth;
            let on = |plant: &Stand| {
                let root = plant.root();
                root.sector == node.sector
                    && [root.u, root.v].map(|n| u32::from(n) / side) == [node.x, node.y]
            };
            let rooted: Vec<_> = plants.iter().filter(|(plant, _)| on(plant)).collect();
            if rooted.is_empty() {
                continue;
            }
            let built = &self.built[&node];
            let points = built.points(node);
            let ground = super::plants::Ground {
                sector: node.sector,
                corner: [node.x, node.y].map(|n| n * side),
                side,
                points: &points,
                dense: &built.dense,
            };
            // Those that grow now, or do not, of the ones a list is to have.
            let now = |grows: bool, listed: &dyn Fn(&Stand) -> bool| -> Vec<PlantRecord> {
                (rooted.iter())
                    .filter(|(plant, now)| *now == grows && listed(plant))
                    .map(|(plant, _)| ground.record(generator, plant))
                    .collect()
            };
            if let Some(planted) = built.planted {
                let listed = |plant: &Stand| planted.bushes || plant.is_tree();
                let (gone, come) = (now(false, &listed), now(true, &listed));
                let id = node.id();
                self.changes.push(TerrainChange::Regrow { id, gone, come });
            }
            let begun = self.planting.iter_mut().flatten();
            for begun in begun.filter(|begun| begun.node == node) {
                let listed =
                    |plant: &Stand| (begun.bushes || plant.is_tree()) && begun.listed(plant.root());
                let (gone, come) = (now(false, &listed), now(true, &listed));
                begun.regrow(&gone, come);
            }
        }
    }

    /// Whether the last update found nothing at all to do.
    #[cfg(test)]
    pub(crate) fn finished(&self) -> bool {
        self.finished
    }

    /// Whether a patch is to have a plant rooted in a column among those it
    /// carries: a tree, or a bush.
    #[cfg(test)]
    pub(crate) fn carries(&self, id: PatchId, root: Column, tree: bool) -> bool {
        let node = (self.built.keys()).find(|node| node.id() == id);
        let Some(node) = node.filter(|node| node.sector == root.sector) else {
            return false;
        };
        let over = Node::over(self.body, SurfacePoint::center_of(root), node.depth);
        let held = self.built[node].held();
        over == *node && (held == Wanted::All || tree && held == Wanted::Trees)
    }

    /// How far plants are drawn, metres, or `None` for none drawn: a patch
    /// carries its plants only where some of them would be drawn.
    pub fn set_reach(&mut self, reach_m: Option<f32>) {
        self.reach_m = reach_m;
    }

    /// How far off every patch drawn carries its trees, and its bushes,
    /// metres: past it some do not, so a renderer lets them go before.
    pub fn carries_m(&self) -> [f32; 2] {
        let [trees_m, bushes_m] =
            [PLANTS_AFAR, BUSHES_AFAR].map(|afar| nearest_m(self.body, afar + 1) as f32);
        [trees_m, bushes_m.min(BUSHES_M)]
    }

    /// What grows on the body changed: every patch is built again, and its
    /// plants listed again. Nothing comes down first, so there is never a
    /// hole.
    pub fn replant(&mut self) {
        self.stale.extend(self.built.keys().copied());
        for planted in self.built.values_mut().filter_map(|b| b.planted.as_mut()) {
            planted.stale = true;
        }
        self.planting = [None, None];
        self.sown.forget();
    }

    /// Mesh uploads and removals since the last call, in order.
    pub fn drain_changes(&mut self) -> Vec<TerrainChange> {
        core::mem::take(&mut self.changes)
    }

    /// Picks the patches to draw from each eye, the view's first, building
    /// missing ones within what is left of `budget`, and taking from it what
    /// it builds. Every camera is relative to the body's centre; `aspect` is
    /// width over height. One list an eye.
    pub fn update(
        &mut self,
        generator: &Generator,
        flora: Option<&Flora>,
        cover: Cover,
        eyes: &[Viewpoint],
        aspect: f32,
        budget: &mut Budget,
    ) -> Vec<Vec<PatchId>> {
        self.select(generator, flora, cover, eyes, aspect, budget)
    }

    /// Like [`Terrain::update`], but builds until nothing is missing. For
    /// headless renders, where the first frame is the only frame.
    pub fn settle(
        &mut self,
        generator: &Generator,
        flora: Option<&Flora>,
        cover: Cover,
        eyes: &[Viewpoint],
        aspect: f32,
    ) -> Vec<Vec<PatchId>> {
        loop {
            let mut everything = Budget {
                builds: usize::MAX,
                regrows: usize::MAX,
                tiles: usize::MAX,
                timer: None,
            };
            let patches = self.select(generator, flora, cover, eyes, aspect, &mut everything);
            if self.finished {
                return patches;
            }
        }
    }

    /// Whether the last update found nothing to build but plants far off:
    /// what is drawn is the view at the detail it is meant to have, its
    /// farthest woods still the colour of their ground. A step, a leap or a
    /// new recipe unsettle it until the streamer catches up.
    pub fn settled(&self) -> bool {
        self.settled
    }

    fn select(
        &mut self,
        generator: &Generator,
        flora: Option<&Flora>,
        cover: Cover,
        eyes: &[Viewpoint],
        aspect: f32,
        budget: &mut Budget,
    ) -> Vec<Vec<PatchId>> {
        self.frame += 1;
        self.casters.clear();
        let mut draw: Vec<Vec<PatchId>> = eyes.iter().map(|_| Vec::new()).collect();
        // How near a node is: to the nearest eye, each as far as its
        // coarseness makes it.
        let nearness = |center: DVec3| {
            eyes.iter()
                .map(|eye| (center - eye.camera.position).length() * eye.coarseness)
                .fold(f64::INFINITY, f64::min)
        };
        let mut missing: Vec<(f64, Node)> = Vec::new();
        let mut regrown: Vec<(f64, Node)> = Vec::new();
        let mut unplanted: Vec<(f64, Node, bool)> = Vec::new();
        let reach_m = self.reach_m.filter(|_| flora.is_some());
        let wants = |node: Node, built: &Built| {
            wanted(node, nearness(built.center) - built.radius_m, reach_m)
        };
        if reach_m != self.carried_m {
            self.carried_m = reach_m;
            self.sown.keep(reach_m.unwrap_or_default());
            for (&node, built) in &mut self.built {
                if wants(node, built) == Wanted::Nothing && built.planted.take().is_some() {
                    self.changes.push(TerrainChange::Grow(node.id(), None));
                }
            }
        }

        let body = self.body;
        let mut stack: Vec<Node> = Sector::ALL
            .into_iter()
            .map(|sector| Node {
                body,
                sector,
                depth: 0,
                x: 0,
                y: 0,
            })
            .collect();
        while let Some(node) = stack.pop() {
            let Some(built) = self.built.get_mut(&node) else {
                // Only roots get here unbuilt: children are visited once ready.
                missing.push((0.0, node));
                continue;
            };
            built.last_used = self.frame;
            built.visited = self.frame;
            let (center, seen_m) = (built.center, built.seen_m());
            let own = wants(node, built);
            let (held, waits) = (built.held(), !built.holds(own));

            let distance = nearness(center);
            if self.stale.contains(&node) {
                regrown.push((distance, node));
            }
            // A patch gives way to those that take its place only once they
            // carry the plants it is drawn with, whichever is the finer.
            let near = distance < node.side_m() * SPLIT_DISTANCE;
            if node.depth < body.max_depth() && (near || waits) {
                let children = node.children();
                let mut ready = true;
                let mut wait: Vec<(Node, bool)> = Vec::new();
                for child in children {
                    let own = self.built.get(&child).map(|built| wants(child, built));
                    let clothed = own.is_some_and(|own| self.clothed(child, own.min(held)));
                    match self.built.get_mut(&child) {
                        Some(built) => {
                            // Siblings of a drawn node must not age out under it.
                            if near {
                                built.last_used = self.frame;
                            }
                            if !clothed {
                                wait.push((child, own == Some(Wanted::All)));
                            }
                        }
                        None => {
                            ready = false;
                            if near {
                                missing.push((distance, child));
                            }
                        }
                    }
                }
                let split = ready && wait.is_empty();
                if near && !split {
                    unplanted.extend(wait.into_iter().map(|(child, all)| (distance, child, all)));
                }
                if split {
                    if !near {
                        unplanted.push((distance, node, own == Wanted::All));
                    }
                    stack.extend(children);
                    continue;
                }
            }
            let stale = |planted: Planted| planted.stale && own != Wanted::Nothing;
            if waits || self.built[&node].planted.is_some_and(stale) {
                unplanted.push((distance, node, own == Wanted::All));
            }
            for (eye, drawn) in eyes.iter().zip(&mut draw) {
                if visible(body, &eye.camera, aspect, center, seen_m) {
                    drawn.push(node.id());
                }
            }
        }

        let ground = missing.is_empty() && regrown.is_empty();
        self.finished = ground && unplanted.is_empty();
        self.settled = ground && unplanted.iter().all(|&(_, node, _)| far(node));
        self.stood |= self.settled;
        // Near before far for grass, then coarse before fine, near before
        // far, for ground: the picture sharpens evenly.
        regrown.sort_by(|a, b| a.0.total_cmp(&b.0));
        let regrows = budget.regrows.min(budget.builds);
        missing.sort_by(|a, b| (a.1.depth, a.0).partial_cmp(&(b.1.depth, b.0)).unwrap());
        let regrow = regrown.into_iter().take(regrows);
        let fill = missing.into_iter().take(budget.builds - regrow.len());
        budget.regrows -= regrow.len();
        budget.builds -= regrow.len() + fill.len();
        for (_, node) in regrow.chain(fill) {
            let samples = samples(generator, node);
            let mesh = build(generator, flora, node, &samples, cover);
            let planted = self.built.get(&node).and_then(|built| built.planted);
            let built = Built {
                planted,
                last_used: self.frame,
                ..Built::of(body, &mesh)
            };
            self.built.insert(node, built);
            self.stale.remove(&node);
            self.changes.push(TerrainChange::Add(node.id(), mesh));
        }
        if let Some(flora) = flora {
            let listing_ms = match (self.stood, ground) {
                (true, _) => LISTING_MS,
                (false, ground) => OPENING_MS[usize::from(ground)],
            };
            self.list(generator, flora, cover, unplanted, budget, listing_ms);
        }
        // The sun's shadows are the view's own.
        if let Some(eye) = eyes.first() {
            self.select_shadow_lod(eye.camera.position);
        }
        self.evict();
        draw
    }

    /// Whether the plants of a node's ground are there to be drawn: its own,
    /// or, where it was never drawn itself, those of the finer that cover it.
    fn clothed(&self, node: Node, wanted: Wanted) -> bool {
        self.built.get(&node).is_some_and(|built| {
            built.holds(wanted)
                || node.depth < self.body.max_depth()
                    && (node.children().into_iter()).all(|child| self.clothed(child, wanted))
        })
    }

    /// Lists the plants of the patches that wait for theirs, a square at a
    /// time: the near before the far, the nearest first, but one begun
    /// before the rest of its own.
    fn list(
        &mut self,
        generator: &Generator,
        flora: &Flora,
        cover: Cover,
        mut waiting: Vec<(f64, Node, bool)>,
        budget: &mut Budget,
        listing_ms: f64,
    ) {
        if !self.stood {
            waiting.retain(|&(_, node, _)| !far(node));
        }
        for begun in &mut self.planting {
            begun.take_if(|begun| !waiting.iter().any(|&(_, node, _)| node == begun.node));
        }
        let begun = |planting: &[Option<Planting>; 2], node: Node| {
            let own = &planting[usize::from(far(node))];
            own.as_ref().is_some_and(|own| own.node == node)
        };
        waiting.sort_by(|&(a_m, a, _), &(b_m, b, _)| {
            let rank = |node| (far(node), !begun(&self.planting, node));
            rank(a).cmp(&rank(b)).then(a_m.total_cmp(&b_m))
        });
        let ends = (budget.timer).map(|now| (now, now() + listing_ms));
        let spent = |tiles: usize| match ends {
            Some((now, end)) => now() >= end,
            None => tiles == 0,
        };
        for (_, node, bushes) in waiting {
            if spent(budget.tiles) {
                return;
            }
            let slot = usize::from(far(node));
            let built = &self.built[&node];
            let mut planting =
                (self.planting[slot].take()).unwrap_or_else(|| Planting::new(node, built, bushes));
            let mut whole = false;
            while !whole && !spent(budget.tiles) {
                whole = planting.step(&built.dense, &mut self.sown, generator, flora, cover);
                budget.tiles = budget.tiles.saturating_sub(1);
            }
            if !whole {
                self.planting[slot] = Some(planting);
                return;
            }
            if !self.meshed {
                self.meshed = true;
                let meshes = gaia::flora::meshes();
                self.changes.push(TerrainChange::Plants(meshes.into()));
            }
            let Planting {
                bushes, mut plants, ..
            } = planting;
            let built = self.built.get_mut(&node).expect("a patch waits built");
            super::plants::beside(&mut plants, built.radius_m as f32);
            built.planted = Some(Planted {
                bushes,
                stale: false,
            });
            let change = TerrainChange::Grow(node.id(), Some(plants));
            self.changes.push(change);
        }
    }

    /// Shadows reuse built ancestors, never schedule extra generation. Nearby
    /// contacts keep metre detail; distant terrain casts from a coarser mesh.
    fn select_shadow_lod(&mut self, eye: DVec3) {
        let mut stack: Vec<_> = Sector::ALL
            .into_iter()
            .map(|sector| Node {
                body: self.body,
                sector,
                depth: 0,
                x: 0,
                y: 0,
            })
            .collect();
        while let Some(node) = stack.pop() {
            let Some(built) = self.built.get(&node) else {
                continue;
            };
            let distance = (built.center - eye).length() - built.radius_m;
            let target = if distance < 250.0 {
                0.0
            } else if distance < f64::from(BUSHES_M) {
                // The coarsest that carry bushes, as far as any is drawn.
                4.0
            } else {
                16.0
            };
            let children = node.children();
            // Where it lacks plants those that stand in for it have theirs;
            // and it gives way to them only once they carry those it casts,
            // as the view has it, or a wood would blink between its light
            // and its shade.
            let waits = !built.holds(wanted(node, distance, self.carried_m));
            let held = built.held();
            let clothed = |child: Node| {
                self.built.get(&child).is_some_and(|built| {
                    let away_m = (built.center - eye).length() - built.radius_m;
                    self.clothed(child, wanted(child, away_m, self.carried_m).min(held))
                })
            };
            if node.depth < self.body.max_depth()
                && (waits || node.side_m() / f64::from(PATCH_GRID) > target)
                && children.into_iter().all(clothed)
            {
                stack.extend(children);
            } else {
                // Ground coarser than a shadow texel cannot be in a shadow map
                // at all: one of its triangles spans hundreds of texels and its
                // depth varies across a single one by more than any bias can
                // lift, so every one of them fails its own depth test and turns
                // black. Nothing is lost by leaving it out, because ground seen
                // from that far is lit by the angle of the sun, which is what
                // lights a body from space anyway. The trees that stand on it
                // cast still.
                if coarse(node) && built.planted.is_none() {
                    continue;
                }
                self.casters.push(node.id());
                self.built
                    .get_mut(&node)
                    .expect("selected built node")
                    .last_used = self.frame;
            }
        }
    }

    /// The node whose ground the last update drew over a point, and what it
    /// keeps: the deepest one it visited there. None where it drew nothing.
    fn drawn_over(&self, point: SurfacePoint) -> Option<(Node, &Built)> {
        let at = |depth: u32| Node::over(self.body, point, depth);
        let visited = |node: Node| {
            let built = self.built.get(&node)?;
            (built.visited == self.frame).then_some((node, built))
        };
        let mut drawn = visited(at(0))?;
        for depth in 1..=self.body.max_depth() {
            match visited(at(depth)) {
                Some(deeper) => drawn = deeper,
                None => break,
            }
        }
        Some(drawn)
    }

    /// How far a line from a point along a direction, unit, both from the
    /// body's centre, runs before it goes into the ground the last update
    /// drew, metres, within `reach_m`: none where it meets none, or where
    /// nothing is drawn. It steps at half the spacing of the ground drawn
    /// where it passes, then halves in, and samples no generator: the
    /// ground it meets is the one the eye sees, kept when each patch was
    /// built.
    pub fn ground_run_m(&self, from: DVec3, toward: DVec3, reach_m: f64) -> Option<f64> {
        let grid = self.body.grid();
        let radius_m = self.body.radius_m();
        let mut drawn: Option<(Node, &Built)> = None;
        // How far under the ground drawn a point of the line is, metres,
        // and the spacing of that ground: the node over the last point is
        // kept while it holds the next.
        let mut under = |away_m: f64| {
            let at = from + toward * away_m;
            let length = at.length();
            let point = grid.surface_point((at / length).to_array());
            if !drawn.is_some_and(|(node, _)| node.holds(point)) {
                drawn = self.drawn_over(point);
            }
            let (node, built) = drawn?;
            let spacing_m = node.side_m() / f64::from(G);
            Some((built.ground_m(node, point) - (length - radius_m), spacing_m))
        };
        let (_, mut spacing_m) = under(0.0)?;
        let mut over_m = 0.0;
        while over_m < reach_m {
            let away_m = (over_m + spacing_m / 2.0).min(reach_m);
            let (depth_m, spacing) = under(away_m)?;
            if depth_m > 0.0 {
                let mut under_m = away_m;
                for _ in 0..HALVINGS {
                    let middle_m = (over_m + under_m) / 2.0;
                    match under(middle_m)?.0 > 0.0 {
                        true => under_m = middle_m,
                        false => over_m = middle_m,
                    }
                }
                return Some(under_m);
            }
            (over_m, spacing_m) = (away_m, spacing);
        }
        None
    }

    /// The spacing of the finest mesh built so far over a direction from the
    /// body's centre: the footprint the ground is *drawn* with there. Collision
    /// uses the full terrain, and a coarse mesh can sit well above it (small
    /// craters are faded out of it), so whatever must stay above what is on
    /// screen, the camera and a flyer, asks for the ground at this footprint.
    pub fn drawn_footprint_m(&self, direction: DVec3) -> f64 {
        let grid = self.body.grid();
        let point = grid.surface_point(direction.to_array());
        let side = f64::from(grid.side());
        let (s, t) = (
            (point.u / side).clamp(0.0, 1.0 - 1e-12),
            (point.v / side).clamp(0.0, 1.0 - 1e-12),
        );
        let mut finest = Node {
            body: self.body,
            sector: point.sector,
            depth: 0,
            x: 0,
            y: 0,
        };
        for depth in 1..=self.body.max_depth() {
            let cells = f64::from(1u32 << depth);
            let node = Node {
                body: self.body,
                sector: point.sector,
                depth,
                x: (s * cells) as u32,
                y: (t * cells) as u32,
            };
            if !self.built.contains_key(&node) {
                break;
            }
            finest = node;
        }
        finest.side_m() / f64::from(G)
    }

    /// Drops the patches unused for the longest while the cache is over size.
    fn evict(&mut self) {
        if self.built.len() <= CACHE_PATCHES {
            return;
        }
        let mut idle: Vec<(u64, Node)> = self
            .built
            .iter()
            .filter(|(_, built)| built.last_used < self.frame)
            .map(|(node, built)| (built.last_used, *node))
            .collect();
        idle.sort_by_key(|(last_used, node)| (*last_used, core::cmp::Reverse(node.depth)));
        let excess = self.built.len() - CACHE_PATCHES;
        for (_, node) in idle.into_iter().take(excess) {
            self.built.remove(&node);
            self.stale.remove(&node);
            self.changes.push(TerrainChange::Remove(node.id()));
        }
    }
}

/// Inside the view frustum and not behind the body's own horizon.
fn visible(body: Body, camera: &Camera, aspect: f32, center: DVec3, radius_m: f64) -> bool {
    // Horizon: compare angles at the body's centre. Ground never sits below
    // the deepest floor, so a sphere at that depth is the occluder.
    let eye = camera.position.length();
    let reach = center.length() + radius_m;
    let angle = (camera.position / eye)
        .dot(center.normalize())
        .clamp(-1.0, 1.0)
        .acos();
    let occluder = body.radius_m() - body.deepest_m();
    let horizon = (occluder / eye).min(1.0).acos() + (occluder / reach).min(1.0).acos();
    if angle - radius_m / body.radius_m() > horizon {
        return false;
    }

    // Frustum: four side planes through the eye, in camera space.
    let p = camera.rotation.inverse() * (center - camera.position);
    let half_y = f64::from(camera.fov_y / 2.0);
    let half_x = (half_y.tan() * f64::from(aspect)).atan();
    let outside = |lateral: f64, half: f64| {
        // Signed distance to the plane tilted `half` from the view axis.
        lateral.abs() * half.cos() + p.z * half.sin() > radius_m
    };
    !(outside(p.x, half_x) || outside(p.y, half_y))
}

/// Whether a node carries tufts: on a body that grows them, at a depth
/// that holds any.
fn grows(node: Node) -> bool {
    let side = node.body.grid().side() >> node.depth;
    node.body.kind == Kind::Planet && super::grass::grows(side)
}

/// Whether a node's ground is too coarse to be in a shadow map.
fn coarse(node: Node) -> bool {
    node.side_m() / f64::from(PATCH_GRID) > scene::SHADOW_CASTER_CELL_M
}

/// The most subdivisions short of the finest a patch still carries the
/// trees rooted in it, a 2 km patch, and its bushes, a 128 m one: coarser
/// ones are drawn only from past where either is.
const PLANTS_AFAR: u32 = 7;
const BUSHES_AFAR: u32 = 3;
/// How far off a bush is drawn at most, metres: a few pixels.
const BUSHES_M: f32 = 400.0;
/// A patch is given its plants before any of them is near enough to be
/// drawn: from this many times as far.
const AHEAD: f64 = 1.15;
/// How far a patch's farthest corner stands from its middle, of its side:
/// at a sector's middle, where its patches are the widest.
const HALF_DIAGONAL: f64 = 0.82;

/// How far a viewer may have plants drawn, metres: never short of the
/// trunks that stop a body, kept a few finest patches about it, and never
/// past the coarsest patches that carry plants.
pub const PLANTS_M: [f32; 2] = [100.0, 4100.0];

/// How near an eye the ground of a patch `afar` depths short of the finest
/// is drawn at all, metres: nearer, those finer stand in its place.
fn nearest_m(body: Body, afar: u32) -> f64 {
    let finest_m =
        body.radius_m() * core::f64::consts::FRAC_PI_2 / f64::from(1u32 << body.max_depth());
    finest_m * f64::from(1u32 << afar) * (SPLIT_DISTANCE - HALF_DIAGONAL)
}

/// The plants a patch is to carry.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Wanted {
    Nothing,
    Trees,
    /// Its bushes too.
    All,
}

/// What a node is to carry of the plants rooted in it where they are drawn
/// as far as `reach_m`, its nearest ground `away_m` from an eye.
fn wanted(node: Node, away_m: f64, reach_m: Option<f32>) -> Wanted {
    let Some(reach_m) = reach_m.filter(|_| node.body.has_plants()) else {
        return Wanted::Nothing;
    };
    let afar = node.body.max_depth() - node.depth;
    let within = |m: f32| away_m < f64::from(m) * AHEAD;
    match () {
        _ if afar <= BUSHES_AFAR && within(reach_m.min(BUSHES_M)) => Wanted::All,
        _ if afar <= PLANTS_AFAR && within(reach_m) => Wanted::Trees,
        _ => Wanted::Nothing,
    }
}

/// The ground of a node at its grid of samples, row by row, each with
/// where it stands from the body's centre: one ring past the rim, so rim
/// normals match the neighbours'.
fn samples(generator: &Generator, node: Node) -> Vec<(DVec3, Sample)> {
    let body = node.body;
    let spacing_m = node.side_m() / f64::from(G);
    let stride = (G + 3) as usize;
    let mut samples = Vec::with_capacity(stride * stride);
    for j in -1..=G + 1 {
        for i in -1..=G + 1 {
            let direction =
                node.direction(f64::from(i) / f64::from(G), f64::from(j) / f64::from(G));
            let sample = body.sample(generator, direction, spacing_m);
            samples.push((
                DVec3::from(direction) * (body.radius_m() + sample.height_m),
                sample,
            ));
        }
    }
    samples
}

/// Meshes one node.
fn build(
    generator: &Generator,
    flora: Option<&Flora>,
    node: Node,
    samples: &[(DVec3, Sample)],
    cover: Cover,
) -> TerrainMesh {
    let body = node.body;
    let radius = body.radius_m();
    let stride = (G + 3) as usize;
    let spacing_m = node.side_m() / f64::from(G);
    let at = |i: i32, j: i32| &samples[(j + 1) as usize * stride + (i + 1) as usize];

    let origin = middle(samples);
    let mut vertices = vertices(generator, flora, node, samples);

    // The square of the sector the patch spans, in blocks.
    let side = body.grid().side() >> node.depth;
    let corner = [node.x, node.y].map(|n| n * side);

    // Skirts hide the cracks between neighbours of different depth.
    let drop_m = spacing_m * 2.0;
    let runs = [
        (0..=G).map(|k| (k, 0)).collect::<Vec<_>>(),
        (0..=G).map(|k| (k, G)).collect(),
        (0..=G).map(|k| (0, k)).collect(),
        (0..=G).map(|k| (G, k)).collect(),
    ];
    for &(i, j) in runs.iter().flatten() {
        let mut vertex = vertices[(j * (G + 1) + i) as usize];
        let down = -(at(i, j).0.normalize() * drop_m).as_vec3();
        vertex.position = (Vec3::from(vertex.position) + down).to_array();
        vertices.push(vertex);
    }

    // The sea over this patch: the same grid flattened to sea level. The ring
    // counts too, so a neighbour's shoreline never leaves a gap at the rim.
    let wet = body.has_sea() && samples.iter().any(|(_, sample)| sample.height_m < 0.0);
    let water = wet.then(|| {
        let sea = |(i, j): (i32, i32)| {
            let (position, sample) = at(i, j);
            WaterVertex {
                position: (position.normalize() * radius - origin)
                    .as_vec3()
                    .to_array(),
                depth_m: -sample.height_m as f32,
            }
        };
        // The sea is see-through, so a lowered skirt would show through the
        // neighbour's surface. The sphere is smooth enough to need none: the
        // skirt run collapses onto the rim.
        let grid = (0..=G).flat_map(|j| (0..=G).map(move |i| (i, j)));
        grid.chain(runs.iter().flatten().copied())
            .map(sea)
            .collect()
    });
    let grass = if grows(node) {
        let beds = flora.map_or_else(Beds::default, |flora| {
            flora.beds(generator, node.sector, corner, side)
        });
        super::grass::build(
            super::grass::Patch {
                seed: generator.recipe().seed,
                sector: node.sector.index() as u32,
                cell: [node.x, node.y],
                depth: node.depth,
                sector_side: body.grid().side(),
            },
            origin,
            &vertices,
            samples,
            &|column, heights| cover.covered(node.sector, column, heights),
            &beds,
        )
    } else {
        Vec::new()
    };
    TerrainMesh {
        grass,
        coarse: coarse(node),
        origin,
        vertices,
        // A heightfield patch is a regular grid, so it shares one index buffer
        // with every other patch and carries none of its own.
        indices: Vec::new(),
        water,
    }
}

/// Where a node's samples have their middle, from the body's centre: what
/// everything a patch draws is placed from.
fn middle(samples: &[(DVec3, Sample)]) -> DVec3 {
    let stride = (G + 3) as usize;
    samples[(G / 2 + 1) as usize * stride + (G / 2 + 1) as usize].0
}

/// The ground of a node at its grid, row by row, without its skirts.
fn vertices(
    generator: &Generator,
    flora: Option<&Flora>,
    node: Node,
    samples: &[(DVec3, Sample)],
) -> Vec<TerrainVertex> {
    let stride = (G + 3) as usize;
    let at = |i: i32, j: i32| &samples[(j + 1) as usize * stride + (i + 1) as usize];
    let origin = middle(samples);
    // Past the plants drawn, a patch wears the wood's colour where they
    // would stand, so a forest stays one past them.
    let canopy = flora.filter(|_| node.body.has_plants()).map(|flora| {
        let direction = |[i, j]: [u32; 2]| at(i as i32, j as i32).0.normalize().to_array();
        flora.canopy(generator, node.side_m(), G as u32, direction)
    });
    let mut vertices = Vec::with_capacity(PATCH_VERTICES as usize);
    for j in 0..=G {
        for i in 0..=G {
            let (position, sample) = *at(i, j);
            let along_u = at(i + 1, j).0 - at(i - 1, j).0;
            let along_v = at(i, j + 1).0 - at(i, j - 1).0;
            let normal = along_u.cross(along_v).normalize();
            // A vertex under the shore wears the cover of the highest land
            // beside it, so no beach bleeds uphill across a coarse triangle.
            let cover = if shore(sample) {
                let around = (-1..=1).flat_map(|dj| (-1..=1).map(move |di| (di, dj)));
                around
                    .map(|(di, dj)| at(i + di, j + dj).1)
                    .filter(|beside| !shore(*beside))
                    .max_by(|a, b| a.height_m.total_cmp(&b.height_m))
                    .unwrap_or(sample)
            } else {
                sample
            };
            let canopy = canopy
                .as_ref()
                .map_or(0.0, |canopy| canopy.at([i as u32, j as u32], sample));
            vertices.push(TerrainVertex {
                position: (position - origin).as_vec3().to_array(),
                normal: normal.as_vec3().to_array(),
                color: color(cover),
                canopy: canopy as f32,
            });
        }
    }
    vertices
}

/// Ground the renderer paints by height over the sea, never by vertex.
fn shore(sample: Sample) -> bool {
    matches!(
        sample.material,
        Material::Sand | Material::Seabed | Material::Water
    )
}

/// Albedo and gloss of the ground cover. Rock on slopes and the shore (sand,
/// sea floor) are the renderer's job: it sees the slope and the height per
/// pixel, the same at every LOD. A shore color here only shows where no land
/// is near, under the renderer's own.
fn color(sample: Sample) -> [u8; 4] {
    match sample.material {
        Material::Snow => [236, 238, 240, 70],
        Material::Sand => [206, 192, 150, 8],
        Material::Grass => [104, 138, 70, 0],
        // A shade off the meadow: open ground that waits for its trees, no tufts.
        Material::Forest => [92, 128, 66, 0],
        Material::Rock => [118, 112, 106, 12],
        // v1 calls everything under the sea water; it is sea floor all the same.
        Material::Seabed | Material::Water => [112, 116, 98, 0],
        Material::Regolith => [112, 110, 105, 0],
        // Worked earth under a volume: bare, a little warmer than rock.
        Material::Plot => [128, 112, 90, 0],
    }
}

#[cfg(test)]
mod tests {
    use topology::Column;
    use worldgen::Recipe;

    use super::*;

    /// How far over the ground drawn at its foot a plant's lowest point may
    /// stand, metres: a hair, never a gap.
    const HAIR_M: f32 = 0.02;

    struct Planet {
        generator: Generator,
        flora: Flora,
        body: Body,
    }

    impl Planet {
        fn new(seed: u64) -> Planet {
            let generator = Generator::new(Recipe::new(seed)).unwrap();
            let flora = Flora::grow(&generator);
            let body = Body::new(Kind::Planet, generator.sphere());
            Planet {
                generator,
                flora,
                body,
            }
        }

        /// The node of a depth that holds a column.
        fn node(&self, column: Column, depth: u32) -> Node {
            let side = self.body.grid().side() >> depth;
            Node {
                body: self.body,
                sector: column.sector,
                depth,
                x: u32::from(column.u) / side,
                y: u32::from(column.v) / side,
            }
        }

        /// A patch, and the plants it carries.
        fn grown(&self, node: Node) -> (TerrainMesh, Vec<PlantRecord>) {
            let samples = samples(&self.generator, node);
            let flora = Some(&self.flora);
            let mesh = build(&self.generator, flora, node, &samples, &Bare);
            let built = Built::of(node.body, &mesh);
            let bushes = node.depth + BUSHES_AFAR >= node.body.max_depth();
            let mut planting = Planting::new(node, &built, bushes);
            let sown = &mut crate::plants::Sown::default();
            while !planting.step(&built.dense, sown, &self.generator, &self.flora, &Bare) {}
            (mesh, planting.plants)
        }

        /// Where the default place's wood is, the ground under it, metres
        /// from the body's centre, and the way north of it, all but.
        fn wood(&self) -> (Column, DVec3, f64, DVec3) {
            let grid = self.body.grid();
            let wood = topology::place(grid, "0-9AR0000").unwrap().column;
            let up = DVec3::from(grid.column_direction(wood));
            let sample = self.body.sample(&self.generator, up.to_array(), 1.0);
            let ground_m = self.body.radius_m() + sample.height_m;
            (wood, up, ground_m, up.any_orthonormal_vector())
        }

        /// The ground a patch draws under a point, metres from the body's
        /// centre, and its normal there.
        fn ground(&self, node: Node, mesh: &TerrainMesh, at: Vec3) -> (f64, Vec3) {
            let grid = self.body.grid();
            let side = grid.side() >> node.depth;
            let point = grid.surface_point((mesh.origin + at.as_dvec3()).normalize().to_array());
            let samples = [(point.u, node.x), (point.v, node.y)]
                .map(|(t, n)| ((t - f64::from(n * side)) / f64::from(side) * f64::from(G)) as f32);
            let (ground, normal) = super::super::grass::surface(
                &mesh.vertices,
                samples[0].clamp(0.0, G as f32),
                samples[1].clamp(0.0, G as f32),
            );
            ((mesh.origin + ground.as_dvec3()).length(), normal)
        }
    }

    /// The corners of a plant's mesh, metres about its foot.
    fn corners(mesh: &scene::PlantMesh) -> impl Iterator<Item = (Vec3, bool)> + '_ {
        let unit = |n: i16| f32::from(n) / f32::from(i16::MAX) * scene::PLANT_SPAN_M;
        (mesh.vertices.iter()).map(move |v| (Vec3::from(v.position.map(unit)), v.stroke[1] > 0))
    }

    /// Where a point of its mesh is drawn, from its patch's origin.
    fn drawn_at(plant: &PlantRecord, up: Vec3, at: Vec3) -> Vec3 {
        let [x, y, z, _] = plant.forward.map(|n| f32::from(n) / f32::from(i16::MAX));
        let x = Vec3::new(x, y, z).normalize();
        let turned = x * at.x + up * at.y + x.cross(up) * at.z;
        Vec3::from(plant.position) + turned * plant.scale
    }

    fn looking(position: DVec3, forward: DVec3, fov_y: f32) -> Viewpoint {
        let up = position.normalize();
        let back = -forward.normalize();
        let right = up.cross(back).normalize_or(up.any_orthonormal_vector());
        let rotation =
            glam::DQuat::from_mat3(&glam::DMat3::from_cols(right, back.cross(right), back));
        Viewpoint {
            camera: Camera {
                position,
                rotation,
                fov_y,
                near: 0.1,
            },
            coarseness: 1.0,
        }
    }

    /// Patches carry plants only while they are drawn: none come while the
    /// reach says none, those carried go as it stops or life does, and with
    /// them goes the bigger ball a view culls a patch by.
    #[test]
    fn a_wood_carries_plants_only_while_they_are_drawn() {
        let planet = Planet::new(1);
        let (_, up, ground_m, north) = planet.wood();
        let eyes = [looking(up * (ground_m + 1.7), north, 1.0)];
        let reach = Some(Effects::light().plants_reach_m);
        let mut terrain = Terrain::new(planet.body);
        let mut carried: HashMap<PatchId, usize> = HashMap::new();
        for (flora, reach, grows) in [
            (Some(&planet.flora), None, false),
            (Some(&planet.flora), reach, true),
            (None, reach, false),
            (Some(&planet.flora), reach, true),
            (Some(&planet.flora), None, false),
        ] {
            terrain.set_reach(reach);
            terrain.settle(&planet.generator, flora, &Bare, &eyes, 1.0);
            for change in terrain.drain_changes() {
                match change {
                    TerrainChange::Grow(id, Some(plants)) => {
                        carried.insert(id, plants.len());
                    }
                    TerrainChange::Grow(id, None) | TerrainChange::Remove(id) => {
                        carried.remove(&id);
                    }
                    _ => {}
                }
            }
            let plants: usize = carried.values().sum();
            assert_eq!(plants > 100, grows, "{plants} plants at {reach:?}");
            assert_eq!(!carried.is_empty(), grows, "{} patches", carried.len());
            let planted = terrain.built.values().filter(|b| b.planted.is_some());
            assert_eq!(planted.count(), carried.len());
        }
    }

    /// However far plants are drawn, every patch drawn with ground nearer
    /// than that is to carry them, and none past it lists any: a coarser one
    /// than carries them is never drawn so near.
    #[test]
    fn every_patch_within_the_reach_carries_plants() {
        let planet = Planet::new(1);
        let finest = planet.body.max_depth();
        for effects in [Effects::light(), Effects::medium(), Effects::default()] {
            let reach = Some(effects.plants_reach_m);
            let reach_m = f64::from(effects.plants_reach_m);
            for afar in 0..finest {
                let node = planet.node(planet.wood().0, finest - afar);
                let drawn_m = if afar == 0 {
                    0.0
                } else {
                    nearest_m(planet.body, afar)
                };
                for away_m in (0..60).map(|k| drawn_m + f64::from(k) * 100.0) {
                    let own = wanted(node, away_m, reach);
                    let bushes_m = reach_m.min(f64::from(BUSHES_M));
                    assert!(
                        away_m > reach_m || own != Wanted::Nothing,
                        "{afar} at {away_m}"
                    );
                    assert!(
                        away_m > bushes_m || own == Wanted::All,
                        "{afar} at {away_m}"
                    );
                    assert!(away_m < reach_m * AHEAD || own == Wanted::Nothing);
                }
            }
        }
    }

    /// Every plant, at every level that draws plants, stands on the ground
    /// drawn under it, on a slope too: so none jumps as its patch splits,
    /// and the lowest point of its mesh is never more than a hair over it.
    #[test]
    fn every_plant_stands_on_the_ground_drawn_under_it() {
        let meshes = gaia::flora::meshes();
        let lowest = meshes.each_ref().map(|mesh| {
            let low = corners(mesh).map(|(at, _)| at.y);
            low.fold(f32::INFINITY, f32::min)
        });
        let sunk_m = gaia::flora::SUNK_M as f32;
        let mut steepest = 1.0f32;
        let mut stood = [0; scene::PLANTS];
        for seed in [0x8d7e_6661_1e10_84c0, 1, 0xdead_beef] {
            let planet = Planet::new(seed);
            let finest = planet.body.max_depth();
            let side = planet.body.grid().side();
            let woods = Sector::ALL
                .into_iter()
                .flat_map(|sector| (1..48).map(move |k| (sector, k)))
                .map(|(sector, k)| Column::new(sector, (k * side / 48) as u16, (side / 3) as u16))
                .filter(|&column| planet.grown(planet.node(column, finest)).1.len() >= 2)
                .take(6);
            for column in woods {
                for depth in finest - PLANTS_AFAR..=finest {
                    let node = planet.node(column, depth);
                    let (mesh, plants) = planet.grown(node);
                    // A kilometre of wood tells no more by all its trees.
                    let every = plants.len() / 400 + 1;
                    for plant in plants.iter().step_by(every) {
                        let foot = Vec3::from(plant.position);
                        let up = (mesh.origin + foot.as_dvec3()).normalize().as_vec3();
                        let (ground_m, normal) = planet.ground(node, &mesh, foot);
                        steepest = steepest.min(normal.dot(up));
                        let foot_m = (mesh.origin + foot.as_dvec3()).length();
                        let off_m = foot_m - (ground_m - f64::from(sunk_m));
                        // Read back along the up, the ground of a wide cell
                        // is off by the square of its side.
                        let cell_m = node.side_m() / f64::from(G);
                        assert!(
                            off_m.abs() < 0.01f64.max(cell_m * cell_m * 2e-5),
                            "seed {seed:x} depth {depth}: a plant stands {off_m:.2} m off its ground"
                        );
                        let kind = usize::from(plant.kind);
                        stood[kind] += 1;
                        let over_m = lowest[kind] * plant.scale - sunk_m;
                        assert!(over_m <= HAIR_M, "kind {kind} stands {over_m:.2} m over");
                        assert!(depth + BUSHES_AFAR >= finest || kind < scene::TREES);
                    }
                }
            }
        }
        // Slopes were among the places: ground tilted past where plants
        // begin to thin out.
        assert!(
            steepest < 0.9,
            "the steepest ground under a plant: {steepest}"
        );
        assert!(stood.iter().all(|&n| n >= 30), "of each kind: {stood:?}");
    }

    /// Which trees stand is the world's to say, never the patch's that draws
    /// them: a square of wood holds the same ones at every level.
    #[test]
    fn the_same_trees_stand_at_every_level() {
        let planet = Planet::new(1);
        let grid = planet.body.grid();
        let finest = planet.body.max_depth();
        let (wood, ..) = planet.wood();
        let whole = planet.node(wood, finest - 4);
        let side = grid.side() >> whole.depth;
        let corner = [whole.x, whole.y].map(|n| n * side);
        let standing = |depth: u32| {
            let own = grid.side() >> depth;
            let nodes = (0..side.div_ceil(own).pow(2)).map(|k| {
                let across = side.div_ceil(own);
                let at = [k % across, k / across].map(|n| n * own);
                let [u, v] = [corner[0] + at[0], corner[1] + at[1]];
                planet.node(Column::new(whole.sector, u as u16, v as u16), depth)
            });
            let mut trees: Vec<[u16; 2]> = nodes
                .flat_map(|node| {
                    let (mesh, plants) = planet.grown(node);
                    let trees = plants
                        .into_iter()
                        .filter(|p| usize::from(p.kind) < scene::TREES);
                    trees.map(move |plant| {
                        let foot = mesh.origin + Vec3::from(plant.position).as_dvec3();
                        let root = grid.column_of(grid.surface_point(foot.normalize().to_array()));
                        [root.u, root.v]
                    })
                })
                .filter(|&[u, v]| {
                    let inside = |n: u16, from: u32| (from..from + side).contains(&u32::from(n));
                    inside(u, corner[0]) && inside(v, corner[1])
                })
                .collect();
            trees.sort_unstable();
            trees
        };
        let fine = standing(finest);
        assert!(fine.len() > 100, "{} trees", fine.len());
        for depth in finest - PLANTS_AFAR..finest {
            assert!(standing(depth) == fine, "other trees at depth {depth}");
        }
    }

    /// The finest patches draw each tree the flora roots there, in its own
    /// column, its wood where its trunk stops a body, bent the same way.
    #[test]
    fn a_tree_is_drawn_where_its_trunk_stops_a_body() {
        let planet = Planet::new(1);
        let (sphere, grid) = (planet.generator.sphere(), planet.body.grid());
        let meshes = gaia::flora::meshes();
        let finest = planet.body.max_depth();
        let side = grid.side() >> finest;
        let (root, ..) = planet.wood();
        let near = |k: u32| (-6i32..=6).map(move |d| (k as i32 + d) as u32);
        let middle = planet.node(root, finest);
        let (mut trees, mut leaning) = (0, 0);
        for node in
            near(middle.y).flat_map(|y| near(middle.x).map(move |x| Node { x, y, ..middle }))
        {
            let (mesh, plants) = planet.grown(node);
            let corner = [node.x, node.y].map(|n| n * side);
            let sown = planet
                .flora
                .trees(&planet.generator, node.sector, corner, side);
            let rooted = |tree: gaia::flora::Grown| Some((tree, tree.rooted(&planet.generator)?));
            let sown: Vec<_> = sown.into_iter().filter_map(rooted).collect();
            let drawn = plants.iter().filter(|p| usize::from(p.kind) < scene::TREES);
            assert_eq!(drawn.clone().count(), sown.len());
            for ((tree, root), plant) in sown.iter().zip(drawn) {
                trees += 1;
                let foot = mesh.origin + Vec3::from(plant.position).as_dvec3();
                let column = grid.column_of(grid.surface_point(foot.normalize().to_array()));
                assert_eq!(column, root.column);
                let up = foot.normalize().as_vec3();
                let wood: Vec<Vec3> = corners(&meshes[usize::from(plant.kind)])
                    .filter(|&(_, wood)| wood)
                    .map(|(at, _)| drawn_at(plant, up, at))
                    .collect();
                for ([du, dv], layers) in tree.trunk(sphere) {
                    // Over the roots, which spread past the trunk.
                    for layer in layers.filter(|&layer| layer >= 3) {
                        let column = Column::new(
                            node.sector,
                            (i32::from(root.column.u) + du) as u16,
                            (i32::from(root.column.v) + dv) as u16,
                        );
                        let block = topology::Address::new(column, root.h + layer as i16);
                        let block = DVec3::from(sphere.block_centre(block)) - mesh.origin;
                        let block = block.as_vec3();
                        // Its rings stand up to two metres apart along it.
                        let apart = |at: &Vec3| {
                            let off = *at - block;
                            let over = off.dot(up);
                            match over.abs() < 2.0 {
                                true => (off - up * over).length(),
                                false => f32::INFINITY,
                            }
                        };
                        let away_m = wood.iter().map(apart).fold(f32::INFINITY, f32::min);
                        assert!(
                            away_m < 0.8,
                            "{tree:?} layer {layer}: {away_m} m off its wood"
                        );
                        let off = block - Vec3::from(plant.position);
                        leaning += usize::from((off - up * off.dot(up)).length() > 1.5);
                    }
                }
            }
        }
        assert!(
            trees >= 50 && leaning >= 50,
            "{trees} trees, {leaning} leaning blocks"
        );
    }

    /// Once the world stands, a body going through it at speed sees no wood
    /// blink out: a patch drawn without the plants it would carry never
    /// takes the place of one that had them, and those near never stand
    /// bare.
    #[test]
    fn no_patch_gives_way_to_one_whose_plants_are_not_listed() {
        let planet = Planet::new(1);
        let (_, up, ground_m, north) = planet.wood();
        let mut terrain = Terrain::new(planet.body);
        let mut held: HashSet<PatchId> = HashSet::new();
        let finest = planet.body.max_depth();
        for frame in 0..240 {
            let ahead = (up + north * (f64::from(frame) * 1.5 / ground_m)).normalize();
            let eyes = [looking(ahead * (ground_m + 40.0), north - up * 0.3, 1.0)];
            let flora = Some(&planet.flora);
            let drawn = match frame {
                0 => terrain.settle(&planet.generator, flora, &Bare, &eyes, 1.8),
                _ => {
                    let budget = &mut Budget::frame(None);
                    terrain.update(&planet.generator, flora, &Bare, &eyes, 1.8, budget)
                }
            };
            let had = held.clone();
            for change in terrain.drain_changes() {
                match change {
                    TerrainChange::Grow(id, Some(_)) => {
                        held.insert(id);
                    }
                    TerrainChange::Grow(id, None) | TerrainChange::Remove(id) => {
                        held.remove(&id);
                    }
                    _ => {}
                }
            }
            let bare =
                |node: &Node| node.depth + PLANTS_AFAR >= finest && !had.contains(&node.id());
            let drawn: HashSet<PatchId> = drawn.into_iter().flatten().collect();
            for node in terrain
                .built
                .keys()
                .filter(|node| drawn.contains(&node.id()))
            {
                if frame == 0 || !bare(node) {
                    continue;
                }
                assert!(far(*node), "frame {frame}: {:?} is bare", node.id());
                let over = (1..=node.depth).map(|up| Node {
                    depth: node.depth - up,
                    x: node.x >> up,
                    y: node.y >> up,
                    ..*node
                });
                for over in over {
                    assert!(
                        !had.contains(&over.id()),
                        "frame {frame}: {:?} blinks",
                        over.id()
                    );
                }
            }
        }
    }

    /// A plant that meets the view is drawn: from an eye low
    /// in a wood and walking through it, turned through a full circle and
    /// from the feet to overhead, at each preset's reach, every patch with
    /// an end of one of its plants in the view, past the near plane and
    /// within the reach, is among the patches drawn.
    #[test]
    fn every_plant_in_view_is_drawn() {
        let planet = Planet::new(1);
        let (_, up, ground_m, north) = planet.wood();
        let east = up.cross(north);
        // The eye stands low, then higher as a boom hangs it, stepping
        // forward through the trunks.
        let eyes: Vec<DVec3> = [(0.0, 1.7), (4.0, 1.7), (8.0, 1.7), (12.0, 4.0)]
            .into_iter()
            .map(|(ahead_m, over_m)| up * (ground_m + over_m) + north * ahead_m)
            .collect();
        let aspect = 16.0 / 9.0;
        // The ends of each mesh, the way of every corner and side of a cube.
        let ways: Vec<Vec3> = (0..27)
            .map(|k| Vec3::new((k % 3) as f32, (k / 3 % 3) as f32, (k / 9) as f32) - Vec3::ONE)
            .collect();
        let ends = gaia::flora::meshes().map(|mesh| {
            let far = |way: &Vec3| {
                let along = |a: &Vec3, b: &Vec3| a.dot(*way).total_cmp(&b.dot(*way));
                corners(&mesh).map(|(at, _)| at).max_by(along).unwrap()
            };
            ways.iter().map(far).collect::<Vec<Vec3>>()
        });
        let mut missed = Vec::new();
        for effects in [Effects::light(), Effects::medium(), Effects::default()] {
            let reach_m = f64::from(effects.plants_reach_m);
            let mut terrain = Terrain::new(planet.body);
            terrain.set_reach(Some(effects.plants_reach_m));
            let mut origins: HashMap<PatchId, DVec3> = HashMap::new();
            let mut plants: HashMap<PatchId, Vec<PlantRecord>> = HashMap::new();
            for &eye in &eyes {
                let ahead = looking(eye, north, 1.0);
                terrain.settle(
                    &planet.generator,
                    Some(&planet.flora),
                    &Bare,
                    &[ahead],
                    aspect,
                );
                for change in terrain.drain_changes() {
                    match change {
                        TerrainChange::Add(id, mesh) => {
                            origins.insert(id, mesh.origin);
                        }
                        TerrainChange::Grow(id, Some(own)) => {
                            plants.insert(id, own);
                        }
                        TerrainChange::Grow(id, None) | TerrainChange::Remove(id) => {
                            plants.remove(&id);
                        }
                        TerrainChange::Regrow { .. } | TerrainChange::Plants(_) => {}
                    }
                }
                // The patches drawn from here, whichever way the eye turns:
                // a wide view down each axis.
                let around: HashSet<PatchId> = [up, -up, north, -north, east, -east]
                    .into_iter()
                    .flat_map(|axis| {
                        let wide = looking(eye, axis + north * 1e-3, 2.4);
                        terrain.update(
                            &planet.generator,
                            Some(&planet.flora),
                            &Bare,
                            &[wide],
                            1.0,
                            &mut Budget::frame(None),
                        )
                    })
                    .flatten()
                    .collect();
                for bearing in (0..16).map(|k| f64::from(k) * core::f64::consts::TAU / 16.0) {
                    for pitch_deg in [-80.0, -45.0, -20.0, 0.0, 20.0, 45.0, 80.0f64] {
                        let pitch = pitch_deg.to_radians();
                        let level = north * bearing.cos() + east * bearing.sin();
                        let forward = level * pitch.cos() + up * pitch.sin();
                        let view = looking(eye, forward, 1.0);
                        let drawn: HashSet<PatchId> = terrain
                            .update(
                                &planet.generator,
                                Some(&planet.flora),
                                &Bare,
                                &[view],
                                aspect,
                                &mut Budget::frame(None),
                            )
                            .into_iter()
                            .flatten()
                            .collect();
                        let inverse = view.camera.rotation.inverse();
                        let half_y = 0.5f64;
                        let half_x = (half_y.tan() * f64::from(aspect)).atan();
                        let seen = |point: DVec3| {
                            let at = inverse * (point - eye);
                            let depth = -at.z;
                            depth > 0.1
                                && at.length() < reach_m
                                && at.x.abs() <= depth * half_x.tan()
                                && at.y.abs() <= depth * half_y.tan()
                        };
                        for id in around.difference(&drawn) {
                            let Some(own) = plants.get(id) else { continue };
                            let in_view = own.iter().any(|plant| {
                                let foot = origins[id] + Vec3::from(plant.position).as_dvec3();
                                let up = foot.normalize().as_vec3();
                                (ends[usize::from(plant.kind)].iter()).any(|&end| {
                                    seen(origins[id] + drawn_at(plant, up, end).as_dvec3())
                                })
                            });
                            if in_view {
                                missed.push((
                                    effects.plants_reach_m,
                                    eye,
                                    bearing.to_degrees(),
                                    pitch_deg,
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            missed.is_empty(),
            "{} patches with plants in view were not drawn, the first {:?}",
            missed.len(),
            missed.first()
        );
    }

    #[test]
    fn a_line_of_sight_goes_into_the_ground_drawn_and_through_none_where_none_is() {
        let planet = Planet::new(1);
        let (grid, radius_m) = (planet.body.grid(), planet.body.radius_m());
        let column = topology::place(grid, "0-9AR0000").unwrap().column;
        let up = DVec3::from(grid.column_direction(column));
        let ground = |direction: DVec3| {
            let height_m = planet
                .body
                .sample(&planet.generator, direction.to_array(), 1.0)
                .height_m;
            direction * (radius_m + height_m)
        };
        let north = up.any_orthonormal_vector();
        let eye = ground(up) + up * 30.0;
        let mut terrain = Terrain::new(planet.body);
        assert_eq!(
            terrain.ground_run_m(eye, -up, 100.0),
            None,
            "nothing drawn yet"
        );
        let back = -north;
        let right = up.cross(back);
        let rotation =
            glam::DQuat::from_mat3(&glam::DMat3::from_cols(right, back.cross(right), back));
        let ahead = Viewpoint {
            camera: Camera {
                position: eye,
                rotation,
                fov_y: 1.0,
                near: 0.1,
            },
            coarseness: 1.0,
        };
        terrain.settle(&planet.generator, None, &Bare, &[ahead], 16.0 / 9.0);
        assert_eq!(terrain.ground_run_m(eye, up, 256.0), None, "the sky");
        // From 30 m up, at the ground 10, 50 and 250 m off: in where the
        // line meets the ground drawn, by the generator's ground.
        for off_m in [10.0, 50.0, 250.0] {
            let target = ground((up + north * (off_m / radius_m)).normalize());
            let toward = (target - eye).normalize();
            let away_m = (target - eye).length();
            let run_m = terrain
                .ground_run_m(eye, toward, away_m + 50.0)
                .expect("the ground");
            let at = eye + toward * run_m;
            let point = grid.surface_point(at.normalize().to_array());
            let (node, built) = terrain.drawn_over(point).unwrap();
            let spacing_m = node.side_m() / f64::from(G);
            let depth_m = built.ground_m(node, point) - (at.length() - radius_m);
            assert!(
                (0.0..spacing_m / 8.0).contains(&depth_m),
                "{off_m} m off: {depth_m} m under the ground drawn, spaced {spacing_m} m"
            );
            assert!(
                (run_m - away_m).abs() < spacing_m * 4.0,
                "{off_m} m off: in at {run_m} m, the generator's ground at {away_m} m"
            );
        }
    }

    /// What an eye that moves a frame at a time is shown of the plants a
    /// place grows.
    struct Watch<'a> {
        planet: &'a Planet,
        terrain: Terrain,
        /// By the patch that carries them, the columns they are rooted in.
        carried: HashMap<PatchId, HashSet<Column>>,
        origins: HashMap<PatchId, DVec3>,
        /// Every plant sown, where, and whether it is a tree.
        standing: Vec<(Column, SurfacePoint, DVec3, bool)>,
        drawn: Vec<bool>,
        casting: Vec<bool>,
        frame: usize,
    }

    impl<'a> Watch<'a> {
        /// Over one in a few of the plants about a column, as far as any is
        /// drawn.
        fn new(planet: &'a Planet, middle: Column) -> Watch<'a> {
            let grid = planet.body.grid();
            let around = (3500.0 / topology::BLOCK_M) as u32;
            let corner = [middle.u, middle.v].map(|c| u32::from(c) - around);
            let (generator, side) = (&planet.generator, 2 * around);
            let mut sown = planet.flora.trees(generator, middle.sector, corner, side);
            let near = (1400.0 / topology::BLOCK_M) as u32;
            let inner = corner.map(|c| c + around - near);
            sown.extend(
                planet
                    .flora
                    .bushes(generator, middle.sector, inner, 2 * near),
            );
            let standing = sown.iter().step_by(11).map(|plant| {
                let up = DVec3::from(grid.column_direction(plant.root));
                let over_m = planet.body.radius_m() + generator.sample(up.to_array()).height_m;
                let point = SurfacePoint::center_of(plant.root);
                (plant.root, point, up * over_m, plant.is_tree())
            });
            let standing: Vec<_> = standing.collect();
            Watch {
                planet,
                terrain: Terrain::new(planet.body),
                carried: HashMap::new(),
                origins: HashMap::new(),
                drawn: vec![false; standing.len()],
                casting: vec![false; standing.len()],
                standing,
                frame: 0,
            }
        }

        /// Empties the world, to go another way over it.
        fn begin(&mut self) {
            self.terrain = Terrain::new(self.planet.body);
            self.carried.clear();
            self.drawn.fill(false);
            self.casting.fill(false);
            self.frame = 0;
        }

        /// One frame from an eye; the plants drawn, or casting, the frame
        /// before and not now, by how far they stand and whether they are
        /// trees.
        fn see(&mut self, eye: DVec3, forward: DVec3) -> Vec<(f64, bool)> {
            let (planet, eyes) = (self.planet, [looking(eye, forward, 1.0)]);
            let flora = Some(&planet.flora);
            if self.frame == 0 {
                self.terrain
                    .settle(&planet.generator, flora, &Bare, &eyes, 1.8);
            } else {
                let budget = &mut Budget::frame(None);
                self.terrain
                    .update(&planet.generator, flora, &Bare, &eyes, 1.8, budget);
            }
            let grid = planet.body.grid();
            for change in self.terrain.drain_changes() {
                match change {
                    TerrainChange::Add(id, mesh) => {
                        self.origins.insert(id, mesh.origin);
                    }
                    TerrainChange::Grow(id, Some(plants)) => {
                        let origin = self.origins[&id];
                        let columns = plants.iter().map(|plant| {
                            let at = origin + Vec3::from(plant.position).as_dvec3();
                            grid.column_of(grid.surface_point(at.normalize().to_array()))
                        });
                        self.carried.insert(id, columns.collect());
                    }
                    TerrainChange::Grow(id, None) | TerrainChange::Remove(id) => {
                        self.carried.remove(&id);
                    }
                    TerrainChange::Regrow { .. } | TerrainChange::Plants(_) => {}
                }
            }
            let casters: HashSet<PatchId> = self.terrain.shadow_patches().iter().copied().collect();
            let mut gone = Vec::new();
            for (k, &(root, point, at, tree)) in self.standing.iter().enumerate() {
                let node = self.terrain.drawn_over(point).expect("ground everywhere").0;
                let carried = self.carried.get(&node.id());
                let drawn = carried.is_some_and(|columns| columns.contains(&root));
                let [trees_m, bushes_m] = self.terrain.carries_m().map(f64::from);
                let away_m = at.distance(eye);
                let casting = (0..=planet.body.max_depth()).any(|depth| {
                    let id = Node::over(planet.body, point, depth).id();
                    casters.contains(&id)
                        && (self.carried.get(&id)).is_some_and(|columns| columns.contains(&root))
                });
                let went = self.drawn[k] && !drawn || self.casting[k] && !casting;
                if went && away_m < if tree { trees_m } else { bushes_m } {
                    gone.push((away_m, tree));
                }
                (self.drawn[k], self.casting[k]) = (drawn, casting);
            }
            self.frame += 1;
            gone
        }
    }

    /// A plant that stands is drawn, and casts its shadow: over a wood,
    /// however the eye goes, on foot, in flight, away again, up its boom or
    /// turning about, none there in a frame is missing in the next, as near
    /// as the patches say they carry them.
    #[test]
    fn no_plant_in_reach_ever_goes() {
        let planet = Planet::new(1);
        let grid = planet.body.grid();
        let place = topology::place(grid, "0-5N5F9BG").unwrap().column;
        let up = DVec3::from(grid.column_direction(place));
        let ground_m = planet.body.radius_m() + planet.generator.sample(up.to_array()).height_m;
        let north = up.any_orthonormal_vector();
        let east = up.cross(north);
        let at = |ahead_m: f64, over_m: f64| {
            (up + north * (ahead_m / ground_m)).normalize() * (ground_m + over_m)
        };
        let down = north - up * 0.2;
        type Path<'a> = Box<dyn Fn(f64) -> (DVec3, DVec3) + 'a>;
        let paths: [(&str, Path); 5] = [
            ("walks", Box::new(|k| (at(k * 0.15, 3.0), north))),
            ("flies", Box::new(|k| (at(k * 1.5, 67.0), down))),
            ("backs", Box::new(|k| (at(900.0 - k * 1.5, 67.0), down))),
            (
                "climbs",
                Box::new(|k| {
                    let boom_m = 21.0 - 19.0 * (k / 95.0).cos();
                    (at(0.0, 3.0) + (up * 0.3 - north) * boom_m, north)
                }),
            ),
            (
                "turns",
                Box::new(|k| {
                    let way = north * (k / 95.0).cos() + east * (k / 95.0).sin();
                    (at(0.0, 3.0) - way * 6.0, way)
                }),
            ),
        ];
        let mut watch = Watch::new(&planet, place);
        for (name, path) in paths {
            watch.begin();
            for k in 0..600 {
                let (eye, forward) = path(f64::from(k));
                let gone = watch.see(eye, forward);
                assert!(
                    gone.is_empty(),
                    "an eye {name}, frame {k}: {} plants go, the first {:?}",
                    gone.len(),
                    gone[0]
                );
            }
        }
    }
}
