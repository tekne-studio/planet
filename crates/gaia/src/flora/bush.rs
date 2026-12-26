//! Where bushes stand. The address is cut into spots of four blocks, finer
//! than the trees', and each draws from its key whether a bush would grow
//! there, where its root is, and its kind and size. A bush is rooted in a
//! column of its own, as a tree is, on ground that takes it, and keeps off
//! the foot of every plant sown before it: so what is built clears each by
//! its own address, and none hangs on another plant's.

use topology::{Column, Grid, Sector};

use super::grove::{level, noise, thicket};
use super::grown::Grown;
use super::model::TREES;
use super::spot::{Placing, Seedling};
use super::stream::Stream;

const BUSH: u64 = 0x5_5000;
const KIND: u64 = 0x5_5100;
/// Blocks a spot spans a side, as a power of two.
const SPOT_BITS: u32 = 2;
/// The chance a spot holds a bush in the thick of a thicket, and anywhere
/// that plants grow.
const THICKET: f64 = 0.4;
const LONE: f64 = 0.007;
/// How near another plant's root a bush's never is, in blocks.
const APART: u64 = 3;
/// Metres across which a kind keeps together.
const KIND_M: f64 = 24.0;
/// The least a model is scaled and how much more it may be.
const SCALES: [f64; 2] = [0.62, 0.62];

/// Every bush whose root stands in a square of a sector, `side` blocks from
/// `corner`, in the order of their spots.
pub(crate) fn sown(placing: &mut Placing<'_>) -> Vec<Grown> {
    let (sector, corner, side) = placing.square;
    let blocks = placing.generator.sphere().blocks();
    let end = corner.map(|c| (c + side).min(blocks.side()));
    let mut bushes = Vec::new();
    for j in corner[1] >> SPOT_BITS..=(end[1] - 1) >> SPOT_BITS {
        for i in corner[0] >> SPOT_BITS..=(end[0] - 1) >> SPOT_BITS {
            let Some(bush) = drawn(placing, sector, [i, j]) else {
                continue;
            };
            let at = [bush.root.u, bush.root.v].map(u32::from);
            if (0..2).all(|k| (corner[k]..end[k]).contains(&at[k]))
                && clear(placing, blocks, bush.root)
            {
                bushes.push(bush);
            }
        }
    }
    bushes
}

/// What a spot would grow, from its key and the place its root is in.
fn drawn(placing: &mut Placing, sector: Sector, spot: [u32; 2]) -> Option<Grown> {
    let generator = placing.generator;
    let seed = generator.recipe().seed;
    let mut stream = Stream::new(&[
        seed ^ BUSH,
        sector.index() as u64,
        u64::from(spot[0]),
        u64::from(spot[1]),
    ]);
    // Most spots hold nothing whatever their place: the roll before it.
    let roll = stream.unit();
    if roll >= THICKET + LONE {
        return None;
    }
    let [u, v] = spot.map(|n| ((n << SPOT_BITS) + stream.below(1 << SPOT_BITS)) as u16);
    let root = Column::new(sector, u, v);
    let growth = placing.place(root).growth;
    if roll >= growth * (THICKET + LONE) {
        return None;
    }
    let at = level(generator, root);
    if roll >= growth * (THICKET * thicket(generator, at) + LONE) {
        return None;
    }
    // Each kind keeps to patches of its own.
    let which = noise(generator, KIND, KIND_M, at) + (stream.unit() - 0.5) * 0.24;
    Some(Grown {
        root,
        kind: TREES as u8 + u8::from(which > 0.44) + u8::from(which > 0.56),
        scale: SCALES[0] + SCALES[1] * stream.unit(),
        turn: stream.unit() * core::f64::consts::TAU,
        footing: stream.unit(),
    })
}

/// Whether no plant is rooted within [`APART`] of a column.
fn clear(placing: &mut Placing, blocks: Grid, root: Column) -> bool {
    placing
        .around(root)
        .iter()
        .all(|&Seedling { root: other, .. }| {
            (blocks.distance_squared(root, other)).is_none_or(|d2| d2 > APART * APART)
        })
}
