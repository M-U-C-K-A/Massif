//! The export dialog's profiles and what it says before exporting, through
//! the app.

use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_assets::instance::GameFolder;
use massif_core::generate::Landform;
use massif_core::rules::Preset;

type App = Harness<'static, MassifApp>;

fn app(tiles: i32) -> App {
    let mut h = Harness::builder().with_size(vec2(1600.0, 900.0)).with_accessibility_check(false).wgpu().build_eframe(move |cc| {
        theme::install(&cc.egui_ctx);
        let mut app = MassifApp::for_tests(generate(&GenParams { tiles_x: tiles, tiles_z: tiles, landform: Landform::Hills, ..GenParams::default() }));
        app.settings.theme = ThemeChoice::Dark;
        app
    });
    h.run_steps(3);
    h
}

fn form(h: &mut App) -> &mut ExportForm {
    match &mut h.state_mut().dialog {
        Some(Dialog::Export(form)) => form,
        _ => panic!("the export dialog"),
    }
}

fn open(h: &mut App) {
    h.state_mut().dialog = None;
    h.state_mut().open_export_dialog();
    h.run_steps(6);
}

fn click(h: &mut App, label: &str) {
    h.get_by_label(label).hover();
    h.run_steps(2);
    h.get_by_label(label).click();
    h.run_steps(4);
}

/// Steps until the map is measured and the folder looked at.
fn settle(h: &mut App) {
    h.run_steps(2);
    let started = std::time::Instant::now();
    while form(h).forecast.known().is_none() {
        assert!(started.elapsed().as_secs() < 300, "the map is measured");
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.run_steps(1);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.run_steps(8);
}

fn export(h: &mut App) {
    click(h, "Export");
    while !h.state().jobs.is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.run_steps(1);
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("massif-export-ui-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A profile saved from the dialog, taken again in a click by another map,
/// updated, renamed, deleted and brought back; its folder gone is said and
/// nothing is exported until it is there; the size and the world replaced are
/// said before.
#[test]
fn export_profiles_from_the_dialog() {
    let root = temp("profiles");
    let saves = root.join("saves here");
    std::fs::create_dir_all(&saves).unwrap();
    let mut h = app(2);
    open(&mut h);
    assert!(form(&mut h).profile.is_none(), "none at first");
    let f = form(&mut h);
    f.set_folder(saves.clone());
    assert!(f.use_version("1.20.1"));
    (f.rules, f.hardcore, f.name) = (Preset::Frozen.rules(), true, "Hills".into());
    let (center, size) = f.fit.unwrap();
    f.border = massif_anvil::WorldBorder { center, size };
    h.run_steps(3);
    // Named in the menu, as it proposes.
    click(&mut h, "Save as profile…");
    click(&mut h, "Save");
    assert_eq!(form(&mut h).profile.as_deref(), Some("My export"));
    let saved = h.state().settings.world_export.profiles.clone();
    assert_eq!((saved.len(), &saved[0].folder, saved[0].version.as_str(), saved[0].border), (1, &saves, "1.20.1", Border::Map), "kept in the settings at once");
    // The size known before, the world exported, the profile kept with the map.
    settle(&mut h);
    assert!(h.query_by_label_contains("256 chunks, ").is_some(), "4 tiles of 64 chunks");
    assert!(h.query_by_label("Java 1.20.1").is_some());
    export(&mut h);
    assert!(saves.join("Hills").join("level.dat").is_file());
    assert_eq!(h.state().doc.world.meta.export_choices.as_ref().unwrap().profile.as_deref(), Some("My export"));
    // Again: the same profile, and what would be replaced.
    open(&mut h);
    assert_eq!(form(&mut h).profile.as_deref(), Some("My export"));
    assert!(!form(&mut h).profile_changed());
    form(&mut h).name = "Hills".into();
    settle(&mut h);
    assert!(h.query_by_label_contains("A world of Java 1.20.1, last saved").is_some());
    assert!(h.query_by_label_contains("and its level.dat").is_some());
    // Another map, never exported: the last profile, fitted to it.
    h.state_mut().doc.world.meta.export_choices = None;
    h.state_mut().doc.world.meta.export_rules = None;
    open(&mut h);
    let f = form(&mut h);
    assert_eq!((f.profile.as_deref(), f.rules, f.hardcore, f.target.name.as_str(), &f.parent), (Some("My export"), Preset::Frozen.rules(), true, "1.20.1", &saves));
    // Changed, then updated, and that undone.
    f.hardcore = false;
    h.run_steps(3);
    click(&mut h, "Update");
    assert!(!h.state().settings.world_export.profiles[0].hardcore);
    click(&mut h, &theme::with_icon(Icon::Undo2, "Undo"));
    assert!(h.state().settings.world_export.profiles[0].hardcore, "as it was");
    // A click on it takes its settings back.
    click(&mut h, "My export");
    assert!(form(&mut h).hardcore);
    // Renamed, the last profile used with it; onto another, that one goes,
    // and comes back undone.
    form(&mut h).rename_profile(0, "Server");
    h.run_steps(3);
    assert_eq!(h.state().settings.world_export.profile.as_deref(), Some("Server"));
    form(&mut h).save_profile("Test");
    form(&mut h).rename_profile(1, "Server");
    assert_eq!(form(&mut h).profiles.len(), 1);
    form(&mut h).undo_profiles();
    assert_eq!(form(&mut h).profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Server", "Test"]);
    // Deleted from its menu, and brought back.
    h.run_steps(3);
    // (The areas under the dialog have menus of the same icon.)
    let row = h.get_by_label("Profile").rect().center().y;
    h.get_all_by_label(&theme::glyph(Icon::Ellipsis).to_string()).find(|n| (n.rect().center().y - row).abs() < 4.0).unwrap().click();
    h.run_steps(4);
    click(&mut h, &theme::with_icon(Icon::Trash2, "Delete the profile"));
    assert_eq!(h.state().settings.world_export.profiles.len(), 1);
    click(&mut h, &theme::with_icon(Icon::Undo2, "Undo"));
    assert_eq!(h.state().settings.world_export.profiles.len(), 2);
    assert_eq!(form(&mut h).profile.as_deref(), Some("Test"));
    // The settings as eframe keeps them.
    let kept = h.state().settings.world_export.clone();
    let mut store = super::super::tests::MemoryStorage::default();
    eframe::set_value(&mut store, "massif.settings", &h.state().settings);
    assert_eq!(eframe::get_value::<Settings>(&store, "massif.settings").unwrap().world_export, kept);
    // Its folder gone: said, and nothing exported.
    std::fs::remove_dir_all(&saves).unwrap();
    h.run_steps(4);
    assert!(h.query_by_label_contains("is not there any more: make it again").is_some());
    h.get_by_label("Export").click();
    h.run_steps(3);
    assert!(h.state().jobs.is_empty() && !saves.exists(), "no folder made on its own");
    click(&mut h, "Make it again");
    assert!(saves.is_dir() && form(&mut h).missing.is_none());
    // A data pack gone, a version not known.
    let gone = ExportProfile { version: "9.9".into(), datapacks: vec![root.join("trees.zip")], ..form(&mut h).profiles[0].clone() };
    form(&mut h).use_profile(&gone);
    h.run_steps(4);
    assert!(h.query_by_label_contains("Java 9.9, which is not known here").is_some());
    assert!(h.query_by_label_contains("left out: trees.zip").is_some());
    let _ = std::fs::remove_dir_all(&root);
}

/// The rules kept for new maps, and an instance picked: its saves, its
/// version, its name.
#[test]
fn usual_rules_and_instances() {
    let root = temp("instances");
    let pack = root.join("Fabulously Optimized");
    std::fs::create_dir_all(pack.join(".minecraft").join("mods")).unwrap();
    std::fs::write(pack.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.11"}]}"#).unwrap();
    std::fs::write(pack.join("instance.cfg"), "name=Fabulously Optimized\n").unwrap();
    let games = massif_assets::instance::games_in([root.clone()]);
    assert_eq!(games, [GameFolder { dir: pack.join(".minecraft"), name: "Fabulously Optimized".into(), minecraft: Some("1.21.11".into()) }]);
    let mut h = app(2);
    open(&mut h);
    form(&mut h).games = Some(Games::of(games));
    form(&mut h).use_version("1.20.1");
    h.run_steps(3);
    click(&mut h, "Instances");
    click(&mut h, "Fabulously Optimized  ·  1.21.11");
    let f = form(&mut h);
    assert_eq!((f.target.name.as_str(), &f.parent, f.missing.clone()), ("1.21.11", &pack.join(".minecraft").join("saves"), None), "its saves, made by the export");
    assert_eq!(f.as_profile("x").instance.unwrap().name, "Fabulously Optimized");
    f.tab = ExportTab::Rules;
    f.rules = Preset::SurvivalSafe.rules();
    f.game_mode = GameMode::Survival;
    h.run_steps(4);
    h.get_by_label("Use for new maps").scroll_to_me();
    h.run_steps(4);
    click(&mut h, "Use for new maps");
    assert_eq!(h.state().settings.world_export.default_rules.map(|r| (r.rules, r.game_mode)), Some((Preset::SurvivalSafe.rules(), 0)));
    // A new map has them; one exported before keeps its own.
    open(&mut h);
    assert_eq!((form(&mut h).rules, form(&mut h).game_mode), (Preset::SurvivalSafe.rules(), GameMode::Survival));
    h.state_mut().doc.world.meta.export_rules = Some(ExportRules { rules: Preset::Frozen.rules(), game_mode: 1, difficulty: 2 });
    open(&mut h);
    assert_eq!(form(&mut h).rules, Preset::Frozen.rules());
    let _ = std::fs::remove_dir_all(&root);
}

/// The dialog to look at (MASSIF_SNAPSHOT_DIR): three profiles, one chosen
/// and changed; a world replaced; a drive not connected; the rules.
#[test]
fn export_profiles_pictures() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let mut h = app(24);
    h.state_mut().doc.world.meta.name = "Northern valleys".into();
    let me = PathBuf::from("/Users/me/Library/Application Support");
    let pack = InstanceRef { dir: me.join("PrismLauncher/instances/Fabulously Optimized/.minecraft"), name: "Fabulously Optimized".into() };
    let profile = |name: &str, folder: PathBuf, instance: Option<InstanceRef>, version: &str| ExportProfile { name: name.into(), folder, instance, version: version.into(), ..Default::default() };
    h.state_mut().settings.world_export.profiles = vec![
        ExportProfile { rules: Preset::Frozen.rules(), ..profile("Fabulously Optimized", pack.dir.join("saves"), Some(pack.clone()), "1.21.11") },
        ExportProfile { rules: Preset::SurvivalSafe.rules(), game_mode: 0, border: Border::Map, ..profile("Survival server", me.join("minecraft/saves"), None, "1.20.1") },
        profile("On the SSD", "/Volumes/Travel SSD/Minecraft/saves".into(), None, "1.21.11"),
    ];
    let shot = |h: &mut App, name: &str| {
        h.event(egui::Event::PointerGone);
        h.run_steps(4);
        h.render().unwrap().save(dir.join(format!("export-profiles-{name}.png"))).unwrap();
    };
    h.state_mut().settings.world_export.profile = Some("Fabulously Optimized".into());
    open(&mut h);
    let games = |f: &mut ExportForm| f.games = Some(Games::of(vec![GameFolder { dir: me.join("minecraft"), name: "Minecraft".into(), minecraft: Some("26.3".into()) }, GameFolder { dir: pack.dir.clone(), name: pack.name.clone(), minecraft: Some("1.21.11".into()) }]));
    games(form(&mut h));
    settle(&mut h);
    shot(&mut h, "chosen");
    // A world of that name already there.
    let root = temp("pictures");
    let world = root.join("Northern valleys");
    std::fs::create_dir_all(world.join("region")).unwrap();
    massif_anvil::export(&generate(&GenParams { tiles_x: 8, tiles_z: 8, ..GenParams::default() }), &world, &ExportOptions { overwrite: true, target: massif_anvil::Target::release("1.20.1").unwrap(), ..Default::default() }, &Default::default()).unwrap();
    form(&mut h).set_folder(root.clone());
    form(&mut h).name = "Northern valleys".into();
    settle(&mut h);
    shot(&mut h, "replace");
    form(&mut h).tab = ExportTab::Rules;
    shot(&mut h, "rules");
    form(&mut h).tab = ExportTab::General;
    h.run_steps(2);
    click(&mut h, "On the SSD");
    settle(&mut h);
    shot(&mut h, "drive");
    let _ = std::fs::remove_dir_all(&root);
}
