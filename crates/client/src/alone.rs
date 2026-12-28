//! What is built, seen alone: with no planet round it, on a plain floor, in
//! the light of one hour, by day or by night, an eye turning about it. The ground is
//! not streamed, no body is drawn and nothing lives: what a frame draws is
//! the cells and the parts, as the world draws them. This client's own body
//! may walk it, held up by the floor.

use glam::{DMat3, DQuat, DVec3};
use scene::{Camera, VolumeDraw};
use seat::PLOT_BITS;
use topology::{BLOCK_M, SurfacePoint};
use voxel::Span;
use worldgen::Generator;

use crate::cells::Cells;
use crate::controller::LOOK_RAD_PER_PX;
use crate::seam::Light;
use crate::{Feet, Seat};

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
/// How wide a picture of it is for its height, and how much farther than the
/// nearest that takes it all in its eye is.
const PICTURE: f64 = 16.0 / 9.0;
const ROOM: f64 = 1.08;
/// How much of the distance a line of zoom keeps.
const LINE: f64 = 0.9;
/// How far the sun has gone from noon, radians, by day: a morning, with
/// shadows.
const DAY: f64 = -0.75;
/// And by night: the midnight before, when the sun is under what is seen and
/// its glow past no side of the floor, and the moon is up and nearly full.
const NIGHT: f64 = -core::f64::consts::PI;
/// How high over the ground what is seen alone stands, in blocks: clear of
/// every hill its volumes hold, whose ground is not there.
const ALOFT: i32 = 128;
/// How long a body that left the floor falls before it is taken home,
/// seconds: long enough to see what is built rise away, and short of the
/// ground that is not drawn, [`ALOFT`] under it. Time and not depth, so it
/// is as long under a tall build as under a low one.
const FALL_S: f64 = 2.5;
/// Blocks across the middle of an empty floor the eye takes in.
const EMPTY_BLOCKS: i32 = 24;
/// Blocks of floor past what stands on it, of its longer side, and at least.
const MARGIN: f64 = 0.35;
const MARGIN_MIN: i32 = 12;
/// How far off what is built a body begins to walk it, blocks: on the floor.
const CLEAR: f64 = 8.0;

/// The view of what is built alone.
pub(crate) struct Alone {
    seat: Seat,
    /// The box of what is built, and the ways its `u` and `v` run, unit.
    span: Span,
    ways: [DVec3; 2],
    /// What is seen stands over it: over dry land, as high as the floor.
    home: Feet,
    /// Whether the body walks it.
    walks: bool,
    /// How long that body has been falling under the floor, seconds.
    fallen_s: f64,
    /// Whether it was just opened, and nothing is yet in a hand.
    fresh: bool,
    /// The light it is seen in.
    pub light: Light,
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
    /// Where what is seen alone stands, for a body whose feet are on dry
    /// land: over the middle of their plot, and the box an eye looks at with
    /// nothing there.
    pub fn over(feet: Feet) -> (Feet, Span) {
        let side = 1 << PLOT_BITS;
        let middle = |n: f64| (n.floor() as i32 >> PLOT_BITS) * side + side / 2;
        let [x, y] = [feet.point.u, feet.point.v].map(middle);
        let z = (feet.height_m / BLOCK_M).round() as i32 + ALOFT;
        let half = EMPTY_BLOCKS / 2;
        let home = Feet {
            seat: feet.seat,
            point: SurfacePoint::new(feet.seat.sector(), f64::from(x), f64::from(y)),
            height_m: f64::from(z) * BLOCK_M,
        };
        let empty = Span::between([x - half, y - half, z], [x + half, y + half, z + half]);
        (home, empty)
    }

    /// The view of a box of a seat's cells.
    pub fn of(home: Feet, span: Span, cells: &Cells, generator: &Generator) -> Alone {
        let mut alone = Alone {
            seat: home.seat,
            span,
            ways: [DVec3::X, DVec3::Y],
            home,
            walks: false,
            fallen_s: 0.0,
            fresh: true,
            light: Light::Day,
            middle: DVec3::ZERO,
            basis: DMat3::IDENTITY,
            whole_m: 0.0,
            turn: 0.6,
            tilt: TILT,
            away: START,
        };
        alone.look_at(span, cells, generator);
        alone
    }

    /// Turns about another box of the seat's cells from here on, from the
    /// side and as near as the eye was to the one before, over the same floor.
    pub fn look_at(&mut self, span: Span, cells: &Cells, generator: &Generator) {
        let size = span.size().map(f64::from);
        let corner = |p: [i32; 3]| cells.corner(generator, self.seat, p);
        let end = span.max.map(|n| n + 1);
        let up = (corner([span.min[0], span.min[1], end[2]]) - corner(span.min)).normalize();
        let east = corner([end[0], span.min[1], span.min[2]]) - corner(span.min);
        let east = (east - up * east.dot(up)).normalize();
        let north = corner([span.min[0], end[1], span.min[2]]) - corner(span.min);
        let radius_m = (size.iter().map(|n| n * n).sum::<f64>()).sqrt() * BLOCK_M / 2.0;
        self.middle = (corner(span.min) + corner(end)) / 2.0;
        self.basis = DMat3::from_cols(east, up, east.cross(up));
        self.whole_m = radius_m.max(2.0) / (f64::from(FOV_Y) / 2.0).sin();
        self.ways = [east, north.normalize()];
        self.span = span;
    }

    /// The eye a picture of a box of the seat's cells is taken from: the side
    /// one just opened is seen from, as near as leaves every corner of it in
    /// a picture as wide as [`PICTURE`], whoever walks it and wherever the
    /// eye went.
    pub fn portrait(
        &self,
        span: Span,
        cells: &Cells,
        generator: &Generator,
        aspect: f32,
    ) -> Camera {
        let seen = Alone::of(self.home, span, cells, generator);
        let mut camera = seen.camera(aspect);
        let turned = camera.rotation.inverse();
        let high = (f64::from(FOV_Y) / 2.0).tan();
        // The picture is cut out of the middle of a view wider than it, and
        // out of a narrower one across all of it.
        let wide = high * f64::from(aspect).min(PICTURE);
        let high = wide / PICTURE;
        let far = (0..8).map(|corner| {
            let side = |axis: usize| match corner >> axis & 1 {
                0 => span.min[axis],
                _ => span.max[axis] + 1,
            };
            let at = cells.corner(generator, self.seat, [side(0), side(1), side(2)]);
            let at = turned * (at - seen.middle);
            at.z + f64::max(at.x.abs() / wide, at.y.abs() / high)
        });
        let far = far.fold(2.0, f64::max) * ROOM;
        camera.position = seen.middle + camera.rotation * DVec3::Z * far;
        camera
    }

    /// Lays the floor under what is seen, and opens a volume over each plot
    /// it is under: whole ones, so wherever there is floor there is room to
    /// build in.
    pub fn settle(&self, cells: &mut Cells, generator: &Generator) {
        let floor = floor_under(self.span);
        cells.lay_floor(self.seat, generator, floor);
        let along = |axis: usize| (floor.min[axis]..=floor.max[axis]).step_by(1 << PLOT_BITS);
        let at = |x: i32, y: i32| {
            let middle = |n: i32| f64::from(n + (1 << PLOT_BITS) / 2);
            SurfacePoint::new(self.seat.sector(), middle(x), middle(y))
        };
        let over = along(1).flat_map(|y| along(0).map(move |x| at(x, y)));
        cells.open_all(generator, self.seat, &over.collect::<Vec<_>>());
    }

    /// Whether it was opened since this was last asked.
    pub fn take_fresh(&mut self) -> bool {
        core::mem::take(&mut self.fresh)
    }

    pub fn home(&self) -> Feet {
        self.home
    }

    pub fn walks(&self) -> bool {
        self.walks
    }

    pub fn walk(&mut self, on: bool) {
        self.walks = on;
        self.fallen_s = 0.0;
    }

    /// Counts a fall under the floor, or its end, and says whether it has
    /// gone on for as long as one does ([`FALL_S`]).
    pub fn fell(&mut self, falls: bool, dt: f64) -> bool {
        self.fallen_s = if falls { self.fallen_s + dt } else { 0.0 };
        self.fallen_s >= FALL_S
    }

    /// Where a body begins to walk it: on the floor, on the side the eye is
    /// on, clear of all that is built; and the way it faces, to the middle.
    pub fn start(&self) -> (SurfacePoint, DVec3) {
        let eye = self.camera(1.0).position - self.middle;
        let [x, y] = self.ways.map(|way| eye.dot(way));
        let size = self.span.size().map(|n| f64::from(n) / 2.0);
        // As far as leaves the box by the side the eye is on, then clear.
        let out = f64::min(size[0] / x.abs().max(1e-9), size[1] / y.abs().max(1e-9));
        let far = out + CLEAR / x.hypot(y).max(1e-9);
        let along = |axis: usize, way: f64| f64::from(self.span.min[axis]) + size[axis] + way * far;
        let point = SurfacePoint::new(self.seat.sector(), along(0, x), along(1, y));
        (point, -(self.ways[0] * x + self.ways[1] * y).normalize())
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

    /// How far round its day the sun of the view is, radians: it stands
    /// still.
    pub fn day_angle(&self) -> f64 {
        let up = self.basis.y_axis;
        let from_noon = match self.light {
            Light::Day => DAY,
            Light::Night => NIGHT,
        };
        up.z.atan2(up.x) + from_noon
    }

    /// The floor, to draw.
    pub fn floor(&self, cells: &Cells) -> VolumeDraw {
        cells.floor_drawn(self.seat)
    }
}

/// The floor under a box: a slab one block thick that goes on past it, to
/// the sides of the plots it reaches into.
fn floor_under(span: Span) -> Span {
    let [x, y, _] = span.size().map(f64::from);
    let margin = ((x.max(y) * MARGIN) as i32).max(MARGIN_MIN);
    let z = span.min[2] - 1;
    let first = |n: i32| (n - margin) >> PLOT_BITS << PLOT_BITS;
    let last = |n: i32| ((((n + margin) >> PLOT_BITS) + 1) << PLOT_BITS) - 1;
    Span::between(
        [first(span.min[0]), first(span.min[1]), z],
        [last(span.max[0]), last(span.max[1]), z],
    )
}
