//! What stands within reach of the body, counted before it is deleted: the
//! cells and the parts a copy with that reach would take, and the landmarks
//! and the portals it would leave. The cells are counted a few chunks a turn,
//! and all of it again only once the reach goes elsewhere, or a cell or a part
//! changes: a turn where nothing did reads nothing.

use client::{Host, PartId, Seat};
use part::Shape;
use serde::Serialize;
use voxel::Span;

/// Chunks whose cells are counted in one turn.
const CHUNKS_A_TURN: usize = 64;

/// What a front end is told stands within reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Within {
    /// `None` while they are being counted, or are yet to come.
    pub cells: Option<usize>,
    /// The parts that are no landmark and no portal.
    pub parts: usize,
    pub landmarks: usize,
    pub portals: usize,
    /// Volumes with nothing in them.
    pub empty: usize,
}

/// What the client holds a count was made of: how many changes the cells had
/// taken and how many the parts, and whether all that is near had come.
type Held = (u64, u64, bool);

/// What stands over a box of columns, being counted.
pub struct Counting {
    seat: Seat,
    span: Span,
    held: Held,
    /// The chunks left to count.
    left: Vec<Span>,
    cells: usize,
    /// All that is said of it, its cells once they are counted.
    within: Within,
}

impl Counting {
    fn begin(seat: Seat, span: Span, host: &Host<'_>) -> Counting {
        let cells = host.cells();
        let mut within = Within {
            empty: cells.empties(seat, span).count(),
            ..Within::default()
        };
        for (_, part) in parts_over(seat, span, host) {
            *match part.shape {
                Shape::Landmark(_) => &mut within.landmarks,
                Shape::Portal(_) => &mut within.portals,
                _ => &mut within.parts,
            } += 1;
        }
        Counting {
            seat,
            span,
            held: Counting::held(host),
            left: cells.stored_in(seat, span).collect(),
            cells: 0,
            within,
        }
    }

    fn held(host: &Host<'_>) -> Held {
        let cells = host.cells();
        (cells.revision(), host.parts().changed(), cells.come())
    }

    fn is_of(&self, seat: Seat, span: Span, host: &Host<'_>) -> bool {
        (self.seat, self.span, self.held) == (seat, span, Counting::held(host))
    }

    /// Counts up to `chunks` more chunks of the cells.
    fn more(&mut self, host: &Host<'_>, chunks: usize) {
        let cells = host.cells();
        let from = self.left.len().saturating_sub(chunks);
        for chunk in self.left.drain(from..) {
            let read = cells.read(self.seat, chunk);
            self.cells += read.iter().filter(|cell| !cell.is_air()).count();
        }
        let come = cells.come() && !cells.wanting(self.seat, self.span);
        if come && self.left.is_empty() {
            self.within.cells = Some(self.cells);
        }
    }

    /// Whether some of it is still to be counted.
    pub fn working(&self) -> bool {
        !self.left.is_empty()
    }
}

/// The parts of a seat whose anchor is over a box of columns.
pub fn parts_over<'a>(
    seat: Seat,
    span: Span,
    host: &'a Host<'_>,
) -> impl Iterator<Item = (PartId, &'a part::Part)> {
    host.parts()
        .all()
        .filter(move |(_, on, part)| *on == seat && over(span, part))
        .map(|(id, _, part)| (id, part))
}

/// Whether a part's anchor is over a box of columns, at whatever height.
fn over(span: Span, part: &part::Part) -> bool {
    let [u, v, _] = part.pose.at.map(|n| n.floor() as i32);
    span.contains([u, v, span.min[2]])
}

/// Whether anything built stands over a box of columns.
pub fn any_cell(seat: Seat, span: Span, host: &Host<'_>) -> bool {
    let mut stored = host.cells().stored(seat, span);
    stored.any(|(_, cells)| cells.iter().any(|cell| !cell.is_air()))
}

/// Counts what stands over a box of columns, up to `chunks` more chunks of
/// its cells now.
pub fn count(
    counting: &mut Option<Counting>,
    seat: Seat,
    span: Span,
    host: &Host<'_>,
    chunks: Option<usize>,
) -> Within {
    let known = (counting.as_ref()).is_some_and(|counting| counting.is_of(seat, span, host));
    if !known {
        *counting = None;
    }
    let counting = counting.get_or_insert_with(|| Counting::begin(seat, span, host));
    if !known || counting.working() {
        counting.more(host, chunks.unwrap_or(CHUNKS_A_TURN));
    }
    counting.within
}
