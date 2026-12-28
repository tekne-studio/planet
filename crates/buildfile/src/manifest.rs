//! A build as its manifest says it, and back. What is read is checked here,
//! whole: past this the build is one any world can be asked for.

use std::collections::BTreeMap;

use part::{Part, Shape};
use protocol::Message;
use protocol::build as wire;
use seat::{Seat, part_from_wire, part_wire};
use voxel::{Cell, Edge, Finish, Paint, pack, unpack};

use crate::{Build, CELLS, CHUNKS, FILES, Ground, PARTS, REACH, Refusal};

/// The most heights of the ground a build says.
const HEIGHTS: usize = 1 << 18;

/// The seat a part is read and written on: the file says none, and what
/// reads it seats each part anew.
fn unseated() -> Seat {
    Seat::from_key(0).expect("the first sector of the planet")
}

pub fn write(build: &Build, files: impl Iterator<Item = (String, u64)>) -> Vec<u8> {
    // Only the paints it uses, in the order of the bytes that say them.
    let mut used = [false; 256];
    for paint in (build.chunks.values().flatten()).filter_map(|c| c.paint()) {
        used[usize::from(paint)] = true;
    }
    let paints: Vec<u8> = (0..=u8::MAX).filter(|&b| used[usize::from(b)]).collect();
    let mut places = [0; 256];
    for (&paint, place) in paints.iter().zip(0..) {
        places[usize::from(paint)] = place;
    }
    let chunk = |(&[x, y, z], cells): (&[i32; 3], &Vec<Cell>)| {
        let named: Vec<Cell> = (cells.iter())
            .map(|cell| {
                cell.paint()
                    .map_or(Cell::AIR, |paint| Cell::solid(places[usize::from(paint)]))
            })
            .collect();
        wire::Chunk {
            x,
            y,
            z,
            runs: pack(&named),
        }
    };
    wire::Build {
        generator: build.generator,
        paints: paints.iter().map(|&byte| paint_wire(byte)).collect(),
        chunks: build.chunks.iter().map(chunk).collect(),
        parts: (build.parts.iter())
            .map(|part| protocol::parts::Part {
                seat: None,
                ..part_wire(unseated(), part)
            })
            .collect(),
        ground: build.ground.as_ref().map(|ground| wire::Ground {
            x: ground.corner[0],
            y: ground.corner[1],
            step: ground.step,
            across: ground.across,
            heights: ground.heights.clone(),
        }),
        files: files
            .map(|(name, length)| wire::File { name, length })
            .collect(),
    }
    .encode_to_vec()
}

/// The number a message says next, its bytes taken from `rest`.
fn varint(rest: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, after) = rest.split_first()?;
        *rest = after;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

/// Refuses a manifest whose lists are longer than a build's, by its fields
/// alone. Decoding makes room for each entry, and one with nothing in it is
/// two bytes: read first, a small file would ask for a hundred times its size.
fn count(mut rest: &[u8]) -> Result<(), Refusal> {
    let mut left = [(2, Cell::PAINTS), (3, CHUNKS), (4, PARTS), (6, FILES)];
    while !rest.is_empty() {
        let key = varint(&mut rest).ok_or(Refusal::Damaged)?;
        if let Some((_, left)) = left.iter_mut().find(|(tag, _)| *tag == key >> 3) {
            *left = left.checked_sub(1).ok_or(Refusal::Size)?;
        }
        let long = match key & 7 {
            0 => varint(&mut rest).map(|_| 0),
            1 => Some(8),
            2 => varint(&mut rest),
            5 => Some(4),
            _ => None,
        };
        let long = long.and_then(|n| usize::try_from(n).ok());
        rest = long.and_then(|n| rest.get(n..)).ok_or(Refusal::Damaged)?;
    }
    Ok(())
}

/// The build a manifest says, and its files, each with how long it is.
pub fn read(manifest: &[u8]) -> Result<(Build, Vec<(String, u64)>), Refusal> {
    count(manifest)?;
    let said = wire::Build::decode(manifest).map_err(|_| Refusal::Damaged)?;
    let paints = (said.paints.iter())
        .map(paint_from_wire)
        .collect::<Result<Vec<u8>, Refusal>>()?;
    let mut chunks = BTreeMap::new();
    for chunk in &said.chunks {
        let at = [chunk.x, chunk.y, chunk.z];
        if at
            .iter()
            .zip(REACH)
            .any(|(n, reach)| !(-reach..reach).contains(n))
        {
            return Err(Refusal::Size);
        }
        let named = unpack(&chunk.runs, CELLS).ok_or(Refusal::Damaged)?;
        let cells = (named.into_iter())
            .map(|cell| match cell.paint() {
                None => Some(Cell::AIR),
                Some(place) => paints.get(usize::from(place)).copied().map(Cell::solid),
            })
            .collect::<Option<Vec<Cell>>>()
            .ok_or(Refusal::Damaged)?;
        let empty = cells.iter().all(|cell| cell.is_air());
        if empty || chunks.insert(at, cells).is_some() {
            return Err(Refusal::Damaged);
        }
    }
    let parts = (said.parts.into_iter())
        .map(part)
        .collect::<Result<Vec<Part>, Refusal>>()?;
    let leads = |part: &Part| match part.shape {
        Shape::Portal(portal) => portal.to.is_none_or(|to| {
            let place = usize::try_from(to.0).ok().and_then(|n| n.checked_sub(1));
            let landmark = place.and_then(|place| parts.get(place));
            landmark.is_some_and(|part| matches!(part.shape, Shape::Landmark(_)))
        }),
        _ => true,
    };
    if !parts.iter().all(leads) {
        return Err(Refusal::Damaged);
    }
    let build = Build {
        generator: said.generator,
        chunks,
        parts,
        ground: said.ground.map(ground).transpose()?,
    };
    let files: Vec<(String, u64)> = (said.files.into_iter())
        .map(|file| (file.name, file.length))
        .collect();
    // It carries what its parts show, and nothing else.
    match files.iter().map(|(name, _)| name).eq(&build.files()) {
        true => Ok((build, files)),
        false => Err(Refusal::Damaged),
    }
}

/// A part of the file. A shape this engine has no name for is a later one's.
fn part(said: protocol::parts::Part) -> Result<Part, Refusal> {
    if said
        .shape
        .as_ref()
        .is_none_or(|shape| shape.shape.is_none())
    {
        return Err(Refusal::Newer);
    }
    let seated = protocol::parts::Part {
        seat: Some(unseated().wire()),
        ..said
    };
    let (_, part) = part_from_wire(&seated).ok_or(Refusal::Damaged)?;
    Ok(part)
}

fn ground(said: wire::Ground) -> Result<Ground, Refusal> {
    let (across, count) = (said.across as usize, said.heights.len());
    if count > HEIGHTS {
        return Err(Refusal::Size);
    }
    let whole = across > 0 && count > 0 && count % across == 0;
    if !whole || said.step == 0 || said.heights.iter().any(|height| !height.is_finite()) {
        return Err(Refusal::Damaged);
    }
    Ok(Ground {
        corner: [said.x, said.y],
        step: said.step,
        across: said.across,
        heights: said.heights,
    })
}

fn paint_wire(byte: u8) -> wire::Paint {
    let paint = Paint::of(byte);
    wire::Paint {
        color: u32::from(paint.color),
        finish: match paint.finish {
            Finish::Matte => wire::Finish::Matte,
            Finish::Glass => wire::Finish::Glass,
            Finish::Light => wire::Finish::Light,
        }
        .into(),
        edge: match paint.edge {
            Edge::None => wire::Edge::None,
            Edge::Black => wire::Edge::Black,
            Edge::White => wire::Edge::White,
        }
        .into(),
    }
}

/// The byte of a paint of the file. A colour, a finish or an edge this
/// engine has no name for is a later one's.
fn paint_from_wire(said: &wire::Paint) -> Result<u8, Refusal> {
    let color = u8::try_from(said.color).map_err(|_| Refusal::Newer)?;
    if color >= Paint::COLORS {
        return Err(Refusal::Newer);
    }
    let paint = Paint {
        color,
        finish: match said.finish() {
            wire::Finish::Matte => Finish::Matte,
            wire::Finish::Glass => Finish::Glass,
            wire::Finish::Light => Finish::Light,
            wire::Finish::Unspecified => return Err(Refusal::Newer),
        },
        edge: match said.edge() {
            wire::Edge::None => Edge::None,
            wire::Edge::Black => Edge::Black,
            wire::Edge::White => Edge::White,
            wire::Edge::Unspecified => return Err(Refusal::Newer),
        },
    };
    Ok(paint.byte())
}
