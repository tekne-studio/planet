//! A build on its way back to the ground: where it would stand around the
//! body or where a hand held it, how it is turned and how it meets the
//! ground there, worked out a few columns a turn. What is worked out is
//! exactly what lands, so what is shown see-through is what will stand.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use buildfile::{Build, Ground};
use client::{Brought, Host, Seat, part_box};
use glam::DQuat;
use part::{Part, PartId, Shape};
use serde::{Deserialize, Serialize};
use topology::SurfacePoint;
use voxel::{CHUNK, Cell, Span, Volumes};

use crate::Refusal;
use crate::copy::under;

/// How a build meets the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Footing {
    /// As it is, with nothing added: as low as it can be with none of it in
    /// the ground.
    #[default]
    AsIs,
    /// As high over the ground as it stood, with nothing added: as low as it
    /// can be with no more ground showing in it than there was, so what was
    /// under the ground is under it here. For one that says its ground.
    AsItStood,
    /// As high as it stood, and its columns that stood on the ground go down
    /// to meet it where it falls away.
    Pillars,
}

/// A place in a seat: its cell.
type Place = (Seat, [i32; 3]);

/// Chunks turned and put in place in one turn.
const CHUNKS_A_TURN: usize = 64;
/// Plots whose room is asked in one turn.
const PLOTS_A_TURN: usize = 4;
/// A build this small is worked out in the turn it moves in; a larger one
/// waits until it has been still for [`STILL_S`].
const SMALL_CHUNKS: usize = 24;
const SMALL_GROUND: usize = 200;
const STILL_S: f64 = 0.25;
/// Blocks from one place to the next where the ground is read under a build
/// that stands as it is.
const REST_STEP: i32 = 4;
/// Blocks of a column that go into the ground under where it meets it: the
/// ground is read every few columns, and none of it may show under a wall.
const BURIED: i32 = 1;

/// Blocks a height read back from a file may be off by: over the ground it
/// left, a build stands where it stood and not a block higher.
const ROUNDED: f64 = 1e-3;

/// A column of a build that stood on the ground.
struct Foot {
    column: [i32; 2],
    /// The lowest cell of it, and what that is.
    lowest: i32,
    cell: Cell,
}

/// A place the ground here is read at, turned as the build is.
struct Read {
    /// A corner of a column, from the origin, and the height that is not to
    /// be under the ground there: where the ground stood, or the lowest of
    /// what is built around it.
    at: [i32; 2],
    height: f64,
}

/// What of a build's place is worked out.
enum Stage {
    /// Waiting for it to be still.
    Moving { for_s: f64 },
    /// The ground here at each place it was read there, as far as it is.
    Ground(Vec<f64>),
    /// Its chunks put in place, so far, over the ground here, and how high
    /// it stands.
    Cells {
        ground: Vec<f64>,
        high: i32,
        next: usize,
        cells: BTreeMap<[i32; 3], Vec<Cell>>,
    },
    /// The room there is in each plot it takes, so far.
    Rooms {
        ground: Vec<f64>,
        high: i32,
        cells: BTreeMap<[i32; 3], Vec<Cell>>,
        rooms: BTreeMap<[i32; 2], Span>,
        left: Vec<([i32; 2], Vec<[i32; 2]>)>,
    },
    /// All of it, or why it cannot stand here.
    Done(Result<Brought, Refusal>),
}

/// What a build seen alone was as it came: where its origin stands, and the
/// ground it stood on and the world it left, which the floor says nothing of.
#[derive(Clone)]
pub struct Stood {
    pub at: [i32; 3],
    /// The height of the lowest of it, over the floor.
    pub floor: i32,
    ground: Option<Ground>,
    pub generator: u32,
}

impl Stood {
    /// How high the ground it came with stood at a column of the seat, in
    /// blocks. `None` past where that was read.
    pub fn ground(&self, column: [i32; 2]) -> Option<f64> {
        let ground = self.ground.as_ref()?;
        let along = |axis: usize| {
            let from = self.at[axis] + ground.corner[axis];
            f64::from(column[axis] - from) / f64::from(ground.step)
        };
        let (x, y) = (along(0), along(1));
        let rows = ground.heights.len() / ground.across.max(1) as usize;
        let within = |n: f64, many: usize| (0.0..=many as f64 - 1.0).contains(&n);
        let read = within(x, ground.across as usize) && within(y, rows);
        let height = read.then(|| height_at(ground, x, y)).flatten()?;
        Some(f64::from(self.at[2]) + height)
    }
}

/// A build in hand to be stood.
pub struct Standing {
    build: Build,
    /// Which way it is turned: quarters, from `u` toward `v`.
    quarters: u8,
    /// How far a hand moved it from where it is held, in blocks.
    by: [i32; 3],
    footing: Footing,
    /// Whether it stands at the height it is held at, whatever is under it.
    fixed: bool,
    /// Where it is held still; around the body while it is not.
    held: Option<Place>,
    /// Where it was last worked out for.
    at: Option<Place>,
    /// The ground it stood on, and its columns that did, turned.
    ground: Vec<Read>,
    step: i32,
    /// The lowest of it all over what it covers, turned: what rests on the
    /// ground when it stands as it is.
    rest: Vec<Read>,
    /// The box its cells and its parts fill, from the origin, not turned.
    filled: Span,
    feet: Vec<Foot>,
    stage: Stage,
    /// Whether it lands as soon as it is worked out.
    wanted: bool,
    /// The files that came with it: a part that shows one waits for it.
    brings: BTreeSet<String>,
}

/// A build that is to land: what lands at once, and the parts that wait.
pub struct Landing {
    pub seat: Seat,
    pub build: Brought,
    pub waiting: Vec<Part>,
}

/// What a front end is told of a build in hand.
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub struct Stands {
    pub quarters: u8,
    pub by: [i32; 3],
    pub footing: Footing,
    /// Whether it says the ground it stood on, to stand as high here.
    pub stood: bool,
    /// Whether a column of it stood on the ground, to be taken down to it.
    pub pillars: bool,
    /// Whether it is held where it is, and no longer follows the body.
    pub held: bool,
    /// Whether it is worked out, and would land.
    pub ready: bool,
    /// Why it cannot stand where it is.
    pub refusal: Option<Refusal>,
}

/// The box a build's cells and its parts fill, from the origin.
fn filled(build: &Build) -> Span {
    let cells = build
        .chunks()
        .filter_map(|(span, cells)| span.filled(cells));
    let parts = build.parts().iter().map(part_box);
    let all = cells.chain(parts).reduce(Span::joined);
    all.unwrap_or(Span::cell([0; 3]))
}

/// A cell turned a quarter about the origin, from `u` toward `v`, so many
/// times. The origin is a corner of cells.
fn turned(mut at: [i32; 3], quarters: u8) -> [i32; 3] {
    for _ in 0..quarters % 4 {
        at = [-at[1] - 1, at[0], at[2]];
    }
    at
}

/// A place between cells turned so.
fn turned_point<T: Copy + core::ops::Neg<Output = T>>(mut at: [T; 2], quarters: u8) -> [T; 2] {
    for _ in 0..quarters % 4 {
        at = [-at[1], at[0]];
    }
    at
}

/// Where a build that follows the body has its origin: the cell the feet are
/// in.
fn around_feet(host: &Host<'_>) -> Place {
    let feet = host.feet();
    (feet.seat, under(feet))
}

impl Standing {
    pub fn of(build: Build, brings: BTreeSet<String>) -> Standing {
        let mut standing = Standing {
            build,
            quarters: 0,
            by: [0; 3],
            footing: Footing::default(),
            fixed: false,
            held: None,
            at: None,
            ground: Vec::new(),
            step: 1,
            rest: Vec::new(),
            filled: Span::cell([0; 3]),
            feet: Vec::new(),
            stage: Stage::Moving { for_s: 0.0 },
            wanted: false,
            brings,
        };
        standing.read_build();
        standing
    }

    /// A build stood with its lowest cell at a height and its middle over a
    /// column, whatever the ground: how it is seen alone. One that is the
    /// build `before` changed is counted from where that one was, so what
    /// both hold stands where it stood, unless some of it would be under the
    /// floor. The box it fills is said with it, and what a file made of it
    /// again keeps.
    pub fn stood(
        build: Build,
        host: &Host<'_>,
        (seat, over): Place,
        before: Option<[i32; 3]>,
    ) -> Result<(Brought, Span, Stood), Refusal> {
        let (ground, generator) = (build.ground.clone(), build.generator);
        let mut standing = Standing::of(build, BTreeSet::new());
        let size = standing.size();
        let middle = |axis: usize| (size.min[axis] + size.max[axis]).div_euclid(2);
        let before = before.filter(|at| at[2] + size.min[2] >= over[2]);
        let at = before.unwrap_or_else(|| {
            [
                over[0] - middle(0),
                over[1] - middle(1),
                over[2] - size.min[2],
            ]
        });
        standing.fixed = true;
        standing.held = Some((seat, at));
        standing.turn_over(host, f64::INFINITY, usize::MAX);
        match standing.stage {
            Stage::Done(done) => {
                let stood = Stood {
                    at,
                    floor: over[2],
                    ground,
                    generator,
                };
                done.map(|build| (build, size.moved(at), stood))
            }
            _ => Err(Refusal::Busy),
        }
    }

    /// Reads which of its columns stood on the ground, and where the ground
    /// was, turned as it is.
    fn read_build(&mut self) {
        let mut lowest: BTreeMap<[i32; 2], (i32, Cell)> = BTreeMap::new();
        for (span, cells) in self.build.chunks() {
            for (at, &cell) in span.cells().zip(cells).filter(|(_, cell)| !cell.is_air()) {
                let held = lowest.entry([at[0], at[1]]).or_insert((at[2], cell));
                if at[2] < held.0 {
                    *held = (at[2], cell);
                }
            }
        }
        let rest = self.lowest_around(&lowest);
        let parts = self.build.parts().iter();
        let parts = parts.map(|part| part.pose.at[2].floor() as i32);
        let floor = lowest.values().map(|(z, _)| *z).min();
        let floor = floor.or(parts.min()).unwrap_or(0);
        self.filled = filled(&self.build);
        let ground = self.build.ground.as_ref();
        self.step = ground.map_or(1, |ground| ground.step as i32);
        // Of a build that says nothing of its ground, the lowest cells stood
        // on it.
        let stood = |[x, y]: [i32; 2], z: i32| match ground {
            None => z == floor,
            Some(ground) => {
                let at =
                    |n: i32, corner: i32| (f64::from(n - corner) + 0.5) / f64::from(ground.step);
                let (x, y) = (at(x, ground.corner[0]), at(y, ground.corner[1]));
                height_at(ground, x, y).is_some_and(|height| f64::from(z) <= height + 1.0)
            }
        };
        let feet: Vec<([i32; 2], (i32, Cell))> = lowest
            .into_iter()
            .filter(|&(column, (z, _))| stood(column, z))
            .collect();
        // What tells how high it stands is the ground by its feet; with
        // none, all of it.
        let near: BTreeSet<[i32; 2]> = feet
            .iter()
            .flat_map(|([x, y], _)| {
                let low = |n: i32, corner: i32| (n - corner).div_euclid(self.step);
                let corner = ground.map_or([0, 0], |ground| ground.corner);
                let (x, y) = (low(*x, corner[0]), low(*y, corner[1]));
                [[x, y], [x + 1, y], [x, y + 1], [x + 1, y + 1]]
            })
            .collect();
        let quarters = self.quarters;
        self.rest = rest;
        self.ground = match ground {
            Some(ground) => (ground.heights.iter().enumerate())
                .map(|(at, &height)| {
                    let (x, y) = (
                        at as i32 % ground.across as i32,
                        at as i32 / ground.across as i32,
                    );
                    ([x, y], f64::from(height))
                })
                .filter(|(at, _)| near.is_empty() || near.contains(at))
                .map(|([x, y], height)| Read {
                    at: turned_point(
                        [
                            ground.corner[0] + x * self.step,
                            ground.corner[1] + y * self.step,
                        ],
                        quarters,
                    ),
                    height,
                })
                .collect(),
            None => near
                .iter()
                .map(|&at| Read {
                    at: turned_point(at, quarters),
                    height: f64::from(floor),
                })
                .collect(),
        };
        self.feet = feet
            .into_iter()
            .map(|([x, y], (lowest, cell))| {
                let [x, y, _] = turned([x, y, 0], quarters);
                Foot {
                    column: [x, y],
                    lowest,
                    cell,
                }
            })
            .collect();
    }

    /// The lowest thing built around each place the ground is read at when it
    /// stands as it is, of its columns and of the boxes of its parts.
    fn lowest_around(&self, columns: &BTreeMap<[i32; 2], (i32, Cell)>) -> Vec<Read> {
        let mut lowest: BTreeMap<[i32; 2], i32> = BTreeMap::new();
        let mut around = |min: [i32; 2], max: [i32; 2], z: i32| {
            let low = min.map(|n| n.div_euclid(REST_STEP));
            let high = max.map(|n| n.div_euclid(REST_STEP) + 1);
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    let held = lowest.entry([x, y]).or_insert(z);
                    *held = z.min(*held);
                }
            }
        };
        for (&column, &(z, _)) in columns {
            around(column, column, z);
        }
        for span in self.build.parts().iter().map(part_box) {
            let [x, y, z] = span.min;
            around([x, y], [span.max[0], span.max[1]], z);
        }
        let read = |(at, z): ([i32; 2], i32)| Read {
            at: turned_point(at.map(|n| n * REST_STEP), self.quarters),
            height: f64::from(z),
        };
        lowest.into_iter().map(read).collect()
    }

    /// Where the ground is read for how it meets it now.
    fn reads(&self) -> &[Read] {
        match self.footing {
            Footing::AsIs => &self.rest,
            Footing::AsItStood | Footing::Pillars => &self.ground,
        }
    }

    /// The box it fills, from the origin, turned as it is.
    fn size(&self) -> Span {
        let ends = [self.filled.min, self.filled.max];
        let [low, high] = ends.map(|end| turned(end, self.quarters));
        Span::between(low, high)
    }

    /// How far its origin moves for its middle to stay where it was before
    /// it was turned: a build turns round its own middle, and its origin,
    /// where the body that copied it stood, may be far from it.
    fn aside(&self) -> [i32; 3] {
        let (was, now) = (self.filled, self.size());
        let middle = |span: Span, axis: usize| (span.min[axis] + span.max[axis]).div_euclid(2);
        [0, 1, 2].map(|axis| middle(was, axis) - middle(now, axis))
    }

    /// Where it is now: the cell its origin is at, before the ground says
    /// how high.
    fn place(&self, host: &Host<'_>) -> Place {
        let (seat, at) = self.held.unwrap_or_else(|| around_feet(host));
        let aside = self.aside();
        (
            seat,
            [0, 1, 2].map(|axis| at[axis] + self.by[axis] + aside[axis]),
        )
    }

    /// The box it stands in, to be shown while it is worked out.
    pub fn around(&self, host: &Host<'_>) -> (Seat, Span) {
        let (seat, at) = self.place(host);
        (seat, self.size().moved(at))
    }

    /// Turns it a quarter so many times, round its own middle.
    pub fn turn(&mut self, quarters: i32) {
        self.quarters = (i32::from(self.quarters) + quarters).rem_euclid(4) as u8;
        self.read_build();
        self.again();
    }

    /// Moves it, in blocks along `u`, along `v` and up.
    pub fn shift(&mut self, by: [i32; 3]) {
        self.by = [0, 1, 2].map(|axis| self.by[axis].saturating_add(by[axis]).clamp(-1024, 1024));
        self.again();
    }

    pub fn meet(&mut self, footing: Footing) {
        self.footing = footing;
        self.again();
    }

    /// Holds it where it is, or lets it follow the body again. One that is
    /// held stays where it was, however far the body went since.
    pub fn hold(&mut self, on: bool, host: &Host<'_>) {
        self.held = on.then(|| self.held.unwrap_or_else(|| around_feet(host)));
    }

    /// Works its place out again from the start.
    pub fn again(&mut self) {
        self.at = None;
        self.wanted = false;
    }

    /// Lands it once it is worked out, held where it is meanwhile.
    pub fn want(&mut self, host: &Host<'_>) {
        self.hold(true, host);
        self.wanted = true;
    }

    /// What is to land now, or why it cannot. What shows a file that came
    /// with it lands later: no part names a file the world lacks.
    pub fn take_wanted(&mut self) -> Option<Result<Landing, Refusal>> {
        let (seat, _) = self.at?;
        let Stage::Done(done) = &self.stage else {
            return None;
        };
        if !core::mem::take(&mut self.wanted) {
            return None;
        }
        Some(done.clone().map(|mut build| {
            let waits = |part: &Part| {
                let files = part.shape.files();
                files.iter().any(|name| self.brings.contains(name))
            };
            let (waiting, parts) = build.parts.into_iter().partition(waits);
            build.parts = parts;
            Landing {
                seat,
                build,
                waiting,
            }
        }))
    }

    /// Whether some of its place is still to be worked out, now that it is
    /// still.
    pub fn working(&self) -> bool {
        !matches!(self.stage, Stage::Done(_))
    }

    pub fn state(&self) -> Stands {
        let done = match &self.stage {
            Stage::Done(done) => Some(done),
            _ => None,
        };
        Stands {
            quarters: self.quarters,
            by: self.by,
            footing: self.footing,
            stood: self.build.ground.is_some(),
            pillars: !self.feet.is_empty(),
            held: self.held.is_some(),
            ready: done.is_some_and(Result::is_ok),
            refusal: done.and_then(|done| done.as_ref().err().copied()),
        }
    }

    /// Works out a little more of where it stands, `dt_s` after the last
    /// turn. True when what is to be shown is another: the build whole, once
    /// [`Standing::shown`] says it, or its box again.
    pub fn turn_over(&mut self, host: &Host<'_>, dt_s: f64, columns: usize) -> bool {
        let now = self.place(host);
        // The ground says how high it stands, and the feet do not.
        let apart = |(seat, at): Place, (also, to): Place| seat != also || at[..2] != to[..2];
        let moved = self.at.is_none_or(|at| apart(at, now));
        if moved {
            self.at = Some(now);
            self.stage = Stage::Moving { for_s: 0.0 };
        }
        let small = self.build.chunks().len() <= SMALL_CHUNKS && self.reads().len() <= SMALL_GROUND;
        if let Stage::Moving { for_s } = &mut self.stage {
            *for_s += dt_s;
            if !small && *for_s < STILL_S {
                return moved;
            }
            self.stage = Stage::Ground(Vec::with_capacity(self.reads().len()));
        }
        if matches!(self.stage, Stage::Done(_)) {
            return moved;
        }
        loop {
            self.work(host, now, columns);
            if matches!(self.stage, Stage::Done(_)) {
                return true;
            }
            if !small && columns != usize::MAX {
                return moved;
            }
        }
    }

    /// The build where it would stand, once that is worked out.
    pub fn shown(&self) -> Option<(Seat, &Brought)> {
        match (&self.stage, self.at) {
            (Stage::Done(Ok(build)), Some((seat, _))) => Some((seat, build)),
            _ => None,
        }
    }

    /// One turn's work on the stage it is at.
    fn work(&mut self, host: &Host<'_>, (seat, at): Place, columns: usize) {
        let stage = core::mem::replace(&mut self.stage, Stage::Moving { for_s: 0.0 });
        self.stage = match stage {
            Stage::Ground(mut read) => {
                let from = read.len();
                let more = self.reads()[from..].iter().take(columns);
                read.extend(more.map(|there| {
                    let [u, v] = [0, 1].map(|axis| f64::from(at[axis] + there.at[axis]));
                    host.ground(seat, SurfacePoint::new(seat.sector(), u, v))
                }));
                match read.len() == self.reads().len() {
                    false => Stage::Ground(read),
                    true => {
                        let rise = self.reads().iter().zip(&read);
                        let rise = rise.map(|(there, here)| here - there.height);
                        let ground = rise.reduce(f64::max);
                        let ground = ground.map(|rise| (rise - ROUNDED).ceil() as i32);
                        let high = match ground {
                            Some(ground) if !self.fixed => ground + self.by[2],
                            _ => at[2],
                        };
                        Stage::Cells {
                            ground: read,
                            high,
                            next: 0,
                            cells: BTreeMap::new(),
                        }
                    }
                }
            }
            Stage::Cells {
                ground,
                high,
                next,
                mut cells,
            } => {
                let count = if columns == usize::MAX {
                    usize::MAX
                } else {
                    CHUNKS_A_TURN
                };
                let chunks = self.build.chunks().skip(next).take(count);
                for (span, held) in chunks {
                    for (from, &cell) in span.cells().zip(held).filter(|(_, c)| !c.is_air()) {
                        let [x, y, z] = turned(from, self.quarters);
                        put(&mut cells, [at[0] + x, at[1] + y, high + z], cell);
                    }
                }
                let next = next.saturating_add(count);
                match next < self.build.chunks().len() {
                    true => Stage::Cells {
                        ground,
                        high,
                        next,
                        cells,
                    },
                    false => {
                        let mut plots: BTreeMap<[i32; 2], BTreeSet<[i32; 2]>> = BTreeMap::new();
                        for &[x, y, _] in cells.keys() {
                            let plot = [x, y].map(|n| n >> client::PLOT_BITS);
                            plots.entry(plot).or_default().insert([x, y]);
                        }
                        let left = plots.into_iter();
                        Stage::Rooms {
                            ground,
                            high,
                            cells,
                            rooms: BTreeMap::new(),
                            left: left
                                .map(|(plot, columns)| (plot, columns.into_iter().collect()))
                                .collect(),
                        }
                    }
                }
            }
            Stage::Rooms {
                ground,
                high,
                mut cells,
                mut rooms,
                mut left,
            } => {
                let count = if columns == usize::MAX {
                    usize::MAX
                } else {
                    PLOTS_A_TURN
                };
                for _ in 0..count.min(left.len()) {
                    let (plot, columns) = left.pop().expect("as many as it holds");
                    match room(host, seat, &columns) {
                        Ok(room) => rooms.insert(plot, room),
                        Err(why) => {
                            self.stage = Stage::Done(Err(why));
                            return;
                        }
                    };
                }
                match left.is_empty() {
                    false => Stage::Rooms {
                        ground,
                        high,
                        cells,
                        rooms,
                        left,
                    },
                    true => {
                        if self.footing == Footing::Pillars {
                            self.reach_ground(at, high, &ground, &rooms, &mut cells);
                        }
                        Stage::Done(self.done(host, seat, [at[0], at[1], high], cells, &rooms))
                    }
                }
            }
            stage => stage,
        };
    }

    /// Takes the columns that stood on the ground down to the ground here.
    fn reach_ground(
        &self,
        at: [i32; 3],
        high: i32,
        ground: &[f64],
        rooms: &BTreeMap<[i32; 2], Span>,
        cells: &mut BTreeMap<[i32; 3], Vec<Cell>>,
    ) {
        let read = self.ground.iter().zip(ground);
        let read: BTreeMap<[i32; 2], f64> = read.map(|(there, &here)| (there.at, here)).collect();
        let step = self.step;
        // Where the ground was read, turned, from any of its places.
        let Some(&[x0, y0]) = read.keys().next() else {
            return;
        };
        for foot in &self.feet {
            let [x, y] = foot.column;
            let low = |n: i32, from: i32| (n - from).div_euclid(step) * step + from;
            let corner = [low(x, x0), low(y, y0)];
            let within = |n: i32, low: i32| (f64::from(n - low) + 0.5) / f64::from(step);
            let height = between(within(x, corner[0]), within(y, corner[1]), |dx, dy| {
                let column = [corner[0] + dx as i32 * step, corner[1] + dy as i32 * step];
                read.get(&column).copied()
            });
            let (x, y) = (at[0] + x, at[1] + y);
            let plot = [x, y].map(|n| n >> client::PLOT_BITS);
            let (Some(height), Some(room)) = (height, rooms.get(&plot)) else {
                continue;
            };
            let bottom = (height.floor() as i32 - BURIED).max(room.min[2]);
            for z in bottom..high + foot.lowest {
                put(cells, [x, y, z], foot.cell);
            }
        }
    }

    /// The build in place, if there is room for all of it.
    fn done(
        &self,
        host: &Host<'_>,
        seat: Seat,
        at: [i32; 3],
        cells: BTreeMap<[i32; 3], Vec<Cell>>,
        rooms: &BTreeMap<[i32; 2], Span>,
    ) -> Result<Brought, Refusal> {
        for (&corner, held) in &cells {
            let span = Volumes::chunk_span(corner);
            let plot = [corner[0], corner[1]].map(|n| n >> client::PLOT_BITS);
            let room = rooms.get(&plot).ok_or(Refusal::Seam)?;
            if room.meet(span) == Some(span) {
                continue;
            }
            for (at, _) in span.cells().zip(held).filter(|(_, cell)| !cell.is_air()) {
                if at[2] > room.max[2] {
                    return Err(Refusal::High);
                }
                if at[2] < room.min[2] {
                    return Err(Refusal::Low);
                }
            }
        }
        let parts = self.parts(host, seat, at);
        match parts.iter().all(|part| host.fits(seat, part)) {
            true => Ok(Brought {
                chunks: cells.into_iter().collect(),
                parts,
            }),
            false => Err(Refusal::Seam),
        }
    }

    /// Its parts in place, each by the cells here as it was by its own, the
    /// landmarks first, and each portal led to where its own went.
    fn parts(&self, host: &Host<'_>, seat: Seat, at: [i32; 3]) -> Vec<Part> {
        let turn = DQuat::from_rotation_z(f64::from(self.quarters) * FRAC_PI_2);
        let parts = self.build.parts();
        let landmark = |&place: &usize| matches!(parts[place].shape, Shape::Landmark(_));
        let (mut order, rest): (Vec<usize>, Vec<usize>) = (0..parts.len()).partition(landmark);
        order.extend(rest);
        let mut went = vec![0; parts.len()];
        for (&was, now) in order.iter().zip(1..) {
            went[was] = now;
        }
        let gone = |PartId(was): PartId| went.get(usize::try_from(was).ok()?.checked_sub(1)?);
        order
            .into_iter()
            .map(|place| {
                let mut part = parts[place];
                let [u, v, h] = part.pose.at;
                let [u, v] = turned_point([u, v], self.quarters);
                part.pose.at = [
                    f64::from(at[0]) + u,
                    f64::from(at[1]) + v,
                    f64::from(at[2]) + h,
                ];
                part.pose.rotation = (turn * part.pose.rotation).normalize();
                part.pose = host.leaned(seat, &part.pose);
                if let Shape::Portal(portal) = &mut part.shape {
                    portal.to = portal.to.and_then(gone).copied().map(PartId);
                }
                part
            })
            .collect()
    }
}

/// Puts a cell in the chunk it is in.
pub(crate) fn put(chunks: &mut BTreeMap<[i32; 3], Vec<Cell>>, at: [i32; 3], cell: Cell) {
    let side = CHUNK as i32;
    let corner = at.map(|n| n.div_euclid(side) * side);
    let cells = chunks
        .entry(corner)
        .or_insert_with(|| vec![Cell::AIR; (CHUNK * CHUNK * CHUNK) as usize]);
    cells[Volumes::chunk_span(corner).index(at)] = cell;
}

/// The room the plot of some chunks has, asked by the first of their columns
/// a volume can stand by, as the world asks it.
pub(crate) fn room(host: &Host<'_>, seat: Seat, columns: &[[i32; 2]]) -> Result<Span, Refusal> {
    let mut why = Refusal::Seam;
    for column in columns {
        let [u, v] = column.map(|n| f64::from(n) + f64::from(CHUNK) / 2.0);
        match host.room(seat, SurfacePoint::new(seat.sector(), u, v)) {
            Ok(room) => return Ok(room),
            Err(refusal) => why = refusal.into(),
        }
    }
    Err(why)
}

/// How high the ground under a build was between the places it was read at,
/// in steps from the first of them.
fn height_at(ground: &Ground, x: f64, y: f64) -> Option<f64> {
    between(x, y, |x, y| {
        let across = ground.across as usize;
        let at = (x < across).then(|| ground.heights.get(y * across + x));
        at.flatten().map(|&height| f64::from(height))
    })
}

/// A height between the four places it was read at around a point, in steps
/// between them. Of a corner not read, the others say.
fn between(x: f64, y: f64, read: impl Fn(usize, usize) -> Option<f64>) -> Option<f64> {
    let (x0, y0) = (x.max(0.0).floor(), y.max(0.0).floor());
    let (dx, dy) = ((x - x0).clamp(0.0, 1.0), (y - y0).clamp(0.0, 1.0));
    let (x0, y0) = (x0 as usize, y0 as usize);
    let corners = [
        (0, 0, (1.0 - dx) * (1.0 - dy)),
        (1, 0, dx * (1.0 - dy)),
        (0, 1, (1.0 - dx) * dy),
        (1, 1, dx * dy),
    ];
    let (mut height, mut weight) = (0.0, 0.0);
    for (x, y, share) in corners {
        if let Some(read) = read(x0 + x, y0 + y) {
            height += read * share;
            weight += share;
        }
    }
    (weight > 0.0).then(|| height / weight)
}
