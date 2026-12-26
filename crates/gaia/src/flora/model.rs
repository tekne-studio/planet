//! The models trees and bushes are drawn from, as `scripts/trees.ts` lays
//! their files: what a client draws whole, and where the drawn trunk stands,
//! which is the wall a body meets.
//!
//! A file, little endian, is a header, then columns: the places its wood's
//! quads share, the quads by their corners among them, its hearts and its
//! leaves. The trunk's quads come first, ring by ring from under the ground.

use std::sync::LazyLock;

/// Metres a whole of 16 bits spans, either way.
const SPAN: f64 = 16.0;
/// Bytes before the columns.
const HEADER: usize = 56;

/// A slice of a drawn trunk, metres from its foot: `y` is up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ring {
    pub middle: [f64; 3],
    pub radius: f64,
}

/// A tree or a bush as it is drawn, at a scale of one.
#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    /// How high it stands and how far it reaches from its axis, metres.
    pub top: f64,
    pub wide: f64,
    /// Its trunk, from under the ground up.
    trunk: Vec<Ring>,
}

/// Every tree's model, by [`super::Tree::kind`].
pub(crate) static TREES: LazyLock<[Model; 3]> = LazyLock::new(|| {
    [
        include_bytes!("models/broad.bin").as_slice(),
        include_bytes!("models/slim.bin"),
        include_bytes!("models/bent.bin"),
    ]
    .map(Model::read)
});

/// Every bush's model, by [`super::Bush::kind`].
pub(crate) static BUSHES: LazyLock<[Model; 3]> = LazyLock::new(|| {
    [
        include_bytes!("models/bush-round.bin").as_slice(),
        include_bytes!("models/bush-low.bin"),
        include_bytes!("models/bush-arching.bin"),
    ]
    .map(Model::read)
});

impl Model {
    fn read(file: &[u8]) -> Model {
        let float = |k: usize| f32::from_le_bytes(file[k * 4..][..4].try_into().expect("a header"));
        let count =
            |k: usize| usize::from(u16::from_le_bytes([file[44 + k * 2], file[45 + k * 2]]));
        let [places, quads, sides, rings] = [0, 1, 4, 5].map(count);
        let mut columns = Columns(&file[HEADER..]);
        let place: [Vec<i32>; 3] = core::array::from_fn(|_| columns.steps(places));
        let corner: [Vec<i32>; 4] = core::array::from_fn(|_| columns.steps(quads));
        let trunk = (0..rings)
            .map(|ring| {
                // A quad's first corner is on its lower ring and its last
                // over it, so the top ring is read from under it.
                let (row, side) = match ring + 1 < rings {
                    true => (ring, 0),
                    false => (ring - 1, 3),
                };
                Ring::about((0..sides).map(|k| {
                    let at = corner[side][row * sides + k] as usize;
                    [0, 1, 2].map(|axis| f64::from(place[axis][at]) / 32767.0 * SPAN)
                }))
            })
            .collect();
        Model {
            top: f64::from(float(0)),
            wide: f64::from(float(1)),
            trunk,
        }
    }

    /// The trunk where it is cut at a height, metres from its foot: its
    /// lowest ring under it, `None` over it.
    pub(crate) fn trunk_at(&self, height: f64) -> Option<Ring> {
        let height = height.max(self.trunk[0].middle[1]);
        let pair = self
            .trunk
            .windows(2)
            .find(|pair| (pair[0].middle[1]..pair[1].middle[1]).contains(&height))?;
        let [low, high] = [pair[0], pair[1]];
        let t = (height - low.middle[1]) / (high.middle[1] - low.middle[1]);
        let blend = |a: f64, b: f64| a + (b - a) * t;
        Some(Ring {
            middle: [0, 1, 2].map(|k| blend(low.middle[k], high.middle[k])),
            radius: blend(low.radius, high.radius),
        })
    }
}

impl Ring {
    /// The ring some corners stand on.
    fn about(corners: impl ExactSizeIterator<Item = [f64; 3]> + Clone) -> Ring {
        let share = 1.0 / corners.len() as f64;
        let middle = corners.clone().fold([0.0; 3], |sum, at| {
            [0, 1, 2].map(|k| sum[k] + at[k] * share)
        });
        let radius = corners
            .map(|at| {
                let away = [0, 1, 2].map(|k| at[k] - middle[k]);
                libm::sqrt(away.iter().map(|d| d * d).sum()) * share
            })
            .sum();
        Ring { middle, radius }
    }
}

/// The columns of a file, read one after another.
struct Columns<'a>(&'a [u8]);

impl<'a> Columns<'a> {
    fn bytes(&mut self, n: usize) -> &'a [u8] {
        let (own, rest) = self.0.split_at(n);
        self.0 = rest;
        own
    }

    /// Whole numbers kept as steps, each from the one before, the low bytes
    /// of all of them and then the high.
    fn steps(&mut self, n: usize) -> Vec<i32> {
        let [low, high] = [self.bytes(n), self.bytes(n)];
        let mut at = 0;
        low.iter()
            .zip(high)
            .map(|(&low, &high)| {
                let step = i32::from(u16::from_le_bytes([low, high]));
                at += (step >> 1) ^ -(step & 1);
                at
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tree's trunk rises from under the ground to over a person's
    /// head, thinner as it goes, and never leaves its crown.
    #[test]
    fn a_trunk_rises_from_under_the_ground() {
        for model in TREES.iter() {
            assert!(model.trunk[0].middle[1] < -1.0, "its foot is in the ground");
            assert!(model.trunk_at(4.0).is_some(), "it stands over a head");
            assert!(model.trunk_at(model.top).is_none(), "it ends in its crown");
            for pair in model.trunk[1..].windows(2) {
                assert!(pair[1].middle[1] > pair[0].middle[1], "{pair:?}");
                assert!(pair[1].radius < pair[0].radius, "{pair:?}");
            }
            let foot = model.trunk_at(0.0).unwrap();
            assert!((0.3..1.0).contains(&foot.radius), "{foot:?}");
        }
    }
}
