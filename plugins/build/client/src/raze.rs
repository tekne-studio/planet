//! What stands within reach of the body, counted before it is deleted: the
//! cells and the parts a copy with that reach would take, and the landmarks
//! and the portals it would leave. The cells are counted a few chunks a turn,
//! and again once the reach goes elsewhere or one of them changes.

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

/// The cells of a box being counted.
pub struct Counting {
    seat: Seat,
    span: Span,
    /// How many changes the cells had taken when it began.
    revision: u64,
    /// The chunks left to count.
    left: Vec<Span>,
    cells: usize,
}

impl Counting {
    fn begin(seat: Seat, span: Span, host: &Host<'_>) -> Counting {
        let cells = host.cells();
        Counting {
            seat,
            span,
            revision: cells.revision(),
            left: cells.stored_in(seat, span).collect(),
            cells: 0,
        }
    }

    fn is_of(&self, seat: Seat, span: Span, host: &Host<'_>) -> bool {
        (self.seat, self.span, self.revision) == (seat, span, host.cells().revision())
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
    if !counting
        .as_ref()
        .is_some_and(|held| held.is_of(seat, span, host))
    {
        *counting = None;
    }
    let held = counting.get_or_insert_with(|| Counting::begin(seat, span, host));
    let chunks = chunks.unwrap_or(CHUNKS_A_TURN);
    let from = held.left.len().saturating_sub(chunks);
    for chunk in held.left.drain(from..) {
        let cells = host.cells().read(seat, chunk);
        held.cells += cells.iter().filter(|cell| !cell.is_air()).count();
    }
    let come = host.cells().come() && !host.cells().wanting(seat, span);
    let mut within = Within {
        cells: (come && !held.working()).then_some(held.cells),
        empty: host.cells().empties(seat, span).count(),
        ..Within::default()
    };
    for (_, part) in parts_over(seat, span, host) {
        *match part.shape {
            Shape::Landmark(_) => &mut within.landmarks,
            Shape::Portal(_) => &mut within.portals,
            _ => &mut within.parts,
        } += 1;
    }
    within
}
