//! What stands around a body, copied: every cell and part within reach of
//! its feet, said from them, whatever volumes they stand in. It is read off
//! what this client holds, so nothing is asked of the world.
//!
//! The cells and the parts are read at once, as they stand when it is asked
//! for; the ground under them is read a few rows a turn after.

use buildfile::{Build, Ground};
use std::collections::BTreeSet;

use client::{Feet, Host, PartId, Seat};
use part::Part;
use topology::SurfacePoint;
use voxel::{Cell, Span};

use crate::raze::parts_over;
use crate::stand::Stood;
use crate::{Refusal, level};

/// How far around the feet a copy may reach, in blocks, along each side of
/// the ground: 16, 32, 64 and 128 metres. The corner of the widest is well
/// within what a client holds of a world whole.
pub const REACHES: [u32; 4] = [32, 64, 128, 256];
/// The sides of what is copied are cut by this many blocks, so what shows
/// it stands still while a body takes a few steps.
const CUT: i32 = 8;
/// Blocks between the columns whose ground is read.
const STEP: u32 = 4;
/// How far what shows a copy stands under the feet and over them, in blocks:
/// a copy takes what is at any height, and a wall to the sky shows nothing.
const SHOWN: [i32; 2] = [16, 48];

/// The box a copy takes around a body: the columns within reach of its
/// feet, at any height.
pub fn around(feet: Feet, reach: u32) -> Span {
    let reach = reach as i32;
    let side = |at: f64| {
        let at = at.floor() as i32;
        let low = (at - reach).div_euclid(CUT) * CUT;
        let high = (at + reach).div_euclid(CUT) * CUT + CUT - 1;
        [low, high]
    };
    let ([x0, x1], [y0, y1]) = (side(feet.point.u), side(feet.point.v));
    Span {
        min: [x0, y0, i32::MIN / 2],
        max: [x1, y1, i32::MAX / 2],
    }
}

/// The same box as it is shown: near the feet alone.
pub fn shown(feet: Feet, reach: u32) -> Span {
    let floor = level(feet).div_euclid(CUT) * CUT;
    let Span { mut min, mut max } = around(feet, reach);
    (min[2], max[2]) = (floor - SHOWN[0], floor + SHOWN[1] - 1);
    Span { min, max }
}

/// What was copied, and what of it does not come.
#[derive(Clone, Debug)]
pub struct Copied {
    pub build: Build,
    /// Whether something built goes on past the reach, and is cut there.
    pub cut: bool,
    /// The files it shows that came with it in a file, by their names: the
    /// world may lack them. None of a copy of what stands here.
    pub brings: BTreeSet<String>,
}

/// A copy whose ground is still being read.
pub struct Copying {
    seat: Seat,
    /// What the copy is counted from: the cell the feet are in.
    origin: [i32; 3],
    /// What stands alone as it came, when that is what is copied.
    stood: Option<Stood>,
    ground: Ground,
    rows: u32,
    copied: Copied,
}

impl Copying {
    /// Copies the cells within reach of a body's feet, and if asked the
    /// parts, but those that belong to the place.
    pub fn of(
        feet: Feet,
        reach: u32,
        with_parts: bool,
        host: &Host<'_>,
    ) -> Result<Copying, Refusal> {
        let span = around(feet, reach);
        if !host.cells().come() || host.cells().wanting(feet.seat, span) {
            return Err(Refusal::Far);
        }
        let goes = |part: &Part| with_parts && !part.shape.is_of_the_place();
        Copying::taken(feet.seat, span, under(feet), goes, host)
    }

    /// Copies all that stands where a build is seen alone, the landmarks and
    /// the portals its file came with among it, counted from
    /// where the one that came stands, or from over the middle of the floor.
    /// Over the ground that one came with, it says that ground again, so a
    /// file opened and saved meets a hill as it did.
    pub fn whole(home: Feet, stood: Option<Stood>, host: &Host<'_>) -> Result<Copying, Refusal> {
        let everywhere = Span {
            min: [i32::MIN / 2; 3],
            max: [i32::MAX / 2; 3],
        };
        let origin = stood.as_ref().map_or(under(home), |stood| stood.at);
        let mut copying = Copying::taken(home.seat, everywhere, origin, |_| true, host)?;
        if let Some(stood) = &stood {
            copying.copied.build.generator = stood.generator;
        }
        copying.stood = stood;
        Ok(copying)
    }

    /// Copies the cells of a box, and the parts that go whose anchor is in
    /// it, counted from a cell.
    fn taken(
        seat: Seat,
        span: Span,
        origin: [i32; 3],
        goes: impl Fn(&Part) -> bool,
        host: &Host<'_>,
    ) -> Result<Copying, Refusal> {
        let (cells, parts) = (host.cells(), host.parts());
        let from = |at: [i32; 3]| [0, 1, 2].map(|i| at[i] - origin[i]);
        let mut build = Build::new(host.generator_version());
        let mut cut = false;
        for (held, laid) in cells.stored(seat, span) {
            if build.chunks().len() > buildfile::CHUNKS {
                return Err(Refusal::Size);
            }
            for (at, cell) in held.cells().zip(laid).filter(|(_, cell)| !cell.is_air()) {
                build.set(from(at), cell);
                cut |= beyond(span, at).is_some_and(|next| !cells.cell(seat, next).is_air());
            }
        }
        // A part goes when its anchor is in the box: a part is never cut.
        let taken: Vec<(PartId, Part)> = parts_over(seat, span, host)
            .filter(|(_, part)| goes(part))
            .map(|(id, part)| {
                let mut part = *part;
                part.pose = host.squared(seat, &part.pose);
                part.pose.at = [0, 1, 2].map(|i| part.pose.at[i] - f64::from(origin[i]));
                // A portal says its landmark by the name everyone knows it
                // by; one the world has yet to name is led to by none.
                (PartId(parts.known_as(id).unwrap_or(0)), part)
            })
            .collect();
        if taken.len() > buildfile::PARTS {
            return Err(Refusal::Size);
        }
        build.take_parts(&taken);
        let Some([low, high]) = columns(&build) else {
            return Err(Refusal::Nothing);
        };
        let across = |i: usize| ((high[i] - low[i]) as u32).div_ceil(STEP) + 1;
        Ok(Copying {
            seat,
            origin,
            stood: None,
            ground: Ground {
                corner: low,
                step: STEP,
                across: across(0),
                heights: Vec::with_capacity((across(0) * across(1)) as usize),
            },
            rows: across(1),
            copied: Copied {
                build,
                cut,
                brings: BTreeSet::new(),
            },
        })
    }

    /// Reads the ground at up to `columns` more columns, whole rows of them.
    /// What was copied, once all is read.
    pub fn more(&mut self, host: &Host<'_>, columns: usize) -> Option<Copied> {
        let Copying { seat, origin, .. } = *self;
        let stood = self.stood.as_ref();
        let raised = stood.is_some_and(|stood| host.floor() > Some(stood.floor));
        let ground = &mut self.ground;
        let across = ground.across as usize;
        let read = ground.heights.len() / across;
        let rows = (columns / across).max(1);
        for row in read..read.saturating_add(rows).min(self.rows as usize) {
            let v = origin[1] + ground.corner[1] + row as i32 * STEP as i32;
            ground.heights.extend((0..across).map(|column| {
                let u = origin[0] + ground.corner[0] + column as i32 * STEP as i32;
                let point = SurfacePoint::new(seat.sector(), f64::from(u), f64::from(v));
                let came = stood.and_then(|stood| stood.ground([u, v]));
                let here = host.ground(seat, point);
                // Cut from under, it stands on the floor raised to it.
                let height = came.map_or(here, |came| match raised {
                    true => came.max(here),
                    false => came,
                });
                (height - f64::from(origin[2])) as f32
            }));
        }
        if ground.heights.len() < across * self.rows as usize {
            return None;
        }
        let mut copied = self.copied.clone();
        copied.build.ground = Some(ground.clone());
        Some(copied)
    }
}

/// The cell some feet are in.
pub fn under(feet: Feet) -> [i32; 3] {
    let SurfacePoint { u, v, .. } = feet.point;
    [span_floor(u), span_floor(v), level(feet)]
}

fn span_floor(at: f64) -> i32 {
    at.floor() as i32
}

/// The cell next to one on the side of a box, out of it along the ground.
fn beyond(span: Span, at: [i32; 3]) -> Option<[i32; 3]> {
    (0..2).find_map(|axis| {
        let step = match at[axis] {
            n if n == span.min[axis] => -1,
            n if n == span.max[axis] => 1,
            _ => return None,
        };
        let mut next = at;
        next[axis] += step;
        Some(next)
    })
}

/// The columns a build stands over, from its lowest corner to past its
/// highest. `None` for one that holds nothing.
fn columns(build: &Build) -> Option<[[i32; 2]; 2]> {
    let solid = |(span, cells): (Span, &[Cell])| {
        let held = span.cells().zip(cells.to_vec());
        let held = held.filter(|(_, cell)| !cell.is_air());
        held.map(|([x, y, _], _)| [x, y]).collect::<Vec<_>>()
    };
    let cells = build.chunks().flat_map(solid);
    let parts = (build.parts().iter()).map(|part| {
        let [x, y, _] = part.pose.at.map(span_floor);
        [x, y]
    });
    cells.chain(parts).fold(None, |held, [x, y]| {
        let [low, high] = held.unwrap_or([[x, y], [x + 1, y + 1]]);
        Some([
            [low[0].min(x), low[1].min(y)],
            [high[0].max(x + 1), high[1].max(y + 1)],
        ])
    })
}

/// The bytes base64 says, whole groups of four digits. `None` for what is
/// none.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let digit = |c: u8| {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        Some(u32::from(value))
    };
    if text.len() % 4 != 0 {
        return None;
    }
    let held = text.trim_end_matches('=');
    if text.len() - held.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(held.len() / 4 * 3 + 2);
    for four in held.as_bytes().chunks(4) {
        let mut bits = 0;
        for at in 0..4 {
            bits = bits << 6 | four.get(at).map_or(Some(0), |&c| digit(c))?;
        }
        let bytes = bits.to_be_bytes();
        out.extend(&bytes[1..four.len()]);
    }
    Some(out)
}

/// Bytes as JSON carries them: base64.
pub fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for digit in 0..4 {
            out.push(match digit <= three.len() {
                true => char::from(DIGITS[(bits >> (18 - 6 * digit)) as usize & 63]),
                false => '=',
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{base64, from_base64};

    #[test]
    fn bytes_go_as_base64() {
        let said = ["", "f", "fo", "foo", "foob"].map(|text| base64(text.as_bytes()));
        assert_eq!(said, ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        assert_eq!(base64(&[0xff, 0xef, 0xbe]), "/+++");
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", &[0xff, 0xef, 0xbe]] {
            assert_eq!(from_base64(&base64(bytes)).as_deref(), Some(bytes));
        }
        for wrong in ["Zg=", "Z===", "Zm9*", "Zg==Zg=="] {
            assert_eq!(from_base64(wrong), None, "{wrong}");
        }
    }
}
