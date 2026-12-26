//! The plants gaia grows, as the ground carries them: a record each, of
//! where it stands, how it is turned and the ground about its foot, for the
//! renderer to draw with the meshes gaia has of them.
//! Every patch that holds plants stands them on its own ground, as its
//! grass is, in the column of the cell grid each is rooted in. Which stand
//! is asked of the full detail of the ground alone, whatever patch draws
//! them, so a plant is drawn by whichever patch draws the ground under it
//! and none comes or goes when that patch splits. A bed
//! of flowers is the grass's: it takes only the colour and form of its
//! petals here.

use std::collections::{BTreeMap, HashMap};

use gaia::flora::{Bed, Flora, Grown, Petals, SUNK_M, TRUNK_REACH};
use glam::{DVec3, Vec3};
use scene::{PATCH_GRID, PlantRecord, TREES};
use topology::{Address, BLOCK_M, Column, QuadSphere, Sector, SurfacePoint};
use worldgen::Generator;
use worldgen::noise::{simplex, smoothstep};

use crate::terrain::{Cover, Touched};

/// How closed a canopy is where the wood under it is at its darkest.
const DENSE: f32 = 0.32;
/// The lengths over which plants turn a tone together, metres, whole
/// hillsides then stands of a few, and how much each leans them; and how much
/// each plant leans by itself.
const TONES: [(f64, f64); 2] = [(210.0, 0.62), (48.0, 0.42)];
const OWN_TONE: f64 = 0.3;
/// How far to each side of its foot a plant reads the ground, metres, for
/// one as large as its mesh, and the least.
const FOOT_M: [f32; 2] = [1.4, 0.5];

/// A bed's flower, as a tuft that blooms carries it: the linear albedo of
/// its petals, and their form, `1` to `4`.
pub fn flower(bed: &Bed) -> [u8; 4] {
    let (tone, form) = match bed.petals {
        Petals::Daisy => ([250.0, 247.0, 236.0], 2),
        Petals::Bellflower => ([146.0, 108.0, 232.0], 3),
        Petals::Campion => ([244.0, 116.0, 168.0], 4),
        _ => ([255.0, 212.0, 36.0], 1),
    };
    let [r, g, b] = tone.map(|c: f64| ((c / 255.0).powf(2.2) * 255.0).round() as u8);
    [r, g, b, form]
}

/// Where a plant stands, as what is built asks of it: the column its root
/// is in, and the heights it spans, metres over the datum.
#[derive(Clone, Copy, Debug)]
pub struct Rooting {
    root: Column,
    span_m: [f64; 2],
    /// What its trunk is, and the sphere it stands on. None for a bush.
    tree: Option<(Grown, QuadSphere)>,
}

impl Rooting {
    /// A plant rooted in `root`'s column spanning `span_m`, metres over
    /// the datum: a tree of a test's own.
    #[cfg(test)]
    pub(crate) fn standing(root: Column, span_m: [f64; 2]) -> Rooting {
        Rooting {
            root,
            span_m,
            tree: None,
        }
    }

    /// A plant that rises from the block `root`, as tall as it is drawn.
    pub fn of(plant: &Grown, root: Address, sphere: QuadSphere) -> Rooting {
        Stand::of(plant, root).rooting(sphere)
    }

    /// The column the plant's root is in: which plant it is.
    pub fn root(self) -> Column {
        self.root
    }

    /// Whether the plant grows: no cell stands in its root's column
    /// anywhere over its height, for nothing grows up through a floor, as
    /// no tuft of grass does, nor in any its trunk is drawn through. The
    /// patch that draws a plant and the trunks that stop a body ask this one
    /// question, so a plant is drawn where it stops a body and stops one
    /// where it is drawn, in a volume or out.
    pub fn grows(self, cover: Cover) -> bool {
        let (sector, middle) = (self.root.sector, column_middle(self.root));
        if !cover.about(sector, middle, TRUNK_REACH) {
            return true;
        }
        !cover.covered(sector, middle, self.span_m) && !self.run_through(cover)
    }

    /// Whether what is built stands where the trunk does, over the ground.
    fn run_through(self, cover: Cover) -> bool {
        let Some((tree, sphere)) = self.tree else {
            return false;
        };
        let [u, v] = column_middle(self.root);
        tree.trunk(sphere).into_iter().any(|([du, dv], layers)| {
            let at = SurfacePoint::new(self.root.sector, u + f64::from(du), v + f64::from(dv));
            let column = sphere.blocks().column_of(sphere.blocks().wrapped(at));
            // The middles of its lowest layer and its highest.
            let heights = [layers.start.max(0), layers.end - 1]
                .map(|layer| self.span_m[0] + (f64::from(layer) + 0.5) * BLOCK_M);
            heights[0] <= heights[1] && cover.covered(column.sector, column_middle(column), heights)
        })
    }
}

/// A plant the ground takes, as every patch that draws it has it.
#[derive(Clone, Copy)]
pub struct Stand {
    /// The block it rises from.
    root: Address,
    kind: u8,
    scale: f32,
    turn: f32,
    top_m: f32,
}

impl Stand {
    fn of(plant: &Grown, root: Address) -> Stand {
        Stand {
            root,
            kind: plant.kind,
            scale: plant.scale as f32,
            turn: plant.turn as f32,
            top_m: plant.top_m() as f32,
        }
    }

    fn rooting(&self, sphere: QuadSphere) -> Rooting {
        let form = [self.scale, self.turn].map(f64::from);
        let grown = Grown::standing(self.root.column, self.kind, form);
        let bottom_m = f64::from(self.root.h) * BLOCK_M;
        Rooting {
            root: self.root.column,
            span_m: [bottom_m, bottom_m + BLOCK_M + f64::from(self.top_m)],
            tree: grown.is_tree().then_some((grown, sphere)),
        }
    }
}

/// How closed a wood is under a canopy, as its plants keep it.
pub fn dense(canopy: f32) -> u8 {
    byte(canopy / DENSE)
}

/// A share as a byte.
fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The ground of a patch, as it is drawn: a square of a sector, `side`
/// blocks from `corner`, each vertex of its grid about its middle, and how
/// closed the wood is there.
pub struct Ground<'a> {
    pub sector: Sector,
    pub corner: [u32; 2],
    pub side: u32,
    pub points: &'a [Vec3],
    pub dense: &'a [u8],
}

/// Blocks a square of [`Sown`] spans a side, and the fewest kept.
const SQUARE: u32 = 128;
const SQUARES: usize = 1024;

/// The plants the ground takes in the squares last asked of: a patch that
/// splits hands its ground to four that ask the same of it again.
#[derive(Default)]
pub struct Sown {
    /// How many are kept past [`SQUARES`].
    more: usize,
    squares: HashMap<(Sector, [u32; 2]), Square>,
    asked: u64,
}

struct Square {
    /// Its trees, then its bushes.
    plants: Vec<Stand>,
    bushes: bool,
    asked: u64,
}

impl Sown {
    /// Keeps the squares within a reach, and as many again a little past it.
    pub fn keep(&mut self, reach_m: f32) {
        let across = f64::from(reach_m) * 2.6 / (f64::from(SQUARE) * BLOCK_M);
        self.more = (across * across) as usize;
    }

    /// Forgets them all: other plants grow.
    pub fn forget(&mut self) {
        self.squares.clear();
    }

    /// Those rooted in the square from `corner`, a corner of the squares'
    /// own: its bushes too where `bushes`, and maybe where not.
    fn square(
        &mut self,
        generator: &Generator,
        flora: &Flora,
        sector: Sector,
        corner: [u32; 2],
        bushes: bool,
    ) -> &[Stand] {
        self.asked += 1;
        let most = SQUARES + self.more;
        if self.squares.len() >= most {
            let old = self.asked.saturating_sub(most as u64 * 3 / 4);
            self.squares.retain(|_, square| square.asked >= old);
        }
        let asked = self.asked;
        let rooted = |sown: Vec<Grown>| {
            let taken = |plant: Grown| Some(Stand::of(&plant, plant.rooted(generator)?));
            sown.into_iter().filter_map(taken).collect::<Vec<_>>()
        };
        let square = self.squares.entry((sector, corner)).or_insert_with(|| {
            let sown = match bushes {
                true => flora.wood(generator, sector, corner, SQUARE),
                false => flora.trees(generator, sector, corner, SQUARE),
            };
            Square {
                plants: rooted(sown),
                bushes,
                asked,
            }
        });
        if bushes && !square.bushes {
            let sown = flora.bushes(generator, sector, corner, SQUARE);
            square.plants.extend(rooted(sown));
            square.bushes = true;
        }
        square.asked = asked;
        &square.plants
    }
}

/// The plants rooted in a square of a patch, `side` blocks from `corner`,
/// the bushes only where `bushes`: each stands on the patch's own ground, as
/// its grass does, in the column of blocks its root is in, where it
/// [grows](Rooting::grows).
pub fn standing(
    kept: &mut Sown,
    generator: &Generator,
    flora: &Flora,
    ground: &Ground<'_>,
    (corner, side): ([u32; 2], u32),
    bushes: bool,
    cover: Cover,
) -> Vec<PlantRecord> {
    let mut standing = Vec::new();
    let end = corner.map(|c| c + side);
    for v in (corner[1] / SQUARE..).take_while(|v| v * SQUARE < end[1]) {
        for u in (corner[0] / SQUARE..).take_while(|u| u * SQUARE < end[0]) {
            let own = [u, v].map(|n| n * SQUARE);
            let sown = kept.square(generator, flora, ground.sector, own, bushes);
            let stands = sown.iter().filter(|plant| {
                let Column { u, v, .. } = plant.root.column;
                let at = [u, v].map(u32::from);
                (bushes || plant.is_tree())
                    && (0..2).all(|k| (corner[k]..end[k]).contains(&at[k]))
                    && plant.rooting(generator.sphere()).grows(cover)
            });
            standing.extend(stands.map(|plant| ground.record(generator, plant)));
        }
    }
    standing
}

/// The plants whose place or whose trunk is where what is built was drawn
/// or undrawn, and whether each [grows](Rooting::grows) now: its bushes too
/// where `bushes`, and maybe where not.
pub fn touched(
    kept: &mut Sown,
    generator: &Generator,
    flora: &Flora,
    touched: &[Touched],
    bushes: bool,
    cover: Cover,
) -> Vec<(Stand, bool)> {
    let (sphere, reach) = (generator.sphere(), f64::from(TRUNK_REACH) + 1.0);
    // A square at a time however many of the boxes reach it, over a seam as
    // well.
    struct Reached<'a> {
        sector: Sector,
        by: Vec<&'a Touched>,
    }
    let mut squares: BTreeMap<(usize, [u32; 2]), Reached> = BTreeMap::new();
    for own in touched {
        let ends = own.columns.map(|[low, high]| [low - reach, high + reach]);
        let steps = ends.map(|[low, high]| {
            let step = f64::from(SQUARE) / 2.0;
            (0..=((high - low) / step).ceil() as u32)
                .map(move |k| (low + f64::from(k) * step).min(high))
        });
        for v in steps[1].clone() {
            for u in steps[0].clone() {
                let grid = sphere.blocks();
                let at = grid.column_of(grid.wrapped(SurfacePoint::new(own.sector, u, v)));
                let corner = [at.u, at.v].map(|n| u32::from(n) / SQUARE * SQUARE);
                let key = (at.sector.index(), corner);
                let reached = squares.entry(key).or_insert_with(|| Reached {
                    sector: at.sector,
                    by: Vec::new(),
                });
                if !reached
                    .by
                    .last()
                    .is_some_and(|&last| core::ptr::eq(last, own))
                {
                    reached.by.push(own);
                }
            }
        }
    }
    let mut plants = Vec::new();
    for ((_, corner), Reached { sector, by }) in squares {
        for plant in kept.square(generator, flora, sector, corner, bushes) {
            let rooting = plant.rooting(sphere);
            if by.iter().any(|own| own.reaches(rooting, reach)) {
                plants.push((*plant, rooting.grows(cover)));
            }
        }
    }
    plants
}

impl Touched {
    /// Whether it may be in the way of a plant, `reach` blocks from its root.
    fn reaches(&self, plant: Rooting, reach: f64) -> bool {
        let [low_m, high_m] = self.heights_m;
        let at = column_middle(plant.root);
        plant.span_m[0] <= high_m
            && plant.span_m[1] >= low_m
            && (plant.root.sector != self.sector
                || (0..2).all(|k| {
                    let [low, high] = self.columns[k];
                    (low - reach..=high + reach).contains(&at[k])
                }))
    }
}

impl Stand {
    /// The column it is rooted in.
    pub fn root(&self) -> Column {
        self.root.column
    }

    pub fn is_tree(&self) -> bool {
        usize::from(self.kind) < TREES
    }
}

impl Ground<'_> {
    /// Where the patch draws its ground at a column, `u` and `v` in blocks:
    /// the point from the patch's origin.
    fn at(&self, column: [f64; 2]) -> Vec3 {
        let g = f64::from(PATCH_GRID);
        let at = [0, 1]
            .map(|i| ((column[i] - f64::from(self.corner[i])) / f64::from(self.side) * g) as f32);
        super::grass::triangle(at[0], at[1])
            .into_iter()
            .map(|(id, weight)| self.points[id] * weight)
            .sum()
    }

    /// A plant as the renderer draws it.
    pub fn record(&self, generator: &Generator, plant: &Stand) -> PlantRecord {
        let root = plant.root.column;
        let foot = self.at(column_middle(root));
        let point = SurfacePoint::center_of(root);
        let tangents = generator.sphere().blocks().tangents(point);
        let up = DVec3::from(tangents.up);
        let side = DVec3::from(tangents.du).normalize();
        let (sin, cos) = f64::from(plant.turn).sin_cos();
        let forward = side * cos + up.cross(side) * sin;
        let mut roll = Roll::of(root);
        let place = up * generator.sphere().radius_m();
        let tone = TONES
            .iter()
            .enumerate()
            .map(|(k, &(length_m, lean))| {
                let noise = simplex(k as u64, (place / length_m).to_array());
                (smoothstep(-0.5, 0.5, noise) * 2.0 - 1.0) * lean
            })
            .sum::<f64>()
            + (roll.unit() - 0.5) * OWN_TONE;
        let whole = |x: f64| (x.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        let [x, y, z] = forward.to_array().map(whole);
        let (up, forward) = (up.as_vec3(), forward.as_vec3());
        let step_m = (FOOT_M[0] * plant.scale).max(FOOT_M[1]);
        PlantRecord {
            position: (foot - up * SUNK_M as f32).to_array(),
            scale: plant.scale,
            forward: [x, y, z, whole(tone)],
            kind: plant.kind,
            dense: self.dense(point),
            slope: self.slope(foot, up, forward, step_m),
            rank: byte(roll.unit() as f32),
            pad: [0; 3],
        }
    }

    /// How closed the wood is over a place: at the vertex nearest it.
    fn dense(&self, point: SurfacePoint) -> u8 {
        let g = PATCH_GRID as usize;
        let [i, j] = [(point.u, self.corner[0]), (point.v, self.corner[1])].map(|(t, corner)| {
            let t = (t - f64::from(corner)) / f64::from(self.side) * g as f64;
            (t.round() as usize).min(g)
        });
        self.dense[j * (g + 1) + i]
    }

    /// How the ground drawn rises under a foot along a plant's `x` and `z`,
    /// from a step to each side, as a record keeps it.
    fn slope(&self, foot: Vec3, up: Vec3, x: Vec3, step_m: f32) -> [u8; 2] {
        [x, x.cross(up)].map(|axis| {
            let [ahead, behind] =
                [step_m, -step_m].map(|by| over(self.points, foot + axis * by, up));
            let rise = (ahead - behind) / (2.0 * step_m);
            ((rise + 2.0) * 64.0).round().clamp(0.0, 255.0) as u8
        })
    }
}

/// How high the ground drawn stands over a place, along `up`; past the
/// patch's rim, its last cell goes on.
fn over(points: &[Vec3], at: Vec3, up: Vec3) -> f32 {
    let g = PATCH_GRID as usize;
    let place = |k: usize| points[k];
    let corner = place(0);
    let along = |k: usize| {
        let axis = place(k) - corner;
        let axis = axis - up * axis.dot(up);
        (at - corner).dot(axis) / axis.length_squared() * g as f32
    };
    let (s, t) = (along(g), along(g * (g + 1)));
    let cell = |x: f32| (x.floor().max(0.0) as usize).min(g - 1);
    let (i, j) = (cell(s), cell(t));
    let (s, t) = (s - i as f32, t - j as f32);
    let rise = |i: usize, j: usize| (place(j * (g + 1) + i) - at).dot(up);
    let low = rise(i, j) * (1.0 - s) + rise(i + 1, j) * s;
    let high = rise(i, j + 1) * (1.0 - s) + rise(i + 1, j + 1) * s;
    low * (1.0 - t) + high * t
}

/// Lays plants so that neighbours follow neighbours: along a curve that
/// fills their patch, `radius_m` about its origin.
pub fn beside(plants: &mut [PlantRecord], radius_m: f32) {
    /// Steps a side of the curve's cube, as a power of two.
    const STEPS: u32 = 6;
    let cells = (1u32 << STEPS) as f32;
    let scale = cells / (2.0 * radius_m.max(1.0));
    plants.sort_by_cached_key(|plant| {
        let cell = plant
            .position
            .map(|x| (x * scale + cells / 2.0).clamp(0.0, cells - 1.0) as u32);
        (0..STEPS).fold(0u32, |key, bit| {
            let of = |k: usize| (cell[k] >> bit & 1) << (3 * bit + k as u32);
            key | of(0) | of(1) | of(2)
        })
    });
}

/// The middle of a column of a sector, in blocks.
fn column_middle(column: Column) -> [f64; 2] {
    let middle = SurfacePoint::center_of(column);
    [middle.u, middle.v]
}

/// A plant's own rolls in `0..1`, the same every time it is listed.
struct Roll(u64);

impl Roll {
    fn of(root: Column) -> Roll {
        Roll((root.sector.index() as u64) << 40 | u64::from(root.u) << 20 | u64::from(root.v))
    }

    fn unit(&mut self) -> f64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A foot on an even hill reads the hill's own rise, along whichever way
    /// its tree is turned, at the patch's rim too.
    #[test]
    fn a_foot_reads_the_rise_of_its_hill() {
        let g = PATCH_GRID;
        let hill = |x: f32, z: f32| Vec3::new(x, 0.5 * x - 0.25 * z, z);
        let points: Vec<Vec3> = (0..=g)
            .flat_map(|j| (0..=g).map(move |i| hill(i as f32, j as f32)))
            .collect();
        let ground = Ground {
            sector: Sector::ALL[0],
            corner: [0; 2],
            side: g,
            points: &points,
            dense: &[],
        };
        for at in [hill(16.3, 9.7), hill(0.1, 31.9)] {
            let read = |x: Vec3| ground.slope(at, Vec3::Y, x, 1.4);
            assert_eq!(read(Vec3::X), [160, 112], "along the grid");
            assert_eq!(read(Vec3::Z), [112, 96], "turned a quarter");
        }
    }
}
