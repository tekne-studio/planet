//! What grows on the ground: a tree or a bush, by its model, where it is
//! rooted, how big it is and which way it is turned. What draws one, what a
//! body meets of it and what clears it for what is built all read this.

use core::ops::Range;

use topology::{Address, BLOCK_M, Column, QuadSphere, SurfacePoint, Vec3, vec3};
use worldgen::Generator;

use super::model::{MODELS, Model, TREES};
use super::shape::ROOTS;
use super::spot;

/// How deep a plant's foot stands in the ground, metres.
pub const SUNK_M: f64 = 0.15;
/// The least and the most a model is scaled.
pub(crate) const SCALES: [f64; 2] = [0.4, 1.7];
/// Points a side a trunk is looked for in, over a column.
const LOOKS: i32 = 4;

/// A plant as sown, before the ground under it has a say: the seed and the
/// field alone decide it, so any reader of the ground, in full detail or as
/// a far patch holds it, grows the same ones.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grown {
    /// The column it is rooted in.
    pub root: Column,
    /// Which of [`super::meshes`] it is drawn with.
    pub kind: u8,
    /// Against its model.
    pub scale: f64,
    /// Turned about its foot from `u` toward `v`, radians.
    pub turn: f64,
    /// Against how upright the ground must be, a share of the way from steep
    /// to gentle.
    pub(crate) footing: f64,
}

/// Blocks past which, either way from the column its root is in, no trunk
/// fills one.
pub const TRUNK_REACH: i32 = 8;

impl Grown {
    /// One the ground took, by what a reader keeps of it.
    pub fn standing(root: Column, kind: u8, [scale, turn]: [f64; 2]) -> Grown {
        Grown {
            root,
            kind,
            scale,
            turn,
            footing: 0.0,
        }
    }

    /// Whether it is a tree, whose trunk stops a body: a bush is walked
    /// through.
    pub fn is_tree(&self) -> bool {
        usize::from(self.kind) < TREES
    }

    /// The block it rises from, if the ground under it in full detail, with
    /// what is built, takes it.
    pub fn rooted(&self, generator: &Generator) -> Option<Address> {
        spot::rooted(generator, self.root, self.footing)
    }

    /// How high it stands over its foot, metres.
    pub fn top_m(&self) -> f64 {
        self.model().top * self.scale
    }

    pub(crate) fn model(&self) -> &'static Model {
        &MODELS[usize::from(self.kind)]
    }

    /// The columns its drawn trunk fills, as offsets from its root's, with
    /// the layers it fills them in, from the root block's: in each layer
    /// those it covers half of, and where it is too thin for that the one it
    /// covers most. A bent trunk that comes back over a column has it twice,
    /// and a bush has none.
    pub fn trunk(&self, sphere: QuadSphere) -> Vec<([i32; 2], Range<i32>)> {
        let axes = Axes::at(sphere, self.root, self.turn);
        let mut columns: Vec<([i32; 2], Range<i32>)> = Vec::new();
        if !self.is_tree() {
            return columns;
        }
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

#[cfg(test)]
mod tests {
    use super::super::Flora;
    use super::*;
    use topology::Sector;
    use worldgen::Recipe;

    /// What clears the plants about a thing built looks no higher than the
    /// tallest of them.
    #[test]
    fn none_stands_over_the_tallest() {
        let top = MODELS.iter().map(|model| model.top).fold(0.0, f64::max);
        assert!(top * SCALES[1] < f64::from(super::super::TALLEST) * BLOCK_M);
    }

    /// What is built is looked for no farther from a root than a trunk goes.
    #[test]
    fn no_trunk_goes_past_its_reach() {
        for bits in [11, 16] {
            let sphere = QuadSphere::new(bits).unwrap();
            let side = sphere.blocks().side();
            for (kind, at, turn) in (0..TREES as u8).flat_map(|kind| {
                let places = [1, side / 3, side / 2, side - 2].map(|at| at as u16);
                places.into_iter().flat_map(move |at| {
                    (0..16).map(move |k| (kind, at, f64::from(k) / 16.0 * core::f64::consts::TAU))
                })
            }) {
                let root = Column::new(Sector::ALL[0], at, (side / 2) as u16);
                let tree = Grown::standing(root, kind, [SCALES[1], turn]);
                for ([u, v], _) in tree.trunk(sphere) {
                    assert!(u.abs().max(v.abs()) <= TRUNK_REACH, "{tree:?} at {u} {v}");
                }
            }
        }
    }

    /// How far two shapes of the ground part, the trunk drawn and the columns
    /// it fills, over the layers a person's body meets: how far the drawn
    /// one stands out of its columns, and they out of it, metres.
    fn parted(tree: &Grown, sphere: QuadSphere) -> [f64; 2] {
        let axes = Axes::at(sphere, tree.root, tree.turn);
        let trunk = tree.trunk(sphere);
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
                for tree in flora.trees(&generator, sector, [from; 2], 1024) {
                    parts.push(parted(&tree, sphere));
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
