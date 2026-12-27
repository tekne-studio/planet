//! What is built is the world's: clients in one world, each with building
//! plugged in, and between them the server's own module, run here as the
//! server runs it. A change one makes is seen by who is near, kept for who
//! arrives, and taken back by the one who made it.

mod world;

use client::Seat;
use topology::{Sector, SurfacePoint};
use voxel::{Gesture, Span};

use world::{World, same};

#[test]
fn what_is_built_is_the_worlds() {
    let mut world = World::found();
    let (a, b) = (
        world.enter(protocol::Level::Builder, "4-77AEYRG"),
        world.enter(protocol::Level::Builder, "4-77AEYRG"),
    );
    // A visitor a long walk away, on the same sector.
    let far = world.enter(protocol::Level::Anonymous, "4-77AEYRG");
    let point = world.client(a).host("build").feet().point;
    let away = SurfacePoint::new(point.sector, point.u + 4000.0, point.v);
    world.client(far).teleport(away);
    world.live(0.5);

    // One lays a platform. The other, beside it, holds the same cells; the
    // visitor far away holds none of it.
    world
        .client(a)
        .command_json(r#"{"type":"build.platform","side":16}"#);
    world
        .client(a)
        .command_json(r#"{"type":"build.lay","base":"deck"}"#);
    world.live(0.5);
    assert_eq!(world.client(a).cells().history(), (true, false));
    let slab = same(&world.here[a].client, &world.here[b].client, point).expect("both hold it");
    assert!(slab >= 256, "{slab}");
    assert!(!world.client(far).cells().covers(point.sector.into(), point));
    assert_eq!(world.client(b).cells().history(), (false, false));

    // The visitor walks over, and is shown what stands there.
    world.client(far).teleport(point);
    world.live(1.5);
    assert_eq!(
        same(&world.here[a].client, &world.here[far].client, point),
        Some(slab)
    );

    // Both builders fill the same box at once, each in a paint of its own.
    // The world takes one first, and both end with what the world holds.
    let held = world
        .client(a)
        .cells()
        .bounds_over(point.sector.into(), point)
        .unwrap();
    let top = (held.min[2]..=held.max[2])
        .rev()
        .find(|&z| {
            !world
                .client(a)
                .cells()
                .cell(point.sector, [point.u as i32, point.v as i32, z])
                .is_air()
        })
        .expect("the slab");
    let (x, y) = (point.u as i32, point.v as i32);
    let span = Span::between([x, y, top + 1], [x + 2, y, top + 1]);
    let seat = Seat::Sector(point.sector);
    for (who, paint) in [(a, 1), (b, 2)] {
        let made = world
            .client(who)
            .host("build")
            .apply(seat, &[Gesture::Create { span, paint }]);
        assert_eq!(made, Ok(true));
    }
    assert_eq!(
        world.client(b).cells().cell(point.sector, span.min).paint(),
        Some(2)
    );
    world.live(0.2);
    for who in [a, b, far] {
        let cell = world.client(who).cells().cell(point.sector, span.min);
        assert_eq!(cell.paint(), Some(1), "client {who}");
    }
    assert_eq!(
        same(&world.here[a].client, &world.here[b].client, point),
        Some(slab + 3)
    );

    // The one who made it takes it back, and it is gone for everyone.
    world.client(a).host("build").take_back().unwrap();
    world.live(0.2);
    for who in [a, b, far] {
        assert!(
            world
                .client(who)
                .cells()
                .cell(point.sector, span.min)
                .is_air(),
            "client {who}"
        );
    }
    assert_eq!(world.client(a).cells().history(), (true, true));
    world.client(a).host("build").put_back().unwrap();
    world.live(0.2);
    assert_eq!(
        same(&world.here[a].client, &world.here[far].client, point),
        Some(slab + 3)
    );
    assert_eq!(world.client(a).cells().history(), (true, false));

    // A visitor changes nothing, here or in the world.
    let refused = world
        .client(far)
        .host("build")
        .apply(seat, &[Gesture::Delete { span }]);
    assert_eq!(refused, Err(client::Refusal::Level));

    // One closes the volume, and it is gone for everyone near, cells and
    // all. It is a change of theirs: taken back, the volume stands again for
    // everyone as it was, and put back, it is gone again.
    world.client(a).command_json(r#"{"type":"build.close"}"#);
    assert!(!world.client(a).cells().covers(point.sector.into(), point));
    world.live(0.2);
    for who in [a, b, far] {
        assert!(
            !world.client(who).cells().covers(point.sector.into(), point),
            "client {who}"
        );
    }
    assert_eq!(world.client(a).cells().history(), (true, false));
    world.client(a).command_json(r#"{"type":"build.undo"}"#);
    world.live(0.2);
    for who in [b, far] {
        assert_eq!(
            same(&world.here[a].client, &world.here[who].client, point),
            Some(slab + 3),
            "client {who}"
        );
    }
    world.client(a).command_json(r#"{"type":"build.redo"}"#);
    world.live(0.2);
    assert!(!world.client(b).cells().covers(point.sector.into(), point));
    world.client(a).command_json(r#"{"type":"build.undo"}"#);
    world.live(0.2);
    assert_eq!(
        same(&world.here[a].client, &world.here[b].client, point),
        Some(slab + 3)
    );
    // A visitor closes none.
    world.client(far).command_json(r#"{"type":"build.close"}"#);
    world.live(0.2);
    assert!(world.client(a).cells().covers(point.sector.into(), point));

    // Who walks away lets the volume go, and a link that drops takes what
    // the world kept with it.
    world.client(b).teleport(away);
    world.live(1.5);
    assert!(!world.client(b).cells().covers(point.sector.into(), point));
    world.client(a).link_closed();
    assert!(!world.client(a).cells().covers(point.sector.into(), point));
}

#[test]
fn a_volume_far_off_is_held_as_it_is_seen_from_afar() {
    let mut world = World::found();
    let a = world.enter(protocol::Level::Builder, "4-77AEYRG");
    let far = world.enter(protocol::Level::Anonymous, "4-77AEYRG");
    // Three plots along from where the other test of this module builds:
    // the module is one per process, and keeps what that one left.
    let start = world.client(a).host("build").feet().point;
    let point = SurfacePoint::new(start.sector, start.u + 192.0, start.v);
    world.client(a).teleport(point);
    let seat = Seat::Sector(point.sector);
    let along = |blocks: f64| SurfacePoint::new(point.sector, point.u + blocks, point.v);
    // A kilometre off, along the sector.
    world.client(far).teleport(along(2000.0));
    world.live(0.5);
    world
        .client(a)
        .command_json(r#"{"type":"build.platform","side":16}"#);
    world
        .client(a)
        .command_json(r#"{"type":"build.lay","base":"deck"}"#);
    world.live(1.5);

    // The visitor holds none of its cells, and draws it as it is seen from
    // afar.
    assert!(!world.client(far).cells().covers(seat, point));
    assert_eq!(world.client(far).cells().afar_over(seat, point), Some(4));
    assert!(!world.client(far).settled_frame().volumes.is_empty());

    // Walked over, it is held whole, and once it is drawn whole what was
    // drawn afar goes.
    world.client(far).teleport(point);
    world.live(1.5);
    assert_eq!(
        same(&world.here[a].client, &world.here[far].client, point),
        same(&world.here[a].client, &world.here[a].client, point)
    );
    assert_eq!(world.client(far).cells().afar_over(seat, point), None);

    // Walked off past holding distance, it is held afar again, made from
    // what was held of it, and nothing is asked of the world for it.
    world.client(far).teleport(along(1000.0));
    world.live(1.5);
    assert!(!world.client(far).cells().covers(seat, point));
    assert_eq!(world.client(far).cells().afar_over(seat, point), Some(4));

    // Three kilometres off, it is held a step further, made from the copy
    // held afar, and still drawn.
    world.client(far).teleport(along(6000.0));
    world.live(1.5);
    assert_eq!(world.client(far).cells().afar_over(seat, point), Some(16));
    assert!(!world.client(far).settled_frame().volumes.is_empty());

    // Past the last step, it is let go.
    let beyond = if point.u > 32768.0 { -19000.0 } else { 19000.0 };
    world.client(far).teleport(along(beyond));
    world.live(1.5);
    assert_eq!(world.client(far).cells().afar_over(seat, point), None);
    assert!(world.client(far).settled_frame().volumes.is_empty());
}

#[test]
fn what_is_built_over_the_earth_is_kept() {
    let mut world = World::on_the_earth();
    let (a, b) = (
        world.enter(protocol::Level::Builder, "4-77AEYRG"),
        world.enter(protocol::Level::Builder, "4-77AEYRG"),
    );
    // A coast in Brazil, the sea one plot east (crates/seat/tests/earth.json).
    let coast = SurfacePoint::new(Sector::new(0).unwrap(), 30368.0, 64288.0);
    for who in [a, b] {
        world.client(who).teleport(coast);
    }
    world.live(0.5);
    let point = world.client(a).host("build").feet().point;

    // One lays a platform online, and the world seats its volume from the
    // same ground: the other, beside it, holds the same cells.
    world
        .client(a)
        .command_json(r#"{"type":"build.platform","side":16}"#);
    world
        .client(a)
        .command_json(r#"{"type":"build.lay","base":"deck"}"#);
    world.live(0.5);
    assert_eq!(world.client(a).cells().history(), (true, false));
    let slab = same(&world.here[a].client, &world.here[b].client, point).expect("both hold it");
    assert!(slab >= 256, "{slab}");
}
