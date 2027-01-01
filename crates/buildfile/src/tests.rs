use glam::DQuat;
use part::{Cabinet, Clip, ClipKind, ContentId, ImageKind, Media, Name, Portal, Pose};
use protocol::Message;
use protocol::build as wire;
use voxel::{Edge, Finish, Paint};

use super::*;

/// The bytes of a file of the tests, told apart by a number.
fn bytes(n: u8) -> Vec<u8> {
    (0..=n).cycle().take(100 + usize::from(n)).collect()
}

fn id(n: u8) -> ContentId {
    ContentId(Sha256::digest(bytes(n)).into())
}

fn media(n: u8, kind: ImageKind) -> Media {
    Media {
        width: 640,
        height: 480,
        millis: if kind == ImageKind::Mp4 { 9000 } else { 0 },
        thumb: id(n),
        low: id(n + 1),
        full: id(n + 2),
        kind,
    }
}

fn part(shape: Shape, at: [f64; 3]) -> Part {
    Part {
        shape,
        pose: Pose {
            at,
            rotation: DQuat::from_rotation_z(0.7),
            scale: [2.0, 0.5, 3.25],
        },
        paint: 37,
        solid: true,
        met: part::Met::Own,
        motion: None,
        shine: 1.5,
        reach_m: 12.0,
        name: Name::new("a thing"),
        muted: false,
        volume: 0.5,
    }
}

fn paint(color: u8, finish: Finish, edge: Edge) -> Cell {
    let paint = Paint {
        color,
        finish,
        edge,
    };
    Cell::solid(paint.byte())
}

/// A build with every shape a part has, cells either side of the origin and
/// a ground under it.
fn build() -> Build {
    let mut build = Build::new(3);
    for x in -40..40 {
        build.set([x, -3, -1], paint(4, Finish::Matte, Edge::None));
        build.set([x, x / 2, 17], paint(9, Finish::Glass, Edge::Black));
    }
    build.set([0, 0, 0], paint(15, Finish::Light, Edge::White));
    let star = Shape::Landmark(Name::new("home").unwrap());
    let door = |to| Shape::Portal(Portal { to, rim: 12 });
    let cabinet = Shape::Cabinet(Cabinet {
        cart: Some(id(30)),
        skin: Some(media(40, ImageKind::Png)),
    });
    let sound = Shape::Sound(Clip {
        file: id(50),
        kind: ClipKind::Ogg,
        millis: 1234,
    });
    let shapes = [
        Shape::Cube,
        Shape::Vox(id(1).0),
        Shape::Glb(id(2).0),
        Shape::Image(media(10, ImageKind::Jpg)),
        Shape::Image(media(20, ImageKind::Mp4)),
        door(Some(PartId(907))),
        star,
        door(None),
        cabinet,
        sound,
    ];
    let parts: Vec<(PartId, Part)> = (shapes.into_iter().zip(901..))
        .map(|(shape, n)| {
            let away = (n - 901) as f64;
            (PartId(n), part(shape, [away * 1.3 - 4.0, -away, 0.25]))
        })
        .collect();
    build.take_parts(&parts);
    build.ground = Some(Ground {
        corner: [-40, -20],
        step: 4,
        across: 3,
        heights: vec![-1.0, -0.5, 0.0, 0.5, 1.0, 1.5],
    });
    build
}

/// The whole file of a build of the tests.
fn file(build: &Build) -> Vec<u8> {
    let all: Vec<Vec<u8>> = (0..=60).map(bytes).collect();
    let inside: Vec<&Vec<u8>> = (build.files().iter())
        .map(|name| all.iter().find(|bytes| is_named(name, bytes)).unwrap())
        .collect();
    let lengths: Vec<u64> = inside.iter().map(|bytes| bytes.len() as u64).collect();
    let mut file = build.write(&lengths).unwrap();
    inside.iter().for_each(|bytes| file.extend(*bytes));
    file
}

fn read(file: &[u8]) -> Result<Opened, Refusal> {
    open(file, file.len() as u64)
}

/// A file whose manifest is what `change` makes of a build's, under a head
/// that answers for it.
fn forged(change: impl FnOnce(&mut wire::Build)) -> Result<Opened, Refusal> {
    let mut build = Build::new(1);
    build.set([0, 0, 0], Cell::solid(3));
    build.take_parts(&[(PartId(1), part(Shape::Cube, [0.0; 3]))]);
    let file = build.write(&[]).unwrap();
    let mut said = wire::Build::decode(&file[HEAD..]).unwrap();
    change(&mut said);
    let manifest = said.encode_to_vec();
    let mut out = file[..12].to_vec();
    out.extend((manifest.len() as u32).to_le_bytes());
    out.extend(Sha256::digest(&manifest));
    out.extend(manifest);
    read(&out)
}

#[test]
fn a_build_comes_back_as_it_left() {
    let build = build();
    let file = file(&build);
    assert_eq!(needs(&file[..HEAD]).map(|n| n < file.len()), Ok(true));
    let opened = read(&file).unwrap();
    assert_eq!(opened.build, build);
    assert_eq!(opened.build.cell([-40, -3, -1]), build.cell([-40, -3, -1]));
    assert_eq!(opened.build.solid(), 80 + 80 + 1);
}

#[test]
fn the_same_build_is_the_same_bytes() {
    let file = file(&build());
    let again = read(&file).unwrap().build;
    assert_eq!(super::tests::file(&again), file);
}

#[test]
fn every_file_a_part_shows_is_inside_once_under_its_hash() {
    let build = build();
    let file = file(&build);
    let opened = read(&file).unwrap();
    // A model of each kind, three levels of two pictures, a cartridge, the
    // three of its skin and a sound.
    assert_eq!(opened.files.len(), 2 + 6 + 1 + 3 + 1);
    for inside in &opened.files {
        let bytes = &file[inside.bytes.start as usize..inside.bytes.end as usize];
        assert!(is_named(&inside.name, bytes), "{}", inside.name);
    }
    assert_eq!(opened.files.last().unwrap().bytes.end, file.len() as u64);
    let mut twice = Build::new(1);
    let vox = part(Shape::Vox(id(1).0), [0.0; 3]);
    twice.take_parts(&[(PartId(1), vox), (PartId(2), vox)]);
    assert_eq!(twice.files(), vec![format!("{}.vox", id(1).hex())]);
}

#[test]
fn a_portal_leads_to_the_landmark_that_comes_with_it_or_nowhere() {
    let build = build();
    let to = |place: usize| match build.parts()[place].shape {
        Shape::Portal(portal) => portal.to,
        _ => panic!("no portal"),
    };
    assert_eq!((to(5), to(7)), (Some(PartId(7)), None));
    let door = Shape::Portal(Portal {
        to: Some(PartId(5)),
        rim: 0,
    });
    let mut alone = Build::new(1);
    alone.take_parts(&[(PartId(1), part(door, [0.0; 3]))]);
    let Shape::Portal(portal) = alone.parts()[0].shape else {
        panic!("no portal");
    };
    assert_eq!(portal.to, None, "it led to what stays");
    assert!(read(&alone.write(&[]).unwrap()).is_ok());
}

#[test]
fn a_build_carried_leaves_its_landmarks_and_its_portals() {
    let build = build();
    let carried = build.to_carry();
    let left = build.parts().len() - carried.parts().len();
    assert_eq!(left, 3, "a landmark and two portals");
    assert!(
        carried
            .parts()
            .iter()
            .all(|part| !part.shape.is_of_the_place())
    );
    assert_eq!(carried.files(), build.files());
    assert_eq!(carried.solid(), build.solid());
}

#[test]
fn a_cell_emptied_leaves_nothing_behind() {
    let mut build = Build::new(1);
    build.set([5, 5, 5], Cell::AIR);
    assert!(build.is_empty());
    build.set([-1, 5, 5], Cell::solid(1));
    assert!(!build.is_empty());
    build.set([-1, 5, 5], Cell::AIR);
    assert!(build.is_empty());
}

#[test]
fn what_is_no_build_is_refused() {
    let refused = |bytes: &[u8]| read(bytes).unwrap_err();
    assert_eq!(refused(b""), Refusal::Format);
    assert_eq!(refused(b"glTF and more of it"), Refusal::Format);
    let mut later = file(&build());
    later[8] = 2;
    assert_eq!(refused(&later), Refusal::Newer);
    let mut long = file(&build());
    long[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(refused(&long), Refusal::Size);
}

#[test]
fn a_file_cut_or_changed_anywhere_is_damaged() {
    let file = file(&build());
    let end = needs(&file).unwrap();
    for cut in (MAGIC.len()..file.len()).step_by(7) {
        assert_eq!(read(&file[..cut]), Err(Refusal::Damaged), "cut at {cut}");
    }
    let mut longer = file.clone();
    longer.push(0);
    assert_eq!(read(&longer), Err(Refusal::Damaged));
    for at in 16..end {
        let mut changed = file.clone();
        changed[at] ^= 1;
        assert_eq!(read(&changed), Err(Refusal::Damaged), "changed at {at}");
    }
    // Past the manifest, the name of the file it is in tells.
    for at in end..file.len() {
        let mut changed = file.clone();
        changed[at] ^= 1;
        let opened = read(&changed).unwrap();
        let hurt = (opened.files.iter())
            .find(|inside| inside.bytes.contains(&(at as u64)))
            .unwrap();
        let bytes = &changed[hurt.bytes.start as usize..hurt.bytes.end as usize];
        assert!(!is_named(&hurt.name, bytes), "changed at {at}");
    }
}

#[test]
fn a_manifest_that_answers_for_nonsense_is_refused() {
    assert!(forged(|_| {}).is_ok());
    type Change = fn(&mut wire::Build);
    let cases: [(&str, Refusal, Change); 12] = [
        ("runs cut", Refusal::Damaged, |b| {
            b.chunks[0].runs.pop();
        }),
        ("a paint of no table", Refusal::Damaged, |b| {
            b.paints.clear()
        }),
        ("a chunk twice", Refusal::Damaged, |b| {
            b.chunks.push(b.chunks[0].clone());
        }),
        ("a chunk out of reach", Refusal::Size, |b| {
            b.chunks[0].x = i32::MIN;
        }),
        ("too many parts", Refusal::Size, |b| {
            b.parts = vec![b.parts[0].clone(); PARTS + 1];
        }),
        ("a finish to come", Refusal::Newer, |b| {
            b.paints[0].finish = 9
        }),
        ("a colour to come", Refusal::Newer, |b| {
            b.paints[0].color = 200
        }),
        ("a shape to come", Refusal::Newer, |b| {
            b.parts[0].shape = Some(Default::default());
        }),
        ("a pose that is none", Refusal::Damaged, |b| {
            b.parts[0].pose.as_mut().unwrap().u = f64::NAN;
        }),
        ("a file no part shows", Refusal::Damaged, |b| {
            b.files.push(wire::File::default());
        }),
        ("a ground of no width", Refusal::Damaged, |b| {
            b.ground = Some(wire::Ground::default());
        }),
        ("a portal to a cube", Refusal::Damaged, |b| {
            let mut door = b.parts[0].clone();
            let portal = protocol::parts::Portal { to: 1, rim: 0 };
            door.shape = Some(protocol::parts::Shape {
                shape: Some(protocol::parts::shape::Shape::Portal(portal)),
            });
            b.parts.push(door);
        }),
    ];
    for (what, refusal, change) in cases {
        assert_eq!(forged(change), Err(refusal), "{what}");
    }
}

/// A file whose manifest is these bytes, under a head that answers for them.
fn saying(manifest: &[u8]) -> Result<Opened, Refusal> {
    let mut out = MAGIC.to_vec();
    out.extend(FORMAT.to_le_bytes());
    out.extend((manifest.len() as u32).to_le_bytes());
    out.extend(Sha256::digest(manifest));
    out.extend(manifest);
    read(&out)
}

/// An entry with nothing in it is two bytes, and a struct once it is read: a
/// small file could ask for millions of them. Each list is counted as it
/// comes, so what follows one too many, here no message at all, is not read.
#[test]
fn a_list_longer_than_a_build_has_is_refused_before_it_is_read() {
    for (tag, most) in [(2, Cell::PAINTS), (3, CHUNKS), (4, PARTS), (6, FILES)] {
        let empty = [tag << 3 | 2, 0];
        let mut said = empty.repeat(most + 1);
        said.extend([0xff; 12]);
        assert_eq!(saying(&said), Err(Refusal::Size), "of {tag}");
        assert_ne!(saying(&empty.repeat(most)), Err(Refusal::Size), "of {tag}");
    }
    // What this engine has no name for is stepped over, of any kind.
    let mut more = Build::new(1).write(&[]).unwrap()[HEAD..].to_vec();
    more.extend([9 << 3, 0x80, 1, 10 << 3 | 1]);
    more.extend([0; 8]);
    more.extend([11 << 3 | 2, 3, 1, 2, 3, 12 << 3 | 5, 0, 0, 0, 0]);
    assert!(saying(&more).is_ok());
    for cut in [&[0x80][..], &[9 << 3 | 2, 5, 1], &[9 << 3 | 1, 0]] {
        assert_eq!(saying(cut), Err(Refusal::Damaged));
    }
}

/// As many parts as a build has, each showing as many files of its own as a
/// part does.
#[test]
fn a_build_as_full_as_one_may_be_is_read() {
    let own = |n: usize| ContentId(Sha256::digest(n.to_le_bytes()).into());
    let parts: Vec<(PartId, Part)> = (0..PARTS)
        .map(|n| {
            let skin = Media {
                thumb: own(4 * n),
                low: own(4 * n + 1),
                full: own(4 * n + 2),
                ..media(0, ImageKind::Png)
            };
            let cabinet = Cabinet {
                cart: Some(own(4 * n + 3)),
                skin: Some(skin),
            };
            let at = [n as f64, 0.0, 0.0];
            (PartId(n as u64), part(Shape::Cabinet(cabinet), at))
        })
        .collect();
    let mut build = Build::new(1);
    build.take_parts(&parts);
    assert_eq!(build.files().len(), FILES);
    let head = build.write(&[1; FILES]).unwrap();
    let whole = (head.len() + FILES) as u64;
    assert_eq!(open(&head, whole).unwrap().files.len(), FILES);
}

/// What `tests/sample.build` holds, as whoever reads the format outside the
/// engine checks itself against: a line a fact.
fn sample() -> (Vec<u8>, String) {
    let mut build = build();
    for part in &mut build.parts {
        // a turn every machine writes the same
        part.pose.rotation = DQuat::from_xyzw(0.5, 0.5, 0.5, 0.5);
    }
    let bytes = file(&build);
    let opened = read(&bytes).unwrap();
    let mut said = format!(
        "format {FORMAT}\nlength {}\ncells {}\nparts {}\n",
        needs(&bytes[..HEAD]).unwrap(),
        opened.build.solid(),
        opened.build.parts().len()
    );
    for file in &opened.files {
        said += &format!("file {} {}\n", file.name, file.bytes.end - file.bytes.start);
    }
    (bytes, said)
}

/// The sample is what the engine writes today. A format that changes on
/// purpose writes it again: `SAMPLE=write cargo test -p buildfile sample`.
#[test]
fn the_sample_is_what_the_engine_writes() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let (bytes, said) = sample();
    if std::env::var("SAMPLE").is_ok_and(|v| v == "write") {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(format!("{dir}/sample.build"), &bytes).unwrap();
        std::fs::write(format!("{dir}/sample.txt"), &said).unwrap();
    }
    assert!(std::fs::read(format!("{dir}/sample.build")).unwrap() == bytes);
    assert_eq!(
        std::fs::read_to_string(format!("{dir}/sample.txt")).unwrap(),
        said
    );
}
