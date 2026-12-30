//! The villages of three peoples in the blocks of Conquest Reforged, built by
//! the Village tool itself on the map of `village_links_tests`: Medieval on
//! the chalk, of the sand, Japanese among the birches. With `MASSIF_CULTURES`,
//! a map of the three is saved there (`MASSIF_CULTURES_WEALTH` from -1, poor,
//! to 1, rich), which `massif-render`'s
//! `conquest_facades` draws.

use super::designer_conquest_tests::save;
use super::tests::harness_with;
use super::village_links_tests::{SEATS, build_all, land, seat};
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::settlements::{Cell, CellKind, Item};

#[test]
fn villages_of_three_peoples_in_a_mods_blocks() {
    let Some(files) = std::env::var_os("MASSIF_CONQUEST_DIR").and_then(|d| Some(massif_assets::instance::with_mod_in(std::path::Path::new(&d), "conquest").into_iter().next()?.files())) else {
        eprintln!("needs MASSIF_CONQUEST_DIR=<a Conquest Reforged instance>: skipping");
        return;
    };
    let dir = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: every test that sets it sets it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &dir) };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().settings.mod_jars = files.clone();
    h.state_mut().blocks.load(&ctx, None, files);
    let started = std::time::Instant::now();
    while h.state().blocks.is_loading() || h.state().blocks.catalogue.is_none() {
        assert!(started.elapsed().as_secs() < 180, "the blocks did not load: {:?}", h.state().blocks.error);
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let cat = h.state().blocks.catalogue.clone().unwrap();
    crate::view3d_models::read(&cat, None);
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(land(), None, 52);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        let mut s = (*app.doc.dimension().settlements).clone();
        s.villages = vec![seat(1, "Chalkford", SEATS[2], [[-50, -10], [60, -25]], 34), seat(2, "Dunmere", SEATS[1], [[-60, 35], [55, -30]], 34), seat(3, "Sakura", SEATS[3], [[-60, 20], [60, -15]], 34)];
        s.villages[1].pack = Some(crate::settlements_ui::DESERT_PACK.into());
        s.villages[2].pack = Some(crate::settlements_ui::JAPANESE_PACK.into());
        s.villages.iter_mut().for_each(|v| { v.settings.modded = Some("conquest".into()); v.settings.wealth = std::env::var("MASSIF_CULTURES_WEALTH").ok().and_then(|w| w.parse().ok()); });
        s.next_id = 4;
        crate::settlements_ui::commit(&mut app.doc, "villages", s);
    }
    h.run_steps(5);
    build_all(&mut h, Some(crate::settlements_ui::LAND), &[1, 2, 3]);
    if let Some(to) = std::env::var_os("MASSIF_CULTURES") {
        massif_format::save(&h.state_mut().doc.world.snapshot(), &std::path::Path::new(&to).join("cultures.massif")).unwrap();
    }
    let dim = h.state().doc.dimension();
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for s in &dim.structures {
        for c in s.sections.iter() {
            for b in c.blocks.iter() {
                *kinds.entry(s.palette[b.1 as usize].clone()).or_default() += 1;
            }
        }
    }
    let modded: usize = kinds.iter().filter(|k| k.0.starts_with("conquest:")).map(|k| k.1).sum();
    eprintln!("{modded} blocks of the mod of {}", kinds.values().sum::<usize>());
    for state in kinds.keys().filter(|k| k.starts_with("conquest:")) {
        assert_eq!(cat.check_state(state), Ok(()), "{state}");
    }
    for v in &dim.settlements.villages {
        let own: Vec<_> = dim.settlements.buildings.iter().filter(|b| b.village == Some(v.id)).collect();
        eprintln!("{}: {} buildings, {} of cells, {} streets", v.name, own.len(), own.iter().filter(|b| !b.cells.is_empty()).count(), v.streets.len());
        // Each house is one the Building Designer opens; no model is one.
        let houses = own.iter().filter(|b| massif_core::facade_house::style(b).is_some()).count();
        assert!(houses > 20 && own.iter().all(|b| b.cells.is_empty() == b.model.is_some()), "{}: {houses} houses of cells", v.name);
        assert!(own.iter().filter(|b| b.model.is_some()).all(|b| !b.name.contains("ouse")), "{}: a house that is a model", v.name);
        assert!(own.len() > 24 && !v.streets.is_empty(), "{}: {} buildings, {} streets", v.name, own.len(), v.streets.len());
    }
    // Places in the streets drawn by lot, to look from: nothing chosen.
    for v in &dim.settlements.villages {
        for n in 1..=3u64 {
            let p = v.streets[(n.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(v.id as u64 * 0x51_7cc1) >> 20) as usize % v.streets.len()];
            let to = v.streets.iter().min_by_key(|q| (((q[0] - p[0]).pow(2) + (q[1] - p[1]).pow(2) - 324).abs(), **q)).unwrap();
            eprintln!("{} by lot {n}: {},1.8,{},{},5,{},66", v.name, p[0], p[1], to[0], to[1]);
        }
    }
    // Every house of the three opens in the Building Designer. Applied as it
    // is, nothing changes; a storey more, a cell less, and its village's
    // rules draw it again, of the mod's blocks alone.
    let s = dim.settlements.clone();
    h.set_size(egui::vec2(1920.0, 1080.0));
    for (v, name) in [(1, "medieval"), (2, "desert"), (3, "japanese")] {
        let house = s.buildings.iter().filter(|b| b.village == Some(v) && !b.cells.is_empty() && b.params.contains_key("facade rule")).max_by_key(|b| (b.params["facade rule"] as u32 & 32 == 0, b.cells.len().min(9))).unwrap().clone();
        let stands = |h: &Harness<'_, MassifApp>| {
            let st = h.state().doc.dimension().structures.iter().find(|s| s.owner == Some(Item::Building(house.id))).expect("its blocks").clone();
            let mut all: Vec<([i32; 3], String)> = st.sections.iter().flat_map(|c| c.blocks.iter().map(|b| (c.block(b.0), st.palette[b.1 as usize].clone())).collect::<Vec<_>>()).collect();
            all.sort();
            all
        };
        let before = stands(&h);
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(crate::settlements_ui::Designer::new(house.clone()))));
        h.run_steps(8);
        save(&mut h, &format!("{name}-open"));
        h.get_by_label("Apply to the building").click();
        h.run_steps(4);
        assert!(stands(&h) == before, "{name}: applied unchanged, the same blocks");
        let mut more = house.clone();
        for c in &house.cells {
            let over = [c.at[0], c.at[1] + 1, c.at[2]];
            if c.kind == CellKind::Room && !house.cells.iter().any(|o| o.at == over) {
                more.cells.push(Cell { at: over, kind: CellKind::Room });
            }
        }
        let mut less = house.clone();
        let back = house.cells.iter().map(|c| [c.at[2], c.at[0]]).max().unwrap();
        less.cells.retain(|c| [c.at[2], c.at[0]] != back);
        for (what, b) in [("a storey more", more), ("a cell less", less)] {
            for (_, state) in b.blocks() {
                assert!(cat.block(state.split('[').next().unwrap()).is_some() && cat.check_state(&state).is_ok(), "{name}, {what}: {state}");
            }
            h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(crate::settlements_ui::Designer::new(b))));
            h.run_steps(8);
            save(&mut h, &format!("{name}-{}", what.replace(' ', "-")));
        }
        h.state_mut().dialog = None;
        h.run_steps(2);
    }
}
