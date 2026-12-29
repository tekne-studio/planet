//! The cells' system over a room a test holds: a store in memory, the
//! generated ground of the test world, and whoever a test puts in it.

use topology::{BLOCK_M, Sector};
use worldgen::{Generator, Recipe};

use super::*;
use crate::stage::Stage;

/// Where the tests build: dry land in the middle of a sector.
fn place(generator: &Generator) -> SurfacePoint {
    let side = f64::from(generator.sphere().blocks().side());
    SurfacePoint::new(Sector::new(4).unwrap(), side * 0.41, side * 0.37)
}

/// A session standing on the ground at a column.
fn body(generator: &Generator, session: u32, point: SurfacePoint, level: Level) -> Who {
    Who {
        session,
        user: String::new(),
        name: String::new(),
        level,
        stance: Some(Stance {
            sector: point.sector.index() as u32,
            u: point.u as f32,
            v: point.v as f32,
            height_m: (seat::ground(generator, point.sector.into(), point) * BLOCK_M) as f32,
            ..Default::default()
        }),
    }
}

/// A world with a builder where the tests build, and a visitor far along
/// the sector from there.
fn stage() -> (Stage, SurfacePoint) {
    let generator = Generator::new(Recipe::new(1)).unwrap();
    let point = place(&generator);
    let far = SurfacePoint::new(point.sector, point.u + 4000.0, point.v);
    let here = vec![
        body(&generator, 1, point, Level::Builder),
        body(&generator, 2, far, Level::Anonymous),
    ];
    let stage = Stage {
        here,
        ..Stage::of(generator, true)
    };
    (stage, point)
}

fn ask<M: Message>(cells: &mut Cells, stage: &mut Stage, session: u32, kind: &str, op: &M) {
    let who = stage
        .here
        .iter()
        .find(|who| who.session == session)
        .cloned()
        .unwrap();
    stage.refused = None;
    cells.op(kind, &op.encode_to_vec(), &who, stage);
}

fn seat_of(point: SurfacePoint) -> Option<wire::Seat> {
    Some(Seat::Sector(point.sector).wire())
}

fn open(cells: &mut Cells, stage: &mut Stage, session: u32, point: SurfacePoint) {
    let open = wire::Open {
        seat: seat_of(point),
        u: point.u,
        v: point.v,
    };
    ask(cells, stage, session, wire::OPEN, &open);
}

fn change(
    cells: &mut Cells,
    stage: &mut Stage,
    session: u32,
    point: SurfacePoint,
    made: &[Gesture],
) {
    let change = wire::Change {
        seat: seat_of(point),
        gestures: made
            .iter()
            .map(|&gesture| seat::gesture_wire(gesture))
            .collect(),
    };
    ask(cells, stage, session, wire::CHANGE, &change);
}

/// What a session that holds nothing is shown of the volumes near it.
fn seen(
    cells: &mut Cells,
    stage: &mut Stage,
    session: u32,
    held: Vec<wire::Held>,
) -> Vec<wire::Seen> {
    seen_from(cells, stage, session, held, None)
}

/// The same, with an eye elsewhere whose surroundings the session asks for
/// too.
fn seen_from(
    cells: &mut Cells,
    stage: &mut Stage,
    session: u32,
    held: Vec<wire::Held>,
    eye: Option<wire::Eye>,
) -> Vec<wire::Seen> {
    let look = wire::Look {
        held,
        eye,
        waiting: false,
    };
    answer(cells, stage, session, &look)
}

/// What the world answers a session's look with.
fn answer(
    cells: &mut Cells,
    stage: &mut Stage,
    session: u32,
    look: &wire::Look,
) -> Vec<wire::Seen> {
    stage.told.clear();
    ask(cells, stage, session, wire::LOOK, look);
    let seen = stage.told.iter().filter(|(kind, ..)| kind == wire::SEEN);
    seen.map(|(_, payload, to)| {
        assert_eq!(to, &[session]);
        wire::Seen::decode(payload.as_slice()).unwrap()
    })
    .collect()
}

/// The cells of a box as a session that looks is shown them.
fn shown(cells: &mut Cells, stage: &mut Stage, session: u32, span: Span) -> Vec<Cell> {
    let mut volumes = Volumes::new(PLOT_BITS);
    for volume in seen(cells, stage, session, Vec::new())
        .into_iter()
        .flat_map(|seen| seen.volumes)
    {
        let stood = volume.stood.unwrap();
        volumes.open([stood.plot_x, stood.plot_y], stood.low, stood.height);
        for chunk in volume.chunks {
            let cells = unpack(&chunk.cells, CHUNK_CELLS).unwrap();
            volumes.restore(Volumes::chunk_span([chunk.x, chunk.y, chunk.z]), &cells);
        }
    }
    volumes.cells(span)
}

/// A box of cells on the tests' plot, counted from its corner at the height
/// of the ground there.
fn boxed(stage: &Stage, point: SurfacePoint, from: [i32; 3], to: [i32; 3]) -> Span {
    let [x, y] = seat::plot_of(point).map(|n| n << PLOT_BITS);
    let ground = seat::ground(stage.ground.as_ref().unwrap(), point.sector.into(), point);
    let z = ground.ceil() as i32 + 4;
    let at = |cell: [i32; 3]| [x + cell[0], y + cell[1], z + cell[2]];
    Span::between(at(from), at(to))
}

#[test]
fn a_volume_is_seated_by_the_ground_and_told_to_whoever_is_near() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    open(&mut cells, &mut stage, 1, point);
    assert_eq!(stage.refused, None);
    let [(kind, payload, to)] = stage.told.as_slice() else {
        panic!("one event: {:?}", stage.told.len());
    };
    assert_eq!((kind.as_str(), to.as_slice()), (wire::OPENED, &[1][..]));
    let opened = wire::Opened::decode(payload.as_slice()).unwrap();
    let stood = opened.stood.unwrap();
    let stand = seat::survey(stage.ground.as_ref().unwrap(), point.sector.into(), point).unwrap();
    assert_eq!(
        (stood.low, stood.height, stood.version),
        (stand.low, stand.height, 0)
    );
    assert_eq!([stood.plot_x, stood.plot_y], seat::plot_of(point));
    // Asked again, it stands as it stood, and the asker alone is told.
    stage.told.clear();
    open(&mut cells, &mut stage, 1, point);
    assert_eq!(stage.told.len(), 1);
    assert_eq!(stage.store.len(), 1);

    // The edge of a sector stays nature, and so does a world whose recipe
    // the generator cannot read.
    let edge = SurfacePoint::new(point.sector, 10.0, point.v);
    open(&mut cells, &mut stage, 1, edge);
    assert_eq!(stage.refused.as_deref(), Some("seam"));
    stage.ground = None;
    let beside = SurfacePoint::new(point.sector, point.u + 64.0, point.v);
    open(&mut cells, &mut stage, 1, beside);
    assert_eq!(stage.refused.as_deref(), Some("ground"));
}

/// A session waiting on what is near hears, after the volumes it lacks,
/// that it lacks nothing more, and so when it lacks nothing at all; one not
/// waiting hears only the volumes.
#[test]
fn a_waiting_look_hears_that_nothing_near_is_lacking() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let span = boxed(&stage, point, [3, 3, 0], [5, 3, 2]);
    open(&mut cells, &mut stage, 1, point);
    change(
        &mut cells,
        &mut stage,
        1,
        point,
        &[Gesture::Create { span, paint: 5 }],
    );
    let waiting = wire::Look {
        waiting: true,
        ..wire::Look::default()
    };
    let told = answer(&mut cells, &mut stage, 1, &waiting);
    let (last, volumes) = told.split_last().expect("an answer");
    assert!(last.complete && last.volumes.is_empty());
    assert!(!volumes.is_empty() && volumes.iter().all(|seen| !seen.complete));
    let told = answer(&mut cells, &mut stage, 1, &wire::Look::default());
    assert!(!told.is_empty() && told.iter().all(|seen| !seen.complete));
    // Holding all of it, a waiting session hears only that.
    let held = volumes.iter().flat_map(|seen| &seen.volumes).map(|volume| {
        let stood = volume.stood.unwrap();
        wire::Held {
            seat: volume.seat,
            plot_x: stood.plot_x,
            plot_y: stood.plot_y,
            version: stood.version,
            afar: volume.afar,
        }
    });
    let holding = wire::Look {
        held: held.collect(),
        ..waiting.clone()
    };
    let told = answer(&mut cells, &mut stage, 1, &holding);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].complete);
}

/// A look with an eye elsewhere, the eye past a portal, is shown what is
/// near the eye as if the body stood there: a volume two kilometres from
/// the visitor, seen from afar at most, is shown whole when its eye stands
/// by it.
#[test]
fn a_look_with_an_eye_elsewhere_is_shown_what_is_near_the_eye() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let span = boxed(&stage, point, [3, 3, 0], [20, 3, 2]);
    open(&mut cells, &mut stage, 1, point);
    change(
        &mut cells,
        &mut stage,
        1,
        point,
        &[Gesture::Create { span, paint: 5 }],
    );
    let mut again = Cells::default();
    let whole = |seen: Vec<wire::Seen>| {
        seen.iter()
            .flat_map(|seen| seen.volumes.iter())
            .any(|volume| volume.afar == 0)
    };
    assert!(
        !whole(seen(&mut again, &mut stage, 2, Vec::new())),
        "two kilometres off, the volume is not shown whole"
    );
    let ground = stage.ground.as_ref().unwrap();
    let eye = wire::Eye {
        seat: seat_of(point),
        u: point.u as f32,
        v: point.v as f32,
        height_m: (seat::ground(ground, point.sector.into(), point) * BLOCK_M) as f32,
    };
    let mut again = Cells::default();
    assert!(
        whole(seen_from(&mut again, &mut stage, 2, Vec::new(), Some(eye))),
        "with an eye by the volume, it is shown whole"
    );
}

#[test]
fn a_change_is_kept_told_to_who_is_near_and_shown_to_who_arrives() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let span = boxed(&stage, point, [3, 3, 0], [20, 3, 2]);
    let made = [Gesture::Create { span, paint: 5 }];

    // Where no volume stands, a change lands nowhere.
    change(&mut cells, &mut stage, 1, point, &made);
    assert_eq!(stage.refused.as_deref(), Some("volume"));

    open(&mut cells, &mut stage, 1, point);
    stage.told.clear();
    change(&mut cells, &mut stage, 1, point, &made);
    assert_eq!(stage.refused, None);
    let [(kind, payload, to)] = stage.told.as_slice() else {
        panic!("one event");
    };
    // The builder is near and hears it; the visitor far away does not.
    assert_eq!((kind.as_str(), to.as_slice()), (wire::CHANGED, &[1][..]));
    let changed = wire::Changed::decode(payload.as_slice()).unwrap();
    assert_eq!((changed.session, changed.stood[0].version), (1, 1));
    assert_eq!(seat::gesture_from_wire(&changed.gestures[0]), Some(made[0]));

    // A new instance of the module reads it all back from the store. The
    // visitor two kilometres off is shown it as it is seen from afar, a few
    // bytes a chunk, and nothing more while it holds it so.
    let mut again = Cells::default();
    let afar = seen(&mut again, &mut stage, 2, Vec::new());
    let volume = afar
        .iter()
        .flat_map(|seen| &seen.volumes)
        .next()
        .expect("afar");
    assert_eq!(volume.afar, 4);
    // The row of 18 cells is in two chunks, and is a row of 5 afar.
    let afar_cells: Vec<Cell> = volume
        .chunks
        .iter()
        .flat_map(|chunk| unpack(&chunk.cells, 64).expect("a chunk afar"))
        .collect();
    let solid = afar_cells.iter().filter(|cell| !cell.is_air());
    assert!(solid.clone().all(|cell| cell.paint() == Some(5)));
    assert!(solid.count() >= 5);
    let [x, y] = seat::plot_of(point);
    let held_afar = wire::Held {
        seat: seat_of(point),
        plot_x: x,
        plot_y: y,
        version: 1,
        afar: 4,
    };
    assert!(seen(&mut again, &mut stage, 2, vec![held_afar]).is_empty());
    // Further still, a step further: a cell for each chunk, and nothing
    // more to a client that holds it nearer.
    let mut further = stage.here[1].stance.clone().unwrap();
    further.u += 1000.0;
    let walked = stage.here[1].stance.replace(further.clone());
    assert!(seen(&mut again, &mut stage, 2, vec![held_afar]).is_empty());
    let further_off = seen(&mut again, &mut stage, 2, Vec::new());
    let volume = further_off.iter().flat_map(|seen| &seen.volumes).next();
    let volume = volume.expect("further afar");
    assert_eq!(volume.afar, 16);
    let one = |chunk: &wire::Chunk| unpack(&chunk.cells, 1) == Some(vec![Cell::solid(5)]);
    assert!(volume.chunks.iter().all(one));
    // And past the last step, not at all.
    let mut beyond = further;
    beyond.u += 17000.0;
    stage.here[1].stance = Some(beyond);
    assert!(seen(&mut again, &mut stage, 2, Vec::new()).is_empty());
    stage.here[1].stance = walked;
    // Whoever looks from near is shown it whole: the visitor, walked over.
    stage.here[1].stance = stage.here[0].stance.clone();
    let kept = shown(&mut again, &mut stage, 2, span);
    assert!(kept.iter().all(|cell| cell.paint() == Some(5)));
    // Held at the version it stands at, a look shows nothing more; held at
    // another, it is shown whole again; one that stands nowhere is gone.
    let [x, y] = seat::plot_of(point);
    let held = |plot_x: i32, version: u64| wire::Held {
        seat: seat_of(point),
        plot_x,
        plot_y: y,
        version,
        afar: 0,
    };
    assert!(seen(&mut again, &mut stage, 2, vec![held(x, 1)]).is_empty());
    assert_eq!(seen(&mut again, &mut stage, 2, vec![held(x, 0)]).len(), 1);
    let looked = seen(&mut again, &mut stage, 2, vec![held(x, 1), held(x + 9, 3)]);
    let [only] = looked.as_slice() else {
        panic!("one answer");
    };
    assert!(only.volumes.is_empty());
    assert_eq!(only.gone, vec![held(x + 9, 3)]);
}

#[test]
fn a_change_is_bounded_and_what_is_no_message_is_refused() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    open(&mut cells, &mut stage, 1, point);
    let wide = boxed(&stage, point, [0, 0, 0], [300, 0, 0]);
    change(
        &mut cells,
        &mut stage,
        1,
        point,
        &[Gesture::Delete { span: wide }],
    );
    assert_eq!(stage.refused.take().as_deref(), Some("reach"));
    // A plot 128 m high is one change; a cell more is not, nor is as much
    // again over the same cells.
    let whole = boxed(&stage, point, [0, 0, 0], [63, 63, 255]);
    let empty = |span| Gesture::Delete { span };
    change(&mut cells, &mut stage, 1, point, &[empty(whole)]);
    assert_eq!(stage.refused.take(), None);
    let corners = [whole.min, whole.max].map(Span::cell);
    let above = Span::cell(boxed(&stage, point, [0, 0, 256], [0, 0, 256]).min);
    for large in [
        vec![empty(corners[0]), empty(corners[1]), empty(above)],
        vec![empty(whole), empty(corners[0])],
    ] {
        change(&mut cells, &mut stage, 1, point, &large);
        assert_eq!(stage.refused.take().as_deref(), Some("size"));
    }
    let who = stage.here[0].clone();
    for kind in [wire::OPEN, wire::CHANGE, wire::LOOK] {
        stage.refused = None;
        cells.op(kind, &[0xff, 0xff, 0xff], &who, &mut stage);
        assert_eq!(stage.refused.as_deref(), Some("message"), "{kind}");
    }
    // A change that changes nothing lands, and nobody is told.
    stage.told.clear();
    let air = boxed(&stage, point, [1, 1, 1], [2, 2, 2]);
    change(
        &mut cells,
        &mut stage,
        1,
        point,
        &[Gesture::Delete { span: air }],
    );
    assert_eq!((stage.refused.clone(), stage.told.len()), (None, 0));
}

#[test]
fn taking_back_leaves_what_someone_else_changed_since() {
    let (mut stage, point) = stage();
    stage.here[1] = Who {
        session: 2,
        level: Level::Builder,
        ..stage.here[0].clone()
    };
    let mut cells = Cells::default();
    open(&mut cells, &mut stage, 1, point);
    let row = boxed(&stage, point, [3, 3, 0], [8, 3, 0]);
    let one = boxed(&stage, point, [5, 3, 0], [5, 3, 0]);
    change(
        &mut cells,
        &mut stage,
        1,
        point,
        &[Gesture::Create {
            span: row,
            paint: 1,
        }],
    );
    // Someone else repaints one cell of the row.
    change(
        &mut cells,
        &mut stage,
        2,
        point,
        &[Gesture::Paint {
            span: one,
            paint: 9,
        }],
    );

    stage.told.clear();
    ask(
        &mut cells,
        &mut stage,
        1,
        wire::TAKE_BACK,
        &wire::TakeBack {},
    );
    assert_eq!(stage.refused, None);
    let (kind, payload, to) = stage.told.last().unwrap();
    assert_eq!(
        (kind.as_str(), to.as_slice()),
        (wire::RESTORED, &[1, 2][..])
    );
    let restored = wire::Restored::decode(payload.as_slice()).unwrap();
    assert_eq!(restored.stood[0].version, 3);
    let now = shown(&mut cells, &mut stage, 2, row);
    let paints: Vec<Option<u8>> = now.iter().map(|cell| cell.paint()).collect();
    assert_eq!(paints, [None, None, Some(9), None, None, None]);
    assert_eq!(unpack(&restored.cells, 6), Some(now));

    // Put back, the row is whole again around the cell that was repainted.
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    let paints: Vec<Option<u8>> = shown(&mut cells, &mut stage, 2, row)
        .iter()
        .map(|cell| cell.paint())
        .collect();
    assert_eq!(
        paints,
        [Some(1), Some(1), Some(9), Some(1), Some(1), Some(1)]
    );
    // There is nothing more to put back, and one who left takes nothing back.
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    assert_eq!(stage.refused.as_deref(), Some("none"));
    cells.gone(1);
    ask(
        &mut cells,
        &mut stage,
        1,
        wire::TAKE_BACK,
        &wire::TakeBack {},
    );
    assert_eq!(stage.refused.as_deref(), Some("none"));
}

/// Razes the plot a point is on, whole.
/// Noise takes two bytes a cell, so what would be told to take it back is
/// more than a message carries: the change is refused, and what stood stands.
#[test]
fn a_change_that_no_undo_could_bring_back_is_refused_whole() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    open(&mut cells, &mut stage, 1, point);
    let size = [64, 64, 128];
    // Chunks are named by the frame, which the ground does not stand level with.
    let level = |span: Span| span.moved([0, 0, -span.min[2] & 15]);
    let whole = level(boxed(&stage, point, [0, 0, 0], size.map(|n| n - 1)));
    let noise: Vec<Cell> = (0..CHUNK_CELLS)
        .map(|n| Cell::solid((n % 2) as u8))
        .collect();
    let noise = pack(&noise);
    let mut chunks = Vec::new();
    for x in (0..size[0]).step_by(16) {
        for y in (0..size[1]).step_by(16) {
            for z in (0..size[2]).step_by(16) {
                chunks.push(wire::Chunk {
                    x: whole.min[0] + x,
                    y: whole.min[1] + y,
                    z: whole.min[2] + z,
                    cells: noise.clone(),
                });
            }
        }
    }
    lay(&mut cells, &mut stage, point, &chunks, false);
    assert_eq!(stage.refused, None);
    let stood = shown(&mut cells, &mut stage, 1, whole);
    let empty = |span| [Gesture::Delete { span }];
    change(&mut cells, &mut stage, 1, point, &empty(whole));
    assert_eq!(stage.refused.take().as_deref(), Some("size"));
    assert!(shown(&mut cells, &mut stage, 1, whole) == stood);
    // Most of it goes, and comes back.
    let half = level(boxed(&stage, point, [0, 0, 0], [63, 63, 99]));
    change(&mut cells, &mut stage, 1, point, &empty(half));
    assert_eq!(stage.refused, None);
    take_back(&mut cells, &mut stage);
    assert_eq!(stage.refused, None);
    assert!(shown(&mut cells, &mut stage, 1, whole) == stood);
}

fn raze(cells: &mut Cells, stage: &mut Stage, session: u32, point: SurfacePoint) {
    let [x, y] = seat::plot_of(point).map(|n| n << PLOT_BITS);
    let side = (1 << PLOT_BITS) - 1;
    raze_over(cells, stage, session, point, [x, y], [x + side, y + side]);
}

fn raze_over(
    cells: &mut Cells,
    stage: &mut Stage,
    session: u32,
    point: SurfacePoint,
    [x0, y0]: [i32; 2],
    [x1, y1]: [i32; 2],
) {
    let seat = seat_of(point);
    let raze = wire::Raze {
        seat,
        x0,
        y0,
        x1,
        y1,
        joins: false,
    };
    ask(cells, stage, session, wire::RAZE, &raze);
}

#[test]
fn a_raze_empties_a_box_of_columns_across_volumes_and_closes_those_left_with_nothing() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let (span, chunks) = bar(&stage, point, 9);
    lay(&mut cells, &mut stage, point, &chunks, false);
    assert_eq!(stage.refused, None);
    let volumes = |stage: &Stage| {
        let kept = stage.store.keys().filter(|key| key[0] == b'v');
        kept.count()
    };
    let stood = volumes(&stage);
    assert!(stood >= 2, "over several plots: {stood}");
    let whole = stage.store.clone();
    let solid = |cells: &mut Cells, stage: &mut Stage| {
        let shown = shown(cells, stage, 1, span);
        let columns = span.cells().zip(shown);
        columns
            .filter(|(_, cell)| !cell.is_air())
            .map(|(at, _)| at[0])
            .collect::<BTreeSet<i32>>()
    };
    let all = solid(&mut cells, &mut stage);

    // Its last columns stay, and nothing else does.
    let (low, high) = (span.min, span.max);
    let last = [high[0] - 5, high[1]];
    raze_over(&mut cells, &mut stage, 1, point, [low[0], low[1]], last);
    assert_eq!(stage.refused, None);
    let left = solid(&mut cells, &mut stage);
    assert_eq!(left, (high[0] - 4..=high[0]).collect());
    assert_eq!(volumes(&stage), 1, "the one that still holds some");

    // One change, taken back whole and put back whole.
    take_back(&mut cells, &mut stage);
    assert_eq!(solid(&mut cells, &mut stage), all);
    assert_eq!(volumes(&stage), stood);
    let chunks_of = |store: &BTreeMap<Vec<u8>, Vec<u8>>| {
        let kept = store.iter().filter(|(key, _)| key[0] == b'c');
        kept.map(|(key, cells)| (key.clone(), cells.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(chunks_of(&stage.store), chunks_of(&whole));
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    assert_eq!(solid(&mut cells, &mut stage), left);
    assert_eq!(volumes(&stage), 1);

    // Two that join are one weight, and a part that finds nothing lands.
    take_back(&mut cells, &mut stage);
    let half = [low[0] + 10, high[1]];
    raze_over(&mut cells, &mut stage, 1, point, [low[0], low[1]], half);
    let rest = wire::Raze {
        seat: seat_of(point),
        x0: half[0] + 1,
        y0: low[1],
        x1: last[0],
        y1: last[1],
        joins: true,
    };
    for _ in 0..2 {
        ask(&mut cells, &mut stage, 1, wire::RAZE, &rest);
        assert_eq!(stage.refused, None);
    }
    assert_eq!(solid(&mut cells, &mut stage), left);
    let history = &cells.histories[&1];
    assert!(history.laid().is_some_and(|bytes| bytes > 0));

    // Turned about, or wider than a raze goes, it is refused.
    raze_over(&mut cells, &mut stage, 1, point, last, [low[0], low[1]]);
    assert_eq!(stage.refused.as_deref(), Some("message"));
    let far = [low[0] + RAZE as i32, low[1]];
    raze_over(&mut cells, &mut stage, 1, point, [low[0], low[1]], far);
    assert_eq!(stage.refused.as_deref(), Some("reach"));
    assert_eq!(solid(&mut cells, &mut stage), left);
}

#[test]
fn a_raze_that_no_undo_could_bring_back_is_refused_whole() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    // Slabs of every colour at once, which pack to more bytes than the cells
    // of a building do.
    let (span, _) = bar(&stage, point, 1);
    let [x, y] = seat::plot_of(point).map(|n| n << PLOT_BITS);
    let z = span.min[2].div_euclid(CHUNK as i32) * CHUNK as i32 + CHUNK as i32;
    let side = CHUNK as i32;
    let mixed: Vec<Cell> = (0..CHUNK_CELLS)
        .map(|n| Cell::solid((n * 7 % 31) as u8))
        .collect();
    let packed = pack(&mixed);
    let layers = (HISTORY_BYTES / packed.len()).div_ceil(64) as i32 + 1;
    for layer in 0..layers {
        let chunks = (0..64).map(|n| wire::Chunk {
            x: x + n % 8 * side,
            y: y + n / 8 * side,
            z: z + layer * side,
            cells: packed.clone(),
        });
        lay(
            &mut cells,
            &mut stage,
            point,
            &chunks.collect::<Vec<_>>(),
            false,
        );
        assert_eq!(stage.refused, None);
    }
    let whole = stage.store.clone();
    // All at once is more chunks than an op carries, and in parts that join
    // it is more than is kept of one change.
    stage.told.clear();
    raze_over(&mut cells, &mut stage, 1, point, [x, y], [x + 127, y + 127]);
    assert_eq!(stage.refused.as_deref(), Some("size"));
    assert!(stage.store == whole && stage.told.is_empty());
    let part = |column: i32| wire::Raze {
        seat: seat_of(point),
        x0: x + column * side,
        y0: y,
        x1: x + column * side + side - 1,
        y1: y + 127,
        joins: column > 0,
    };
    let landed = (0..8).take_while(|&column| {
        ask(&mut cells, &mut stage, 1, wire::RAZE, &part(column));
        stage.refused.is_none()
    });
    let landed = landed.count();
    assert_eq!(stage.refused.as_deref(), Some("size"));
    assert!((1..8).contains(&landed), "{landed}");
    for _ in 0..landed {
        take_back(&mut cells, &mut stage);
        assert_eq!(stage.refused, None);
    }
    let chunks = |store: &BTreeMap<Vec<u8>, Vec<u8>>| {
        let kept = store.iter().filter(|(key, _)| key[0] == b'c');
        kept.map(|(key, cells)| (key.clone(), cells.clone()))
            .collect::<Vec<_>>()
    };
    assert!(chunks(&stage.store) == chunks(&whole));
}

#[test]
fn a_volume_is_closed_and_stands_again_when_that_is_taken_back() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    // Where no volume stands there is none to close.
    raze(&mut cells, &mut stage, 1, point);
    assert_eq!(stage.refused.as_deref(), Some("volume"));

    open(&mut cells, &mut stage, 1, point);
    let row = boxed(&stage, point, [3, 3, 0], [8, 3, 0]);
    let made = [Gesture::Create {
        span: row,
        paint: 1,
    }];
    change(&mut cells, &mut stage, 1, point, &made);
    assert!(!stage.store.is_empty());

    // Closed, the store holds nothing of it, and who is near is told it is
    // gone: the one far along the sector hears nothing.
    stage.told.clear();
    raze(&mut cells, &mut stage, 1, point);
    assert_eq!(stage.refused, None);
    assert!(stage.store.is_empty());
    let (kind, payload, to) = stage.told.last().unwrap();
    assert_eq!((kind.as_str(), to.as_slice()), (wire::SEEN, &[1][..]));
    let gone = wire::Seen::decode(payload.as_slice()).unwrap().gone;
    assert_eq!(gone.len(), 1);
    assert!(seen(&mut cells, &mut stage, 1, Vec::new()).is_empty());
    // A look that still holds it is told the same.
    let told = seen(&mut cells, &mut stage, 1, gone.clone());
    assert_eq!(told[0].gone, gone);

    // Taken back, it stands as it was, shown to who is near, at a version
    // no client holds.
    stage.told.clear();
    ask(
        &mut cells,
        &mut stage,
        1,
        wire::TAKE_BACK,
        &wire::TakeBack {},
    );
    assert_eq!(stage.refused, None);
    let kinds: Vec<&str> = stage.told.iter().map(|(kind, ..)| kind.as_str()).collect();
    assert_eq!(kinds, [wire::OPENED, wire::LAID]);
    let (_, payload, to) = &stage.told[0];
    assert_eq!(to.as_slice(), &[1][..]);
    let back = wire::Opened::decode(payload.as_slice()).unwrap();
    assert_eq!(back.stood.unwrap().version, gone[0].version + 1);
    let paints = |cells: Vec<Cell>| cells.iter().map(|cell| cell.paint()).collect::<Vec<_>>();
    assert_eq!(paints(shown(&mut cells, &mut stage, 1, row)), [Some(1); 6]);

    // The change before it is still this session's to take back, and to put
    // back: then the closing is put back too, and the plot is nature again.
    ask(
        &mut cells,
        &mut stage,
        1,
        wire::TAKE_BACK,
        &wire::TakeBack {},
    );
    assert_eq!(paints(shown(&mut cells, &mut stage, 1, row)), [None; 6]);
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    assert_eq!(stage.refused, None);
    assert!(stage.store.is_empty());

    // Where someone opened another since and built in it, taking it back
    // leaves theirs, and brings the rest back round it.
    open(&mut cells, &mut stage, 2, point);
    let theirs = [Gesture::Create {
        span: Span::cell(row.min),
        paint: 9,
    }];
    change(&mut cells, &mut stage, 2, point, &theirs);
    assert_eq!(stage.refused, None);
    ask(
        &mut cells,
        &mut stage,
        1,
        wire::TAKE_BACK,
        &wire::TakeBack {},
    );
    let mut back = [Some(1); 6];
    back[0] = Some(9);
    assert_eq!(paints(shown(&mut cells, &mut stage, 1, row)), back);
}

#[test]
fn the_cells_are_a_builders_to_change_and_anyones_to_look_at() {
    let ops = Cells::default().ops();
    let level = |kind: &str| ops.iter().find(|op| op.kind == kind).map(|op| op.level);
    let builder = [
        wire::OPEN,
        wire::CHANGE,
        wire::RAZE,
        wire::TAKE_BACK,
        wire::PUT_BACK,
    ];
    for kind in builder {
        assert_eq!(level(kind), Some(Level::Builder), "{kind}");
    }
    assert_eq!(level(wire::LOOK), Some(Level::Anonymous));
}

#[test]
fn a_volume_stands_on_the_moon_and_is_told_to_whoever_is_there() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let generator = Generator::new(Recipe::new(1)).unwrap();
    // A column of the moon, on the moon's own grid, and the stance of a
    // body standing on it: said on the planet's grid, as every stance is.
    let seat = Seat::Moon(point.sector);
    let side = f64::from(generator.moon().blocks().side());
    let column = SurfacePoint::new(point.sector, side * 0.41, side * 0.37);
    let direction = generator.moon().blocks().direction(column);
    let said = generator.sphere().blocks().surface_point(direction);
    let ground = seat::ground(&generator, seat, column);
    let on_moon = |who: &mut Who| {
        who.stance = Some(Stance {
            body: Body::Moon.into(),
            sector: said.sector.index() as u32,
            u: said.u as f32,
            v: said.v as f32,
            height_m: (ground * BLOCK_M) as f32,
            ..Default::default()
        });
    };
    on_moon(&mut stage.here[0]);
    // A visitor on the planet, at the column the same numbers name there.
    stage.here[1].stance = Some(Stance {
        sector: column.sector.index() as u32,
        u: column.u as f32,
        v: column.v as f32,
        ..Default::default()
    });
    let open = wire::Open {
        seat: Some(seat.wire()),
        u: column.u,
        v: column.v,
    };
    ask(&mut cells, &mut stage, 1, wire::OPEN, &open);
    assert_eq!(stage.refused, None);
    let stand = seat::survey(&generator, seat, column).unwrap();
    let [x, y] = seat::plot_of(column).map(|n| n << PLOT_BITS);
    let z = ground.ceil() as i32 + 2;
    let span = Span::between([x + 3, y + 3, z], [x + 6, y + 4, z + 1]);
    let made = wire::Change {
        seat: Some(seat.wire()),
        gestures: vec![seat::gesture_wire(Gesture::Create { span, paint: 5 })],
    };
    stage.told.clear();
    ask(&mut cells, &mut stage, 1, wire::CHANGE, &made);
    assert_eq!(stage.refused, None);
    // Whoever is on the moon hears of it. Nobody on the planet does.
    let [(kind, _, to)] = stage.told.as_slice() else {
        panic!("one event: {:?}", stage.told.len());
    };
    assert_eq!((kind.as_str(), to.as_slice()), (wire::CHANGED, &[1][..]));
    assert!(seen(&mut cells, &mut stage, 2, Vec::new()).is_empty());
    // It is kept apart from what the planet holds at the same numbers, and
    // shown whole to a body that comes near it on the moon.
    assert!(stage.store.keys().all(|key| key[1] == seat.key()));
    on_moon(&mut stage.here[1]);
    let shown = seen(&mut cells, &mut stage, 2, Vec::new());
    let volume = shown.iter().flat_map(|seen| &seen.volumes).next().unwrap();
    assert_eq!(Seat::from_wire(volume.seat.as_ref()), Some(seat));
    let stood = volume.stood.as_ref().unwrap();
    assert_eq!((stood.low, stood.height), (stand.low, stand.height));
    assert!(!volume.chunks.is_empty());
    // A new instance reads it back as a volume of the moon.
    let mut again = Cells::default();
    assert_eq!(
        seen(&mut again, &mut stage, 2, Vec::new()).len(),
        shown.len()
    );
}

/// A bar of a build three plots long over the tests' ground, one cell thick
/// and air round it, as the chunks a session lays.
fn bar(stage: &Stage, point: SurfacePoint, paint: u8) -> (Span, Vec<wire::Chunk>) {
    let span = boxed(stage, point, [-20, 5, 0], [90, 5, 0]);
    let mut chunks: BTreeMap<[i32; 3], Vec<Cell>> = BTreeMap::new();
    for at in span.cells() {
        let corner = at.map(|n| n.div_euclid(CHUNK as i32) * CHUNK as i32);
        let cells = chunks
            .entry(corner)
            .or_insert_with(|| vec![Cell::AIR; CHUNK_CELLS]);
        cells[Volumes::chunk_span(corner).index(at)] = Cell::solid(paint);
    }
    let chunks = chunks.into_iter().map(|([x, y, z], cells)| wire::Chunk {
        x,
        y,
        z,
        cells: pack(&cells),
    });
    (span, chunks.collect())
}

fn lay(
    cells: &mut Cells,
    stage: &mut Stage,
    point: SurfacePoint,
    chunks: &[wire::Chunk],
    joins: bool,
) {
    let lay = wire::Lay {
        seat: seat_of(point),
        chunks: chunks.to_vec(),
        joins,
    };
    stage.told.clear();
    ask(cells, stage, 1, wire::LAY, &lay);
}

fn take_back(cells: &mut Cells, stage: &mut Stage) {
    stage.told.clear();
    ask(cells, stage, 1, wire::TAKE_BACK, &wire::TakeBack {});
}

/// Every mix of air and solid in a run of eight, and a last run cut short.
#[test]
fn solid_cells_go_over_what_stood_and_air_leaves_it() {
    let stood: Vec<Cell> = (0..12).map(|n| Cell::solid(n + 10)).collect();
    for mix in 0..1u32 << 8 {
        let brought: Vec<Cell> = (0..12u8)
            .map(|n| match mix >> (n % 8) & 1 {
                1 => Cell::solid(n + 100),
                _ => Cell::AIR,
            })
            .collect();
        let mut laid = stood.clone();
        lay_over(&mut laid, &brought);
        for n in 0..12 {
            let want = if brought[n].is_air() {
                stood[n]
            } else {
                brought[n]
            };
            assert_eq!(laid[n], want, "{mix:08b}, cell {n}");
        }
    }
}

#[test]
fn a_build_laid_opens_its_volumes_and_taken_back_leaves_what_stood() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    open(&mut cells, &mut stage, 1, point);
    // A post stands through the bar and one cell over it, beside its air.
    let post = boxed(&stage, point, [30, 5, 0], [30, 5, 3]);
    let made = [Gesture::Create {
        span: post,
        paint: 9,
    }];
    change(&mut cells, &mut stage, 1, point, &made);
    let before = stage.store.clone();
    let (span, chunks) = bar(&stage, point, 5);

    lay(&mut cells, &mut stage, point, &chunks, false);
    assert_eq!(stage.refused, None);
    let kinds: Vec<&str> = stage.told.iter().map(|(kind, ..)| kind.as_str()).collect();
    assert_eq!(kinds, [wire::OPENED, wire::OPENED, wire::LAID]);
    let laid = wire::Laid::decode(stage.told[2].1.as_slice()).unwrap();
    assert_eq!((laid.session, laid.stood.len()), (1, 3));
    let bar_cells = shown(&mut cells, &mut stage, 1, span);
    assert!(bar_cells.iter().all(|cell| cell.paint() == Some(5)));
    let over = boxed(&stage, point, [30, 5, 1], [30, 5, 3]);
    let kept = shown(&mut cells, &mut stage, 1, over);
    assert!(
        kept.iter().all(|cell| cell.paint() == Some(9)),
        "its air leaves the post"
    );

    // Taken back whole: the post is as it was, and the volumes it opened go.
    take_back(&mut cells, &mut stage);
    assert_eq!(stage.refused, None);
    let kinds: Vec<&str> = stage.told.iter().map(|(kind, ..)| kind.as_str()).collect();
    assert_eq!(kinds, [wire::LAID, wire::SEEN, wire::SEEN]);
    let keys = |store: &BTreeMap<Vec<u8>, Vec<u8>>| store.keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&stage.store), keys(&before));
    let chunks_of = |store: &BTreeMap<Vec<u8>, Vec<u8>>| {
        let chunks = store.iter().filter(|(key, _)| key[0] == b'c');
        chunks
            .map(|(key, cells)| (key.clone(), cells.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(chunks_of(&stage.store), chunks_of(&before));

    // Put back, it stands again; and a new instance reads it from the store.
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    let mut again = Cells::default();
    assert_eq!(shown(&mut again, &mut stage, 1, span), bar_cells);
}

#[test]
fn a_build_taken_back_leaves_what_another_built_over_it_since() {
    let (mut stage, point) = stage();
    let second = body(stage.ground.as_ref().unwrap(), 3, point, Level::Builder);
    stage.here.push(second);
    let mut cells = Cells::default();
    let (span, chunks) = bar(&stage, point, 5);
    lay(&mut cells, &mut stage, point, &chunks, false);
    // Another paints a cell of it and builds one beside it, in a plot it
    // opened.
    let painted = boxed(&stage, point, [70, 5, 0], [70, 5, 0]);
    let made = [Gesture::Paint {
        span: painted,
        paint: 7,
    }];
    change(&mut cells, &mut stage, 3, point, &made);
    take_back(&mut cells, &mut stage);
    let left = shown(&mut cells, &mut stage, 1, span);
    let solid: Vec<u8> = left.iter().filter_map(|cell| cell.paint()).collect();
    assert_eq!(solid, [7], "the cell another painted stays, in its volume");
}

#[test]
fn a_build_laid_by_several_is_joined_or_refused_whole() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let (span, chunks) = bar(&stage, point, 5);
    // Nothing to join.
    lay(&mut cells, &mut stage, point, &chunks, true);
    assert_eq!(stage.refused.as_deref(), Some("joins"));
    assert!(stage.store.is_empty() && stage.told.is_empty());

    let (first, second) = chunks.split_at(3);
    lay(&mut cells, &mut stage, point, first, false);
    lay(&mut cells, &mut stage, point, second, true);
    assert_eq!(stage.refused, None);
    let laid = shown(&mut cells, &mut stage, 1, span);
    assert!(laid.iter().all(|cell| !cell.is_air()));
    take_back(&mut cells, &mut stage);
    take_back(&mut cells, &mut stage);
    assert!(stage.store.is_empty(), "both taken back, nature again");

    // The history lets go of joined changes together, never of one of them.
    let history = cells.histories.get_mut(&1).unwrap();
    let kept = |joins| Kept::Laid {
        seat: point.sector.into(),
        joins,
        chunks: Vec::new(),
        opened: Vec::new(),
        closed: Vec::new(),
        reseated: Vec::new(),
    };
    for _ in 0..HISTORY / 2 {
        history.did(kept(false));
        history.did(kept(true));
    }
    history.did(kept(false));
    assert_eq!(history.done.len(), HISTORY - 1);
    assert!(!history.done[0].joins());
}

#[test]
fn a_lay_that_cannot_land_whole_changes_nothing() {
    let (mut stage, point) = stage();
    let mut cells = Cells::default();
    let (_, chunks) = bar(&stage, point, 5);
    let refused = |cells: &mut Cells, stage: &mut Stage, chunks: &[wire::Chunk]| {
        lay(cells, stage, point, chunks, false);
        assert!(stage.store.is_empty() && stage.told.is_empty());
        stage.refused.clone().expect("refused")
    };
    // Under what a volume holds, twice the same chunk, off the grid of
    // chunks, cells that are no chunk, none, and more than one op takes.
    let moved = |by: [i32; 3]| {
        let mut chunks = chunks.clone();
        let last = chunks.last_mut().unwrap();
        (last.x, last.y, last.z) = (last.x + by[0], last.y + by[1], last.z + by[2]);
        chunks
    };
    assert_eq!(
        refused(&mut cells, &mut stage, &moved([0, 0, -4096])),
        "volume"
    );
    let twice = [chunks.clone(), chunks.clone()].concat();
    assert_eq!(refused(&mut cells, &mut stage, &twice), "message");
    assert_eq!(
        refused(&mut cells, &mut stage, &moved([1, 0, 0])),
        "message"
    );
    let mut broken = chunks.clone();
    broken[0].cells.pop();
    assert_eq!(refused(&mut cells, &mut stage, &broken), "message");
    assert_eq!(refused(&mut cells, &mut stage, &[]), "message");
    let many = vec![chunks[0].clone(); seat::LAY_CHUNKS + 1];
    assert_eq!(refused(&mut cells, &mut stage, &many), "reach");
    // On the edge of the sector, where no volume stands.
    let x = chunks.last().unwrap().x;
    let edge = moved([-x, 0, 0]);
    assert_eq!(refused(&mut cells, &mut stage, &edge), "seam");
}

/// The records of a world where the tests' plot was opened with a floor
/// `up` cells higher than one opened now.
fn opened_shallow(stage: &mut Stage, point: SurfacePoint, up: i32) -> Stand {
    let seat = Seat::Sector(point.sector);
    let now = seat::survey(stage.ground.as_ref().unwrap(), seat, point).unwrap();
    let stand = Stand {
        low: now.low + up,
        height: now.height - up as u32,
    };
    let stood = Stood { stand, version: 7 };
    let plot = seat::plot_of(point);
    let record = stood.wire(plot).encode_to_vec();
    stage.store.insert(volume_key(seat, plot), record);
    stand
}

/// How the volume of the tests' plot stands, as the store keeps it.
fn kept_stood(stage: &Stage, point: SurfacePoint) -> wire::Stood {
    let seat = Seat::Sector(point.sector);
    let record = &stage.store[&volume_key(seat, seat::plot_of(point))];
    wire::Stood::decode(record.as_slice()).unwrap()
}

/// A chunk of one paint whose lowest cells are the lowest a volume opened
/// now on the tests' plot has.
fn deepest(stage: &Stage, point: SurfacePoint, paint: u8) -> (Span, wire::Chunk) {
    let seat = Seat::Sector(point.sector);
    let now = seat::survey(stage.ground.as_ref().unwrap(), seat, point).unwrap();
    let [x, y] = seat::plot_of(point).map(|n| n << PLOT_BITS);
    let chunk = wire::Chunk {
        x,
        y,
        z: bottom(now),
        cells: pack(&vec![Cell::solid(paint); CHUNK_CELLS]),
    };
    (Volumes::chunk_span([x, y, chunk.z]), chunk)
}

#[test]
fn a_build_laid_deeper_than_a_volume_goes_takes_it_down_and_taken_back_brings_it_up() {
    let (mut stage, point) = stage();
    let was = opened_shallow(&mut stage, point, 24);
    let mut cells = Cells::default();
    // Something stands in it before, and stays through all of it.
    let post = boxed(&stage, point, [30, 5, 0], [30, 5, 3]);
    let made = [Gesture::Create {
        span: post,
        paint: 9,
    }];
    change(&mut cells, &mut stage, 1, point, &made);
    assert_eq!(kept_stood(&stage, point).low, was.low);
    let (span, chunk) = deepest(&stage, point, 5);

    lay(&mut cells, &mut stage, point, &[chunk], false);
    assert_eq!(stage.refused, None);
    let kinds: Vec<&str> = stage.told.iter().map(|(kind, ..)| kind.as_str()).collect();
    assert_eq!(kinds, [wire::RESEATED, wire::LAID]);
    let stood = kept_stood(&stage, point);
    assert_eq!(stood.low, was.low - 24);
    assert_eq!(
        stood.low + stood.height as i32,
        was.low + was.height as i32,
        "its top stays"
    );
    let whole = |cells: &mut Cells, stage: &mut Stage, span| {
        let shown = shown(cells, stage, 1, span);
        shown.iter().all(|cell| !cell.is_air())
    };
    assert!(whole(&mut cells, &mut stage, span));
    assert!(whole(&mut cells, &mut stage, post));

    take_back(&mut cells, &mut stage);
    let kinds: Vec<&str> = stage.told.iter().map(|(kind, ..)| kind.as_str()).collect();
    assert_eq!(kinds, [wire::LAID, wire::RESEATED]);
    let stood = kept_stood(&stage, point);
    assert_eq!((stood.low, stood.height), (was.low, was.height));
    assert!(whole(&mut cells, &mut stage, post));

    // Put back, it goes down again; and a new instance reads it so.
    ask(&mut cells, &mut stage, 1, wire::PUT_BACK, &wire::PutBack {});
    let mut again = Cells::default();
    assert!(whole(&mut again, &mut stage, span));
    assert!(whole(&mut again, &mut stage, post));
}

#[test]
fn a_floor_stays_down_while_someone_elses_build_stands_on_it() {
    let (mut stage, point) = stage();
    let was = opened_shallow(&mut stage, point, 24);
    stage.here[1] = body(stage.ground.as_ref().unwrap(), 2, point, Level::Builder);
    let mut cells = Cells::default();
    let (span, chunk) = deepest(&stage, point, 5);
    lay(&mut cells, &mut stage, point, &[chunk], false);
    let [x, y, z] = span.min;
    let corner = Span::between([x + 20, y + 20, z], [x + 20, y + 20, z]);
    let made = [Gesture::Create {
        span: corner,
        paint: 3,
    }];
    change(&mut cells, &mut stage, 2, point, &made);
    assert_eq!(stage.refused, None);
    take_back(&mut cells, &mut stage);
    assert_eq!(kept_stood(&stage, point).low, was.low - 24);
    let theirs = shown(&mut cells, &mut stage, 1, corner);
    assert_eq!(theirs[0].paint(), Some(3));
}

#[test]
fn a_chunk_under_the_floor_a_volume_has_now_is_refused_and_moves_none() {
    let (mut stage, point) = stage();
    opened_shallow(&mut stage, point, 24);
    let before = stage.store.clone();
    let mut cells = Cells::default();
    let (_, mut chunk) = deepest(&stage, point, 5);
    chunk.z -= CHUNK as i32;
    lay(&mut cells, &mut stage, point, &[chunk], false);
    assert_eq!(stage.refused.as_deref(), Some("volume"));
    assert_eq!(stage.store, before);
    assert!(stage.told.is_empty());
}
