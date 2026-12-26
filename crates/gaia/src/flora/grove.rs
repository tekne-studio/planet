//! How a wood is grouped: it opens and closes every hundred metres or so,
//! into groups of trees and the clearings between them, and bushes gather in
//! clumps along the rims.

use topology::{Column, Vec3, vec3};
use worldgen::Generator;

use super::stream::Stream;

const CROWD: [u64; 2] = [0x5_4100, 0x5_4200];
const CLUMP: u64 = 0x5_4400;
/// Metres across which a wood opens and closes, across which its rims turn,
/// and across which bushes gather.
const CROWD_M: [f64; 2] = [95.0, 30.0];
const CLUMP_M: f64 = 19.0;
/// How crowded a place is where the first trees stand and where they stand
/// as thick as they can.
const THICK: [f64; 2] = [0.31, 0.55];
/// The chance a tree stands alone in a clearing.
const LONE: f64 = 0.04;
/// How crowded a rim is at its middle, and how far from that it ends.
const RIM: [f64; 2] = [0.385, 0.09];

/// Where a column stands at the sea, metres from the planet's middle: a
/// height moves no wood.
pub(crate) fn level(generator: &Generator, column: Column) -> Vec3 {
    let sphere = generator.sphere();
    vec3::scale(sphere.blocks().column_direction(column), sphere.radius_m())
}

/// How crowded with trees a place is, 0 to 1.
fn crowd(generator: &Generator, at: Vec3) -> f64 {
    let [wide, fine] = [0, 1].map(|k| noise(generator, CROWD[k], CROWD_M[k], at));
    0.6 * wide + 0.4 * fine
}

/// How thick a wood is at a place, 0 to 1: nothing in a clearing.
pub(crate) fn thickness(generator: &Generator, at: Vec3) -> f64 {
    ((crowd(generator, at) - THICK[0]) / (THICK[1] - THICK[0])).clamp(0.0, 1.0)
}

/// Whether a tree stands where a wood is so thick, by its own roll, 0 to 1:
/// the one rule that opens a clearing, where one here and there still does.
pub(crate) fn stands(thickness: f64, roll: f64) -> bool {
    roll < LONE + 1.5 * thickness
}

/// How thick bushes gather at a place, 0 to 1: in clumps along a wood's rim.
pub(crate) fn thicket(generator: &Generator, at: Vec3) -> f64 {
    let clump = ((noise(generator, CLUMP, CLUMP_M, at) - 0.4) / 0.2).clamp(0.0, 1.0);
    if clump == 0.0 {
        return 0.0;
    }
    let off = (crowd(generator, at) - RIM[0]).abs() / RIM[1];
    clump * libm::sqrt((1.0 - off).max(0.0))
}

/// A slow noise over a world, 0 to 1, that turns every so many metres.
pub(crate) fn noise(generator: &Generator, which: u64, turns_m: f64, at: Vec3) -> f64 {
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
