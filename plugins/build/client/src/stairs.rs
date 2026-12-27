//! A flight of stairs ahead of the body, along the one of the four ways of
//! its cells it looks nearest to. It goes down from the edge of a floor to
//! what is under it, up to the top of what stands ahead, or up so many steps
//! with nothing to reach, a block a step, as a walker and a horse take them.
//! It opens the volumes it passes through, as a build brought does.

use std::collections::{BTreeMap, BTreeSet};

use client::{Brought, Feet, Host, PLOT_BITS, Seat};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use topology::{BLOCK_M, SurfacePoint};
use voxel::{Cell, Span};

use crate::stand::{put, room};
use crate::{Refusal, level};

/// How wide a flight can be, in blocks.
pub const WIDTHS: [u32; 4] = [2, 4, 8, 16];
/// How deep each step can be, in blocks: from steep to gentle.
pub const DEPTHS: [u32; 3] = [1, 2, 3];
/// How many steps a flight can be asked for.
pub const STEPS: [u32; 4] = [4, 8, 16, 32];
/// Steps of a flight up with nothing to reach and no count asked for.
const FREE: i32 = 8;
/// How far ahead of the feet an edge or something to climb is looked for,
/// how far up its top is, and how far under feet in the air a floor is, in
/// blocks.
const AHEAD: i32 = 24;
const OVER: i32 = 128;
const UNDER: i32 = 256;
/// The most steps of a flight.
const MOST: i32 = 256;
/// Blocks an open step is thick, so it holds on to the next one down.
const THICK: i32 = 2;

/// Which way a flight goes from the feet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// Down from an edge ahead, else up.
    #[default]
    Auto,
    Up,
    Down,
}

/// How a flight is made.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Stairs {
    pub way: Way,
    pub width: u32,
    pub depth: u32,
    /// How many steps it has. None for as many as reach.
    pub steps: Option<u32>,
}

impl Default for Stairs {
    fn default() -> Stairs {
        Stairs {
            way: Way::Auto,
            width: WIDTHS[1],
            depth: DEPTHS[1],
            steps: None,
        }
    }
}

impl Stairs {
    /// The nearest to it of what is on offer.
    pub fn on_offer(self) -> Stairs {
        let nearest = |on: &[u32], asked: u32| {
            let nearest = on.iter().copied().min_by_key(|n| n.abs_diff(asked));
            nearest.unwrap_or(asked)
        };
        Stairs {
            way: self.way,
            width: nearest(&WIDTHS, self.width),
            depth: nearest(&DEPTHS, self.depth),
            steps: self.steps.map(|asked| nearest(&STEPS, asked)),
        }
    }
}

/// Where a flight is looked for: the feet, and the way they look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stand {
    seat: Seat,
    /// The cell the feet are in, on the floor under them.
    feet: [i32; 3],
    /// The axis looked along, and which way.
    axis: usize,
    out: i32,
}

impl Stand {
    fn of(host: &Host<'_>, feet: Feet, forward: DVec3) -> Stand {
        let seat = feet.seat;
        let mut cell = [
            feet.point.u.floor() as i32,
            feet.point.v.floor() as i32,
            level(feet),
        ];
        let along = [0, 1].map(|axis| {
            let mut next = cell;
            next[axis] += 1;
            (host.corner(seat, next) - host.corner(seat, cell)).dot(forward)
        });
        let axis = usize::from(along[1].abs() > along[0].abs());
        let stand = Stand {
            seat,
            feet: cell,
            axis,
            out: if along[axis] < 0.0 { -1 } else { 1 },
        };
        cell[2] = stand.floor(host, 0).unwrap_or(cell[2]);
        Stand {
            feet: cell,
            ..stand
        }
    }

    /// The cell so far ahead of the feet, so far to one side, at a height.
    fn cell(self, ahead: i32, aside: i32, z: i32) -> [i32; 3] {
        let mut cell = self.feet;
        cell[self.axis] += self.out * ahead;
        cell[1 - self.axis] += aside;
        cell[2] = z;
        cell
    }

    fn solid(self, host: &Host<'_>, ahead: i32, z: i32) -> bool {
        !host
            .cells()
            .cell(self.seat, self.cell(ahead, 0, z))
            .is_air()
    }

    /// The first cell feet stand in at a column ahead, no higher than they
    /// are: over what is built or over the ground.
    fn floor(self, host: &Host<'_>, ahead: i32) -> Option<i32> {
        let [x, y, z] = self.cell(ahead, 0, self.feet[2]);
        let ground = ground(host, self.seat, [x, y]).round() as i32;
        let low = ground.max(z - UNDER);
        let built = (low..z).rev().find(|&under| self.solid(host, ahead, under));
        built
            .map(|under| under + 1)
            .or((ground >= z - UNDER).then_some(ground.min(z)))
    }

    /// How far ahead the floor ends, at least two blocks over what is past it.
    fn edge(self, host: &Host<'_>) -> Option<i32> {
        let z = self.feet[2];
        (1..=AHEAD).find(|&ahead| self.floor(host, ahead).is_none_or(|floor| floor <= z - 2))
    }

    /// How far ahead something too high to step on stands, and the cell feet
    /// stand in on top of it. Under a roof, what hangs from it is no such
    /// thing: only what stands at the feet's own height is.
    fn climb(self, host: &Host<'_>) -> Option<(i32, i32)> {
        let z = self.feet[2];
        let roofed = (z..z + OVER).any(|over| self.solid(host, 0, over));
        let reach = if roofed { 2 } else { OVER };
        (1..=AHEAD).find_map(|ahead| {
            let foot = (z..z + reach).find(|&at| self.solid(host, ahead, at))?;
            let top = (foot..z + OVER).find(|&at| !self.solid(host, ahead, at))?;
            (top >= z + 2).then_some((ahead, top))
        })
    }
}

/// A flight where it would stand, and what it was found for.
#[derive(Debug)]
pub struct Flight {
    stand: Stand,
    stairs: Stairs,
    revision: u64,
    /// The top of each step, or why there is no flight.
    steps: Result<Vec<Span>, Refusal>,
}

impl Flight {
    /// The flight ahead of a body that looks `forward`. The one before is
    /// kept while nothing of it changed.
    pub fn ahead(
        host: &Host<'_>,
        forward: DVec3,
        stairs: Stairs,
        before: Option<Flight>,
    ) -> Flight {
        let stand = Stand::of(host, host.feet(), forward);
        let revision = host.cells().revision();
        let same = |held: &Flight| {
            held.stand == stand && held.stairs == stairs && held.revision == revision
        };
        before.filter(same).unwrap_or_else(|| Flight {
            stand,
            stairs,
            revision,
            steps: steps(host, stand, stairs),
        })
    }

    pub fn seat(&self) -> Seat {
        self.stand.seat
    }

    /// The top of each step, none with no flight.
    pub fn treads(&self) -> &[Span] {
        self.steps.as_deref().unwrap_or(&[])
    }

    /// How high a body stands on the flight at a column, in metres, when the
    /// flight passes there at its feet or over them.
    pub fn floor_m(&self, feet: Feet) -> Option<f64> {
        let (x, y) = (feet.point.u.floor() as i32, feet.point.v.floor() as i32);
        let tread = self.treads().iter().find(|tread| {
            let z = tread.min[2];
            z >= level(feet) && tread.contains([x, y, z])
        })?;
        Some(f64::from(tread.max[2] + 1) * BLOCK_M)
    }

    /// The flight as it lands, in a paint, with room for all of it: open
    /// under its steps, or solid down to what is under them. What is built
    /// where it passes stays as it is.
    pub fn build(&self, host: &Host<'_>, paint: u8, solid: bool) -> Result<Brought, Refusal> {
        let seat = self.stand.seat;
        let treads = self.steps.as_ref().map_err(|why| *why)?;
        let mut columns: BTreeMap<[i32; 2], [i32; 2]> = BTreeMap::new();
        for tread in treads {
            for [x, y, z] in tread.cells() {
                let bottom = match solid {
                    true => {
                        let ground = (ground(host, seat, [x, y]).floor() as i32 - 1).min(z);
                        let built = (ground..z)
                            .rev()
                            .find(|&at| !host.cells().cell(seat, [x, y, at]).is_air());
                        built.map_or(ground, |at| at + 1)
                    }
                    false => z + 1 - THICK,
                };
                columns.insert([x, y], [bottom, z]);
            }
        }
        let plot = |column: [i32; 2]| column.map(|n| n >> PLOT_BITS);
        let mut plots: BTreeMap<[i32; 2], BTreeSet<[i32; 2]>> = BTreeMap::new();
        for &column in columns.keys() {
            let side = voxel::CHUNK as i32;
            let chunk = column.map(|n| n.div_euclid(side) * side);
            plots.entry(plot(column)).or_default().insert(chunk);
        }
        let mut rooms = BTreeMap::new();
        for (plot, chunks) in plots {
            let chunks: Vec<[i32; 2]> = chunks.into_iter().collect();
            rooms.insert(plot, room(host, seat, &chunks)?);
        }
        let mut chunks = BTreeMap::new();
        for (column, [bottom, top]) in columns {
            let room = rooms[&plot(column)];
            if top > room.max[2] {
                return Err(Refusal::High);
            }
            for z in bottom.max(room.min[2])..=top {
                let at = [column[0], column[1], z];
                if host.cells().cell(seat, at).is_air() {
                    put(&mut chunks, at, Cell::solid(paint));
                }
            }
        }
        match chunks.is_empty() {
            true => Err(Refusal::Steps),
            false => Ok(Brought {
                chunks: chunks.into_iter().collect(),
                parts: Vec::new(),
            }),
        }
    }
}

/// How high the ground is at the middle of a column, in blocks.
fn ground(host: &Host<'_>, seat: Seat, column: [i32; 2]) -> f64 {
    let [u, v] = column.map(|n| f64::from(n) + 0.5);
    host.ground(seat, SurfacePoint::new(seat.sector(), u, v))
}

/// The steps of a flight, from the end near what it was found by.
fn steps(host: &Host<'_>, stand: Stand, stairs: Stairs) -> Result<Vec<Span>, Refusal> {
    let edge = match stairs.way {
        Way::Up => None,
        Way::Auto | Way::Down => stand.edge(host),
    };
    match (edge, stairs.way) {
        (Some(edge), _) => down(host, stand, stairs, edge),
        (None, Way::Down) => Err(Refusal::Steps),
        (None, _) => Ok(up(host, stand, stairs)),
    }
}

/// One step: how far ahead it begins, and how high.
fn tread(stand: Stand, stairs: Stairs, ahead: i32, z: i32) -> Span {
    let (width, depth) = (stairs.width as i32, stairs.depth as i32);
    Span::between(
        stand.cell(ahead, -width / 2, z),
        stand.cell(ahead + depth - 1, width - width / 2 - 1, z),
    )
}

/// Steps up to the top of what is ahead, the last one under it, or as many
/// as asked for from the feet on.
fn up(host: &Host<'_>, stand: Stand, stairs: Stairs) -> Vec<Span> {
    let z = stand.feet[2];
    let depth = stairs.depth as i32;
    let (first, count) = match (stand.climb(host), stairs.steps) {
        (Some((ahead, top)), None) => (ahead - (top - z - 1) * depth, top - z - 1),
        (_, asked) => (2, asked.map_or(FREE, |asked| asked as i32)),
    };
    (0..count)
        .map(|step| tread(stand, stairs, first + step * depth, z + step))
        .collect()
}

/// Steps down from an edge, until one would be in the ground all along or in
/// what is built.
fn down(host: &Host<'_>, stand: Stand, stairs: Stairs, edge: i32) -> Result<Vec<Span>, Refusal> {
    let most = stairs.steps.map_or(MOST, |asked| asked as i32);
    let mut steps = Vec::new();
    for step in 0..most {
        let z = stand.feet[2] - 2 - step;
        let tread = tread(stand, stairs, edge + step * stairs.depth as i32, z);
        // The ground is read at the corners of a step.
        let [low, high] = [tread.min, tread.max];
        let corners = [
            [low[0], low[1]],
            [low[0], high[1]],
            [high[0], low[1]],
            [high[0], high[1]],
        ];
        let buried = corners
            .iter()
            .all(|&column| ground(host, stand.seat, column) >= f64::from(z + 1));
        let built = tread
            .cells()
            .all(|at| !host.cells().cell(stand.seat, at).is_air());
        if buried || built {
            return match steps.is_empty() {
                true => Err(Refusal::Steps),
                false => Ok(steps),
            };
        }
        steps.push(tread);
    }
    match stairs.steps {
        Some(_) => Ok(steps),
        None => Err(Refusal::High),
    }
}
