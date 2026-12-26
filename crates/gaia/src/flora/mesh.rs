//! What a tree or a bush is drawn with whole: its wood, the dark hearts of
//! its crown and its leaves, laid out from the columns of its file
//! ([`super::model`]).

use core::f32::consts::TAU;

use glam::Vec3;
use scene::{PLANT_SPAN_M, PlantMesh, PlantVertex};

use super::model::{Columns, FILES, HEADER, count, float};

/// The meshes a world's plants are drawn with: the trees by
/// [`super::Tree::kind`], then the bushes by [`super::Bush::kind`].
pub fn meshes() -> [PlantMesh; 6] {
    FILES.map(laid)
}

fn laid(file: &[u8]) -> PlantMesh {
    let [top, wide, middle, radius] = [0, 1, 2, 3].map(|k| float(file, k));
    let [leaf, bark] = [4, 7].map(|at| [0, 1, 2].map(|k| float(file, at + k)));
    let [places, quads, hearts, leaves] = [0, 1, 2, 3].map(|k| count(file, k));
    let mut mesh = PlantMesh {
        vertices: Vec::with_capacity(quads * 4 + hearts * BALL.len() + leaves * 5),
        indices: Vec::with_capacity(quads * 6 + hearts * BALL_FACES.len() + leaves * 9),
        top,
        wide,
        middle,
        radius,
        leaf,
        bark,
    };
    let mut columns = Columns(&file[HEADER..]);
    wood(&mut mesh, &mut columns, places, quads);
    crown(&mut mesh, &mut columns, hearts);
    foliage(&mut mesh, &mut columns, leaves, float(file, 10));
    mesh
}

/// The quads of the wood, by the places their corners share.
fn wood(mesh: &mut PlantMesh, columns: &mut Columns<'_>, places: usize, quads: usize) {
    let place: [Vec<i32>; 3] = core::array::from_fn(|_| columns.steps(places));
    let corners: [Vec<i32>; 4] = core::array::from_fn(|_| columns.steps(quads));
    let normals = columns.normals(quads);
    let [tone, value] = [columns.signed(quads), columns.signed(quads)];
    for quad in 0..quads {
        let corners = corners.iter().map(|corner| PlantVertex {
            position: [0, 1, 2].map(|k| place[k][corner[quad] as usize] as i16),
            corner: [0; 2],
            normal: facing(normals[quad]),
            stroke: [tone[quad], i8::MAX, value[quad], 0],
        });
        add(mesh, corners, &[0, 1, 2, 0, 2, 3]);
    }
}

/// The hearts of the crown, balls that hide its far side.
fn crown(mesh: &mut PlantMesh, columns: &mut Columns<'_>, hearts: usize) {
    let spans: [Vec<i32>; 6] = core::array::from_fn(|_| columns.steps(hearts));
    let balls = (0..hearts).map(|heart| {
        let of = |k: usize| spans[k][heart] as f32 / 32767.0 * PLANT_SPAN_M;
        [0, 3].map(|k| Vec3::new(of(k), of(k + 1), of(k + 2)))
    });
    for [middle, half] in balls {
        let values = columns.signed(BALL.len());
        let corners = BALL.iter().zip(values).map(|(corner, value)| {
            let normal = Vec3::from(*corner).normalize();
            PlantVertex {
                position: whole(middle + normal * half),
                corner: [0; 2],
                normal: facing(normal),
                stroke: [small(-0.2), 0, value, 0],
            }
        });
        add(mesh, corners, &BALL_FACES);
    }
}

/// The leaves, each of five corners even about its rib: a tip, two shoulders
/// and two of its foot, none quite in place, and lighter to its tip. `star`
/// is how wide one is for its length.
fn foliage(mesh: &mut PlantMesh, columns: &mut Columns<'_>, leaves: usize, star: f32) {
    let at: [Vec<i32>; 3] = core::array::from_fn(|_| columns.steps(leaves));
    let normals = columns.normals(leaves);
    let [warm, value] = [columns.signed(leaves), columns.signed(leaves)];
    let [spin, half, long] = [0; 3].map(|_| columns.bytes(leaves));
    let shape = [
        ([1.28, 0.0], 0.07),
        ([0.3, star], 0.0),
        ([-0.72, star * 0.62], -0.05),
        ([-0.72, -star * 0.62], -0.05),
        ([0.3, -star], 0.0),
    ];
    let mut dice = 0x9e37_79b9u32;
    let mut loose = || {
        dice ^= dice << 13;
        dice ^= dice >> 17;
        dice ^= dice << 5;
        0.95 + 0.1 * (dice >> 8) as f32 / (1 << 24) as f32
    };
    for leaf in 0..leaves {
        let middle = Vec3::from([0, 1, 2].map(|k| at[k][leaf] as f32 / 256.0));
        let turn = f32::from(spin[leaf]) / 256.0 * TAU;
        let (sin, cos) = (libm::sinf(turn), libm::cosf(turn));
        let half = f32::from(half[leaf]) / 400.0;
        let long = f32::from(long[leaf]) / 50.0;
        let corners = shape.map(|([x, y], lighter)| {
            let (x, y) = (x * half * long * loose(), y * half * loose());
            PlantVertex {
                position: whole(middle),
                corner: [x * cos - y * sin, x * sin + y * cos]
                    .map(|v| small(v / scene::PLANT_LEAF_M)),
                normal: facing(normals[leaf]),
                stroke: [
                    warm[leaf],
                    0,
                    small(f32::from(value[leaf]) / 127.0 + lighter),
                    i8::MAX,
                ],
            }
        });
        add(mesh, corners.into_iter(), &[0, 1, 4, 1, 2, 4, 2, 3, 4]);
    }
}

fn add(mesh: &mut PlantMesh, corners: impl Iterator<Item = PlantVertex>, faces: &[u16]) {
    let base = mesh.vertices.len() as u16;
    mesh.vertices.extend(corners);
    mesh.indices.extend(faces.iter().map(|k| base + k));
}

fn small(v: f32) -> i8 {
    (v.clamp(-1.0, 1.0) * 127.0).round() as i8
}

fn whole(at: Vec3) -> [i16; 3] {
    at.to_array()
        .map(|v| ((v / PLANT_SPAN_M).clamp(-1.0, 1.0) * 32767.0).round() as i16)
}

fn facing(normal: Vec3) -> [i8; 4] {
    [small(normal.x), small(normal.y), small(normal.z), 0]
}

/// A ball of twenty faces.
const GOLD: f32 = 1.618_034;
const BALL: [[f32; 3]; 12] = [
    [-1.0, GOLD, 0.0],
    [1.0, GOLD, 0.0],
    [-1.0, -GOLD, 0.0],
    [1.0, -GOLD, 0.0],
    [0.0, -1.0, GOLD],
    [0.0, 1.0, GOLD],
    [0.0, -1.0, -GOLD],
    [0.0, 1.0, -GOLD],
    [GOLD, 0.0, -1.0],
    [GOLD, 0.0, 1.0],
    [-GOLD, 0.0, -1.0],
    [-GOLD, 0.0, 1.0],
];
#[rustfmt::skip]
const BALL_FACES: [u16; 60] = [
    0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8,
    3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mesh is whole triangles over its own corners, each of them
    /// within the reach and under the height it says it has.
    #[test]
    fn a_mesh_stays_within_what_it_says() {
        for mesh in meshes() {
            assert_eq!(mesh.indices.len() % 3, 0);
            assert!(
                mesh.indices
                    .iter()
                    .all(|&k| usize::from(k) < mesh.vertices.len())
            );
            for vertex in &mesh.vertices {
                let [x, y, z] = vertex
                    .position
                    .map(|v| f32::from(v) / 32767.0 * PLANT_SPAN_M);
                assert!(y <= mesh.top + 0.01, "{y} over {}", mesh.top);
                // Its roots go wider, and into the ground.
                let away = x.hypot(z);
                assert!(
                    y < 1.0 || away <= mesh.wide + 0.01,
                    "{away} past {}",
                    mesh.wide
                );
            }
        }
    }
}
