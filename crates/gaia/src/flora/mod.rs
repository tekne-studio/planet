//! What grows on the ground: trees and shrubs where it is grass or forest,
//! grown from the world's seed. Every machine grows the same plants in the
//! same places, so nothing of them is stored or sent.
//!
//! - [`field`]: what kind of place a point is, a meadow, a shrubland or a
//!   wood, and how much grows there;
//! - [`kinds`]: what may grow, as data;
//! - [`bloom`]: where flowers bloom, in beds;
//! - [`lsystem`]: how a kind branches;
//! - [`shape`]: the room it takes, carved from its branches;
//! - [`spot`]: where each plant stands;
//! - [`grove`]: how a wood is grouped, and where bushes gather;
//! - [`tree`]: which tree a seedling grows into, how big and which way turned;
//! - [`bush`]: where each bush stands;
//! - [`grown`]: a tree or a bush, and the trunk a body meets;
//! - [`model`]: the models trees are drawn from, and their trunks;
//!   [`mesh`]: the meshes they are drawn with.
//!
//! A world's kinds come in [`VARIANTS`] shapes each, grown once for it; a
//! plant is one of them, turned. Where it stands is read from the ground
//! the generator makes, before what is built over it.

mod bloom;
mod bush;
mod field;
mod grove;
mod grown;
mod kinds;
mod lsystem;
mod mesh;
mod model;
mod shape;
mod spot;
mod stream;
mod tree;

use topology::Sector;

use spot::Placing;
use stream::Stream;
use worldgen::{Direction, Generator, Sample};

pub use bloom::{Bed, Beds};
pub use grown::{Grown, SUNK_M, TRUNK_REACH};
pub use kinds::Petals;
pub use mesh::meshes;
pub use shape::{Shape, TALLEST};

/// Shapes grown of each kind.
pub const VARIANTS: u16 = 16;
const VARIANT: u64 = 0x5_3000;
const ELDER: u64 = 0x5_3100;
/// The share of the ground crowns cover where every spot holds a plant.
const CROWNS: f64 = 0.6;

/// How much of the ground the crowns cover over a square of it
/// ([`Flora::canopy`]), at the points a reader samples it. The field turns
/// slowly, so its turns are read at a lattice of those points no finer than
/// its corners, and blended between; the ground leans it at each point, so
/// the wood follows the ground the reader draws.
pub struct Canopy<'a> {
    generator: &'a Generator,
    /// Samples between two lattice points, along each side.
    step: u32,
    /// Lattice cells along each side.
    cells: u32,
    /// The field's turn at each lattice point, row by row.
    turns: Vec<f64>,
}

impl<'a> Canopy<'a> {
    fn new(
        generator: &'a Generator,
        side_m: f64,
        samples: u32,
        direction: impl Fn([u32; 2]) -> Direction,
    ) -> Self {
        let samples = samples.max(1);
        // As many samples a step as fit in a corner's span, and a whole
        // number of steps along the side.
        let mut step = (f64::from(samples) * field::CORNER_M / side_m).max(1.0) as u32;
        step = step.min(samples);
        while samples % step != 0 {
            step -= 1;
        }
        let cells = samples / step;
        let turns = (0..=cells)
            .flat_map(|j| (0..=cells).map(move |i| [i * step, j * step]))
            .map(|at| field::turn(generator, direction(at)))
            .collect();
        Canopy {
            generator,
            step,
            cells,
            turns,
        }
    }

    /// The share covered at the reader's sample `[i, j]`, where the ground
    /// is as that sample says, `0` where nothing grows.
    pub fn at(&self, at: [u32; 2], ground: Sample) -> f64 {
        let (step, cells) = (self.step, self.cells);
        let [ci, cj] = at.map(|k| (k / step).min(cells - 1));
        let [fi, fj] = [(at[0], ci), (at[1], cj)]
            .map(|(k, c)| f64::from(k.saturating_sub(c * step)) / f64::from(step));
        let turn = |i: u32, j: u32| self.turns[(j * (cells + 1) + i) as usize];
        let low = turn(ci, cj) + (turn(ci + 1, cj) - turn(ci, cj)) * fi;
        let high = turn(ci, cj + 1) + (turn(ci + 1, cj + 1) - turn(ci, cj + 1)) * fi;
        let turn = low + (high - low) * fj;
        spot::density(field::placed(self.generator, turn, ground)) * CROWNS
    }
}

/// What grows on one world: the shapes of its kinds, grown from its seed.
#[derive(Clone, Debug)]
pub struct Flora {
    shapes: Vec<Shape>,
}

impl Flora {
    /// Grows every variant of every kind for the world a generator makes,
    /// each from its own stream of the seed.
    pub fn grow(generator: &Generator) -> Flora {
        let seed = generator.recipe().seed;
        let shapes = (0..kinds::KINDS.len() as u16)
            .flat_map(|kind| {
                let mut stream = Stream::new(&[seed ^ ELDER, u64::from(kind)]);
                let elder = stream.below(u32::from(VARIANTS)) as u16;
                (0..VARIANTS).map(move |variant| (kind, variant, variant == elder))
            })
            .map(|(kind, variant, elder)| {
                let mut stream =
                    Stream::new(&[seed ^ VARIANT, u64::from(kind), u64::from(variant)]);
                let kind = &kinds::KINDS[usize::from(kind)];
                let [least, most, eldest] = kind.sizes;
                let size = match elder {
                    true => eldest,
                    false => least + (most - least) * stream.unit(),
                };
                // A plant grows its size from the ground; its roots go as
                // deep whatever its size, its trunk carried down to them.
                let mut growth = lsystem::grow(&kind.rule, [0.5, 0.5, 0.0], size, &mut stream);
                // A plant whose wood hides in its leaves has no trunk to
                // stand on: it stands on its lowest masses, sunk into the
                // ground by its share of their height and none deeper.
                if let Some(sunk) = kind.look.sunk {
                    let crown = shape::crown(&growth.leaves, kind.look.squash);
                    let depth = crown
                        .iter()
                        .map(|puff| puff.middle[2] - puff.radii[1] * (1.0 - sunk))
                        .fold(f64::INFINITY, f64::min);
                    if depth.is_finite() {
                        growth.lower(depth);
                    }
                }
                if let Some(&first) = growth.segments.first() {
                    let roots = lsystem::Segment {
                        from: [0.5, 0.5, -f64::from(shape::ROOTS)],
                        to: first.from,
                        radius: first.radius,
                    };
                    growth.segments.insert(0, roots);
                }
                Shape::carve(&growth, &kind.look, &mut stream)
            })
            .collect();
        Flora { shapes }
    }

    /// Every shape a plant may have: [`VARIANTS`] of each kind, kind by kind.
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// Every tree sown in a square of a sector, `side` blocks from `corner`,
    /// before the ground under it has a say, in the order of their spots:
    /// the seedlings that have a trunk, but those a clearing takes. Two
    /// squares agree where they overlap.
    pub fn trees(
        &self,
        generator: &Generator,
        sector: Sector,
        corner: [u32; 2],
        side: u32,
    ) -> Vec<Grown> {
        self.trees_of(&mut Placing::new(generator, self, sector, corner, side))
    }

    /// Every tree of a square, then every bush, as [`Flora::trees`] and
    /// [`Flora::bushes`] have them: asked together, the trees a bush keeps
    /// off are sown once.
    pub fn wood(
        &self,
        generator: &Generator,
        sector: Sector,
        corner: [u32; 2],
        side: u32,
    ) -> Vec<Grown> {
        let mut placing = Placing::new(generator, self, sector, corner, side);
        let mut wood = self.trees_of(&mut placing);
        wood.extend(bush::sown(&mut placing));
        wood
    }

    fn trees_of(&self, placing: &mut Placing<'_>) -> Vec<Grown> {
        spot::seedlings(placing)
            .iter()
            .filter_map(|seedling| {
                let shape = &self.shapes[usize::from(seedling.shape)];
                shape
                    .tree
                    .then(|| tree::grown(placing.generator, shape, seedling))
                    .flatten()
            })
            .collect()
    }

    /// Every bush sown in a square of a sector, `side` blocks from `corner`,
    /// before the ground under it has a say, in the order of their spots:
    /// each at an address of its own, off every other plant's foot. Two
    /// squares agree where they overlap.
    pub fn bushes(
        &self,
        generator: &Generator,
        sector: Sector,
        corner: [u32; 2],
        side: u32,
    ) -> Vec<Grown> {
        bush::sown(&mut Placing::new(generator, self, sector, corner, side))
    }

    /// How much of the ground the crowns cover over a square of it,
    /// `side_m` across, for a reader that samples it at `samples + 1`
    /// points along each side, `[i, j]` toward `direction([i, j])`: one too
    /// far off to draw the plants. The field there, never the plants
    /// themselves.
    pub fn canopy<'a>(
        &self,
        generator: &'a Generator,
        side_m: f64,
        samples: u32,
        direction: impl Fn([u32; 2]) -> Direction,
    ) -> Canopy<'a> {
        Canopy::new(generator, side_m, samples, direction)
    }

    /// Every bed of flowers of a sector that reaches into a square, `side`
    /// blocks from `corner`.
    pub fn beds(&self, generator: &Generator, sector: Sector, corner: [u32; 2], side: u32) -> Beds {
        bloom::beds(generator, sector, corner, side)
    }
}

#[cfg(test)]
mod tests {
    use super::field::Field;
    use super::shape::MAX_REACH;
    use super::spot::{Seedling, density};
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use topology::{Column, Dir};
    use worldgen::{Params, Recipe};

    /// The canopy over a square is the field itself at the points its
    /// lattice reads, and blended between them it strays from the field by
    /// a sliver of a cover that reaches 0.6: the wood far off looks as it
    /// would read point by point.
    #[test]
    fn the_canopy_is_the_field_at_its_lattice() {
        let generator = Generator::new(Recipe::new(1)).unwrap();
        let grid = generator.sphere().blocks();
        let samples = 32;
        // A wood about a kilometre across, on the default seed.
        let wood = topology::place(grid, "0-9AR0000").unwrap().column;
        for side_m in [64.0, 256.0] {
            let side_blocks = side_m / topology::BLOCK_M;
            let direction = |[i, j]: [u32; 2]| {
                let [u, v] = [i, j].map(|k| f64::from(k) / f64::from(samples) * side_blocks);
                grid.direction(topology::SurfacePoint::new(
                    wood.sector,
                    f64::from(wood.u) + u,
                    f64::from(wood.v) + v,
                ))
            };
            let canopy = Canopy::new(&generator, side_m, samples, direction);
            let step = canopy.step;
            assert!(
                step > 1,
                "a {side_m} m square reads its field at fewer points"
            );
            let (mut worst, mut covered): (f64, f64) = (0.0, 0.0);
            for j in 0..=samples {
                for i in 0..=samples {
                    let d = direction([i, j]);
                    let ground = generator.sample(d);
                    let exact = density(field::place(&generator, d, ground)) * CROWNS;
                    let read = canopy.at([i, j], ground);
                    if i % step == 0 && j % step == 0 {
                        assert_eq!(read, exact, "at the lattice point {i}, {j}");
                    }
                    worst = worst.max((read - exact).abs());
                    covered = covered.max(exact);
                }
            }
            assert!(covered > 0.3, "{side_m} m: no wood to read, {covered}");
            assert!(
                worst < 0.04,
                "{side_m} m: strays {worst} between lattice points"
            );
        }
    }

    /// The field, and the chance of a plant it gives, stay in their bounds
    /// wherever they are read and however tall the world is made.
    #[test]
    fn the_field_stays_in_its_bounds() {
        for seed in [0, 1, 0xdead_beef, u64::MAX] {
            for relief_m in [100.0, 1400.0, 5000.0] {
                let recipe = Recipe {
                    params: Params {
                        relief_m,
                        ..Params::default()
                    },
                    ..Recipe::new(seed)
                };
                let generator = Generator::new(recipe).unwrap();
                let side = f64::from(generator.sphere().blocks().side());
                let mut field = Field::new(&generator);
                let mut stream = Stream::new(&[seed]);
                for _ in 0..2000 {
                    let sector = Sector::ALL[stream.below(6) as usize];
                    let place = field.at(sector, stream.unit() * side, stream.unit() * side);
                    assert!((0.0..=1.0).contains(&place.wild), "{place:?}");
                    assert!((0.0..=1.0).contains(&place.growth), "{place:?}");
                    assert!(place.height.is_finite(), "{place:?}");
                    assert!((0.0..=1.0).contains(&density(place)), "{place:?}");
                    let kinds = kinds::KINDS.iter().map(|kind| &kind.habitat);
                    let flowers = kinds::FLOWERS.iter().map(|flower| &flower.habitat);
                    for habitat in kinds.chain(flowers) {
                        let weight = habitat.weight(place);
                        assert!(weight.is_finite() && weight >= 0.0, "{place:?}");
                    }
                }
            }
        }
    }

    /// No shape reaches past what placement keeps apart, nor over the
    /// tallest, and one whose wood hides sinks into the ground its kind's
    /// share of its height: the room it takes is a tree's or a shrub's.
    #[test]
    fn every_shape_stands_within_its_reach() {
        for seed in [0, 1, 0xdead_beef, u64::MAX] {
            let generator = Generator::new(Recipe::new(seed)).unwrap();
            for (index, shape) in Flora::grow(&generator).shapes.iter().enumerate() {
                let kind = &kinds::KINDS[index / usize::from(VARIANTS)];
                assert!(shape.reach <= MAX_REACH);
                assert!((1..=TALLEST as i32).contains(&shape.top), "{shape:?}");
                assert!((1..=2 * MAX_REACH + 1).contains(&shape.wide), "{shape:?}");
                assert_eq!(shape.tree, kind.look.sunk.is_none());
            }
        }
    }

    fn sown(
        flora: &Flora,
        generator: &Generator,
        at: (Sector, [u32; 2]),
        side: u32,
    ) -> Vec<Seedling> {
        spot::seedlings(&mut Placing::new(generator, flora, at.0, at.1, side))
    }

    /// Along every edge of the first sector, the plants on its two sides keep
    /// as far apart as plants anywhere do.
    #[test]
    fn plants_keep_apart_across_a_seam() {
        let generator = Generator::new(Recipe::new(1)).unwrap();
        let flora = Flora::grow(&generator);
        let blocks = generator.sphere().blocks();
        let side = blocks.side();
        let home = Sector::ALL[0];
        let reach = |s: &Seedling| u64::from(flora.shapes[usize::from(s.shape)].reach);
        let mut pairs = 0;
        for k in (64..side - 64).step_by(side as usize / 24) {
            let (far, along) = ((side - 1) as u16, k as u16);
            for (corner, [u, v], dir) in [
                ([side - 32, k], [far, along], Dir::UPos),
                ([0, k], [0, along], Dir::UNeg),
                ([k, side - 32], [along, far], Dir::VPos),
                ([k, 0], [along, 0], Dir::VNeg),
            ] {
                let here = sown(&flora, &generator, (home, corner), 32);
                let over = blocks.step(Column::new(home, u, v), dir).column;
                let low = |x: u16| u32::from(x).saturating_sub(32).min(side - 64);
                let beyond = (over.sector, [low(over.u), low(over.v)]);
                let there = sown(&flora, &generator, beyond, 64);
                for (a, b) in here.iter().flat_map(|a| there.iter().map(move |b| (a, b))) {
                    let apart = blocks.distance_squared(a.root, b.root).unwrap();
                    let reach = reach(a) + reach(b);
                    assert!(apart > reach * reach, "{a:?} and {b:?} meet over the seam");
                    pairs += 1;
                }
            }
        }
        assert!(pairs > 100, "only {pairs} pairs faced over a seam");
    }

    /// How many of the seedlings of a wood stand as trees, a hectare of it at a
    /// time, by where it is; and none stands where no seedling was sown.
    fn hectares(seed: u64) -> BTreeMap<(usize, u32), f64> {
        let generator = Generator::new(Recipe::new(seed)).unwrap();
        let flora = Flora::grow(&generator);
        let side = generator.sphere().blocks().side();
        let mut shares = BTreeMap::new();
        for sector in Sector::ALL {
            for step in 0..576 {
                let corner = [step % 24, step / 24].map(|n| (n + 4) * side / 32);
                let trees = flora.trees(&generator, sector, corner, 200);
                let roots: BTreeSet<Column> = (sown(&flora, &generator, (sector, corner), 200)
                    .iter())
                .filter(|seedling| flora.shapes[usize::from(seedling.shape)].tree)
                .map(|seedling| seedling.root)
                .collect();
                assert!(trees.iter().all(|tree| roots.contains(&tree.root)));
                if roots.len() > 30 {
                    let share = trees.len() as f64 / roots.len() as f64;
                    shares.insert((sector.index(), step), share);
                }
            }
        }
        shares
    }

    const THICK: f64 = 0.8;
    const OPEN: f64 = 0.4;

    /// A tree stands only where a seedling was sown, so what a world has built
    /// keeps the ground it was built on, and a wood opens into clearings: most
    /// of its seedlings stand in one hectare and hardly any in another.
    #[test]
    fn a_tree_stands_where_a_seedling_was_sown() {
        let shares = hectares(1);
        assert!(shares.values().any(|&share| share > THICK), "no wood");
        assert!(shares.values().any(|&share| share < OPEN), "no clearing");
    }

    /// The seed says where a wood opens: what is a clearing of one world is
    /// thick wood in another.
    #[test]
    fn two_seeds_open_their_clearings_in_different_places() {
        let [one, other] = [1, 2].map(hectares);
        let parts = |a: &BTreeMap<_, f64>, b: &BTreeMap<_, f64>| {
            (a.iter()).any(|(at, &share)| share < OPEN && b.get(at).is_some_and(|&b| b > THICK))
        };
        assert!(parts(&one, &other) && parts(&other, &one));
    }
}
