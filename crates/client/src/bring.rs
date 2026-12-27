//! A build brought to a world and stood there: its cells laid in as many ops
//! as they take, then its parts, each op asked once the one before landed.
//! Landed whole, it is one change of the one history. Refused on the way,
//! what landed of it is taken back, and the world is as it was.
//!
//! A volume closed with all that stands in it goes the same way: the volume,
//! then its parts, as one change.
//!
//! Nothing else is changed by this hand meanwhile, so what the world joins to
//! the last op is always the op before.

use std::collections::VecDeque;

use part::{Part, PartId};
use topology::SurfacePoint;
use voxel::{Cell, pack};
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
    Close(SurfacePoint),
    Remove(Vec<PartId>),
}

impl Step {
    fn owner(&self) -> Owner {
        match self {
            Step::Lay(_) | Step::Close(_) => Owner::Cells,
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

    /// Starts to close the volume over a column of a seat, with some parts.
    pub fn clear(&mut self, seat: Seat, over: SurfacePoint, parts: &[PartId], on: Ground<'_>) {
        let parts = parts.chunks(seat::PLACE_PARTS);
        let parts = parts.map(|some| Step::Remove(some.to_vec()));
        let steps = core::iter::once(Step::Close(over)).chain(parts).collect();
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
                Step::Close(over) => {
                    on.cells.close(seat, over);
                    on.cells.last_ask()
                }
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

#[cfg(test)]
mod tests {
    use super::*;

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
