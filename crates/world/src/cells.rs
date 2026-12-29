//! The cells of a world where the world is decided: a system of the core,
//! an owner as a plugin is. It seats a volume by the ground under its plot,
//! applies the gestures a session asks for, keeps what they made in its
//! store, lays a build brought from elsewhere, tells whoever is near, razes
//! what stands over a box of columns, and takes a change back for the one who made it.
//!
//! It holds no cell between two ops: a change reads the chunks it reaches
//! from the store and writes back those it changed. What it holds in memory
//! is what a new instance does without or reads again: where every volume
//! stands, and what each session may take back.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use prost::Message;
use protocol::cells as wire;
use protocol::{Body, Stance};
use seat::{PLOT_BITS, Seat, Stand, TELL_M};
use topology::SurfacePoint;
use voxel::{CHUNK, Cell, Gesture, Span, Volumes, pack, unpack};

use crate::{Level, Measure, Op, Plugin, Room, Who};

/// The version of the cells' wire.
pub const VERSION: u32 = 1;

/// The most gestures one change carries: a solid platform of a plot on the
/// steepest ground is fewer.
const GESTURES: usize = 8192;
/// The most cells a gesture reaches along the ground, and up: a few plots,
/// and as high as a volume rises over its ground.
const REACH: [u32; 3] = [256, 256, 1024];
/// The most columns a raze reaches each way: nine plots, more than the widest
/// copy.
const RAZE: i64 = 9 << PLOT_BITS;
/// Changes a session may take back, and the most bytes they are kept in.
const HISTORY: usize = 100;
const HISTORY_BYTES: usize = 4 << 20;
/// The most bytes of volumes one look is answered with: what is left is
/// asked for again by the next.
const LOOK_BYTES: usize = 4 << 20;
/// The most bytes of chunks one message of a volume carries.
const SEEN_BYTES: usize = 400_000;
const CHUNK_CELLS: usize = (CHUNK * CHUNK * CHUNK) as usize;

type Plot = (Seat, [i32; 2]);
/// A volume opened or closed by a change, by its plot, as it stands when that
/// opens it again.
type Opened = ([i32; 2], Stood);

/// A volume as the world keeps it: where it stands, and how many changes
/// it has taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stood {
    stand: Stand,
    version: u64,
}

impl Stood {
    fn wire(self, plot: [i32; 2]) -> wire::Stood {
        wire::Stood {
            plot_x: plot[0],
            plot_y: plot[1],
            low: self.stand.low,
            height: self.stand.height,
            version: self.version,
        }
    }
}

/// A change that landed, as what takes it back.
enum Kept {
    /// Gestures, and the cells of their box before them, packed.
    Change {
        seat: Seat,
        span: Span,
        gestures: Vec<Gesture>,
        before: Vec<u8>,
    },
    /// Chunks of a build laid, or of what stood razed.
    Laid {
        seat: Seat,
        /// It goes on with the change before it: they are kept together, or
        /// let go together.
        joins: bool,
        chunks: Vec<Laid>,
        /// The volumes opened for it.
        opened: Vec<Opened>,
        /// The volumes it left with nothing in them, closed.
        closed: Vec<Opened>,
        /// The volumes that go down to another floor for it.
        reseated: Vec<Reseat>,
    },
}

/// A volume given another floor: its plot, and how it stood before and after.
type Reseat = ([i32; 2], [Stand; 2]);

/// A chunk a build was laid in or razed from, by its lowest corner: its cells
/// before and after, packed.
struct Laid {
    at: [i32; 3],
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Kept {
    fn bytes(&self) -> usize {
        match self {
            Kept::Change {
                gestures, before, ..
            } => before.len() + gestures.len() * size_of::<Gesture>(),
            Kept::Laid { chunks, .. } => laid_bytes(chunks),
        }
    }

    fn joins(&self) -> bool {
        matches!(self, Kept::Laid { joins: true, .. })
    }
}

fn laid_bytes(chunks: &[Laid]) -> usize {
    let bytes = |laid: &Laid| laid.before.len() + laid.after.len();
    chunks.iter().map(bytes).sum()
}

/// What a session may take back, the last change last, and put back.
#[derive(Default)]
struct History {
    done: Vec<Kept>,
    undone: Vec<Kept>,
}

impl History {
    /// Keeps a change that landed as the last to take back, and lets go of
    /// the oldest over what a session may keep: whole, with every change
    /// joined to it.
    fn did(&mut self, kept: Kept) {
        self.done.push(kept);
        let mut bytes: usize = self.done.iter().map(Kept::bytes).sum();
        while self.done.len() > HISTORY || bytes > HISTORY_BYTES {
            let joined = self.done.iter().skip(1).take_while(|kept| kept.joins());
            let oldest = 1 + joined.count();
            if oldest == self.done.len() {
                break;
            }
            bytes -= self
                .done
                .drain(..oldest)
                .map(|kept| kept.bytes())
                .sum::<usize>();
        }
    }

    /// How many bytes the last change is kept in, with those it joins.
    /// `None` when the last is no `lay` and no `raze`, which nothing joins.
    fn laid(&self) -> Option<usize> {
        let mut bytes = 0;
        for kept in self.done.iter().rev() {
            let Kept::Laid { joins, .. } = kept else {
                return None;
            };
            bytes += kept.bytes();
            if !joins {
                return Some(bytes);
            }
        }
        None
    }
}

/// The system. The host calls it one op at a time.
#[derive(Default)]
pub struct Cells {
    /// Where every volume of the world stands: read from the store by the
    /// first op, and kept in step with it.
    index: Option<BTreeMap<Plot, Stood>>,
    histories: HashMap<u32, History>,
}

/// The system as the server's module holds it.
pub fn system() -> Box<dyn Plugin> {
    Box::new(Cells::default())
}

fn plot_key(tag: u8, seat: Seat, plot: [i32; 2]) -> Vec<u8> {
    let mut key = vec![tag, seat.key()];
    key.extend(plot[0].to_be_bytes());
    key.extend(plot[1].to_be_bytes());
    key
}

/// The key a volume's record is kept under.
fn volume_key(seat: Seat, plot: [i32; 2]) -> Vec<u8> {
    plot_key(b'v', seat, plot)
}

/// The start of the keys a volume's chunks are kept under.
fn chunks_key(seat: Seat, plot: [i32; 2]) -> Vec<u8> {
    plot_key(b'c', seat, plot)
}

/// The key a chunk is kept under: its volume's, and its lowest corner.
fn chunk_key(seat: Seat, chunk: [i32; 3]) -> Vec<u8> {
    let plot = [chunk[0] >> PLOT_BITS, chunk[1] >> PLOT_BITS];
    let mut key = chunks_key(seat, plot);
    for at in chunk {
        key.extend(at.to_be_bytes());
    }
    key
}

/// The lowest cell a volume has, by whole chunks.
fn bottom(stand: Stand) -> i32 {
    stand.low.div_euclid(CHUNK as i32) * CHUNK as i32
}

/// The lowest corner of the chunk a key is of.
fn chunk_of(key: &[u8]) -> Option<[i32; 3]> {
    let at = |n: usize| number(key.get(10 + 4 * n..14 + 4 * n)?);
    Some([at(0)?, at(1)?, at(2)?])
}

fn number(bytes: &[u8]) -> Option<i32> {
    Some(i32::from_be_bytes(bytes.try_into().ok()?))
}

impl Cells {
    /// Where every volume stands, read from the store the first time.
    fn index(&mut self, room: &mut dyn Room) -> &mut BTreeMap<Plot, Stood> {
        self.index.get_or_insert_with(|| {
            let rows = room.scan(b"v");
            let volumes = rows.iter().filter_map(|(key, value)| {
                let seat = Seat::from_key(*key.get(1)?)?;
                let plot = [number(key.get(2..6)?)?, number(key.get(6..10)?)?];
                let kept = wire::Stood::decode(value.as_slice()).ok()?;
                let stand = Stand {
                    low: kept.low,
                    height: kept.height,
                };
                let stood = Stood {
                    stand,
                    version: kept.version,
                };
                Some(((seat, plot), stood))
            });
            volumes.collect()
        })
    }

    /// The volumes that boxes of a seat's cells reach, each opened where it
    /// stands, with the chunks the boxes reach read from the store.
    fn load(&mut self, room: &mut dyn Room, seat: Seat, spans: &[Span]) -> Volumes {
        let mut volumes = self.opened_over(room, seat, spans);
        let chunks: BTreeSet<[i32; 3]> = spans
            .iter()
            .flat_map(|&span| volumes.chunks_in(span))
            .collect();
        for chunk in chunks {
            let kept = room.get(&chunk_key(seat, chunk));
            if let Some(cells) = kept.and_then(|packed| unpack(&packed, CHUNK_CELLS)) {
                volumes.restore(Volumes::chunk_span(chunk), &cells);
            }
        }
        volumes
    }

    /// The volumes that boxes of a seat's cells reach, each opened where it
    /// stands, with none of their cells read.
    fn opened_over(&mut self, room: &mut dyn Room, seat: Seat, spans: &[Span]) -> Volumes {
        let index = self.index(room);
        let mut volumes = Volumes::new(PLOT_BITS);
        for span in spans {
            let lo = [span.min[0] >> PLOT_BITS, span.min[1] >> PLOT_BITS];
            let hi = [span.max[0] >> PLOT_BITS, span.max[1] >> PLOT_BITS];
            for plot in (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])) {
                if let Some(stood) = index.get(&(seat, plot)) {
                    volumes.open(plot, stood.stand.low, stood.stand.height);
                }
            }
        }
        volumes
    }

    /// Keeps the chunks a change reached as they are now, counts the change
    /// in every volume it reached, and says how each stands.
    fn save(
        &mut self,
        room: &mut dyn Room,
        seat: Seat,
        volumes: &Volumes,
        changed: Span,
    ) -> Vec<([i32; 2], Stood)> {
        for chunk in volumes.chunks_in(changed) {
            let cells = volumes.cells(Volumes::chunk_span(chunk));
            let key = chunk_key(seat, chunk);
            match cells.iter().all(|cell| cell.is_air()) {
                true => room.forget(&key),
                false => room.keep(&key, pack(&cells)),
            }
        }
        let lo = [changed.min[0] >> PLOT_BITS, changed.min[1] >> PLOT_BITS];
        let hi = [changed.max[0] >> PLOT_BITS, changed.max[1] >> PLOT_BITS];
        let index = self.index(room);
        let mut touched = Vec::new();
        for plot in (lo[1]..=hi[1]).flat_map(|y| (lo[0]..=hi[0]).map(move |x| [x, y])) {
            if let Some(stood) = index.get_mut(&(seat, plot)) {
                stood.version += 1;
                touched.push((plot, *stood));
            }
        }
        for (plot, stood) in &touched {
            room.keep(&volume_key(seat, *plot), stood.wire(*plot).encode_to_vec());
        }
        touched
    }

    fn open(&mut self, payload: &[u8], who: &Who, room: &mut dyn Room) {
        let Ok(open) = wire::Open::decode(payload) else {
            return room.refuse("message");
        };
        let seat = Seat::from_wire(open.seat.as_ref());
        let (Some(seat), true) = (seat, open.u.is_finite() && open.v.is_finite()) else {
            return room.refuse("message");
        };
        let point = SurfacePoint::new(seat.sector(), open.u, open.v);
        let plot = seat::plot_of(point);
        if let Some(stood) = self.index(room).get(&(seat, plot)).copied() {
            // It stands already: the asker is told where, and nobody else.
            return tell_opened(room, seat, plot, stood, &[who.session]);
        }
        let stand = match room
            .ground()
            .map(|ground| seat::survey(ground, seat, point))
        {
            None => return room.refuse("ground"),
            Some(Err(why)) => return room.refuse(why.code()),
            Some(Ok(stand)) => stand,
        };
        let stood = Stood { stand, version: 0 };
        room.keep(&volume_key(seat, plot), stood.wire(plot).encode_to_vec());
        self.index(room).insert((seat, plot), stood);
        let to = near(room, seat, &[(plot, stood)], TELL_M);
        tell_opened(room, seat, plot, stood, &to);
    }

    fn change(&mut self, payload: &[u8], who: &Who, room: &mut dyn Room) {
        let Ok(change) = wire::Change::decode(payload) else {
            return room.refuse("message");
        };
        let seat = Seat::from_wire(change.seat.as_ref());
        let gestures: Option<Vec<Gesture>> = change
            .gestures
            .iter()
            .map(seat::gesture_from_wire)
            .collect();
        let (Some(seat), Some(gestures)) = (seat, gestures) else {
            return room.refuse("message");
        };
        let within = |gesture: &Gesture| {
            let size = gesture.span().size();
            (0..3).all(|axis| size[axis] <= REACH[axis])
        };
        if gestures.len() > GESTURES || !gestures.iter().all(within) {
            return room.refuse("reach");
        }
        let spans: Vec<Span> = gestures.iter().map(|gesture| gesture.span()).collect();
        if seat::is_too_large(&self.opened_over(room, seat, &spans), &gestures) {
            return room.refuse("size");
        }
        let mut volumes = self.load(room, seat, &spans);
        let reach = spans
            .iter()
            .copied()
            .reduce(|a, b| a.with(b.min).with(b.max));
        // What is kept to take it back is what volumes hold of the change.
        let Some(span) = reach.and_then(|reach| volumes.held(reach)) else {
            return room.refuse("volume");
        };
        let before = volumes.cells(span);
        let changed = gestures
            .iter()
            .filter_map(|&gesture| volumes.apply(gesture))
            .reduce(|a, b| a.with(b.min).with(b.max));
        let Some(changed) = changed else {
            return;
        };
        if seat::is_too_detailed(&before) || seat::is_too_detailed(&volumes.cells(span)) {
            return room.refuse("size");
        }
        let touched = self.save(room, seat, &volumes, changed);
        let history = self.histories.entry(who.session).or_default();
        history.undone.clear();
        history.did(Kept::Change {
            seat,
            span,
            gestures,
            before: pack(&before),
        });
        let changed = wire::Changed {
            session: who.session,
            seat: Some(seat.wire()),
            gestures: change.gestures,
            stood: touched
                .iter()
                .map(|(plot, stood)| stood.wire(*plot))
                .collect(),
        };
        let to = near(room, seat, &touched, TELL_M);
        room.tell(wire::CHANGED, changed.encode_to_vec(), &to);
    }

    /// Lays chunks of a build: their solid cells over what stands, in the
    /// volumes of their plots, opened where none stands. All of it lands, or
    /// none does.
    fn lay(&mut self, payload: &[u8], who: &Who, room: &mut dyn Room) {
        let Ok(lay) = wire::Lay::decode(payload) else {
            return room.refuse("message");
        };
        if lay.chunks.len() > seat::LAY_CHUNKS {
            return room.refuse("reach");
        }
        let brought: Option<BTreeMap<[i32; 3], Vec<Cell>>> = lay
            .chunks
            .iter()
            .map(|chunk| {
                let at = [chunk.x, chunk.y, chunk.z];
                let named = at.iter().all(|n| n.rem_euclid(CHUNK as i32) == 0);
                let cells = unpack(&chunk.cells, CHUNK_CELLS).filter(|_| named)?;
                Some((at, cells))
            })
            .collect();
        let (Some(seat), Some(brought)) = (Seat::from_wire(lay.seat.as_ref()), brought) else {
            return room.refuse("message");
        };
        if brought.is_empty() || brought.len() < lay.chunks.len() {
            return room.refuse("message");
        }
        let history = self.histories.entry(who.session).or_default();
        let joined = match lay.joins {
            true => match history.laid() {
                Some(bytes) => bytes,
                None => return room.refuse("joins"),
            },
            false => 0,
        };
        let opened = match self.opened_for(room, seat, brought.keys()) {
            Ok(opened) => opened,
            Err(why) => return room.refuse(why),
        };
        let reseated = self.reseated_for(room, seat, brought.keys());
        let spans: Vec<Span> = brought.keys().map(|&at| Volumes::chunk_span(at)).collect();
        let mut volumes = self.load(room, seat, &spans);
        for (plot, stood) in &opened {
            volumes.open(*plot, stood.stand.low, stood.stand.height);
        }
        for (plot, [_, stand]) in &reseated {
            volumes.reseat(*plot, stand.low, stand.height);
        }
        let mut chunks = Vec::with_capacity(brought.len());
        for (&at, cells) in &brought {
            let span = Volumes::chunk_span(at);
            let solid = || {
                cells
                    .iter()
                    .zip(span.cells())
                    .filter(|(cell, _)| !cell.is_air())
            };
            let held = volumes.held(span);
            if held != Some(span)
                && solid().any(|(_, at)| held.is_none_or(|held| !held.contains(at)))
            {
                return room.refuse("volume");
            }
            let before = volumes.cells(span);
            let mut after = before.clone();
            lay_over(&mut after, cells);
            volumes.restore(span, &after);
            chunks.push(Laid {
                at,
                before: pack(&before),
                after: pack(&after),
            });
        }
        if joined + laid_bytes(&chunks) > HISTORY_BYTES {
            return room.refuse("size");
        }
        self.stand_all(room, seat, &opened);
        self.reseat(room, seat, &reseated, false);
        self.say_laid(room, who, seat, &volumes, &spans);
        let history = self.histories.entry(who.session).or_default();
        history.undone.clear();
        history.did(Kept::Laid {
            seat,
            joins: lay.joins,
            chunks,
            opened,
            closed: Vec::new(),
            reseated,
        });
    }

    /// The volumes a build needs opened where none stands, seated by the
    /// ground of the first of its chunks a volume can stand by. Or the code
    /// of why one cannot be.
    fn opened_for<'a>(
        &mut self,
        room: &mut dyn Room,
        seat: Seat,
        chunks: impl Iterator<Item = &'a [i32; 3]>,
    ) -> Result<Vec<Opened>, &'static str> {
        let mut columns: BTreeMap<[i32; 2], BTreeSet<[i32; 2]>> = BTreeMap::new();
        for &[x, y, _] in chunks {
            let plot = [x >> PLOT_BITS, y >> PLOT_BITS];
            columns.entry(plot).or_default().insert([x, y]);
        }
        let index = self.index(room);
        columns.retain(|&plot, _| !index.contains_key(&(seat, plot)));
        if columns.is_empty() {
            return Ok(Vec::new());
        }
        let ground = room.ground().ok_or("ground")?;
        let middle = |n: i32| f64::from(n) + f64::from(CHUNK) / 2.0;
        let stand = |columns: BTreeSet<[i32; 2]>| {
            let mut why = "ground";
            for [x, y] in columns {
                let point = SurfacePoint::new(seat.sector(), middle(x), middle(y));
                match seat::survey(ground, seat, point) {
                    Ok(stand) => return Ok(stand),
                    Err(refused) => why = refused.code(),
                }
            }
            Err(why)
        };
        columns
            .into_iter()
            .map(|(plot, columns)| {
                let stood = Stood {
                    stand: stand(columns)?,
                    version: 0,
                };
                Ok((plot, stood))
            })
            .collect()
    }

    /// Stands volumes with nothing in them where none stands, and tells
    /// whoever is near.
    fn stand_all(&mut self, room: &mut dyn Room, seat: Seat, opened: &[Opened]) {
        for &(plot, stood) in opened {
            room.keep(&volume_key(seat, plot), stood.wire(plot).encode_to_vec());
            self.index(room).insert((seat, plot), stood);
            let to = near(room, seat, &[(plot, stood)], TELL_M);
            tell_opened(room, seat, plot, stood, &to);
        }
    }

    /// The volumes whose floor is over some chunks of a build, each with the
    /// one it would be opened with now where that is lower: a volume opened
    /// when they were shallower takes what a new one does.
    fn reseated_for<'a>(
        &mut self,
        room: &mut dyn Room,
        seat: Seat,
        chunks: impl Iterator<Item = &'a [i32; 3]>,
    ) -> Vec<Reseat> {
        let index = self.index(room);
        let mut under: BTreeMap<[i32; 2], (Stand, [i32; 2])> = BTreeMap::new();
        for &[x, y, z] in chunks {
            let plot = [x >> PLOT_BITS, y >> PLOT_BITS];
            if let Some(stood) = index.get(&(seat, plot))
                && z < bottom(stood.stand)
            {
                under.insert(plot, (stood.stand, [x, y]));
            }
        }
        if under.is_empty() {
            return Vec::new();
        }
        let Some(ground) = room.ground() else {
            return Vec::new();
        };
        let middle = |n: i32| f64::from(n) + f64::from(CHUNK) / 2.0;
        under
            .into_iter()
            .filter_map(|(plot, (was, [x, y]))| {
                let point = SurfacePoint::new(seat.sector(), middle(x), middle(y));
                let now = was.deepened(seat::survey(ground, seat, point).ok()?.low);
                (now != was).then_some((plot, [was, now]))
            })
            .collect()
    }

    /// Gives volumes the floor a change needs, or with `back` the one they
    /// had, where nothing stands under it, and tells whoever is near. One
    /// that stands otherwise since stays as it is.
    fn reseat(&mut self, room: &mut dyn Room, seat: Seat, reseated: &[Reseat], back: bool) {
        for &(plot, [was, now]) in reseated {
            let (from, to) = if back { (now, was) } else { (was, now) };
            let stood = self.index(room).get(&(seat, plot)).copied();
            let Some(stood) = stood.filter(|stood| stood.stand == from) else {
                continue;
            };
            let held = |(key, _): &(Vec<u8>, Vec<u8>)| chunk_of(key);
            let chunks = room.scan(&chunks_key(seat, plot));
            if chunks.iter().filter_map(held).any(|at| at[2] < bottom(to)) {
                continue;
            }
            let stood = Stood {
                stand: to,
                version: stood.version + 1,
            };
            room.keep(&volume_key(seat, plot), stood.wire(plot).encode_to_vec());
            self.index(room).insert((seat, plot), stood);
            let said = wire::Reseated {
                seat: Some(seat.wire()),
                stood: vec![stood.wire(plot)],
            };
            let to = near(room, seat, &[(plot, stood)], TELL_M);
            room.tell(wire::RESEATED, said.encode_to_vec(), &to);
        }
    }

    /// Keeps chunks as they are now, counts the change in each volume they
    /// are in, and tells whoever is near, and the asker.
    fn say_laid(
        &mut self,
        room: &mut dyn Room,
        who: &Who,
        seat: Seat,
        volumes: &Volumes,
        spans: &[Span],
    ) {
        let mut said = vec![wire::Laid {
            session: who.session,
            seat: Some(seat.wire()),
            ..Default::default()
        }];
        let (mut bytes, mut plots) = (0, BTreeSet::new());
        for &span in spans {
            let cells = volumes.cells(span);
            let packed = pack(&cells);
            let key = chunk_key(seat, span.min);
            match cells.iter().all(|cell| cell.is_air()) {
                true => room.forget(&key),
                false => room.keep(&key, packed.clone()),
            }
            let [x, y, z] = span.min;
            plots.insert([x >> PLOT_BITS, y >> PLOT_BITS]);
            if bytes > SEEN_BYTES {
                let next = wire::Laid {
                    chunks: Vec::new(),
                    ..said[0].clone()
                };
                said.push(next);
                bytes = 0;
            }
            bytes += packed.len();
            let chunk = wire::Chunk {
                x,
                y,
                z,
                cells: packed,
            };
            said.last_mut().expect("one at least").chunks.push(chunk);
        }
        let index = self.index(room);
        let mut touched = Vec::new();
        for plot in plots {
            if let Some(stood) = index.get_mut(&(seat, plot)) {
                stood.version += 1;
                touched.push((plot, *stood));
            }
        }
        for (plot, stood) in &touched {
            room.keep(&volume_key(seat, *plot), stood.wire(*plot).encode_to_vec());
        }
        let stood = touched.iter().map(|(plot, stood)| stood.wire(*plot));
        said.last_mut().expect("one at least").stood = stood.collect();
        let mut to = near(room, seat, &touched, TELL_M);
        if !to.contains(&who.session) {
            to.push(who.session);
        }
        for laid in said {
            room.tell(wire::LAID, laid.encode_to_vec(), &to);
        }
    }

    /// Empties every cell over a box of columns, in every volume it reaches,
    /// and closes those it leaves with nothing in them.
    fn raze(&mut self, payload: &[u8], who: &Who, room: &mut dyn Room) {
        let Ok(raze) = wire::Raze::decode(payload) else {
            return room.refuse("message");
        };
        let Some(seat) = Seat::from_wire(raze.seat.as_ref()) else {
            return room.refuse("message");
        };
        let ends = [[raze.x0, raze.x1], [raze.y0, raze.y1]];
        let wide = ends.map(|[low, high]| i64::from(high) - i64::from(low) + 1);
        if wide.iter().any(|&wide| wide < 1) {
            return room.refuse("message");
        }
        if wide.iter().any(|&wide| wide > RAZE) {
            return room.refuse("reach");
        }
        let history = self.histories.entry(who.session).or_default();
        let joined = match raze.joins {
            true => match history.laid() {
                Some(bytes) => bytes,
                None => return room.refuse("joins"),
            },
            false => 0,
        };
        let within = |[x, y, _]: [i32; 3]| {
            (raze.x0..=raze.x1).contains(&x) && (raze.y0..=raze.y1).contains(&y)
        };
        let plots = ends.map(|[low, high]| low >> PLOT_BITS..=high >> PLOT_BITS);
        let index = self.index(room);
        let reached: Vec<Opened> = plots[1]
            .clone()
            .flat_map(|y| plots[0].clone().map(move |x| [x, y]))
            .filter_map(|plot| Some((plot, *index.get(&(seat, plot))?)))
            .collect();
        let mut volumes = Volumes::new(PLOT_BITS);
        let (mut chunks, mut bytes) = (Vec::new(), joined);
        for (plot, stood) in &reached {
            volumes.open(*plot, stood.stand.low, stood.stand.height);
            for (key, packed) in room.scan(&chunks_key(seat, *plot)) {
                let Some(at) = chunk_of(&key) else {
                    continue;
                };
                let span = Volumes::chunk_span(at);
                let clear = |axis: usize| {
                    let [low, high] = ends[axis];
                    span.max[axis] < low || high < span.min[axis]
                };
                if clear(0) || clear(1) {
                    continue;
                }
                let Some(before) = unpack(&packed, CHUNK_CELLS) else {
                    continue;
                };
                let stays = |(at, &cell): ([i32; 3], &Cell)| match within(at) {
                    true => Cell::AIR,
                    false => cell,
                };
                let after: Vec<Cell> = span.cells().zip(&before).map(stays).collect();
                if after == before {
                    continue;
                }
                volumes.restore(span, &after);
                let after = pack(&after);
                bytes += packed.len() + after.len();
                if bytes > HISTORY_BYTES || chunks.len() == seat::LAY_CHUNKS {
                    return room.refuse("size");
                }
                chunks.push(Laid {
                    at,
                    before: packed,
                    after,
                });
            }
        }
        if !chunks.is_empty() {
            let spans: Vec<Span> = (chunks.iter())
                .map(|laid| Volumes::chunk_span(laid.at))
                .collect();
            self.say_laid(room, who, seat, &volumes, &spans);
        }
        let mut closed = reached;
        self.shut_empty(room, seat, &mut closed);
        // A part of a longer one may find what it was after gone already.
        if chunks.is_empty() && closed.is_empty() && !raze.joins {
            return room.refuse("volume");
        }
        let history = self.histories.entry(who.session).or_default();
        history.undone.clear();
        history.did(Kept::Laid {
            seat,
            joins: raze.joins,
            chunks,
            opened: Vec::new(),
            closed,
            reseated: Vec::new(),
        });
    }

    /// Closes the volumes among some that hold nothing, and leaves those
    /// alone in the list, each as it is to stand again.
    fn shut_empty(&mut self, room: &mut dyn Room, seat: Seat, volumes: &mut Vec<Opened>) {
        volumes.retain_mut(|(plot, stood)| {
            if !room.scan(&chunks_key(seat, *plot)).is_empty() {
                return false;
            }
            let Some(shut) = self.shut(seat, *plot, room) else {
                return false;
            };
            // One more than it was, so a client that still holds it asks
            // again.
            *stood = Stood {
                version: shut.version + 1,
                ..shut
            };
            true
        });
    }

    /// Takes chunks laid or razed back, or puts them back, cell by cell as
    /// any change is. The volumes that opened close again if nothing stands
    /// in them, and those that closed open where none stands since; put
    /// back, the other way round.
    fn restore_laid(
        &mut self,
        back: bool,
        who: &Who,
        room: &mut dyn Room,
        seat: Seat,
        chunks: &[Laid],
        [stands, shuts]: [&[Opened]; 2],
    ) {
        let index = self.index(room);
        let gone = |plot: &[i32; 2]| !index.contains_key(&(seat, *plot));
        let again: Vec<Opened> = stands
            .iter()
            .filter(|(plot, _)| gone(plot))
            .copied()
            .collect();
        self.stand_all(room, seat, &again);
        let spans: Vec<Span> = chunks
            .iter()
            .map(|laid| Volumes::chunk_span(laid.at))
            .collect();
        let mut volumes = self.load(room, seat, &spans);
        for (laid, &span) in chunks.iter().zip(&spans) {
            let (from, to) = match back {
                true => (&laid.after, &laid.before),
                false => (&laid.before, &laid.after),
            };
            let (from, to) = (unpack(from, CHUNK_CELLS), unpack(to, CHUNK_CELLS));
            let (Some(from), Some(to)) = (from, to) else {
                continue;
            };
            let now = volumes.cells(span);
            let next: Vec<Cell> = (0..CHUNK_CELLS)
                .map(|at| if now[at] == from[at] { to[at] } else { now[at] })
                .collect();
            volumes.restore(span, &next);
        }
        if !spans.is_empty() {
            self.say_laid(room, who, seat, &volumes, &spans);
        }
        self.shut_empty(room, seat, &mut shuts.to_vec());
    }

    /// Takes the volume over a plot out of the world, and tells whoever is
    /// near that it is gone. How it stood, where one did.
    fn shut(&mut self, seat: Seat, plot: [i32; 2], room: &mut dyn Room) -> Option<Stood> {
        let stood = self.index(room).remove(&(seat, plot))?;
        room.forget(&volume_key(seat, plot));
        // Whoever holds it, whole or afar, lets it go.
        let gone = wire::Held {
            seat: Some(seat.wire()),
            plot_x: plot[0],
            plot_y: plot[1],
            version: stood.version,
            afar: 0,
        };
        let seen = wire::Seen {
            volumes: Vec::new(),
            gone: vec![gone],
            complete: false,
        };
        let to = near(room, seat, &[(plot, stood)], TELL_M);
        room.tell(wire::SEEN, seen.encode_to_vec(), &to);
        Some(stood)
    }

    /// Takes back the last change of a session, or puts back the last it
    /// took back. A cell someone else changed since stays as they left it:
    /// taking back restores a cell that is still as the change made it, and
    /// putting back changes one that is still as it was before. A volume
    /// closed stands again where no other stands since, and putting that
    /// back closes it where nobody built in it meanwhile.
    fn restore(&mut self, back: bool, who: &Who, room: &mut dyn Room) {
        let history = self.histories.entry(who.session).or_default();
        let kept = match back {
            true => history.done.pop(),
            false => history.undone.pop(),
        };
        let kept = match kept {
            None => return room.refuse("none"),
            Some(Kept::Laid {
                seat,
                joins,
                chunks,
                opened,
                closed,
                reseated,
            }) => {
                let turned = match back {
                    true => [&closed[..], &opened[..]],
                    false => [&opened[..], &closed[..]],
                };
                if !back {
                    self.reseat(room, seat, &reseated, false);
                }
                self.restore_laid(back, who, room, seat, &chunks, turned);
                if back {
                    self.reseat(room, seat, &reseated, true);
                }
                let kept = Kept::Laid {
                    seat,
                    joins,
                    chunks,
                    opened,
                    closed,
                    reseated,
                };
                let history = self.histories.entry(who.session).or_default();
                match back {
                    true => history.undone.push(kept),
                    false => history.did(kept),
                }
                return;
            }
            Some(kept @ Kept::Change { .. }) => kept,
        };
        let Kept::Change {
            seat,
            span,
            gestures,
            before: packed,
        } = &kept
        else {
            return;
        };
        let (seat, span) = (*seat, *span);
        let count = span.cells().count();
        let Some(before) = unpack(packed, count) else {
            return room.refuse("none");
        };
        let mut volumes = self.load(room, seat, &[span]);
        let now = volumes.cells(span);
        let mut made = volumes.clone();
        made.restore(span, &before);
        for &gesture in gestures {
            made.apply(gesture);
        }
        let after = made.cells(span);
        let (from, to) = match back {
            true => (&after, &before),
            false => (&before, &after),
        };
        let next: Vec<Cell> = (0..count)
            .map(|at| if now[at] == from[at] { to[at] } else { now[at] })
            .collect();
        // What others built there since may be more than a message carries:
        // the change stays, and is no longer one to take back.
        if seat::is_too_detailed(&next) {
            return room.refuse("size");
        }
        let touched = match volumes.restore(span, &next) {
            Some(changed) => self.save(room, seat, &volumes, changed),
            None => Vec::new(),
        };
        let history = self.histories.entry(who.session).or_default();
        match back {
            true => history.undone.push(kept),
            false => history.done.push(kept),
        }
        if touched.is_empty() {
            return;
        }
        let restored = wire::Restored {
            session: who.session,
            seat: Some(seat.wire()),
            x0: span.min[0],
            y0: span.min[1],
            z0: span.min[2],
            x1: span.max[0],
            y1: span.max[1],
            z1: span.max[2],
            cells: pack(&next),
            stood: touched
                .iter()
                .map(|(plot, stood)| stood.wire(*plot))
                .collect(),
        };
        let to = near(room, seat, &touched, TELL_M);
        room.tell(wire::RESTORED, restored.encode_to_vec(), &to);
    }

    /// Answers what a client holds with what it lacks: every volume near its
    /// body that it has not, or has at another version, whole, the nearest
    /// first, and those it holds that stand no more.
    fn look(&mut self, payload: &[u8], who: &Who, room: &mut dyn Room) {
        let Ok(look) = wire::Look::decode(payload) else {
            return room.refuse("message");
        };
        let measure = room.measure();
        // What the client holds of each volume, whole or at a step afar, and
        // at which version.
        let mut held: BTreeMap<Plot, Vec<(i32, u64)>> = BTreeMap::new();
        for at in &look.held {
            if let Some(seat) = Seat::from_wire(at.seat.as_ref()) {
                let scale = i32::try_from(at.afar).unwrap_or(i32::MAX).max(1);
                let into = held.entry((seat, [at.plot_x, at.plot_y])).or_default();
                into.push((scale, at.version));
            }
        }
        let index = self.index(room);
        let gone: Vec<wire::Held> = look
            .held
            .iter()
            .filter(|held| {
                let seat = Seat::from_wire(held.seat.as_ref());
                seat.is_none_or(|seat| !index.contains_key(&(seat, [held.plot_x, held.plot_y])))
            })
            .cloned()
            .collect();
        // Where the body stands, and where its eye past a portal does, when
        // it sees through one: a volume is near if near either.
        let froms: Vec<(Body, [f64; 3])> = who
            .stance
            .as_ref()
            .and_then(|stance| place(&measure, stance))
            .into_iter()
            .chain(look.eye.as_ref().and_then(|eye| eye_place(&measure, eye)))
            .collect();
        // Near, a volume is shown whole; further off, at the step afar its
        // distance asks; and not at all to a client that holds it as it
        // stands at that step or a nearer one.
        let mut lacking: Vec<(f64, Seat, [i32; 2], Stood, i32)> = index
            .iter()
            .filter_map(|(&(seat, plot), &stood)| {
                let away_m = froms
                    .iter()
                    .filter_map(|&from| away_m(&measure, seat, plot, stood, from))
                    .min_by(f64::total_cmp)?;
                let scale = seat::shown_at(away_m)?;
                let holds = held.get(&(seat, plot)).is_some_and(|at| {
                    at.iter()
                        .any(|&(held, version)| held <= scale && version == stood.version)
                });
                (!holds).then_some((away_m, seat, plot, stood, scale))
            })
            .collect();
        lacking.sort_by(|a, b| a.0.total_cmp(&b.0));
        let to = [who.session];
        if !gone.is_empty() {
            let seen = wire::Seen {
                volumes: Vec::new(),
                gone,
                complete: false,
            };
            room.tell(wire::SEEN, seen.encode_to_vec(), &to);
        }
        let mut budget = LOOK_BYTES;
        for (_, seat, plot, stood, scale) in lacking {
            let shown = match scale {
                1 => show(room, seat, plot, stood, &to),
                _ => show_afar(room, seat, plot, stood, scale, &to),
            };
            budget = budget.saturating_sub(shown);
            if budget == 0 {
                break;
            }
        }
        // A client waiting on what is near hears that it has it all, once
        // the world knows where its body is and nothing was left out.
        if look.waiting && !froms.is_empty() && budget > 0 {
            let seen = wire::Seen {
                complete: true,
                ..wire::Seen::default()
            };
            room.tell(wire::SEEN, seen.encode_to_vec(), &to);
        }
    }
}

/// Shows a volume whole, in as many messages as its chunks take. How many
/// bytes of chunks went.
fn show(room: &mut dyn Room, seat: Seat, plot: [i32; 2], stood: Stood, to: &[u32]) -> usize {
    let mut volume = wire::Volume {
        seat: Some(seat.wire()),
        stood: Some(stood.wire(plot)),
        chunks: Vec::new(),
        afar: 0,
        last: Some(false),
    };
    let (mut bytes, mut all) = (0, 0);
    for (key, cells) in room.scan(&chunks_key(seat, plot)) {
        let at = |from: usize| number(key.get(from..from + 4)?);
        let (Some(x), Some(y), Some(z)) = (at(10), at(14), at(18)) else {
            continue;
        };
        bytes += cells.len();
        volume.chunks.push(wire::Chunk { x, y, z, cells });
        if bytes > SEEN_BYTES {
            all += bytes;
            tell_seen(room, &mut volume, to);
            bytes = 0;
        }
    }
    volume.last = Some(true);
    tell_seen(room, &mut volume, to);
    all + bytes
}

/// Shows a volume as it is seen from afar, in one message: each chunk's
/// cells a cell for every `scale` of them each way. How many bytes of chunks
/// went.
fn show_afar(
    room: &mut dyn Room,
    seat: Seat,
    plot: [i32; 2],
    stood: Stood,
    scale: i32,
    to: &[u32],
) -> usize {
    let chunks = room
        .scan(&chunks_key(seat, plot))
        .into_iter()
        .filter_map(|(key, cells)| {
            let at = |from: usize| number(key.get(from..from + 4)?);
            let cells = voxel::chunk_afar(&unpack(&cells, CHUNK_CELLS)?, scale);
            let cells = pack(&cells);
            Some(wire::Chunk {
                x: at(10)?,
                y: at(14)?,
                z: at(18)?,
                cells,
            })
        });
    let mut volume = wire::Volume {
        seat: Some(seat.wire()),
        stood: Some(stood.wire(plot)),
        chunks: chunks.collect(),
        afar: scale as u32,
        last: None,
    };
    let bytes = volume.chunks.iter().map(|chunk| chunk.cells.len()).sum();
    tell_seen(room, &mut volume, to);
    bytes
}

/// Says a volume, or the part of it gathered so far, and starts the next
/// part with no chunk.
fn tell_seen(room: &mut dyn Room, volume: &mut wire::Volume, to: &[u32]) {
    let seen = wire::Seen {
        volumes: vec![volume.clone()],
        gone: Vec::new(),
        complete: false,
    };
    room.tell(wire::SEEN, seen.encode_to_vec(), to);
    volume.chunks.clear();
}

fn tell_opened(room: &mut dyn Room, seat: Seat, plot: [i32; 2], stood: Stood, to: &[u32]) {
    let opened = wire::Opened {
        seat: Some(seat.wire()),
        stood: Some(stood.wire(plot)),
    };
    room.tell(wire::OPENED, opened.encode_to_vec(), to);
}

/// Where a stance is: the body it is on, and metres from that body's centre.
fn place(measure: &Measure, stance: &Stance) -> Option<(Body, [f64; 3])> {
    Some((stance.body(), measure.position(stance)?))
}

/// Where an eye stands, as a look says it: on the body of its seat, metres
/// from that body's centre. `None` for an eye on no seat.
fn eye_place(measure: &Measure, eye: &wire::Eye) -> Option<(Body, [f64; 3])> {
    let seat = Seat::from_wire(eye.seat.as_ref())?;
    let sphere = measure.body(seat.body());
    let point = SurfacePoint::new(seat.sector(), f64::from(eye.u), f64::from(eye.v));
    let from_centre = sphere.radius_m() + f64::from(eye.height_m);
    let direction = sphere.blocks().direction(point);
    Some((seat.body(), direction.map(|axis| axis * from_centre)))
}

/// How far a place is from a volume, metres. `None` from another body:
/// nothing there is near.
fn away_m(
    measure: &Measure,
    seat: Seat,
    plot: [i32; 2],
    stood: Stood,
    (body, at): (Body, [f64; 3]),
) -> Option<f64> {
    let sphere = measure.body(seat.body());
    (body == seat.body()).then(|| seat::away_m(sphere, seat.sector(), plot, stood.stand, at))
}

/// The sessions whose bodies are within reach of any of some volumes of a
/// seat.
fn near(room: &dyn Room, seat: Seat, volumes: &[([i32; 2], Stood)], reach_m: f64) -> Vec<u32> {
    let measure = room.measure();
    let within = |from: (Body, [f64; 3])| {
        volumes.iter().any(|(plot, stood)| {
            away_m(&measure, seat, *plot, *stood, from).is_some_and(|away_m| away_m <= reach_m)
        })
    };
    room.sessions()
        .iter()
        .filter(|who| {
            let from = who
                .stance
                .as_ref()
                .and_then(|stance| place(&measure, stance));
            from.is_some_and(within)
        })
        .map(|who| who.session)
        .collect()
}

impl Plugin for Cells {
    fn name(&self) -> &'static str {
        wire::OWNER
    }

    fn version(&self) -> u32 {
        VERSION
    }

    /// Changing the cells is a builder's and an admin's. Anyone looks.
    fn ops(&self) -> Vec<Op> {
        let builder = [
            wire::OPEN,
            wire::CHANGE,
            wire::LAY,
            wire::RAZE,
            wire::TAKE_BACK,
            wire::PUT_BACK,
        ];
        let mut ops: Vec<Op> = builder
            .into_iter()
            .map(|kind| Op {
                kind,
                level: Level::Builder,
            })
            .collect();
        ops.push(Op {
            kind: wire::LOOK,
            level: Level::Anonymous,
        });
        ops
    }

    fn op(&mut self, kind: &str, payload: &[u8], who: &Who, room: &mut dyn Room) {
        match kind {
            wire::OPEN => self.open(payload, who, room),
            wire::CHANGE => self.change(payload, who, room),
            wire::LAY => self.lay(payload, who, room),
            wire::RAZE => self.raze(payload, who, room),
            wire::TAKE_BACK => self.restore(true, who, room),
            wire::PUT_BACK => self.restore(false, who, room),
            wire::LOOK => self.look(payload, who, room),
            _ => {}
        }
    }

    fn gone(&mut self, session: u32) {
        self.histories.remove(&session);
    }
}

/// Puts the solid cells of `cells` over those of `stood`, which keeps its own
/// where they are air. A build is runs of one or the other, so eight are
/// judged at once, and one by one where the two meet.
fn lay_over(stood: &mut [Cell], cells: &[Cell]) {
    for (stood, cells) in stood.chunks_mut(8).zip(cells.chunks(8)) {
        if cells.iter().all(|cell| !cell.is_air()) {
            stood.copy_from_slice(cells);
        } else if cells.iter().any(|cell| !cell.is_air()) {
            for (stood, cell) in stood.iter_mut().zip(cells) {
                if !cell.is_air() {
                    *stood = *cell;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
