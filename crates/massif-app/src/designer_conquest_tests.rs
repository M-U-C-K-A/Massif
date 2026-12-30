//! The Building Designer on a house of a village built of Conquest
//! Reforged's blocks (MASSIF_CONQUEST_DIR, its instance; nothing without
//! it): it opens as cells, is built again the same, and takes a storey, a
//! wing and another style. With MASSIF_SNAPSHOT_DIR, the window at each step
//! (`conquest-designer-*`), and the house before and after as scenes for
//! `massif-render`'s `conquest_facades` test to draw.

use super::tests::harness_with;
use super::village_links_tests::{build_all, seat};
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::facade_house;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::settlements::{Building, CellKind, Item};

fn dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("MASSIF_SNAPSHOT_DIR")?).join("conquest-designer");
    std::fs::create_dir_all(&dir).unwrap();
    Some(dir)
}

pub(super) fn save(h: &mut Harness<'_, MassifApp>, name: &str) {
    if let Some(dir) = dir() {
        h.run_steps(4);
        h.render().unwrap().save(dir.join(format!("conquest-designer-{name}.png"))).unwrap();
    }
}

/// The house on a paved square, as `facade::Scene::write` has it.
fn scene(b: &Building, name: &str) {
    let Some(dir) = dir() else { return };
    let mut s = massif_core::facade::Scene::default();
    for x in 0..64 {
        for z in 0..64 {
            for y in 0..8 {
                s.blocks.insert([x, y, z], if y == 7 { "conquest:dirty_dark_gray_limestone_cobbles" } else { "minecraft:stone" }.to_owned());
            }
        }
    }
    let (lo, _) = b.cell_bounds();
    let [cw, _, cd] = b.cell;
    for ([x, y, z], state) in b.blocks() {
        s.blocks.insert([28 + x + lo[0] * (cw - 1), 8 + y, 28 + z + lo[2] * (cd - 1)], state);
    }
    s.views.push(("house".into(), [18.5, 13.0, 13.5], [33.0, 13.0, 31.0], 52.0));
    std::fs::write(dir.join(format!("{name}.txt")), s.write()).unwrap();
}

#[test]
fn a_conquest_house_goes_through_the_designer() {
    let Some(files) = std::env::var_os("MASSIF_CONQUEST_DIR").and_then(|d| Some(massif_assets::instance::with_mod_in(std::path::Path::new(&d), "conquest").into_iter().next()?.files())) else {
        eprintln!("needs MASSIF_CONQUEST_DIR=<a Conquest Reforged instance>: skipping");
        return;
    };
    let packs = std::env::temp_dir().join(format!("massif-builtin-packs-{}", std::process::id()));
    // SAFETY: every test that sets it sets it to this same value.
    unsafe { std::env::set_var("MASSIF_BUILTIN_PACKS_DIR", &packs) };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1920.0, 1080.0));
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
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Plains, relief: 120.0, seed: 1, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        let mut s = (*app.doc.dimension().settlements).clone();
        let mut v = seat(1, "Stonebridge", [230, 245], [[-70, 20], [75, 30]], 24);
        v.settings.modded = Some("conquest".into());
        s.villages = vec![v];
        s.next_id = 2;
        crate::settlements_ui::commit(&mut app.doc, "villages", s);
    }
    h.run_steps(3);
    build_all(&mut h, None, &[1]);
    let s = h.state().doc.dimension().settlements.clone();
    let house = s.buildings.iter().filter(|b| facade_house::style(b) == Some(1)).max_by_key(|b| b.cells.len()).expect("a house of cells drawn by the facades' rules").clone();
    eprintln!("{} houses of cells of {} buildings", s.buildings.iter().filter(|b| facade_house::style(b).is_some()).count(), s.buildings.len());
    let stands = |h: &Harness<'_, MassifApp>| {
        let dim = h.state().doc.dimension();
        let st = dim.structures.iter().find(|s| s.owner == Some(Item::Building(house.id))).expect("its blocks");
        let mut all: Vec<([i32; 3], String)> = st.sections.iter().flat_map(|c| c.blocks.iter().map(|b| (c.block(b.0), st.palette[b.1 as usize].clone()))).collect();
        all.sort();
        all
    };
    let before = stands(&h);
    // Opened and applied with nothing changed: the same blocks.
    let open = |h: &mut Harness<'_, MassifApp>, b: &Building| {
        h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(crate::settlements_ui::Designer::new(b.clone()))));
        h.run_steps(5);
    };
    open(&mut h, &house);
    save(&mut h, "1-open");
    scene(&house, "before");
    assert!(h.query_by_label("Conquest").is_some() && h.query_by_label("Japanese").is_some(), "the rows of the blocks and the style");
    h.get_by_label("Apply to the building").click();
    h.run_steps(4);
    assert!(stands(&h) == before, "built again from its cells, the same");
    // A storey over its first room, a wing behind: both in the view.
    let now = h.state().doc.dimension().settlements.building(house.id).unwrap().clone();
    open(&mut h, &now);
    let top = now.cells.iter().filter(|c| c.kind == CellKind::Room).map(|c| c.at).max_by_key(|a| (a[1], -a[0], -a[2])).unwrap();
    let back = now.cells.iter().filter(|c| c.at[1] == 0).map(|c| c.at).max_by_key(|a| (a[2], a[0])).unwrap();
    let d = h.state_mut().designer_for_tests().unwrap();
    d.building.cells.push(massif_core::settlements::Cell { at: [top[0], top[1] + 1, top[2]], kind: CellKind::Room });
    save(&mut h, "2-storey");
    scene(&h.state_mut().designer_for_tests().unwrap().building.clone(), "after");
    let d = h.state_mut().designer_for_tests().unwrap();
    d.building.cells.push(massif_core::settlements::Cell { at: [back[0], 0, back[2] + 1], kind: CellKind::Room });
    d.building.cells.push(massif_core::settlements::Cell { at: [back[0] + 1, 0, back[2]], kind: CellKind::Arch });
    save(&mut h, "3-wing");
    // In the Japanese style, then in the game's blocks, by the panel.
    h.get_by_label("Japanese").click();
    h.run_steps(4);
    let b = h.state_mut().designer_for_tests().unwrap().building.clone();
    assert_eq!(facade_house::style(&b), Some(2));
    save(&mut h, "4-japanese");
    scene(&b, "japanese");
    for (_, state) in b.blocks() {
        assert!(cat.block(state.split('[').next().unwrap()).is_some() && cat.check_state(&state).is_ok(), "{state}");
    }
    h.get_by_label("Minecraft").click();
    h.run_steps(4);
    let b = h.state_mut().designer_for_tests().unwrap().building.clone();
    assert!(facade_house::style(&b).is_none() && b.blocks().iter().all(|(_, s)| s.starts_with("minecraft:")));
    save(&mut h, "5-minecraft");
    // Without the mod's files, a house of the game is offered no other
    // blocks.
    h.state_mut().blocks.catalogue = None;
    h.run_steps(3);
    assert!(h.query_by_label("Conquest").is_none());
}
