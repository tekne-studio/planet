//! What is built, seen alone: with no planet round it, on a plain floor, in
//! the light of a morning that stays, an eye turning about it. The ground is
//! not streamed, no body is drawn and nothing lives: what a frame draws is
//! the cells and the parts, as the world draws them.

use glam::{DMat3, DQuat, DVec3, Vec3};
use scene::{Camera, VolumeDraw};
use topology::BLOCK_M;
use voxel::{CHUNK, Cell, Span, Volumes};
use worldgen::Generator;

use crate::Seat;
use crate::cells::Cells;
use crate::controller::LOOK_RAD_PER_PX;
use crate::day;

/// Vertical field of view, radians.
const FOV_Y: f32 = 0.8;
const NEAR_M: f32 = 0.05;
/// How high the eye starts over the floor, and how low and high it goes,
/// radians.
const TILT: f64 = 0.42;
const LOWEST: f64 = 0.03;
const HIGHEST: f64 = 1.5;
/// How far off the eye starts, how near and how far it goes, of the distance
/// that takes in a ball round all of it: a build is rarely a ball.
const START: f64 = 0.75;
const NEAREST: f64 = 0.08;
const FARTHEST: f64 = 3.0;
/// How much of the distance a line of zoom keeps.
const LINE: f64 = 0.9;
/// How far the sun has gone from noon, radians: a morning, with shadows.
const MORNING: f64 = -0.75;
/// Blocks of floor past what stands on it, of its longer side, and at least.
const MARGIN: f64 = 0.35;
const MARGIN_MIN: i32 = 12;

/// The view of what is built alone.
pub(crate) struct Alone {
    seat: Seat,
    /// The chunks of the floor under it.
    floor: Volumes,
    chunks: Vec<[i32; 3]>,
    drawn: bool,
    /// The middle of what is seen, up there, and how far off all of it is
    /// seen from.
    middle: DVec3,
    basis: DMat3,
    whole_m: f64,
    /// Where the eye is about the middle.
    turn: f64,
    tilt: f64,
    away: f64,
}

impl Alone {
    /// The view of a box of a seat's cells, its floor under them.
    pub fn of(seat: Seat, span: Span, cells: &Cells, generator: &Generator) -> Alone {
        let size = span.size().map(f64::from);
        let margin = (size[0].max(size[1]) * MARGIN) as i32;
        let margin = margin.max(MARGIN_MIN);
        let z = span.min[2] - 1;
        let slab = Span::between(
            [span.min[0] - margin, span.min[1] - margin, z],
            [span.max[0] + margin, span.max[1] + margin, z],
        );
        let (floor, chunks) = slab_of(slab);
        let corner = |p: [i32; 3]| cells.corner(generator, seat, p);
        let end = span.max.map(|n| n + 1);
        let middle = (corner(span.min) + corner(end)) / 2.0;
        let up = (corner([span.min[0], span.min[1], end[2]]) - corner(span.min)).normalize();
        let east = corner([end[0], span.min[1], span.min[2]]) - corner(span.min);
        let east = (east - up * east.dot(up)).normalize();
        let radius_m = (size.iter().map(|n| n * n).sum::<f64>()).sqrt() * BLOCK_M / 2.0;
        Alone {
            seat,
            floor,
            chunks,
            drawn: false,
            middle,
            basis: DMat3::from_cols(east, up, east.cross(up)),
            whole_m: radius_m.max(2.0) / (f64::from(FOV_Y) / 2.0).sin(),
            turn: 0.6,
            tilt: TILT,
            away: START,
        }
    }

    pub fn middle(&self) -> DVec3 {
        self.middle
    }

    /// Turns the eye as a pointer drags it, and brings it nearer by lines.
    pub fn look(&mut self, look: [f32; 2], zoom: f32) {
        self.turn -= f64::from(look[0]) * LOOK_RAD_PER_PX;
        self.tilt = (self.tilt + f64::from(look[1]) * LOOK_RAD_PER_PX).clamp(LOWEST, HIGHEST);
        self.away = (self.away * LINE.powf(f64::from(zoom))).clamp(NEAREST, FARTHEST);
    }

    pub fn camera(&self, aspect: f32) -> Camera {
        // On a tall view the width is what all of it must fit, and none of it
        // is to spare: the eye starts as far as takes the whole ball in.
        let narrow = (f64::from(aspect) * START).clamp(0.15, 1.0);
        let turned = DQuat::from_rotation_y(self.turn) * DQuat::from_rotation_x(-self.tilt);
        let rotation = DQuat::from_mat3(&self.basis) * turned;
        Camera {
            position: self.middle + rotation * DVec3::Z * (self.whole_m / narrow * self.away),
            rotation,
            fov_y: FOV_Y,
            near: NEAR_M,
        }
    }

    /// How far round its day the sun of the view is: it stands still.
    pub fn sun(&self) -> Vec3 {
        let up = self.basis.y_axis;
        day::sun_toward(up.z.atan2(up.x) + MORNING).as_vec3()
    }

    /// The floor, meshed the first time it is drawn.
    pub fn draw(&mut self, cells: &mut Cells, generator: &Generator) -> VolumeDraw {
        if !self.drawn {
            let sides: Vec<_> = (self.chunks.iter())
                .flat_map(|&chunk| self.floor.faces(chunk))
                .collect();
            cells.lay_floor(self.seat, generator, &sides);
            self.drawn = true;
        }
        cells.floor_drawn(self.seat)
    }
}

/// A slab of cells one thick, and the chunks it is in.
fn slab_of(slab: Span) -> (Volumes, Vec<[i32; 3]>) {
    let bits = seat::PLOT_BITS;
    let side = CHUNK as i32;
    let mut floor = Volumes::new(bits);
    let mut chunks = Vec::new();
    let bottom = slab.min[2].div_euclid(side) * side;
    let along = |axis: usize, bits: u32| slab.min[axis] >> bits..=slab.max[axis] >> bits;
    for x in along(0, bits) {
        for y in along(1, bits) {
            floor.open([x, y], bottom, CHUNK);
        }
    }
    let grain = CHUNK.trailing_zeros();
    for x in along(0, grain) {
        for y in along(1, grain) {
            let chunk = [x * side, y * side, bottom];
            let span = Volumes::chunk_span(chunk);
            let cells = span.cells().map(|at| match slab.contains(at) {
                true => Cell::solid(0),
                false => Cell::AIR,
            });
            floor.restore(span, &cells.collect::<Vec<_>>());
            chunks.push(chunk);
        }
    }
    (floor, chunks)
}
