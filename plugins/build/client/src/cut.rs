//! A cut across a build seen alone: how high it is, and what stands under
//! it, which would leave. What stands at each height is counted once, and
//! again when a change lands, so a height dragged costs a sum.

use std::collections::BTreeMap;

use client::{Feet, Guide, Host, part_box};
use voxel::{Gesture, Span};

/// Boxes shown round the parts that would leave: past these, what shows
/// them is the count.
const BOXES: usize = 64;

/// What a cut would take, and how high it may be.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
pub struct Cuts {
    /// Blocks over the floor, 0 for none.
    pub height: i32,
    /// The highest it goes: something is always left.
    pub most: i32,
    pub cells: usize,
    pub parts: usize,
}

/// A cut being set, in place of the tool's own hand.
pub struct Cutting {
    height: i32,
    /// The lowest height there is and what stands at each, cells and parts.
    floor: i32,
    rows: BTreeMap<i32, [usize; 2]>,
    /// The box its cells fill.
    filled: Option<Span>,
    /// Where the changes stood when that was counted.
    counted: u64,
}

impl Cutting {
    /// A cut at a height, over what stands on the floor. `None` in a world.
    pub fn at(height: i32, host: &Host<'_>) -> Option<Cutting> {
        let (seat, floor) = (host.alone_over()?.seat, host.floor()?);
        let mut rows: BTreeMap<i32, [usize; 2]> = BTreeMap::new();
        let filled = host.cells().filled(seat);
        if let Some(filled) = filled {
            for (span, cells) in host.cells().stored(seat, filled) {
                let solid = span.cells().zip(cells).filter(|(_, cell)| !cell.is_air());
                for ([.., z], _) in solid {
                    rows.entry(z).or_default()[0] += 1;
                }
            }
        }
        for (_, on, part) in host.parts().all() {
            if on == seat {
                let z = part.pose.at[2].floor() as i32;
                rows.entry(z).or_default()[1] += 1;
            }
        }
        let mut cutting = Cutting {
            height: 0,
            floor,
            rows,
            filled,
            counted: host.history_mark(),
        };
        cutting.set(height);
        Some(cutting)
    }

    /// Moves it to another height, as far as leaves something standing.
    pub fn set(&mut self, height: i32) {
        self.height = height.clamp(0, self.most());
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    /// Whether anything changed since what stands was counted.
    pub fn stale(&self, host: &Host<'_>) -> bool {
        self.counted != host.history_mark()
    }

    /// The height under which all goes, `None` at the floor, where nothing
    /// is cut.
    pub fn under(&self) -> Option<i32> {
        (self.height > 0).then_some(self.floor + self.height)
    }

    fn most(&self) -> i32 {
        let top = self.rows.last_key_value();
        top.map_or(0, |(&top, _)| (top - self.floor).max(0))
    }

    pub fn cuts(&self) -> Cuts {
        let under = self.under();
        let gone = under.into_iter().flat_map(|under| self.rows.range(..under));
        let [cells, parts] = gone.fold([0, 0], |[cells, parts], (_, row)| {
            [cells + row[0], parts + row[1]]
        });
        Cuts {
            height: self.height,
            most: self.most(),
            cells,
            parts,
        }
    }

    /// Shows what would leave as what is deleted is shown, and a box round
    /// each part that would.
    pub fn show(&self, host: &mut Host<'_>) {
        let Some(Feet { seat, .. }) = host.alone_over() else {
            return;
        };
        let under = self.under();
        let span = self.filled.zip(under).map(|(mut span, under)| {
            span.max[2] = span.max[2].min(under - 1);
            span
        });
        let span = span.filter(|span| span.max[2] >= span.min[2]);
        host.preview(span.map(|span| (seat, Gesture::Delete { span })));
        let gone = |part: &part::Part| under.is_some_and(|z| part.pose.at[2] < f64::from(z));
        let parts = host.parts().all();
        let boxes = parts
            .filter(|(_, on, part)| *on == seat && gone(part))
            .map(|(.., part)| Guide {
                seat,
                span: part_box(part),
                paint: None,
            });
        let boxes: Vec<Guide> = boxes.take(BOXES).collect();
        host.guide(&boxes);
    }
}
