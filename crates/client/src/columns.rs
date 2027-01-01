//! What of a 3D model a body meets, when it is met by its shape: its mesh
//! read into columns over its box, each with the spans of its height that
//! are solid.
//!
//! A column keeps how high its surfaces are as they are, so a tread is stood
//! on where it is drawn, and is as wide as it is, so a plate as thin as paper
//! stops who walks into it. What a closed mesh holds is solid, from a side that
//! faces down to one that faces up: a body that comes down fast into a rock is
//! in the rock, and a room, between a floor that faces up and a ceiling that
//! faces down, stays open.
//!
//! A part may be stretched to any size, so the columns are kept at several
//! widths, each twice the last, and a body meets the widest enough for it.

use glam::{DAffine3, DVec2, DVec3, Vec2, Vec3};
use part::Gap;

use crate::parts::gap_within;

/// The columns along the longer side of a model's footprint, at most.
const MOST: u32 = 512;
/// The columns a small model is read in all the same: a part of it may be
/// stretched, and is then met in them.
const SMALL: u32 = 128;
/// How wide the thinnest columns are, at least, in blocks: of the model at its
/// own size, and of a part a body meets however it was stretched. What a body
/// is stopped by is wider than what is drawn by less than two on each side,
/// so a way a person sees through is a way through.
const LEAST: f64 = 0.125;
/// The same for a part that leans, which a body meets by [`LINES`] and not
/// column by column: under it a wall could be between two of them.
const LEANING: f64 = 0.25;
/// The lines along each side of a body's width it meets a leaning part by.
const LINES: i32 = 5;
/// The most columns a model's triangles may cross in all, each counted as
/// often as it is crossed: what reading it costs. A model over it is read in
/// wider columns.
pub(crate) const MAX_CROSSED: u64 = 1 << 19;
/// The fewest columns along the longer side: a model still over
/// [`MAX_CROSSED`] in these has no shape to tell, and is met by its box.
const FEWEST: u32 = 16;

/// Half of a column, as what covers it is counted.
const HALF: f32 = 0.5;

/// A height in the unit box as it is kept, in 65 535ths of it.
const TALL: f32 = u16::MAX as f32;

/// A stretch of a column that is solid, from its bottom to its top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Span {
    /// Its column along `x`.
    x: u16,
    low: u16,
    high: u16,
}

/// The columns of one width: across `x` and `y` of the unit box, and where the
/// spans of each row of them along `x` begin among `spans`, with one more for
/// the end. A row's are in order of their column and then from the bottom, so
/// one with nothing in it costs nothing: a model is mostly air.
#[derive(Debug)]
struct Level {
    size: [u32; 2],
    rows: Vec<u32>,
    spans: Vec<Span>,
}

/// A model's shape, from the thinnest columns to one.
#[derive(Debug)]
pub(crate) struct Columns {
    levels: Vec<Level>,
}

/// What one triangle fills of one column.
struct Piece {
    row: u32,
    span: Span,
    /// The share of the column it covers, seen from over it: more than none
    /// where it faces up, less where it faces down.
    covers: f32,
}

impl Columns {
    /// Reads the triangles of a mesh in the unit box, `x` and `y` across it
    /// from the middle and `z` up from the bottom, of a model `size` blocks
    /// large. `None` for one with too much in it to be told apart.
    pub fn read(at: &[Vec3], triangles: &[u32], size: [f64; 3]) -> Option<Columns> {
        let longer = size[0].max(size[1]);
        let wanted = (longer / LEAST).ceil().min(f64::from(MOST)) as u32;
        let mut along = wanted.next_power_of_two().max(SMALL);
        let across = loop {
            let across = [size[0], size[1]]
                .map(|side| (f64::from(along) * side / longer).log2().round().max(0.0))
                .map(|power| 1 << power as u32);
            if crossed(at, triangles, across) <= MAX_CROSSED {
                break across;
            }
            along /= 2;
            if along < FEWEST {
                return None;
            }
        };
        let mut levels = vec![Level::read(at, triangles, across)];
        while let Some(wider) = levels.last().and_then(Level::wider) {
            levels.push(wider);
        }

        Some(Columns { levels })
    }

    /// What a body standing at `foot` has under its feet and over its head of
    /// the shape, along `up`, as `part::gap_along` says it of a box: `du` and
    /// `dv` are half the body's width along each axis, and `scale` how many
    /// blocks large the part's box is.
    pub fn gap(
        &self,
        scale: [f64; 3],
        inward: &DAffine3,
        foot: DVec3,
        up: DVec3,
        [du, dv]: [DVec3; 2],
        reach: f64,
    ) -> Option<Gap> {
        let (foot_in, up_in) = (inward.transform_point3(foot), inward.transform_vector3(up));
        let way = [du, dv].map(|half| inward.transform_vector3(half));
        // How far across the box a line up the whole of it goes, in columns.
        let fit = self.fit(scale, LEAST, false);
        let across = (up_in.truncate() / up_in.z.abs().max(f64::MIN_POSITIVE)).abs()
            * DVec2::from(fit.level.size.map(f64::from));
        if across.max_element() < 0.5 {
            return fit.over(foot_in, up_in.z, way, reach);
        }
        let fit = self.fit(scale, LEANING, true);
        let share = |n: i32| f64::from(2 * n) / f64::from(LINES - 1) - 1.0;
        let lines = (0..LINES * LINES).map(|n| du * share(n % LINES) + dv * share(n / LINES));
        let solid = |a, b, runs: &mut _| fit.runs(a, b, runs);
        gap_within(solid, inward, foot, up, lines, reach)
    }

    /// The columns a part whose box is `scale` blocks large is met in: the
    /// thinnest no thinner than `least`. A part squeezed along one axis has
    /// thin ones along it, which an upright body asks all of, so the wider
    /// counts; one that leans is asked by lines, a few apart, and both do. An
    /// axis of one column is as wide as the part and no matter here.
    fn fit(&self, scale: [f64; 3], least: f64, leans: bool) -> Fit<'_> {
        let wide = |level: &Level| {
            let mut sides = (0..2)
                .filter(|&i| level.size[i] > 1)
                .map(|i| scale[i] / f64::from(level.size[i]) >= least);
            match leans {
                true => sides.all(|wide| wide),
                false => level.size == [1, 1] || sides.any(|wide| wide),
            }
        };
        let level = self
            .levels
            .iter()
            .find(|level| wide(level))
            .or(self.levels.last())
            .expect("a shape has a level");
        // Half a column, in shares of the box's height.
        let half = scale[0] / f64::from(level.size[0]) / 2.0;
        Fit {
            level,
            half: half / scale[2],
        }
    }
}

/// How many columns the triangles cross, near enough: what each covers, and
/// what its edges go through, so a cable across a model counts as a cable.
fn crossed(at: &[Vec3], triangles: &[u32], size: [u32; 2]) -> u64 {
    let wide = Vec2::new(size[0] as f32, size[1] as f32);
    triangles
        .chunks_exact(3)
        .map(|corners| {
            let [a, b, c] = [0, 1, 2].map(|k| at[corners[k] as usize].truncate() * wide);
            let covers = (b - a).perp_dot(c - a).abs() / 2.0;
            let through = a.max(b).max(c) - a.min(b).min(c);
            1 + (covers + through.element_sum()) as u64
        })
        .sum()
}

impl Level {
    fn read(at: &[Vec3], triangles: &[u32], size: [u32; 2]) -> Level {
        let mut pieces = Vec::new();
        let (mut strip, mut cut) = (Polygon::default(), Polygon::default());
        for corners in triangles.chunks_exact(3) {
            let corners = [0, 1, 2].map(|k| at[corners[k] as usize]);
            // In columns, so an edge between two is a whole number.
            let wide = Vec3::new(size[0] as f32, size[1] as f32, 1.0);
            let corners = corners.map(|corner| (corner + Vec3::new(0.5, 0.5, 0.0)) * wide);
            let whole = Polygon::from(corners);
            let (from, to) = whole.across(1, size[1]);
            for y in from..=to {
                whole.between(1, y, from == to, &mut strip);
                let (from, to) = strip.across(0, size[0]);
                for x in from..=to {
                    strip.between(0, x, from == to, &mut cut);
                    if let Some(span) = cut.tall(x) {
                        pieces.push(Piece {
                            row: y,
                            span,
                            covers: cut.covers(),
                        });
                    }
                }
            }
        }
        Level::gather(size, pieces)
    }

    /// The pieces of every column joined into its spans.
    fn gather(size: [u32; 2], mut pieces: Vec<Piece>) -> Level {
        let order = |row: u32, span: Span| {
            let [x, low, high] = [span.x, span.low, span.high].map(u64::from);
            u64::from(row) << 48 | x << 32 | low << 16 | high
        };
        pieces.sort_unstable_by_key(|piece| order(piece.row, piece.span));
        let mut rows = Vec::with_capacity(size[1] as usize + 1);
        let mut spans: Vec<Span> = Vec::new();
        for own in pieces.chunk_by(|a, b| (a.row, a.span.x) == (b.row, b.span.x)) {
            if rows.len() <= own[0].row as usize {
                rows.resize(own[0].row as usize + 1, spans.len() as u32);
            }
            // What goes in comes out: a mesh left open here holds nothing.
            let closed = own.iter().map(|piece| piece.covers).sum::<f32>().abs() < HALF;
            // How much of the column is inside the mesh, over what was read.
            let mut inside = 0.0;
            let mut last = own[0].span;
            for piece in own {
                if last.meets(piece.span) || (closed && inside > HALF) {
                    last.high = last.high.max(piece.span.high);
                } else {
                    spans.push(std::mem::replace(&mut last, piece.span));
                }
                inside -= piece.covers;
            }
            spans.push(last);
        }
        rows.resize(size[1] as usize + 1, spans.len() as u32);
        spans.shrink_to_fit();
        Level { size, rows, spans }
    }

    /// The same in columns twice as wide, `None` past one.
    fn wider(&self) -> Option<Level> {
        if self.size == [1, 1] {
            return None;
        }
        let size = self.size.map(|n| (n / 2).max(1));
        // How many of these each of those is over, along each axis.
        let [over_x, over_y] = [0, 1].map(|i| self.size[i] / size[i]);
        let mut rows = Vec::with_capacity(size[1] as usize + 1);
        let mut spans: Vec<Span> = Vec::with_capacity(self.spans.len() / 2);
        let mut own: Vec<Span> = Vec::new();
        for y in 0..size[1] {
            let [from, to] = [y, y + 1].map(|y| self.rows[(y * over_y) as usize] as usize);
            own.clear();
            own.extend(self.spans[from..to].iter().map(|&span| Span {
                x: span.x / over_x as u16,
                ..span
            }));
            own.sort_unstable_by_key(|span| (span.x, span.low));
            rows.push(spans.len() as u32);
            let first = spans.len();
            for &span in &own {
                match spans[first..].last_mut() {
                    Some(last) if last.x == span.x && last.meets(span) => {
                        last.high = last.high.max(span.high);
                    }
                    _ => spans.push(span),
                }
            }
        }
        rows.push(spans.len() as u32);
        spans.shrink_to_fit();
        Some(Level { size, rows, spans })
    }

    /// The spans of a row's columns from one to another, the last among them.
    fn along(&self, y: u32, [from, to]: [u32; 2]) -> &[Span] {
        let [first, end] = [y, y + 1].map(|y| self.rows[y as usize] as usize);
        let row = &self.spans[first..end];
        let row = &row[row.partition_point(|span| u32::from(span.x) < from)..];
        &row[..row.partition_point(|span| u32::from(span.x) <= to)]
    }
}

impl Span {
    /// Whether it reaches one of its column that begins no lower.
    fn meets(self, over: Span) -> bool {
        over.low <= self.high.saturating_add(1)
    }
}

/// The corners of a triangle cut by the four sides of a column: a cut adds
/// one at most.
#[derive(Clone, Copy, Default)]
struct Polygon {
    at: [Vec3; 7],
    many: usize,
}

impl From<[Vec3; 3]> for Polygon {
    fn from([a, b, c]: [Vec3; 3]) -> Polygon {
        let mut polygon = Polygon {
            many: 3,
            ..Polygon::default()
        };
        polygon.at[..3].copy_from_slice(&[a, b, c]);
        polygon
    }
}

impl Polygon {
    fn corners(&self) -> &[Vec3] {
        &self.at[..self.many]
    }

    fn push(&mut self, at: Vec3) {
        if self.many < self.at.len() {
            self.at[self.many] = at;
            self.many += 1;
        }
    }

    /// The columns it reaches along an axis, of `many`, the first and the
    /// last.
    fn across(&self, axis: usize, many: u32) -> (u32, u32) {
        let (low, high) = self
            .corners()
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), at| {
                (low.min(at[axis]), high.max(at[axis]))
            });
        let last = many - 1;
        let from = (low.floor().max(0.0) as u32).min(last);
        // One that ends on an edge between two is in the first.
        let to = (high.ceil() - 1.0).max(0.0) as u32;
        (from, to.clamp(from, last))
    }

    /// What of it is in one column along an axis, `all` when it all is.
    fn between(&self, axis: usize, column: u32, all: bool, cut: &mut Polygon) {
        *cut = *self;
        if all {
            return;
        }
        let edge = column as f32;
        for (sign, edge) in [(1.0, edge), (-1.0, edge + 1.0)] {
            let whole = *cut;
            cut.many = 0;
            for (i, &a) in whole.corners().iter().enumerate() {
                let b = whole.at[(i + 1) % whole.many];
                let (da, db) = ((a[axis] - edge) * sign, (b[axis] - edge) * sign);
                if da >= 0.0 {
                    cut.push(a);
                }
                if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                    cut.push(a + (b - a) * (da / (da - db)));
                }
            }
        }
    }

    /// What it covers seen from over it, in columns: less than none when it
    /// faces down.
    fn covers(&self) -> f32 {
        let corners = self.corners();
        let first = corners.first().copied().unwrap_or_default().truncate();
        corners
            .windows(2)
            .map(|pair| (pair[0].truncate() - first).perp_dot(pair[1].truncate() - first) / 2.0)
            .sum()
    }

    /// From its lowest to its highest, `None` with nothing left of it.
    fn tall(&self, x: u32) -> Option<Span> {
        let (low, high) = self
            .corners()
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), at| {
                (low.min(at.z), high.max(at.z))
            });
        (low <= high).then(|| Span {
            x: x as u16,
            low: (low * TALL).round().clamp(0.0, TALL) as u16,
            high: (high * TALL).round().clamp(0.0, TALL) as u16,
        })
    }
}

/// A shape at the width of columns a body meets it in.
struct Fit<'a> {
    level: &'a Level,
    /// Half a column's width, in shares of the box's height.
    half: f64,
}

impl Fit<'_> {
    /// What is under and over a body whose feet are at `foot` of the unit
    /// box, in a part that stands along `rise`, the height of the box a unit
    /// of the body's up is: every column its width is over, `half` of it
    /// along each of its axes.
    fn over(&self, foot: DVec3, rise: f64, half: [DVec3; 2], reach: f64) -> Option<Gap> {
        let size = DVec2::from(self.level.size.map(f64::from));
        let middle = (foot.truncate() + 0.5) * size;
        let [u, v] = half.map(|half| half.truncate() * size);
        // A place across the box from the middle, in halves of the body.
        let turned = u.perp_dot(v);
        let along = |at: DVec2| DVec2::new(at.perp_dot(v), u.perp_dot(at)) / turned;
        // Half a column to each side is over the body's edge at most.
        let edge = along(DVec2::X).abs() / 2.0 + along(DVec2::Y).abs() / 2.0 + 1.0;
        let wide = u.abs() + v.abs();
        let last = self.level.size.map(|n| i64::from(n) - 1);
        let span = |i: usize| {
            let from = (middle[i] - wide[i]).floor() as i64;
            let to = (middle[i] + wide[i]).floor() as i64;
            from.max(0)..=to.min(last[i])
        };
        let (mut floor, mut ceiling): (Option<f64>, Option<f64>) = (None, None);
        let (across, down) = (span(0), span(1));
        if across.is_empty() {
            return None;
        }
        let across = [*across.start() as u32, *across.end() as u32];
        for y in down {
            for span in self.level.along(y as u32, across) {
                let column = DVec2::new(f64::from(span.x), y as f64) + 0.5;
                if along(column - middle).abs().cmpgt(edge).any() {
                    continue;
                }
                let [a, b] =
                    [span.low, span.high].map(|z| (f64::from(z) / f64::from(TALL) - foot.z) / rise);
                let (low, high) = (a.min(b), a.max(b));
                if low <= reach {
                    floor = Some(floor.map_or(high, |floor: f64| floor.max(high)));
                } else {
                    ceiling = Some(ceiling.map_or(low, |roof: f64| roof.min(low)));
                }
            }
        }
        (floor.is_some() || ceiling.is_some()).then_some(Gap { floor, ceiling })
    }

    /// The solid stretches a line goes through between two places of the
    /// unit box, as shares of the way from `a` to `b`, in order and apart,
    /// put in `runs`.
    ///
    /// A line along the columns reads one of them, its heights as they are.
    /// A part that leans is read across them, and there a span is as thick
    /// as a column is wide, by as much as it leans: a plate as thin as paper
    /// stops a body whichever way it stands.
    fn runs(&self, a: DVec3, b: DVec3, runs: &mut Vec<(f64, f64)>) {
        runs.clear();
        let size = self.level.size.map(f64::from);
        let across = DVec2::from(size);
        let (from, to) = ((a.truncate() + 0.5) * across, (b.truncate() + 0.5) * across);
        let way = to - from;
        let rise = b.z - a.z;
        let leans = way.length() * 2.0 * self.half;
        let pad = self.half * leans / leans.hypot(rise).max(f64::MIN_POSITIVE);
        let last = self.level.size.map(|n| i64::from(n) - 1);
        let step = way.to_array().map(|n| if n > 0.0 { 1 } else { -1 });
        let mut cell = [0, 1].map(|i| (from[i].floor() as i64).clamp(0, last[i]));
        // How far along the next edge of each axis is, and how far apart
        // they are: from column to column, the nearest edge first.
        let mut edge = [0, 1].map(|i| {
            if way[i] == 0.0 {
                return f64::INFINITY;
            }
            let next = cell[i] + i64::from(step[i] > 0);
            ((next as f64 - from[i]) / way[i]).max(0.0)
        });
        let apart = way.to_array().map(|n| (1.0 / n).abs());
        let mut here = 0.0;
        loop {
            let axis = usize::from(edge[1] < edge[0]);
            let leaves = edge[axis].min(1.0);
            let [x, y] = cell.map(|n| n as u32);
            for span in self.level.along(y, [x, x]) {
                let low = f64::from(span.low) / f64::from(TALL) - pad;
                let high = f64::from(span.high) / f64::from(TALL) + pad;
                let (enters, goes) = if rise.abs() < 1e-9 {
                    match (low..=high).contains(&a.z) {
                        true => (here, leaves),
                        false => continue,
                    }
                } else {
                    let (s, t) = ((low - a.z) / rise, (high - a.z) / rise);
                    (s.min(t).max(here), s.max(t).min(leaves))
                };
                if enters <= goes {
                    runs.push((enters, goes));
                }
            }
            if edge[axis] >= 1.0 {
                break;
            }
            here = edge[axis];
            cell[axis] += step[axis];
            edge[axis] += apart[axis];
            if !(0..=last[axis]).contains(&cell[axis]) {
                break;
            }
        }
        join(runs);
    }
}

/// Puts stretches in order, those that touch made one.
fn join(runs: &mut Vec<(f64, f64)>) {
    runs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut kept = 0;
    for at in 0..runs.len() {
        let run = runs[at];
        if kept > 0 && run.0 <= runs[kept - 1].1 + 1e-9 {
            runs[kept - 1].1 = runs[kept - 1].1.max(run.1);
        } else {
            runs[kept] = run;
            kept += 1;
        }
    }
    runs.truncate(kept);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A mesh of boxes said in blocks, and its own size.
    #[derive(Clone, Default)]
    pub(crate) struct Boxes {
        at: Vec<Vec3>,
        triangles: Vec<u32>,
    }

    impl Boxes {
        pub(crate) fn with(mut self, low: [f32; 3], high: [f32; 3]) -> Boxes {
            let base = self.at.len() as u32;
            for i in 0..8 {
                let pick = |axis: usize| [low, high][(i >> axis) & 1][axis];
                self.at.push(Vec3::new(pick(0), pick(1), pick(2)));
            }
            // Each side counter clockwise seen from outside.
            for [a, b, c, d] in [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ] {
                self.triangles
                    .extend([a, b, c, a, c, d].map(|i: u32| base + i));
            }
            self
        }

        pub(crate) fn read(&self) -> (Columns, [f64; 3]) {
            let (low, high) = self
                .at
                .iter()
                .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), &at| {
                    (low.min(at), high.max(at))
                });
            let side = (high - low).max(Vec3::splat(0.01));
            let anchor = Vec3::new((low.x + high.x) / 2.0, (low.y + high.y) / 2.0, low.z);
            let at: Vec<Vec3> = self.at.iter().map(|&p| (p - anchor) / side).collect();
            let size = side.to_array().map(f64::from);
            (Columns::read(&at, &self.triangles, size).unwrap(), size)
        }
    }

    /// The solid stretches over a place of a part as it stands, in blocks.
    fn over((columns, size): &(Columns, [f64; 3]), x: f64, y: f64) -> Vec<[f64; 2]> {
        let at = |z: f64| DVec3::new(x / size[0], y / size[1], z);
        let mut runs = Vec::new();
        columns
            .fit(*size, LEAST, false)
            .runs(at(0.0), at(1.0), &mut runs);
        runs.iter()
            .map(|&(a, b)| [a * size[2], b * size[2]])
            .collect()
    }

    fn near(runs: Vec<[f64; 2]>, want: &[[f64; 2]]) {
        let close = runs.len() == want.len()
            && (runs.iter().flatten())
                .zip(want.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(close, "{runs:?}, not {want:?}");
    }

    #[test]
    fn an_arch_is_open_under_its_head_and_solid_inside() {
        let arch = Boxes::default()
            .with([-8.0, -1.0, 0.0], [-6.0, 1.0, 12.0])
            .with([6.0, -1.0, 0.0], [8.0, 1.0, 12.0])
            .with([-8.0, -1.0, 12.0], [8.0, 1.0, 14.0])
            .read();
        near(over(&arch, 0.0, 0.0), &[[12.0, 14.0]]);
        near(over(&arch, -7.0, 0.0), &[[0.0, 14.0]]);
    }

    #[test]
    fn a_tread_is_as_high_as_it_is_drawn() {
        let mut stair = Boxes::default();
        for i in 0..8 {
            let x = i as f32;
            stair = stair.with([x, 0.0, 0.0], [x + 1.0, 4.0, 0.37 * (x + 1.0)]);
        }
        let stair = stair.read();
        for i in 0..8 {
            let x = f64::from(i);
            near(over(&stair, x - 3.5, 0.0), &[[0.0, 0.37 * (x + 1.0)]]);
        }
    }

    #[test]
    fn a_sheet_has_no_thickness_over_it_and_a_columns_when_it_leans() {
        let sheet = Boxes::default()
            .with([0.0, 0.0, 0.0], [8.0, 8.0, 0.01])
            .read();
        near(over(&sheet, 1.0, 1.0), &[[0.0, 0.01]]);
        // Stood on its edge, a line down the middle of it is in it all the
        // way, and one beside it is not.
        let fit = sheet.0.fit(sheet.1, LEANING, true);
        let mut runs = Vec::new();
        for (z, hit) in [(0.5, true), (-20.0, false), (21.0, false)] {
            fit.runs(
                DVec3::new(-0.5, 0.01, z),
                DVec3::new(0.5, 0.01, z),
                &mut runs,
            );
            assert_eq!(!runs.is_empty(), hit, "{z}: {runs:?}");
            assert!(!hit || runs == [(0.0, 1.0)], "{runs:?}");
        }
    }

    #[test]
    fn a_room_stays_open_between_its_floor_and_its_roof() {
        let house = Boxes::default()
            .with([0.0, 0.0, 0.0], [16.0, 16.0, 0.5])
            .with([0.0, 0.0, 6.0], [16.0, 16.0, 6.5])
            .with([0.0, 0.0, 0.0], [0.5, 16.0, 6.5])
            .with([15.5, 0.0, 0.0], [16.0, 16.0, 6.5])
            .read();
        near(over(&house, 0.0, 0.0), &[[0.0, 0.5], [6.0, 6.5]]);
    }

    #[test]
    fn a_part_stretched_is_met_in_columns_no_thinner_than_a_body_needs() {
        let (columns, size) = Boxes::default().with([0.0; 3], [2.0, 2.0, 2.0]).read();
        let wide = |times: f64| {
            let scale = size.map(|n| n * times);
            scale[0] / f64::from(columns.fit(scale, LEAST, false).level.size[0])
        };
        assert_eq!([0.5, 1.0, 2.0, 64.0].map(wide), [0.125, 0.125, 0.125, 1.0]);
        // Every width holds what the thinnest does.
        for level in &columns.levels {
            assert_eq!(
                level.along(0, [0, 0]),
                [Span {
                    x: 0,
                    low: 0,
                    high: u16::MAX
                }]
            );
        }
    }

    #[test]
    fn a_model_of_sheets_over_sheets_has_no_shape_to_tell() {
        let mut sheets = Boxes::default();
        for i in 0..2000 {
            let z = i as f32 * 0.1;
            sheets = sheets.with([0.0, 0.0, z], [200.0, 200.0, z + 0.05]);
        }
        let side = Vec3::new(200.0, 200.0, 200.0);
        let at: Vec<Vec3> = (sheets.at.iter())
            .map(|&p| p / side - Vec3::new(0.5, 0.5, 0.0))
            .collect();
        assert!(Columns::read(&at, &sheets.triangles, [200.0; 3]).is_none());
    }
}
