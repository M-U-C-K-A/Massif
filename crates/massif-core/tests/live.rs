//! Working on one map together (`massif_core::live`), as the app does it:
//! see `live_harness`.

mod live_harness;

use live_harness::*;
use massif_core::live::{DropReason, Session};

/// Two and three people change everything a map holds at once, take back
/// their steps and do them again, with messages that come late: once all is
/// read, every copy is the same.
#[test]
fn copies_edited_at_once_end_the_same() {
    let runs = std::env::var("MASSIF_LIVE_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
    for seed in 0..runs {
        let people = 2 + (seed as usize % 2);
        let mut room = Room::new(small_map(), people);
        for round in 0..3 {
            at_random(&mut room, seed * 100 + round, 40);
            if let Err(e) = room.same() {
                panic!("seed {seed}, round {round}, {people} people: {e}");
            }
        }
        // Someone who comes now has the same map.
        room.joins(9);
        room.same().unwrap_or_else(|e| panic!("seed {seed}: who joins late: {e}"));
        at_random(&mut room, seed * 100 + 50, 20);
        room.same().unwrap_or_else(|e| panic!("seed {seed}: after who joined late: {e}"));
    }
}

/// Three people, a long while without a pause in which all is read.
#[test]
fn a_long_session_ends_the_same() {
    let runs = std::env::var("MASSIF_LIVE_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(16);
    for seed in 0..runs {
        let mut room = Room::new(small_map(), 3);
        at_random(&mut room, 7000 + seed, 150);
        room.same().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
}

/// One person working alone in a session takes back every step, of every
/// kind, to the map as it was (but for the entries of lists that stay, with
/// nothing using them), and does them all again.
#[test]
fn every_kind_of_step_is_taken_back_and_done_again() {
    for kind in 0..KINDS {
        let mut room = Room::new(small_map(), 2);
        for seed in 0..4 {
            let mut d = Draw(1000 + seed);
            step(&mut room.0[1], &mut d, kind, seed as usize);
            room.quiet();
        }
        // The lists as they are now, the rest as it will be again.
        let mut worlds = vec![room.0[0].world.snapshot()];
        while room.0[1].session.can_undo() {
            room.undo(1, false);
            room.quiet();
            room.same().unwrap_or_else(|e| panic!("kind {kind}: {e}"));
            worlds.push(room.0[0].world.snapshot());
        }
        assert!(room.0[1].notes.is_empty(), "kind {kind}: {:?}", room.0[1].notes);
        let mut first = small_map();
        let now = &mut room.0[0].world;
        first.registry = now.registry.clone();
        for (a, b) in first.dims.iter_mut().zip(&now.dims) {
            a.caves = b.caves.clone();
            assert!(b.caves.defs().iter().all(|c| c.removed), "kind {kind}: caves taken back are marked removed");
        }
        assert_eq!(differ(&first, now), None, "kind {kind}: taken back");
        worlds.pop();
        while room.0[1].session.can_redo() {
            room.undo(1, true);
            room.quiet();
            let was = worlds.pop().expect("as many steps again");
            assert_eq!(differ(&was, &room.0[0].world), None, "kind {kind}: done again");
        }
        assert!(worlds.is_empty(), "kind {kind}");
    }
}

/// Undo takes back one's own part of a tile and leaves another's; a village
/// another has built in since is not taken from them.
#[test]
fn undo_leaves_what_others_did() {
    let mut room = Room::new(small_map(), 3);
    let at = massif_core::TilePos::new(1, 1);
    let paint = |room: &mut Room, i: usize, from: usize, h: f32| {
        let p = &mut room.0[i];
        p.history.begin("raise", 0);
        let mut ground = p.history.edit(&mut p.world, 0);
        let t = ground.tile_mut(at).unwrap();
        (0..8 * 128).for_each(|k| t.top.set(from * 128 + k, h));
        p.history.commit();
        room.quiet();
    };
    let height = |room: &Room, z: usize| room.0[0].world.dims[0].ground().view(at).unwrap().top.get(z * 128);
    let before = height(&room, 0);
    paint(&mut room, 1, 0, 90.0);
    paint(&mut room, 2, 4, 100.0);
    room.undo(1, false);
    room.quiet();
    room.same().unwrap();
    assert_eq!((height(&room, 0), height(&room, 4), height(&room, 11)), (before, 100.0, 100.0), "one's own rows are back, the others' stay");
    assert!(room.0[1].notes.iter().any(|n| n.why == DropReason::Changed), "and it is said");

    // A village, then a house in it by someone else.
    let settle = |room: &mut Room, i: usize, f: &dyn Fn(&mut massif_core::settlements::Settlements)| {
        let p = &mut room.0[i];
        p.history.begin("village", 0);
        let mut s = (*p.world.dims[0].settlements).clone();
        f(&mut s);
        p.history.edit(&mut p.world, 0).set_settlements(s);
        p.history.commit();
        room.quiet();
    };
    let house = |s: &mut massif_core::settlements::Settlements, x: i32| {
        use massif_core::settlements::*;
        let id = s.take_id();
        let mut b = Building::new(id, [x, 65, 10], BuildingSource::Architecture { pack: "preview".into(), style: "House".into() });
        b.cells = vec![Cell { at: [0; 3], kind: CellKind::Room }];
        b.village = s.villages.first().map(|v| v.id);
        s.buildings.push(b);
    };
    settle(&mut room, 1, &|s| {
        let id = s.take_id();
        s.villages.push(serde_json::from_value(serde_json::json!({"id": id, "name": "Riverside", "outline": [[0, 0], [60, 0], [60, 60]]})).unwrap());
    });
    settle(&mut room, 1, &|s| house(s, 5));
    settle(&mut room, 2, &|s| house(s, 30));
    let count = |room: &Room| { let s = &room.0[0].world.dims[0].settlements; (s.villages.len(), s.buildings.len(), room.0[0].world.dims[0].structures.len()) };
    assert_eq!(count(&room), (1, 2, 2));
    room.undo(1, false);
    room.quiet();
    assert_eq!(count(&room), (1, 1, 1), "one's own house goes");
    room.undo(1, false);
    room.quiet();
    room.same().unwrap();
    assert_eq!(count(&room), (1, 1, 1), "the village stays: another's house stands in it");
    // The numbers each gave are apart.
    let ids: Vec<u32> = room.0[0].world.dims[0].settlements.buildings.iter().map(|b| b.id >> 16).collect();
    assert_eq!(ids, vec![3]);
}

/// A river is an object of everyone's map: another can take it away, with
/// the land put back as it was before it; its author's undo takes it off
/// where nobody changed it since, and leaves it whole when another dug it
/// anew. Numbers given by two people are apart.
#[test]
fn a_river_is_everyones() {
    use massif_core::hydro::tool;
    let mut room = Room::new(small_map(), 3);
    let start = room.0[0].world.snapshot();
    let edit = |room: &mut Room, i: usize, f: &mut dyn FnMut(&mut massif_core::history::Edit)| {
        let p = &mut room.0[i];
        p.history.begin("River", 0);
        f(&mut p.history.edit(&mut p.world, 0));
        p.history.commit();
    };
    let soils = [None, Some(2), Some(2), Some(1), Some(2), Some(1)];
    let rivers = |room: &Room, i: usize| room.0[i].world.dims[0].rivers.iter().map(|r| r.id).collect::<Vec<_>>();
    // Two at once, apart.
    edit(&mut room, 1, &mut |e| assert!(dig(e, (20.0, 60.0), 90, 6.0, soils, 1).is_some()));
    edit(&mut room, 2, &mut |e| assert!(dig(e, (20.0, 300.0), 90, 6.0, soils, 1).is_some()));
    room.quiet();
    room.same().unwrap();
    let ids = rivers(&room, 0);
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0] >> 16, ids[1] >> 16, "{ids:?}");
    // The first is taken away by the host, the second by its author's undo.
    let theirs = room.0[1].world.dims[0].rivers.iter().find(|r| r.points[0].1 < 100.0).unwrap().id;
    edit(&mut room, 0, &mut |e| assert!(tool::remove(e, theirs)));
    room.quiet();
    room.undo(2, false);
    room.quiet();
    room.same().unwrap();
    assert_eq!(differ(&start, &room.0[1].world), None, "the land as it was before both");
    // The author's undo of a river that is gone does nothing, and says so.
    room.undo(1, false);
    room.quiet();
    room.same().unwrap();
    assert_eq!(differ(&start, &room.0[1].world), None);
    assert!(room.0[1].notes.iter().any(|n| n.why == DropReason::Changed));
    // Dug anew by another: it stays when its first author undoes.
    edit(&mut room, 1, &mut |e| assert!(dig(e, (20.0, 60.0), 90, 6.0, soils, 1).is_some()));
    room.quiet();
    let first = rivers(&room, 2)[0];
    edit(&mut room, 2, &mut |e| assert!(tool::remove(e, first) && dig(e, (20.0, 60.0), 90, 8.0, soils, 1).is_some()));
    room.quiet();
    let there = room.0[0].world.snapshot();
    room.undo(1, false);
    room.quiet();
    room.same().unwrap();
    assert_eq!(differ(&there, &room.0[0].world), None);
    // And the second author's undo gives the first river back.
    room.undo(2, false);
    room.quiet();
    room.same().unwrap();
    assert_eq!(rivers(&room, 0), [first]);
    edit(&mut room, 0, &mut |e| assert!(tool::remove(e, first)));
    room.quiet();
    room.same().unwrap();
    assert_eq!(differ(&start, &room.0[2].world), None);
}

/// Who only looks on changes nothing, on their own copy either.
#[test]
fn a_viewer_changes_nothing() {
    let mut room = Room::new(small_map(), 2);
    room.0[1].session.set_viewer(true);
    for kind in 0..KINDS {
        step(&mut room.0[1], &mut Draw(kind as u64), kind, kind);
        room.look(1);
    }
    room.quiet();
    room.same().unwrap();
    assert_eq!(differ(&small_map(), &room.0[1].world), None);
    assert!(room.0[1].notes.iter().all(|n| n.why == DropReason::NotYours) && !room.0[1].notes.is_empty());
}

/// Once the session is left, numbers are given as ever, and one's own paths
/// are still in one's own map alone.
#[test]
fn leaving_gives_the_map_back() {
    let mut room = Room::new(small_map(), 2);
    step(&mut room.0[1], &mut Draw(3), 8, 1);
    room.quiet();
    let recipe = |room: &Room, i: usize| room.0[i].world.dims[0].structures[0].recipe.clone().unwrap();
    assert!(recipe(&room, 1).contains("/home/me/1/hut.schem"));
    assert_eq!(recipe(&room, 0), r#"{"Schematic":{"file":"hut.schem"}}"#);
    let mut map = small_map();
    let alone = map.dims[0].next_structure_id();
    let s = Session::host(&mut map).unwrap();
    assert_ne!(map.dims[0].next_structure_id(), alone);
    s.leave(&mut map);
    assert_eq!(map.dims[0].next_structure_id(), alone);
}

/// What working together costs on a map of 16,384 × 16,384 blocks: a frame
/// with nothing new, a stroke of one's own, a stroke of another's.
#[test]
#[ignore]
fn costs() {
    use massif_core::{Tile, TilePos};
    use std::time::Instant;
    let mut w = small_map();
    for z in 0..128 {
        for x in 0..128 {
            let mut t = Tile::ground(64.0, (x + z) as u16 % 5, 62);
            (0..128 * 128).for_each(|i| t.top.set(i, 60.0 + ((i % 128) as f32 * 0.07 + x as f32).sin() * 20.0 + ((i / 128) as f32 * 0.05 + z as f32).cos() * 9.0));
            t.compact();
            w.dims[0].ground_mut().insert(TilePos::new(x, z), t);
        }
        w.dims[0].ground_mut().trim(256);
    }
    let best = |f: &mut dyn FnMut()| (0..20).map(|_| { let t = Instant::now(); f(); t.elapsed() }).min().unwrap();
    let t = Instant::now();
    let mut room = Room::new(w, 2);
    println!("cost: hosted and joined, {:?}", t.elapsed());
    let t = Instant::now();
    let (welcome, parts) = room.0[0].session.welcome(7, false).unwrap();
    let bytes: usize = welcome.len() + parts.map(|p| p.len()).sum::<usize>();
    println!("cost: the map told to who joins, {:?}, {bytes} bytes", t.elapsed());
    let p = &mut room.0[0];
    println!("cost: a glance with nothing new, {:?}", best(&mut || assert!(p.session.is_quiet(&p.world))));
    println!("cost: a look with nothing new, {:?}", best(&mut || assert!(p.session.collect(&mut p.world).send.is_empty())));
    let other = p.world.snapshot();
    println!("cost: every tile compared, as before, {:?}", best(&mut || {
        let (a, b) = (p.world.dims[0].ground(), other.dims[0].ground());
        assert!(a.positions().all(|q| a.cached_blob(q).zip(b.cached_blob(q)).is_some_and(|(x, y)| std::sync::Arc::ptr_eq(&x, &y))));
    }));
    let (mut mine, mut theirs, mut size) = (Vec::new(), Vec::new(), 0);
    for k in 0..20 {
        let p = &mut room.0[1];
        p.history.begin("raise", 0);
        {
            // A brush of 200 blocks across, on four tiles.
            let mut e = p.history.edit(&mut p.world, 0);
            for (tx, tz) in [(50, 50), (51, 50), (50, 51), (51, 51)] {
                let t = e.tile_mut(TilePos::new(tx, tz)).unwrap();
                for i in 0..128 * 128 {
                    let (x, z) = ((tx * 128 + i as i32 % 128 - 6528) as f32, (tz * 128 + i as i32 / 128 - 6528) as f32);
                    if x * x + z * z < 1.0e4 {
                        t.top.set(i, 70.0 + k as f32 + x * 0.1);
                    }
                }
            }
        }
        p.history.commit();
        let t = Instant::now();
        let out = p.session.collect(&mut p.world);
        mine.push(t.elapsed());
        size = out.send.iter().map(|m| m.bytes.len()).sum();
        for m in out.send {
            let h = &mut room.0[0];
            let t = Instant::now();
            h.session.receive(&mut h.world, 1, &m.bytes).unwrap();
            theirs.push(t.elapsed());
            let p = &mut room.0[1];
            p.session.confirmed(&mut p.world, m.seq).unwrap();
        }
    }
    println!("cost: a stroke of 200 blocks of one's own, {:?}, {size} bytes", mine.iter().min().unwrap());
    println!("cost: the same, another's, {:?}", theirs.iter().min().unwrap());
}
