//! A build in a file: cells and parts said from a point, with the files
//! they show inside, so it opens with no world alive and lands on any.
//!
//! The file is three pieces. A head: eight bytes that name the format, its
//! number, the length of the manifest and its SHA-256. The manifest, a
//! `planet.build.v1.Build`. Then the bytes of each file the manifest names,
//! one after the other, each named by its own SHA-256. The head answers for
//! the manifest and the manifest for the files, so every byte is checked.
//!
//! What reads a build holds the head and the manifest alone: [`open`] says
//! where each file is, and whoever has the bytes takes them from there. A
//! file unknown, damaged or past what an engine holds is a [`Refusal`],
//! before anything is asked of a world.
//!
//! The same build is the same bytes: nothing in it says who, when or where.

mod manifest;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use part::{Part, PartId, PictureLevel, Shape};
use sha2::{Digest, Sha256};
use voxel::{CHUNK, CHUNK_BITS, Cell, Span};

/// The name a build's file ends with.
pub const EXTENSION: &str = "build";
/// The format this engine writes, and the latest it reads.
pub const FORMAT: u32 = 1;
/// The first bytes of a build. The first is no text's, and the line ends
/// after the name are what a transfer that takes the file for text breaks.
const MAGIC: [u8; 8] = *b"\x89BLD\r\n\x1a\n";
/// Bytes before the manifest: the magic, the format, the manifest's length,
/// both little endian, and its SHA-256.
pub const HEAD: usize = 8 + 4 + 4 + 32;

/// The longest manifest read: the heaviest build made by hand says itself in
/// 45 KB, and the largest volume there is, full, in 6.5 MB.
const MANIFEST_BYTES: usize = 16 << 20;
/// The most chunks a build holds: a byte a cell, 64 MB of them unpacked.
pub const CHUNKS: usize = 1 << 14;
/// The most parts a build holds.
pub const PARTS: usize = 1 << 12;
/// The most files a build holds. A part shows four at most: a cabinet, its
/// game and its picture in three sizes.
const FILES: usize = 4 * PARTS;
/// The furthest a chunk is from the origin, in chunks, each way across and
/// up: past every volume within reach of it.
const REACH: [i32; 3] = [64, 64, 128];
/// Cells of a chunk.
const CELLS: usize = (CHUNK * CHUNK * CHUNK) as usize;

/// Why a file is not read as a build.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// It is no build.
    Format,
    /// A later engine made it, and it holds what this one does not know.
    Newer,
    /// It is cut short, or its bytes are not the ones it was made with.
    Damaged,
    /// It holds more than an engine takes.
    Size,
}

impl Refusal {
    /// The code a front end says it by.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Format => "format",
            Refusal::Newer => "newer",
            Refusal::Damaged => "damaged",
            Refusal::Size => "size",
        }
    }
}

/// How high the ground stood under a build, read every `step` blocks.
#[derive(Clone, PartialEq, Debug)]
pub struct Ground {
    /// The first column read, from the origin.
    pub corner: [i32; 2],
    pub step: u32,
    /// Columns read along `x`; the heights run row by row.
    pub across: u32,
    /// Over the origin, in blocks.
    pub heights: Vec<f32>,
}

/// A build: what stood around a point, every place counted from it in
/// blocks.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Build {
    /// The generator of the world it left.
    pub generator: u32,
    /// The chunks that hold something, counted from the origin, each a cell
    /// for each place in [`Span::cells`] order.
    chunks: BTreeMap<[i32; 3], Vec<Cell>>,
    /// The parts. The pose of each is from the origin, and a portal leads to
    /// the place of its landmark among them, counted from 1.
    parts: Vec<Part>,
    pub ground: Option<Ground>,
}

/// A file inside a build: its name, `<sha256>.<kind>`, and where its bytes
/// are.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Inside {
    pub name: String,
    pub bytes: Range<u64>,
}

/// A build read from a file, and the files inside it.
#[derive(Clone, PartialEq, Debug)]
pub struct Opened {
    pub build: Build,
    pub files: Vec<Inside>,
}

impl Build {
    pub fn new(generator: u32) -> Build {
        Build {
            generator,
            ..Build::default()
        }
    }

    /// Puts a cell at a place from the origin.
    pub fn set(&mut self, at: [i32; 3], cell: Cell) {
        let chunk = at.map(|n| n >> CHUNK_BITS);
        if cell.is_air() && !self.chunks.contains_key(&chunk) {
            return;
        }
        let cells = (self.chunks)
            .entry(chunk)
            .or_insert_with(|| vec![Cell::AIR; CELLS]);
        cells[span_of(chunk).index(at)] = cell;
        if cell.is_air() && cells.iter().all(|cell| cell.is_air()) {
            self.chunks.remove(&chunk);
        }
    }

    /// The cell at a place from the origin.
    pub fn cell(&self, at: [i32; 3]) -> Cell {
        let chunk = at.map(|n| n >> CHUNK_BITS);
        (self.chunks.get(&chunk)).map_or(Cell::AIR, |cells| cells[span_of(chunk).index(at)])
    }

    /// The chunks that hold something: the box of each and its cells, in
    /// [`Span::cells`] order.
    pub fn chunks(&self) -> impl ExactSizeIterator<Item = (Span, &[Cell])> {
        (self.chunks.iter()).map(|(&chunk, cells)| (span_of(chunk), cells.as_slice()))
    }

    /// How many cells it holds that are not air.
    pub fn solid(&self) -> usize {
        let cells = self.chunks.values().flatten();
        cells.filter(|cell| !cell.is_air()).count()
    }

    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// Takes the parts of a world, each under its name there and posed from
    /// the origin. A portal goes on leading to a landmark that comes with
    /// it, and to nowhere when that does not.
    pub fn take_parts(&mut self, parts: &[(PartId, Part)]) {
        let landmarks: BTreeMap<PartId, PartId> = (parts.iter().zip(1..))
            .filter(|((_, part), _)| matches!(part.shape, Shape::Landmark(_)))
            .map(|(&(id, _), place)| (id, PartId(place)))
            .collect();
        self.parts = (parts.iter())
            .map(|&(_, mut part)| {
                if let Shape::Portal(portal) = &mut part.shape {
                    portal.to = portal.to.and_then(|to| landmarks.get(&to).copied());
                }
                part
            })
            .collect();
    }

    /// Its parts that go wherever it is copied to, in their order: all but
    /// those that belong to the place it stood at.
    pub fn carried(&self) -> impl Iterator<Item = &Part> {
        let parts = self.parts.iter();
        parts.filter(|part| !part.shape.is_of_the_place())
    }

    /// The same with those parts alone.
    pub fn to_carry(&self) -> Build {
        Build {
            parts: self.carried().copied().collect(),
            ..self.clone()
        }
    }

    /// Whether it holds nothing: no cell and no part.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty() && self.parts.is_empty()
    }

    /// The names of the files its parts show, `<sha256>.<kind>`, each once,
    /// in the order the parts first show them.
    pub fn files(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        (self.parts.iter())
            .flat_map(|part| shown(&part.shape))
            .map(|name| name.trim_start_matches("asset://").to_owned())
            .filter(|name| seen.insert(name.clone()))
            .collect()
    }

    /// The head and the manifest of its file, given how long each file it
    /// shows is, in the order of [`Build::files`]: their bytes follow, in
    /// that order. A build past what an engine takes is refused here, so
    /// none is written that cannot be read.
    pub fn write(&self, lengths: &[u64]) -> Result<Vec<u8>, Refusal> {
        if self.chunks.len() > CHUNKS || self.parts.len() > PARTS {
            return Err(Refusal::Size);
        }
        let files = self.files();
        if files.len() != lengths.len() {
            return Err(Refusal::Damaged);
        }
        let manifest = manifest::write(self, files.into_iter().zip(lengths.iter().copied()));
        if manifest.len() > MANIFEST_BYTES {
            return Err(Refusal::Size);
        }
        let mut out = Vec::with_capacity(HEAD + manifest.len());
        out.extend(MAGIC);
        out.extend(FORMAT.to_le_bytes());
        out.extend((manifest.len() as u32).to_le_bytes());
        out.extend(Sha256::digest(&manifest));
        out.extend(manifest);
        Ok(out)
    }
}

/// How many of the first bytes of a file hold its head and its manifest:
/// what [`open`] needs of it. `head` is its first [`HEAD`] bytes.
pub fn needs(head: &[u8]) -> Result<usize, Refusal> {
    if head.get(..MAGIC.len()) != Some(&MAGIC[..]) {
        return Err(Refusal::Format);
    }
    let number = |at: usize| -> Result<u32, Refusal> {
        let bytes = head.get(at..at + 4).ok_or(Refusal::Damaged)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().map_err(|_| Refusal::Damaged)?,
        ))
    };
    match number(8)? {
        0 => return Err(Refusal::Format),
        FORMAT => {}
        _ => return Err(Refusal::Newer),
    }
    let length = number(12)? as usize;
    match length > MANIFEST_BYTES {
        true => Err(Refusal::Size),
        false => Ok(HEAD + length),
    }
}

/// Reads a build from the first bytes of its file, at least as many as
/// [`needs`] says, and how long the whole file is. The bytes of the files
/// inside are not read here: [`is_named`] says whether they are the ones the
/// build was made with.
pub fn open(first: &[u8], length: u64) -> Result<Opened, Refusal> {
    let end = needs(first)?;
    let manifest = first.get(HEAD..end).ok_or(Refusal::Damaged)?;
    if Sha256::digest(manifest)[..] != first[HEAD - 32..HEAD] {
        return Err(Refusal::Damaged);
    }
    let (build, files) = manifest::read(manifest)?;
    let mut at = end as u64;
    let files = (files.into_iter())
        .map(|(name, long)| {
            let bytes = at..at.checked_add(long).ok_or(Refusal::Damaged)?;
            at = bytes.end;
            Ok(Inside { name, bytes })
        })
        .collect::<Result<Vec<Inside>, Refusal>>()?;
    match at == length {
        true => Ok(Opened { build, files }),
        false => Err(Refusal::Damaged),
    }
}

/// Whether bytes are the ones a file's name says: its SHA-256 before the
/// kind.
pub fn is_named(name: &str, bytes: &[u8]) -> bool {
    let id = name.split_once('.').map(|(hex, _)| hex);
    id.and_then(part::ContentId::parse)
        .is_some_and(|id| id.0 == Sha256::digest(bytes)[..])
}

/// The cells of a chunk counted from the origin, as a box.
fn span_of(chunk: [i32; 3]) -> Span {
    let min = chunk.map(|n| n << CHUNK_BITS);
    Span {
        min,
        max: min.map(|n| n + CHUNK as i32 - 1),
    }
}

/// The asset names of the files a shape shows.
fn shown(shape: &Shape) -> Vec<String> {
    let picture = |media: &part::Media| {
        [PictureLevel::Thumb, PictureLevel::Low, PictureLevel::Full]
            .map(|level| media.name(level))
            .to_vec()
    };
    match shape {
        Shape::Cube | Shape::Landmark(_) | Shape::Portal(_) => Vec::new(),
        Shape::Vox(_) | Shape::Glb(_) => shape.asset().into_iter().collect(),
        Shape::Image(media) => picture(media),
        Shape::Sound(clip) => vec![clip.name()],
        Shape::Cabinet(cabinet) => {
            let cart = cabinet.cart.map(part::Cabinet::cart_name);
            let skin = cabinet.skin.as_ref().map(picture).unwrap_or_default();
            cart.into_iter().chain(skin).collect()
        }
    }
}

#[cfg(test)]
mod tests;
