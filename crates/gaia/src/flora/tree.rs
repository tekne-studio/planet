//! Which tree a seedling grows into: its kind, how big it has grown and which
//! way it is turned, from the place it stands in and its own chance. Kinds
//! keep together, old trees stand in the middle of a wood and young ones at
//! its rim, and in a clearing hardly any stands.

use topology::BLOCK_M;
use worldgen::Generator;

use super::VARIANTS;
use super::grove::{self, level, noise, thickness};
use super::grown::{Grown, SCALES};
use super::model::MODELS;
use super::shape::Shape;
use super::spot::Seedling;
use super::stream::Stream;

const TREE: u64 = 0x5_4000;
const FAMILY: u64 = 0x5_4300;

/// The trees, by their number among the models.
const BROAD: u8 = 0;
const SLIM: u8 = 1;
const BENT: u8 = 2;

/// Metres across which a kind keeps together.
const FAMILY_M: f64 = 80.0;
/// How tall a tree grows before its age has a say, metres.
const GROWN_M: [f64; 2] = [6.0, 11.0];

/// The tree a seedling of a shape grows into, `None` where the wood opens
/// into a clearing.
pub(crate) fn grown(generator: &Generator, shape: &Shape, seedling: &Seedling) -> Option<Grown> {
    let root = seedling.root;
    let mut stream = Stream::new(&[
        generator.recipe().seed ^ TREE,
        root.sector.index() as u64,
        u64::from(root.u),
        u64::from(root.v),
    ]);
    let [grown, giant, blend, stray, turn, stays] = core::array::from_fn(|_| stream.unit());
    let at = level(generator, root);
    let thick = thickness(generator, at);
    if !grove::stands(thick, stays) {
        return None;
    }
    let (near, scale) = nearest(shape, seedling.shape);

    let family = noise(generator, FAMILY, FAMILY_M, at)
        + (blend - 0.5) * 0.16
        + if near == SLIM { 0.04 } else { 0.0 };
    let kind = match family {
        // Slim ones alone leave the ground bare: some broad stand among them.
        f if f > 0.6 && stray < 0.68 => SLIM,
        f if f < 0.27 || thick < 0.4 && stray < 0.4 => BENT,
        _ => BROAD,
    };
    // Old in the middle of a wood, young at its rim, a few of them giants.
    let age = 0.66 + 0.34 * thick + 0.3 * (grown - 0.5);
    let giant = if giant > 0.94 { 1.35 } else { 1.0 };
    let slim = if kind == SLIM { 1.35 } else { 1.0 };
    let top = |kind: u8| MODELS[usize::from(kind)].top;
    let tall = (scale * top(near)).clamp(GROWN_M[0], GROWN_M[1]) * age * giant * slim;
    Some(Grown {
        root,
        kind,
        scale: (tall / top(kind)).clamp(SCALES[0], SCALES[1]),
        turn: turn * core::f64::consts::TAU,
        footing: seedling.footing,
    })
}

/// The model a shape is nearest to, and its scale to be as big.
fn nearest(shape: &Shape, index: u16) -> (u8, f64) {
    let tall = f64::from(shape.top) * BLOCK_M;
    let wide = f64::from(shape.wide) * BLOCK_M / 2.0;
    let kind = match index / VARIANTS {
        0 if tall / wide < 2.34 => BENT,
        _ if tall / wide < 3.6 => BROAD,
        _ => SLIM,
    };
    let model = &MODELS[usize::from(kind)];
    let [up, out] = [tall / model.top, wide / model.wide];
    (kind, libm::cbrt(up * up * out).clamp(0.4, 1.8))
}
