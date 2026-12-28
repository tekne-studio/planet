//! A build brought to a world and stood there: its cells laid in as many ops
//! as they take, then its parts, each op asked once the one before landed.
//! Landed whole, it is one change of the one history. Refused on the way,
//! what landed of it is taken back, and the world is as it was.
//!
//! What stands over a box of columns is razed the same way: the cells, then
//! the parts, as one change.
//!
//! Nothing else is changed by this hand meanwhile, so what the world joins to
//! the last op is always the op before.

use std::collections::VecDeque;

use part::{Part, PartId};
use voxel::{Cell, Span, pack};
use worldgen::Generator;

use crate::cells::{Cells, Seat};
use crate::history::{History, Owner};
use crate::parts::Parts;

/// A build where it is to stand: cells by whole chunks, each by its lowest
/// corner, and parts, all of one seat. A portal leads to the place of its
/// landmark among the parts, counted from 1, and a landmark goes before
/// what leads to it.
#[derive(Clone, Debug, Default)]
pub struct Brought {
    pub chunks: Vec<([i32; 3], Vec<Cell>)>,
    pub parts: Vec<Part>,
}

/// The most bytes of cells one op carries: the world answers other sessions
/// between one and the next.
const LAY_BYTES: usize = 400_000;
/// The most plots one op lays cells in: a volume the world opens costs it
/// the ground under it.
const LAY_PLOTS: usize = 4;

/// What is asked of the world at once.
enum Step {
    Lay(Vec<([i32; 3], Vec<Cell>)>),
    Place(Vec<Part>),
    Raze(Span),
    Remove(Vec<PartId>),
}

impl Step {
    fn owner(&self) -> Owner {
        match self {
            Step::Lay(_) | Step::Raze(_) => Owner::Cells,
            Step::Place(_) | Step::Remove(_) => Owner::Parts,
        }
    }
}

/// The build being stood, and how the last one ended.
#[derive(Default)]
pub(crate) struct Bringing {
    seat: Option<Seat>,
    steps: VecDeque<Step>,
    /// Whose each step that landed was, in order.
    landed: Vec<Owner>,
    /// The op the world has not answered.
    waiting: Option<u32>,
    /// How the last ended, until it is taken: `Err` with the code of why it
    /// was refused.
    ended: Option<Result<(), String>>,
}

/// The systems a build is stood by.
pub(crate) struct Ground<'a> {
    pub generator: &'a Generator,
    pub cells: &'a mut Cells,
    pub parts: &'a mut Parts,
    pub history: &'a mut History,
}

impl Bringing {
    /// Whether a build is being stood.
    pub fn busy(&self) -> bool {
        self.seat.is_some()
    }

    /// Starts to stand a build on a seat.
    pub fn begin(&mut self, seat: Seat, build: Brought, on: Ground<'_>) {
        self.start(seat, steps(build), on);
    }

    /// Starts to raze the cells over a box of columns of a seat, if one is
    /// given, and some parts.
    pub fn raze(&mut self, seat: Seat, cells: Option<Span>, parts: &[PartId], on: Ground<'_>) {
        let parts = parts.chunks(seat::PLACE_PARTS);
        let parts = parts.map(|some| Step::Remove(some.to_vec()));
        let cells = cells.map_or_else(Vec::new, |span| razes(seat, span, on.cells));
        let steps = cells.into_iter().map(Step::Raze).chain(parts).collect();
        self.start(seat, steps, on);
    }

    fn start(&mut self, seat: Seat, steps: VecDeque<Step>, on: Ground<'_>) {
        // What of the parts waits for its cadence goes first: an op in the
        // middle of the build would come between those that join.
        on.parts.send_sets();
        *self = Bringing {
            seat: Some(seat),
            steps,
            ..Bringing::default()
        };
        self.next(on);
    }

    /// Asks for the next step. With no world a step lands at once, and so do
    /// all of them.
    fn next(&mut self, on: Ground<'_>) {
        let Some(seat) = self.seat else {
            return;
        };
        while let Some(step) = self.steps.pop_front() {
            let owner = step.owner();
            let joins = self.landed.last() == Some(&owner);
            self.waiting = match step {
                Step::Lay(chunks) => on.cells.lay(on.generator, seat, chunks, joins),
                Step::Place(parts) => on.parts.place_all(on.generator, seat, &parts, joins),
                Step::Raze(span) => on.cells.raze(seat, span, joins),
                Step::Remove(parts) => on.parts.remove_all(&parts, joins),
            };
            self.landed.push(owner);
            if self.waiting.is_some() {
                return;
            }
        }
        on.history.did_all(&self.landed);
        self.end(Ok(()));
    }

    /// The world answered an op: the next is asked, or what landed is taken
    /// back. False for an op that is none of a build's.
    pub fn answered(&mut self, id: u32, code: &str, on: Ground<'_>) -> bool {
        if self.waiting != Some(id) {
            return false;
        }
        self.waiting = None;
        if code.is_empty() {
            self.next(on);
            return true;
        }
        self.landed.pop();
        while let Some(owner) = self.landed.pop() {
            match owner {
                Owner::Cells => on.cells.take_back(on.generator),
                Owner::Parts => on.parts.restore(on.generator, true),
            }
        }
        self.end(Err(code.to_owned()));
        true
    }

    fn end(&mut self, how: Result<(), String>) {
        *self = Bringing {
            ended: Some(how),
            ..Bringing::default()
        };
    }

    /// The world is gone, with what it kept to take back.
    pub fn lost(&mut self) {
        if self.busy() {
            self.end(Err("offline".to_owned()));
        }
    }

    /// How the last build ended, once.
    pub fn take_ended(&mut self) -> Option<Result<(), String>> {
        self.ended.take()
    }
}

/// The ops a build takes, plot by plot, so what is seen of it grows whole.
fn steps(build: Brought) -> VecDeque<Step> {
    let plot = |at: [i32; 3]| [at[0] >> seat::PLOT_BITS, at[1] >> seat::PLOT_BITS];
    let mut chunks = build.chunks;
    chunks.sort_unstable_by_key(|&(at, _)| (plot(at), at));
    let mut steps = VecDeque::new();
    let (mut lay, mut bytes, mut plots) = (Vec::new(), 0, Vec::new());
    for (at, cells) in chunks {
        let more = pack(&cells).len();
        let opens = plots.last() != Some(&plot(at));
        let full = lay.len() == seat::LAY_CHUNKS
            || bytes + more > LAY_BYTES
            || (opens && plots.len() == LAY_PLOTS);
        if full && !lay.is_empty() {
            steps.push_back(Step::Lay(core::mem::take(&mut lay)));
            (bytes, plots) = (0, Vec::new());
        }
        if plots.last() != Some(&plot(at)) {
            plots.push(plot(at));
        }
        bytes += more;
        lay.push((at, cells));
    }
    if !lay.is_empty() {
        steps.push_back(Step::Lay(lay));
    }
    for parts in build.parts.chunks(seat::PLACE_PARTS) {
        steps.push_back(Step::Place(parts.to_vec()));
    }
    steps
}

/// The boxes of columns a raze of one is asked in, each with no more chunks
/// than an op carries.
fn razes(seat: Seat, span: Span, cells: &Cells) -> Vec<Span> {
    let solid = cells.stored(seat, span);
    let solid = solid.filter(|(_, cells)| cells.iter().any(|cell| !cell.is_air()));
    let held: Vec<(Span, usize)> = solid
        .map(|(held, cells)| (held, pack(&cells).len()))
        .collect();
    if held.is_empty() {
        return vec![span];
    }
    let mut boxes = Vec::new();
    halve(span, held, &mut boxes);
    // A volume with nothing in it goes with the box it is in, and there may
    // be one where no box is left.
    let bare = |empty: &Span| boxes.iter().all(|span| span.meet(*empty).is_none());
    let bare: Vec<Span> = cells.empties(seat, span).filter(bare).collect();
    boxes.extend(bare);
    boxes
}

/// Cuts a box of columns along the edges of chunks until no piece has more of
/// some chunks, each with the bytes it packs to, than an op carries, and keeps
/// those that have any.
fn halve(span: Span, held: Vec<(Span, usize)>, boxes: &mut Vec<Span>) {
    const SIDE: i32 = voxel::CHUNK as i32;
    if held.is_empty() {
        return;
    }
    let chunks = [0, 1].map(|axis| {
        let [low, high] = [span.min[axis], span.max[axis]].map(|n| n.div_euclid(SIDE));
        [low, high - low + 1]
    });
    let axis = usize::from(chunks[1][1] > chunks[0][1]);
    let [low, wide] = chunks[axis];
    // One column of chunks is as high as a volume is, which an op carries.
    let bytes: usize = held.iter().map(|(_, bytes)| bytes).sum();
    if wide == 1 || (held.len() <= seat::LAY_CHUNKS && bytes <= LAY_BYTES) {
        return boxes.push(span);
    }
    let edge = (low + wide / 2) * SIDE;
    let (mut near, mut far) = (span, span);
    (near.max[axis], far.min[axis]) = (edge - 1, edge);
    let (before, after) = held
        .into_iter()
        .partition(|(held, _)| held.max[axis] < edge);
    halve(near, before, boxes);
    halve(far, after, boxes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raze_goes_in_boxes_an_op_carries_that_miss_no_chunk_and_share_none() {
        // A floor of chunks ten high under one end of a box that starts and
        // ends inside a chunk.
        let span = Span::between([-120, 8, 0], [135, 263, 0]);
        let chunk = |x: i32, y: i32, z: i32| {
            Span::between(
                [x * 16, y * 16, z * 16],
                [x * 16 + 15, y * 16 + 15, z * 16 + 15],
            )
        };
        let held: Vec<Span> = (-8..4)
            .flat_map(|x| (0..17).flat_map(move |y| (0..10).map(move |z| chunk(x, y, z))))
            .collect();
        let mut boxes = Vec::new();
        let weighed = held.iter().map(|&held| (held, 100)).collect();
        halve(span, weighed, &mut boxes);
        assert!(boxes.len() > 1);
        let over = |span: &Span, chunk: &Span| {
            let on = |axis: usize| {
                span.min[axis] <= chunk.max[axis] && chunk.min[axis] <= span.max[axis]
            };
            on(0) && on(1)
        };
        for held in &held {
            assert_eq!(boxes.iter().filter(|span| over(span, held)).count(), 1);
        }
        for span in &boxes {
            let chunks = held.iter().filter(|held| over(span, held)).count();
            assert!((1..=seat::LAY_CHUNKS).contains(&chunks), "{chunks}");
        }
        // Heavy ones go fewer at a time.
        let mut heavy = Vec::new();
        let weighed = held.iter().map(|&held| (held, LAY_BYTES / 64)).collect();
        halve(span, weighed, &mut heavy);
        assert!(heavy.len() > boxes.len());
        for span in &heavy {
            assert!(held.iter().filter(|held| over(span, held)).count() <= 64);
        }
    }

    #[test]
    fn a_build_goes_plot_by_plot_a_few_at_a_time() {
        let chunk = |x: i32, z: i32| ([x * 16, 0, z * 16], vec![Cell::solid(1); 4096]);
        let build = Brought {
            // Nine plots of four columns, twenty chunks high.
            chunks: (0..36)
                .flat_map(|x| (0..20).map(move |z| chunk(x, z)))
                .collect(),
            parts: Vec::new(),
        };
        let laid: Vec<Vec<[i32; 3]>> = steps(build)
            .into_iter()
            .map(|step| match step {
                Step::Lay(chunks) => chunks.into_iter().map(|(at, _)| at).collect(),
                _ => panic!("it is cells alone"),
            })
            .collect();
        assert_eq!(laid.iter().map(Vec::len).sum::<usize>(), 720);
        for step in &laid {
            assert!(step.len() <= seat::LAY_CHUNKS);
            let mut plots: Vec<i32> = step.iter().map(|at| at[0] >> 6).collect();
            plots.dedup();
            assert!(plots.len() <= LAY_PLOTS, "{plots:?}");
            assert!(plots.is_sorted());
        }
    }
}
