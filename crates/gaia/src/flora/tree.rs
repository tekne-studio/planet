//! Which tree a plant is: its kind, how big it has grown and which way it is
//! turned, from the place it stands in and its own chance. Kinds keep
//! together, old trees stand in the middle of a wood and young ones at its
//! rim. What draws a tree and what a body meets of it both ask here.

use core::ops::Range;

use topology::{BLOCK_M, Column, QuadSphere, SurfacePoint, Vec3, vec3};
use worldgen::Generator;

use super::model::{Model, TREES};
use super::shape::{ROOTS, Shape};
use super::stream::Stream;
use super::{Plant, VARIANTS};

const TREE: u64 = 0x5_4000;
const CROWD: [u64; 2] = [0x5_4100, 0x5_4200];
const FAMILY: u64 = 0x5_4300;

/// The trees, by their number among the models.
const BROAD: u8 = 0;
const SLIM: u8 = 1;
const BENT: u8 = 2;

/// Metres across which a wood opens and closes: its groups and clearings,
/// and the finer turns of their rims; and across which a kind keeps together.
const CROWD_M: [f64; 2] = [95.0, 30.0];
const FAMILY_M: f64 = 80.0;
/// How crowded a place is where the first trees stand and where they stand
/// as thick as they can.
const THICK: [f64; 2] = [0.31, 0.55];
/// How tall a tree grows before its age has a say, metres.
const GROWN_M: [f64; 2] = [6.0, 11.0];
/// The least and the most a model is scaled.
const SCALES: [f64; 2] = [0.4, 1.7];
/// How deep a tree's foot stands in the ground, metres.
pub const SUNK_M: f64 = 0.15;
/// Points a side a trunk is looked for in, over a column.
const LOOKS: i32 = 4;

/// The tree a plant is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tree {
    /// Which of the models: broad, slim or bent.
    pub kind: u8,
    /// Against its model.
    pub scale: f64,
    /// Turned about its foot from `u` toward `v`, radians.
    pub turn: f64,
}

impl Tree {
    /// The tree a plant of a shape is, rooted in a column.
    pub(crate) fn of(generator: &Generator, shape: &Shape, plant: Plant) -> Tree {
        let root = plant.root.column;
        let mut stream = Stream::new(&[
            generator.recipe().seed ^ TREE,
            root.sector.index() as u64,
            u64::from(root.u),
            u64::from(root.v),
        ]);
        let [grown, giant, blend, stray, turn] = core::array::from_fn(|_| stream.unit());
        let at = level(generator, root);
        let thick = thickness(generator, at);
        let (near, scale) = nearest(shape, plant.shape);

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
        let top = |kind: u8| TREES[usize::from(kind)].top;
        let tall = (scale * top(near)).clamp(GROWN_M[0], GROWN_M[1]) * age * giant * slim;
        Tree {
            kind,
            scale: (tall / top(kind)).clamp(SCALES[0], SCALES[1]),
            turn: turn * core::f64::consts::TAU,
        }
    }

    pub(crate) fn model(&self) -> &'static Model {
        &TREES[usize::from(self.kind)]
    }

    /// The columns its drawn trunk fills, as offsets from its root's, with
    /// the layers it fills them in, from the root block's: in each layer
    /// those it covers half of, and where it is too thin for that the one it
    /// covers most. A bent trunk that comes back over a column has it twice.
    pub fn trunk(&self, sphere: QuadSphere, root: Column) -> Vec<([i32; 2], Range<i32>)> {
        let axes = Axes::at(sphere, root, self.turn);
        let mut columns: Vec<([i32; 2], Range<i32>)> = Vec::new();
        for layer in -ROOTS.. {
            // The ground runs somewhere through the root block: its middle.
            let up_m = f64::from(layer) * BLOCK_M + SUNK_M;
            let Some(cut) = self.model().trunk_at(up_m / self.scale) else {
                break;
            };
            let [x, _, z] = cut.middle.map(|m| m * self.scale);
            let radius = cut.radius * self.scale;
            let middle = axes.blocks([x, z]);
            let reach = axes.reach(radius);
            let span = |k: usize| {
                let [low, high] = [-reach[k], reach[k]].map(|by| libm::floor(middle[k] + by + 0.5));
                low as i32..=high as i32
            };
            let covered = span(1).flat_map(|v| span(0).map(move |u| [u, v]));
            let covered: Vec<_> = covered
                .map(|column| (column, axes.covered(column, [x, z], radius)))
                .collect();
            let most = covered.iter().map(|&(_, looks)| looks).max().unwrap_or(0);
            let least = most.clamp(1, LOOKS * LOOKS / 2);
            for (column, _) in covered.into_iter().filter(|&(_, looks)| looks >= least) {
                match (columns.iter_mut()).find(|(at, layers)| *at == column && layers.end == layer)
                {
                    Some((_, layers)) => layers.end = layer + 1,
                    None => columns.push((column, layer..layer + 1)),
                }
            }
        }
        columns
    }
}

/// The ground about a root, flat: a turned tree's axes against the grid's,
/// which are drawn together toward a sector's corner.
struct Axes {
    /// Metres along the tree's `x` and `z` for a block along `u` and `v`.
    u: [f64; 2],
    v: [f64; 2],
}

impl Axes {
    fn at(sphere: QuadSphere, root: Column, turn: f64) -> Axes {
        let ground = sphere.blocks().tangents(SurfacePoint::center_of(root));
        let side = vec3::normalize(ground.du);
        let across = vec3::cross(ground.up, side);
        let (sin, cos) = libm::sincos(turn);
        let x = vec3::add(vec3::scale(side, cos), vec3::scale(across, sin));
        let z = vec3::cross(x, ground.up);
        let metres = |a: Vec3| {
            let a = vec3::scale(a, sphere.radius_m());
            [vec3::dot(a, x), vec3::dot(a, z)]
        };
        Axes {
            u: metres(ground.du),
            v: metres(ground.dv),
        }
    }

    /// A place about the tree's foot, metres along its axes, in blocks along
    /// the grid's from the middle of its root's column.
    fn blocks(&self, [x, z]: [f64; 2]) -> [f64; 2] {
        let [u, v] = [self.u, self.v];
        let whole = u[0] * v[1] - u[1] * v[0];
        [(x * v[1] - z * v[0]) / whole, (z * u[0] - x * u[1]) / whole]
    }

    /// How far a ring reaches from its middle along `u` and `v`, in blocks.
    fn reach(&self, radius: f64) -> [f64; 2] {
        let [u, v] = [self.u, self.v];
        let whole = (u[0] * v[1] - u[1] * v[0]).abs();
        [v, u].map(|other| radius * libm::hypot(other[0], other[1]) / whole)
    }

    /// How many of the points looked at over a column stand in a ring.
    fn covered(&self, column: [i32; 2], middle: [f64; 2], radius: f64) -> i32 {
        let looks = (0..LOOKS).flat_map(|j| (0..LOOKS).map(move |i| [i, j]));
        looks
            .filter(|look| {
                let [u, v] = [0, 1].map(|k| {
                    f64::from(column[k]) + (f64::from(look[k]) + 0.5) / f64::from(LOOKS) - 0.5
                });
                let away = [0, 1].map(|k| u * self.u[k] + v * self.v[k] - middle[k]);
                away[0] * away[0] + away[1] * away[1] <= radius * radius
            })
            .count() as i32
    }
}

/// The model a shape is nearest to, and its scale to be as big.
fn nearest(shape: &Shape, index: u16) -> (u8, f64) {
    let tall = f64::from(shape.low()[2] + shape.size()[2] as i32) * BLOCK_M;
    let wide = f64::from(shape.size()[0].max(shape.size()[1])) * BLOCK_M / 2.0;
    let kind = match index / VARIANTS {
        0 if tall / wide < 2.34 => BENT,
        _ if tall / wide < 3.6 => BROAD,
        _ => SLIM,
    };
    let model = &TREES[usize::from(kind)];
    let [up, out] = [tall / model.top, wide / model.wide];
    (kind, libm::cbrt(up * up * out).clamp(0.4, 1.8))
}

/// Where a column stands at the sea, metres from the planet's middle: a
/// height moves no wood.
fn level(generator: &Generator, column: Column) -> Vec3 {
    let sphere = generator.sphere();
    vec3::scale(sphere.blocks().column_direction(column), sphere.radius_m())
}

/// How thick a wood is at a place, 0 to 1: nothing in a clearing.
fn thickness(generator: &Generator, at: Vec3) -> f64 {
    let [wide, fine] = [0, 1].map(|k| noise(generator, CROWD[k], CROWD_M[k], at));
    let crowd = 0.6 * wide + 0.4 * fine;
    ((crowd - THICK[0]) / (THICK[1] - THICK[0])).clamp(0.0, 1.0)
}

/// A slow noise over a world, 0 to 1, that turns every so many metres.
fn noise(generator: &Generator, which: u64, turns_m: f64, at: Vec3) -> f64 {
    let seed = generator.recipe().seed ^ which;
    let at = at.map(|x| x / turns_m);
    let cell = at.map(libm::floor);
    let [x, y, z] = [0, 1, 2].map(|k| {
        let t = at[k] - cell[k];
        t * t * (3.0 - 2.0 * t)
    });
    let corner = |step: [i64; 3]| {
        let [x, y, z] = [0, 1, 2].map(|k| (cell[k] as i64 + step[k]) as u64);
        Stream::new(&[seed, x, y, z]).unit()
    };
    let blend = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let line = |j, k| blend(corner([0, j, k]), corner([1, j, k]), x);
    let face = |k| blend(line(0, k), line(1, k), y);
    blend(face(0), face(1), z)
}

#[cfg(test)]
mod tests {
    use super::super::Flora;
    use super::*;
    use topology::Sector;
    use worldgen::Recipe;

    /// How far two shapes of the ground part, the trunk drawn and the columns
    /// it fills, over the layers a person's body meets: how far the drawn
    /// one stands out of its columns, and they out of it, metres.
    fn parted(tree: &Tree, sphere: QuadSphere, root: Column) -> [f64; 2] {
        let axes = Axes::at(sphere, root, tree.turn);
        let trunk = tree.trunk(sphere, root);
        let metres = |[u, v]: [f64; 2]| [0, 1].map(|k| u * axes.u[k] + v * axes.v[k]);
        let mut worst: [f64; 2] = [0.0; 2];
        for layer in 0..4 {
            let height = (f64::from(layer) * BLOCK_M + SUNK_M) / tree.scale;
            let cut = tree.model().trunk_at(height).expect("a trunk that tall");
            let middle = [cut.middle[0], cut.middle[2]].map(|m| m * tree.scale);
            let radius = cut.radius * tree.scale;
            let filled: Vec<[i32; 2]> = (trunk.iter())
                .filter(|(_, layers)| layers.contains(&layer))
                .map(|&(column, _)| column)
                .collect();
            assert!(
                !filled.is_empty(),
                "layer {layer} of {tree:?} lets a body in"
            );
            for k in 0..32 {
                let (sin, cos) = libm::sincos(f64::from(k) / 32.0 * core::f64::consts::TAU);
                let rim = axes.blocks([middle[0] + cos * radius, middle[1] + sin * radius]);
                let out = filled.iter().map(|column| {
                    let near = [0, 1].map(|k| {
                        let c = f64::from(column[k]);
                        rim[k] - rim[k].clamp(c - 0.5, c + 0.5)
                    });
                    let [x, z] = metres(near);
                    libm::hypot(x, z)
                });
                worst[0] = worst[0].max(out.fold(f64::INFINITY, f64::min));
            }
            for [u, v] in filled {
                for corner in [[-0.5, -0.5], [0.5, -0.5], [-0.5, 0.5], [0.5, 0.5]] {
                    let at = metres([f64::from(u) + corner[0], f64::from(v) + corner[1]]);
                    let away = libm::hypot(at[0] - middle[0], at[1] - middle[1]);
                    worst[1] = worst[1].max(away - radius);
                }
            }
        }
        worst
    }

    /// A body meets a tree where it is drawn, in the middle of a sector and
    /// by its corners alike. Columns tell no nearer than this: a trunk may
    /// stand in half of one it does not fill, and touch one it does by a
    /// corner, a column's diagonal from the other.
    #[test]
    fn a_tree_stops_a_body_where_its_trunk_is_drawn() {
        let generator = Generator::new(Recipe::new(1)).unwrap();
        let flora = Flora::grow(&generator);
        let sphere = generator.sphere();
        let side = sphere.blocks().side();
        let mut parts: Vec<[f64; 2]> = Vec::new();
        for sector in Sector::ALL {
            for from in [64, side / 2, side - 1088] {
                for plant in flora.plants(&generator, sector, [from; 2], 1024) {
                    let Some(tree) = flora.tree(&generator, plant) else {
                        continue;
                    };
                    parts.push(parted(&tree, sphere, plant.root.column));
                }
            }
        }
        assert!(parts.len() > 1000, "{} trees", parts.len());
        for (k, most) in [(0, 0.4), (1, 0.72)] {
            let mut by: Vec<f64> = parts.iter().map(|p| p[k]).collect();
            by.sort_by(f64::total_cmp);
            let [middle, last] = [by[by.len() / 2], by[by.len() - 1]];
            println!("{} trees: {middle:.2} m, at worst {last:.2} m", by.len());
            assert!(last < most, "parts by {last} m");
        }
    }
}
