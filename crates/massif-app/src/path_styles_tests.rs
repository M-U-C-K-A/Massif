//! The user's own styles of path: made, changed, undone, kept with the map
//! and in the library, sent as a file; and, with MASSIF_SNAPSHOT_DIR,
//! pictures of the settings and of a path in one.

use super::path_shots::{ROUTE, key, laid, land, settle, site, textured};
use super::tests::harness_with;
use super::view3d_structure_shots::shot_over;
use super::*;
use crate::path_draft::{RoadDraft, RoadSettings, build};
use crate::path_styles as own;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use massif_core::objects::ObjectDef;
use massif_core::path::Style;
use massif_core::path::style::{self, Border, Lamp, Mix, Prop, PropKind};

fn app() -> Harness<'static, MassifApp> {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let app = h.state_mut();
    app.tools.select(Tool::Road);
    app.tools.road = RoadSettings::default();
    // Room for the tool's settings.
    let mut areas = Vec::new();
    app.layout.current().root.areas(&mut areas);
    for (id, _) in areas.iter().filter(|a| a.1 == crate::layout::EditorKind::BrushSettings) {
        app.layout.current_mut().root.remove(*id);
    }
    h.run_steps(6);
    h
}

fn styles(h: &Harness<'_, MassifApp>) -> Vec<String> {
    h.state().doc.world.meta.path_styles.iter().map(|s| s.name.clone()).collect()
}

fn mixed(of: &[(&str, u16)]) -> Mix {
    of.iter().map(|b| (b.0.to_owned(), b.1)).collect()
}

/// Click what is named `label`; what there is instead, if nothing is.
fn click(h: &mut Harness<'_, MassifApp>, label: &str) {
    let all: Vec<String> = h.query_all_by_label_contains("").filter_map(|n| n.accesskit_node().label()).collect();
    assert_eq!(all.iter().filter(|l| *l == label).count(), 1, "{label:?} among {all:?}");
    h.get_by_label(label).click();
}

/// A change made to the style in hand as the settings make it.
fn change(h: &mut Harness<'_, MassifApp>, f: impl FnOnce(&mut Style)) {
    let app = h.state_mut();
    let id = app.tools.road.style.clone();
    let mut s = app.doc.world.meta.path_styles.iter().find(|s| s.id == id).expect("in the map").clone();
    f(&mut s);
    own::hold(&mut app.tools, s);
    h.run_steps(2);
}

/// Duplicated by its button, changed, renamed, reset and deleted: each a
/// step to undo; the styles Massif comes with never change.
#[test]
fn a_style_is_duplicated_changed_and_undone() {
    let mut h = app();
    let shipped: Vec<Style> = massif_core::path::styles().to_vec();
    h.get_by_label_contains("Duplicate to edit").click();
    h.run_steps(4);
    assert_eq!(styles(&h), ["Country 2"]);
    let id = h.state().tools.road.style.clone();
    assert!(id.starts_with("own-"));
    // The copy is laid as what it was made from.
    let spec = h.state().tools.road.path_spec(None).unwrap();
    let from = RoadSettings::default().path_spec(None).unwrap();
    assert_eq!((spec.style.surface.iter().map(|b| &b.0).collect::<Vec<_>>(), spec.width), (from.style.surface.iter().map(|b| &b.0).collect(), from.width));
    // While the pointer is down, the path follows and nothing is written.
    h.event(egui::Event::PointerMoved(egui::pos2(800.0, 890.0)));
    h.event(egui::Event::PointerButton { pos: egui::pos2(800.0, 890.0), button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
    h.step();
    let steps = h.state().doc.history.last_id();
    change(&mut h, |s| s.wear = Some(0.6));
    change(&mut h, |s| s.wear = Some(0.8));
    assert_eq!(h.state().tools.road.path_style().unwrap().wear, Some(0.8));
    assert_eq!(h.state().doc.history.last_id(), steps);
    h.event(egui::Event::PointerButton { pos: egui::pos2(800.0, 890.0), button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
    h.run_steps(3);
    assert_eq!(h.state().doc.world.meta.path_styles[0].wear, Some(0.8));
    assert_eq!(h.state_mut().doc.undo().as_deref(), Some("Change path style"));
    h.run_steps(2);
    assert_eq!(h.state().tools.road.path_style().unwrap().wear, None, "one step for the whole gesture");
    h.state_mut().doc.redo();
    h.run_steps(2);
    // Renamed: a name another has gets a number.
    {
        let app = h.state_mut();
        own::rename(&mut app.tools, &mut app.doc, "Mill lane");
        own::duplicate(&mut app.tools, &mut app.doc);
        own::rename(&mut app.tools, &mut app.doc, "mill LANE");
    }
    assert_eq!(styles(&h), ["Mill lane", "mill LANE 2"]);
    // Reset: Country's own again, under its name; then deleted and back.
    {
        let app = h.state_mut();
        own::reset(&mut app.tools, &mut app.doc);
        let s = app.tools.road.path_style().unwrap();
        assert_eq!((s.wear, s.name.as_str(), &s.surface), (None, "mill LANE 2", &style::style("country").unwrap().surface));
        own::delete(&mut app.tools, &mut app.doc);
        assert_eq!(app.tools.road.style, "country");
    }
    assert_eq!(styles(&h), ["Mill lane"]);
    assert_eq!(h.state_mut().doc.undo().as_deref(), Some("Delete path style"));
    assert_eq!(styles(&h), ["Mill lane", "mill LANE 2"]);
    while h.state_mut().doc.undo().is_some() {}
    h.run_steps(3);
    assert!(styles(&h).is_empty() && h.state().doc.world.meta.path_styles.is_empty());
    assert_eq!(massif_core::path::styles(), shipped);
}

/// A path built stays as it is whatever becomes of its style; the one being
/// laid out follows.
#[test]
fn a_path_built_keeps_its_blocks_when_its_style_changes() {
    let mut h = app();
    let (ox, oz) = site(&land(), &[(0.0, -20.0), (60.0, 20.0)]);
    let lay = |h: &mut Harness<'_, MassifApp>, z: f32| {
        let app = h.state_mut();
        app.tools.road_draft = Some(RoadDraft::of([(ox, oz + z), (ox + 60.0, oz + z)]));
        build(&mut app.doc, &mut app.tools).expect("built");
    };
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(land(), None, 78);
        own::duplicate(&mut app.tools, &mut app.doc);
    }
    change(&mut h, |s| s.surface = mixed(&[("minecraft:bricks", 1)]));
    lay(&mut h, -20.0);
    let built = laid(&h.state().doc.world);
    assert!(built[0].contains("minecraft:bricks"));
    change(&mut h, |s| s.surface = mixed(&[("minecraft:prismarine", 1)]));
    assert_eq!(laid(&h.state().doc.world), built);
    lay(&mut h, 20.0);
    let two = laid(&h.state().doc.world);
    assert_eq!(two[0], built[0]);
    let names = |k: usize| h.state().doc.world.dims[0].structures[k].palette.clone();
    assert!(two[1].contains("minecraft:prismarine") && !two[1].contains("minecraft:bricks"), "{:?}, then {:?}", names(0), names(1));
    let app = h.state_mut();
    own::delete(&mut app.tools, &mut app.doc);
    assert_eq!(laid(&app.doc.world), two);
}

/// Kept with the map in its file, and none in a map that has none; from map
/// to map in the library, which building with one brings into the map in the
/// same step.
#[test]
fn styles_are_kept_with_the_map_and_in_the_library() {
    let mut h = app();
    let dir = std::env::temp_dir().join(format!("massif-path-styles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("map.massif");
    let bare = serde_json::to_string(&h.state().doc.world.meta).unwrap();
    assert!(!bare.contains("path_styles"), "a map without any is written as before");
    {
        let app = h.state_mut();
        own::duplicate(&mut app.tools, &mut app.doc);
        own::rename(&mut app.tools, &mut app.doc, "Mill lane");
        own::save_to_library(&mut app.tools);
        massif_format::save(&app.doc.world, &file).unwrap();
    }
    let kept = h.state().doc.world.meta.path_styles.clone();
    let back = massif_format::load(&file).unwrap();
    assert_eq!(back.meta.path_styles, kept);
    std::fs::remove_dir_all(&dir).unwrap();
    // The library is in the settings, as they are saved.
    let saved = serde_json::to_string(&h.state().tools).unwrap();
    let tools: ToolState = serde_json::from_str(&saved).unwrap();
    assert_eq!(tools.path_library, kept);
    assert!(serde_json::from_str::<ToolState>("{}").unwrap().path_library.is_empty());
    // Another map: the style is there to pick, and comes with the path.
    let app = h.state_mut();
    app.doc = crate::doc::Document::new(land(), None, 77);
    own::pick(&mut app.tools, &app.doc, &kept[0].id);
    assert_eq!(app.tools.road.path_style().unwrap().name, "Mill lane");
    app.tools.road_draft = Some(RoadDraft::of([(-40.0, 0.0), (40.0, 0.0)]));
    build(&mut app.doc, &mut app.tools).expect("built");
    assert_eq!(app.doc.world.meta.path_styles, kept);
    assert_eq!(app.doc.undo().as_deref(), Some("Path"));
    assert!(app.doc.world.meta.path_styles.is_empty() && !app.doc.history.can_undo());
}

/// A file taken in: the same style twice is one style, another of its number
/// or its name is one of its own, and none takes the place of Massif's.
#[test]
fn a_style_read_from_a_file_is_one_of_the_map() {
    let mut h = app();
    let app = h.state_mut();
    own::duplicate(&mut app.tools, &mut app.doc);
    own::rename(&mut app.tools, &mut app.doc, "Mill lane");
    let mine = app.doc.world.meta.path_styles[0].clone();
    let sent = style::read(&style::write(&mine)).unwrap();
    assert_eq!(sent, mine);
    own::take_in(&mut app.tools, &mut app.doc, sent.clone());
    assert_eq!(app.doc.world.meta.path_styles.len(), 1);
    own::take_in(&mut app.tools, &mut app.doc, Style { wear: Some(0.9), ..sent });
    let all = &app.doc.world.meta.path_styles;
    assert_eq!((all.len(), &all[0], all[1].name.as_str()), (2, &mine, "Mill lane 2"));
    assert_ne!(all[1].id, mine.id);
    own::take_in(&mut app.tools, &mut app.doc, Style { id: "country".into(), name: "Country".into(), ..Style::default() });
    assert_eq!(app.doc.world.meta.path_styles[2].name, "Country 2");
    assert!(style::style(&app.tools.road.style).is_none());
}

/// A block of a mod that is not there is shown, named as missing, and laid
/// as it is written.
#[test]
fn a_missing_mod_s_block_is_shown_and_kept() {
    let mut h = app();
    {
        let app = h.state_mut();
        own::duplicate(&mut app.tools, &mut app.doc);
    }
    change(&mut h, |s| {
        s.surface = mixed(&[("minecraft:no_such_block", 1), ("gonemod:old_lane[layers=3]", 1)]);
        s.props = vec![Prop { kind: PropKind::Fence, of: vec!["gonemod:rail".into()], weight: 1, ..Prop::default() }];
        s.lamp = Some(Lamp { light: "gonemod:lamp".into(), ..Lamp::default() });
    });
    h.run_steps(4);
    assert!(h.query_by_label("No Such Block, missing").is_some());
    // (Without the game's files, no one can say what a mod has.)
    assert!(h.query_by_label("Old Lane").is_some());
    let app = h.state_mut();
    app.tools.road.lights = 1.0;
    app.tools.road_draft = Some(RoadDraft::of([(-40.0, 0.0), (40.0, 0.0)]));
    build(&mut app.doc, &mut app.tools).expect("built");
    let laid = laid(&app.doc.world).concat();
    assert!(laid.contains("gonemod:old_lane[layers=3]") && laid.contains("gonemod:lamp"));
}

/// Object files too large to stand beside a path are refused, small ones
/// taken with their colours.
#[test]
fn an_object_beside_a_path_is_small() {
    let cube = |n: u16| ObjectDef::new("Cube", [n; 3], vec!["minecraft:air".into(), "minecraft:stone".into()], vec![1; (n as usize).pow(3)]);
    assert!(own::object_thing(cube(17), 1, None).unwrap_err().contains("17"));
    let p = own::object_thing(cube(4), 3, None).unwrap();
    let o = p.object.unwrap();
    assert_eq!((p.kind, p.weight, o.colors.len()), (PropKind::Object, 3, o.palette.len()));
}

/// Every section of the settings, of every style duplicated, in both
/// themes' narrowest panel or not: nothing panics.
#[test]
fn every_style_opens_in_the_settings() {
    let mut h = app();
    h.set_size(egui::vec2(1600.0, 3200.0));
    h.run_steps(4);
    h.get_by_label_contains("Duplicate to edit").click();
    h.run_steps(4);
    click(&mut h, "Wear, plants, lamps, steps, bridge");
    h.run_steps(30);
    assert!(h.query_by_label("Steps, where it climbs").is_some());
    for s in massif_core::path::styles() {
        let app = h.state_mut();
        own::pick(&mut app.tools, &app.doc, &s.id);
        own::duplicate(&mut app.tools, &mut app.doc);
        h.run_steps(3);
    }
    // One with nothing in it, and one laid each way.
    use massif_core::path::style::Pattern;
    for pattern in [Pattern::Patches, Pattern::Set, Pattern::Boards, Pattern::Tiles, Pattern::Stepping] {
        change(&mut h, |s| *s = Style { id: s.id.clone(), name: s.name.clone(), pattern, ..Style::default() });
        assert!(h.query_by_label("A stretch of the path, from above").is_some());
    }
}

/// A market stall of the user's own: a counter under a striped roof.
fn stall() -> ObjectDef {
    let palette = ["minecraft:air", "minecraft:spruce_fence", "minecraft:barrel[facing=up,open=false]", "minecraft:red_wool", "minecraft:white_wool", "minecraft:hay_block[axis=y]", "minecraft:pumpkin", "minecraft:spruce_planks"].map(String::from).to_vec();
    let (w, h, d) = (5usize, 4usize, 3usize);
    let mut blocks = vec![0u16; w * h * d];
    let mut put = |x: usize, y: usize, z: usize, k: u16| blocks[x + z * w + y * w * d] = k;
    for (x, z) in [(0, 0), (4, 0), (0, 2), (4, 2)] {
        put(x, 0, z, 1);
        put(x, 1, z, 1);
        put(x, 2, z, 1);
    }
    for x in 1..4 {
        put(x, 0, 2, 7);
    }
    for (x, y, z, k) in [(1, 0, 0, 2), (2, 0, 0, 5), (3, 0, 0, 2), (2, 1, 2, 6)] {
        put(x, y, z, k);
    }
    for z in 0..d {
        for x in 0..w {
            put(x, 3, z, 3 + (x % 2) as u16);
        }
    }
    ObjectDef::new("Market stall", [w as u16, h as u16, d as u16], palette, blocks)
}

/// The style of the pictures: Country duplicated and changed as one would.
fn market(h: &mut Harness<'_, MassifApp>) {
    {
        let app = h.state_mut();
        own::pick(&mut app.tools, &app.doc, "town");
        own::duplicate(&mut app.tools, &mut app.doc);
        own::rename(&mut app.tools, &mut app.doc, "Market street");
        app.tools.road.lights = 0.5;
        app.tools.road.decoration = 1.0;
        app.tools.road.edges = 0.35;
    }
    change(h, |s| {
        (s.width, s.edges) = (6.0, 0.35);
        s.surface = mixed(&[("minecraft:bricks", 45), ("minecraft:mud_bricks", 35), ("minecraft:packed_mud", 20)]);
        s.sides = mixed(&[("minecraft:packed_mud", 50), ("minecraft:coarse_dirt", 30), ("minecraft:gravel", 20)]);
        s.wear = Some(0.3);
        s.border = Some(Border { blocks: mixed(&[("minecraft:polished_andesite", 70), ("minecraft:andesite", 30)]), ..Border::default() });
        (s.slab, s.stairs) = ("minecraft:mud_brick_slab".into(), "minecraft:mud_brick_stairs".into());
        s.props = vec![
            Prop { kind: PropKind::Object, weight: 40, object: Some(Box::new(stall())), ..Prop::default() },
            Prop { kind: PropKind::Crates, of: vec!["minecraft:barrel[facing=up]".into(), "minecraft:composter".into()], weight: 25, ..Prop::default() },
            Prop { kind: PropKind::Hedge, of: vec!["minecraft:flowering_azalea_leaves".into()], weight: 35, ..Prop::default() },
        ];
        s.plants = mixed(&[("minecraft:cornflower", 50), ("minecraft:oxeye_daisy", 50)]);
        s.lamp = Some(Lamp { post: ["minecraft:polished_andesite", "minecraft:dark_oak_fence", "minecraft:dark_oak_fence"].map(String::from).to_vec(), light: "minecraft:lantern".into(), cap: "minecraft:dark_oak_slab".into(), every: 20, ..Lamp::default() });
    });
    h.state_mut().tools.road.width = 6.0;
}

/// The settings beside a path being laid out in 3D, the same path built, the
/// blocks to pick from, a mod that is gone: 1600 × 900, in the game's
/// textures.
#[test]
fn a_style_of_ones_own_in_pictures() {
    use crate::layout::EditorKind;
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("path-styles")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let base = land();
    let (ox, oz) = site(&base, &ROUTE);
    let mut h = app();
    textured(&mut h);
    let id = *h.state().maps.keys().next().expect("a map area");
    {
        let app = h.state_mut();
        app.layout.current_mut().root.set_editor(id, EditorKind::View3d);
        app.doc = crate::doc::Document::new(base, None, 51);
        app.map_cache.invalidate_all();
    }
    h.run_steps(3);
    market(&mut h);
    {
        let app = h.state_mut();
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).invalidate_all();
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
        app.tools.road_draft = Some(RoadDraft::of(ROUTE.iter().map(|p| (p.0 + ox, p.1 + oz))));
    }
    settle(&mut h);
    let at = (ox as f64 + 38.0, oz as f64 + 14.0);
    shot_over(&mut h, &dir, "1-settings", at, 1.0, 0.35, 0.62, 58.0);
    // The rest of it, opened, and the blocks to pick from.
    click(&mut h, "Bricks");
    h.run_steps(12);
    h.render().unwrap().save(dir.join("2-picker.png")).unwrap();
    key(&mut h, egui::Key::Escape);
    h.run_steps(4);
    assert!(h.state().tools.road_draft.is_some() && !egui::Popup::is_any_open(&h.ctx), "Escape closes the picker, not the path");
    change(&mut h, |s| s.surface.push(("conquest:cobbled_lane".into(), 30)));
    h.run_steps(4);
    h.render().unwrap().save(dir.join("3-missing.png")).unwrap();
    h.state_mut().doc.undo();
    h.set_size(egui::vec2(1600.0, 2600.0));
    h.run_steps(4);
    click(&mut h, "Wear, plants, lamps, steps, bridge");
    h.run_steps(30);
    h.render().unwrap().save(dir.join("4-all-settings.png")).unwrap();
    h.set_size(egui::vec2(1600.0, 900.0));
    // Built, and seen up close.
    {
        let app = h.state_mut();
        build(&mut app.doc, &mut app.tools).expect("built");
        app.layout.current_mut().maximized = Some(id);
        app.view3d.invalidate_all();
    }
    h.run_steps(4);
    shot_over(&mut h, &dir, "5-built", at, 1.0, 0.35, 0.62, 44.0);
    shot_over(&mut h, &dir, "6-near", (ox as f64 + 20.0, oz as f64 + 20.0), 1.5, 2.0, 0.42, 20.0);
}
