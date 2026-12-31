//! Grow trees: the dialog opened from the object layers, its picture of
//! the tree, and the trees added to a new layer and to the one picked.
//! With MASSIF_SNAPSHOT_DIR, renders of the dialog for a few kinds.

use super::tests::harness_with;
use super::*;
use egui_kittest::kittest::Queryable;

fn ppp() -> f32 {
    std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0)
}

#[test]
fn grown_trees_go_to_a_new_layer_and_to_the_one_picked() {
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.run_steps(3);
    let layers = h.state().doc.world.registry.object_layers.len();
    let objects = h.state().doc.world.registry.objects.len();
    h.state_mut().tools.grow_trees = true;
    h.run_steps(5);
    assert!(matches!(h.state().dialog, Some(Dialog::GrowTrees(_))), "the dialog opens");
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
        let _ = std::fs::create_dir_all(&dir);
        for name in ["oak", "willow", "palm"] {
            if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
                f.pick(&massif_core::species::find(&[], name).unwrap());
            }
            h.run_steps(4);
            h.render().expect("rendered").save(dir.join(format!("grow-trees-{name}@{}x.png", ppp()))).unwrap();
        }
    }
    // The dialog fades in before it takes clicks.
    h.run_steps(20);
    h.get_by_label_contains("to a new layer").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none(), "closed once added");
    let reg = &h.state().doc.world.registry;
    assert_eq!(reg.object_layers.len(), layers + 1, "a new layer");
    // Six trees and six smaller ones for Tree sizes.
    assert_eq!(reg.objects.len(), objects + 12);
    let layer = reg.object_layers.last().unwrap();
    assert_eq!(layer.objects.iter().filter(|o| o.1 > 0).count(), 6);
    assert!(reg.objects[objects..].iter().all(|o| massif_core::treegen::is_grown(&o.source)));
    assert!(reg.objects[objects..].iter().all(|o| o.origin.is_some()), "trees of a species");
    assert_eq!(h.state().tools.object_layer as usize, reg.object_layers.len(), "the new layer is picked");
    // Again, into the layer picked.
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    h.get_by_label_contains("Add to ").click();
    h.run_steps(4);
    let reg = &h.state().doc.world.registry;
    assert_eq!(reg.object_layers.len(), layers + 1, "no other layer");
    assert_eq!(reg.object_layers.last().unwrap().objects.len(), 24);
    // Drooping oaks, saved as the species: every oak of the map grows
    // again, and the map keeps the species.
    let oaks: Vec<usize> = reg.objects.iter().enumerate().filter(|(_, o)| o.origin.as_ref().is_some_and(|g| g.species.split('@').next() == Some("oak"))).map(|(k, _)| k).collect();
    let before: Vec<std::sync::Arc<Vec<u16>>> = oaks.iter().map(|&k| reg.objects[k].blocks.clone()).collect();
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
        assert!(!f.params.habit.is_empty(), "an oak that has its habit");
        f.params.start += 0.1;
        f.params.height += 4.0;
    }
    h.run_steps(4);
    h.get_by_label("Save species").click();
    h.run_steps(4);
    let reg = &h.state().doc.world.registry;
    assert_eq!(reg.species.len(), 1, "the edited oak, kept in the map");
    assert_eq!(massif_core::species::find(&reg.species, "Oak").unwrap().recipe, massif_core::species::Recipe::Grown(reg.species[0].recipe.clone().grown().unwrap()));
    let after: Vec<std::sync::Arc<Vec<u16>>> = oaks.iter().map(|&k| reg.objects[k].blocks.clone()).collect();
    assert!(!oaks.is_empty() && before.iter().zip(&after).all(|(a, b)| a != b), "every oak grown again");
    if let Some(Dialog::GrowTrees(f)) = &h.state().dialog {
        assert!(f.said.as_deref().is_some_and(|s| s.contains(&oaks.len().to_string())), "{:?}", f.said);
    }
}

/// The size of a species with a habit is one of those it comes in; one of
/// before keeps its Scale and its Blocks, and is offered the new way.
/// Rendered light and dark with MASSIF_SNAPSHOT_DIR.
#[test]
fn a_species_comes_in_its_sizes_and_one_of_before_keeps_its_choices() {
    use massif_core::treegen::{Engine, TreePreset, TreeScale};
    for theme in [ThemeChoice::Light, ThemeChoice::Dark] {
        let mut h = harness_with(theme, ppp());
        h.run_steps(3);
        h.state_mut().tools.grow_trees = true;
        h.run_steps(20);
        let params = |h: &egui_kittest::Harness<'_, crate::app::MassifApp>| match &h.state().dialog {
            Some(Dialog::GrowTrees(f)) => f.params.clone(),
            _ => panic!("the dialog is open"),
        };
        // The game's size first in the game's blocks, then those of its kind.
        let p = params(&h);
        assert_eq!((p.habit.as_str(), p.engine, p.survival, p.height), ("oak", Engine::Habit, true, TreePreset::Oak.params_at(TreeScale::Game).height));
        assert!(h.query_by_label("Scale").is_none() && h.query_by_label("Grand").is_none(), "one way of growing");
        h.get_by_label("M").click();
        h.run_steps(4);
        assert_eq!(params(&h).height, 18.0);
        // One saved before habits.
        if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
            f.pick(&massif_core::species::find(&[], "oak").unwrap());
        }
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.scale, p.survival, p.engine), (TreeScale::Game, true, Engine::Rules));
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            let _ = std::fs::create_dir_all(&dir);
            h.render().expect("rendered").save(dir.join(format!("grow-trees-game-{theme:?}@{}x.png", ppp()))).unwrap();
        }
        h.get_by_label("Grand").click();
        h.run_steps(4);
        h.get_by_label("More settings").click();
        h.run_steps(4);
        // (Under the fold of the settings.)
        h.get_by_label("Detailed").click_accesskit();
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.scale, p.survival, p.height), (TreeScale::Grand, false, TreePreset::Oak.params().height));
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            h.render().expect("rendered").save(dir.join(format!("grow-trees-grand-{theme:?}@{}x.png", ppp()))).unwrap();
        }
        h.get_by_label("Game").click();
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.scale, p.survival), (TreeScale::Game, false));
        h.get_by_label("Grow it the new way").click();
        h.run_steps(4);
        assert_eq!((params(&h).habit.as_str(), params(&h).engine), ("oak", Engine::Habit));
        assert!(h.query_by_label("Grow it the new way").is_none());
    }
}

/// Block set and Form: Conquest Reforged lays the mod's blocks and offers
/// its woods and leaves, a form is kept in the species' settings; rendered
/// with MASSIF_SNAPSHOT_DIR.
#[test]
fn conquest_and_forms_are_choices_of_the_species() {
    use massif_core::treegen::{Engine, Form};
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    // The game's blocks and the mod's, where they are (MASSIF_CONQUEST_JAR):
    // the trees with their textures.
    if let Some((vanilla, modded)) = crate::gradient_ui::shots::catalogues() {
        h.state_mut().blocks.catalogue = Some(std::sync::Arc::new(modded.unwrap_or(vanilla)));
    }
    h.run_steps(3);
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    let params = |h: &egui_kittest::Harness<'_, crate::app::MassifApp>| match &h.state().dialog {
        Some(Dialog::GrowTrees(f)) => f.params.clone(),
        _ => panic!("the dialog is open"),
    };
    let shot = |h: &mut egui_kittest::Harness<'_, crate::app::MassifApp>, name: &str| {
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) {
            let _ = std::fs::create_dir_all(&dir);
            h.render().expect("rendered").save(dir.join(format!("grow-trees-{name}@{}x.png", ppp()))).unwrap();
        }
    };
    let shown = |h: &egui_kittest::Harness<'_, crate::app::MassifApp>| match &h.state().dialog {
        Some(Dialog::GrowTrees(f)) => f.shown,
        _ => panic!("the dialog is open"),
    };
    // The tree as it grows first; on a map of Conquest Reforged, its blocks.
    let modded = crate::grow_trees::conquest_loaded(h.state().blocks.catalogue.as_deref());
    assert_eq!(shown(&h), if modded { crate::grow_trees::Shown::Conquest } else { crate::grow_trees::Shown::Procedural });
    assert_eq!(params(&h).block_set.is_some(), modded);
    if modded {
        h.get_by_label("Procedural").click();
        h.run_steps(4);
    }
    shot(&mut h, "procedural");
    h.get_by_label("L").click();
    h.run_steps(4);
    assert_eq!(params(&h).height, 26.0);
    if !crate::grow_trees::conquest_loaded(h.state().blocks.catalogue.as_deref()) {
        // Without the mod's blocks, Conquest Reforged is offered neither as
        // a set nor as a view of the tree; the rest is the same.
        h.get_by_label("Conquest Reforged").click();
        h.run_steps(4);
        assert!(params(&h).block_set.is_none(), "Conquest Reforged is not offered without the mod's blocks");
        assert!(h.query_by_label("Engine").is_none(), "one way of growing, nothing to choose");
        h.get_all_by_label("Dead").last().expect("the form").click();
        h.run_steps(4);
        let p = params(&h);
        assert_eq!((p.engine, p.form), (Engine::Habit, Form::Dead));
        return;
    }
    let p = params(&h);
    assert_eq!(p.block_set.as_ref().map(|s| s.id.as_str()), Some("conquest_trees"));
    // An oak is an oak, in both: its wood and its leaves.
    assert_eq!((p.engine, p.form, p.wood.as_str(), p.leaves.as_str()), (Engine::Habit, Form::Alive, "oak", "minecraft:dark_oak_leaves"));
    shot(&mut h, "procedural-grand");
    // In its blocks, the mod's.
    h.get_by_label("In blocks").click();
    h.run_steps(20);
    assert_eq!(shown(&h), crate::grow_trees::Shown::Conquest);
    shot(&mut h, "conquest");
    h.get_all_by_label("Dead").last().expect("the form").click();
    h.run_steps(20);
    assert_eq!(params(&h).form, Form::Dead);
    shot(&mut h, "conquest-dead");
    // The game's set: the blocks shown follow.
    h.get_by_label("Minecraft").click();
    h.run_steps(4);
    assert_eq!(shown(&h), crate::grow_trees::Shown::Minecraft);
    let p = params(&h);
    assert!(p.block_set.is_none() && p.wood == "oak" && p.leaves == "oak", "back to the game's blocks and leaves");
    assert_eq!((p.engine, p.height), (Engine::Habit, 26.0), "the same tree");
}

/// While a slider moves, the last tree stays until the next is there: no
/// frame of the stage is empty or black. The trees made in the background,
/// as in the app.
#[test]
fn a_slider_moves_and_the_stage_is_never_empty() {
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.run_steps(3);
    h.state_mut().tools.grow_trees = true;
    h.run_steps(20);
    let form = |h: &mut egui_kittest::Harness<'_, crate::app::MassifApp>, f: &mut dyn FnMut(&mut crate::grow_trees::GrowForm)| match &mut h.state_mut().dialog {
        Some(Dialog::GrowTrees(g)) => f(g),
        _ => panic!("the dialog is open"),
    };
    let (mut first, mut rect) = (0, egui::Rect::NOTHING);
    form(&mut h, &mut |f| {
        f.hurry = true;
        (first, rect) = (f.nursery.number, f.stage);
    });
    for k in 0..24 {
        let mut shown = false;
        form(&mut h, &mut |f| {
            f.params.height = 6.0 + k as f32;
            shown = f.nursery.main.is_some();
        });
        assert!(shown, "a tree is there");
        h.run_steps(1);
        if k % 4 == 0 {
            let img = h.render().expect("rendered");
            let (mut dark, mut n, mut colours) = (0, 0, std::collections::HashSet::new());
            for y in (rect.top() as u32 + 6..rect.bottom() as u32 - 30).step_by(5) {
                for x in (rect.left() as u32 + 6..rect.right() as u32 - 6).step_by(5) {
                    let p = img.get_pixel(x, y).0;
                    n += 1;
                    dark += (p[0] as u32 + p[1] as u32 + p[2] as u32 == 0) as u32;
                    colours.insert([p[0] / 16, p[1] / 16, p[2] / 16]);
                }
            }
            assert!(dark * 50 < n, "frame {k}: {dark} black of {n}");
            assert!(colours.len() > 30, "frame {k}: the stage is empty, {} colours", colours.len());
        }
    }
    // The last asked for comes.
    let t = std::time::Instant::now();
    loop {
        h.run_steps(1);
        let mut done = false;
        form(&mut h, &mut |f| done = !f.nursery.busy() && f.nursery.number > first);
        if done {
            break;
        }
        assert!(t.elapsed().as_secs() < 300, "the last tree comes");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The dialog at 1600 x 900, the same tree in the tabs, dark, light and in
/// high contrast (MASSIF_SNAPSHOT_DIR; with the game's textures and the
/// mod's where they are; MASSIF_STAGE, the names of those wanted alone);
/// with MASSIF_PERF, the times of a new tree and of a frame.
#[test]
fn renders_of_the_stage() {
    use crate::grow_trees::Shown;
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let _ = std::fs::create_dir_all(&dir);
    let catalogue = crate::gradient_ui::shots::catalogues().map(|(vanilla, modded)| std::sync::Arc::new(modded.unwrap_or(vanilla)));
    let conquest = crate::grow_trees::conquest_loaded(catalogue.as_deref());
    let only = std::env::var("MASSIF_STAGE").ok();
    // A name (its form first, but for a living tree), the species and how
    // tall; none, for the window as it opens.
    let all = [
        ("dark", ThemeChoice::Dark, false, vec![("first", "", 0.0), ("oak", "oak", 18.0), ("great-oak", "oak", 28.0), ("birch", "birch", 18.0), ("willow", "willow", 18.0), ("spruce", "spruce", 26.0), ("redwood", "giant_sequoia", 36.0), ("dead-oak", "oak", 18.0), ("fallen-oak", "oak", 18.0), ("stump-oak", "oak", 18.0), ("dead-spruce", "spruce", 26.0)]),
        ("light", ThemeChoice::Light, false, vec![("sapling", "oak", 5.0), ("beech", "beech", 18.0), ("pine", "pine", 22.0), ("kapok", "rainforest_giants", 30.0), ("acacia", "acacia", 11.0)]),
        ("contrast", ThemeChoice::Dark, true, vec![("oak", "oak", 18.0)]),
        ("narrow", ThemeChoice::Dark, false, vec![("spruce", "spruce", 26.0)]),
    ];
    for (look, theme, high, trees) in all {
        let trees: Vec<_> = trees.into_iter().filter(|t| only.as_ref().is_none_or(|o| o.split(',').any(|n| n == format!("{look}-{}", t.0)))).collect();
        if trees.is_empty() {
            continue;
        }
        let mut h = harness_with(theme, ppp());
        h.set_size(if look == "narrow" { egui::vec2(900.0, 700.0) } else { egui::vec2(1600.0, 900.0) });
        h.state_mut().blocks.catalogue = catalogue.clone();
        h.state_mut().settings.high_contrast = if high { crate::access::Follow::On } else { crate::access::Follow::Off };
        h.run_steps(3);
        h.state_mut().tools.grow_trees = true;
        h.run_steps(20);
        for (name, species, height) in trees {
            for shown in [Shown::Procedural, Shown::Minecraft, Shown::Conquest] {
                if shown == Shown::Conquest && !conquest {
                    continue;
                }
                if let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog {
                    if species.is_empty() && shown == Shown::Minecraft {
                        continue;
                    }
                    if !species.is_empty() {
                        let set = (conquest && shown != Shown::Minecraft).then(crate::grow_trees::conquest_set);
                        f.pick(&massif_core::species::renewed(&massif_core::species::find(&[], species).expect("built in"), set));
                        f.params.height = height;
                        f.params.form = massif_core::treegen::Form::ALL.into_iter().find(|f| name.starts_with(&format!("{}-", f.id()))).unwrap_or_default();
                    }
                    f.shown = shown;
                }
                let t = std::time::Instant::now();
                h.run_steps(3);
                eprintln!("{look} {name} {shown:?}: the trees in {:?}", t.elapsed());
                h.render().expect("rendered").save(dir.join(format!("stage-{look}-{name}-{shown:?}.png").to_lowercase())).unwrap();
                if std::env::var_os("MASSIF_PERF").is_some() {
                    let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog else { unreachable!() };
                    f.seat.turning = true;
                    h.ctx.all_styles_mut(|s| s.animation_time = 1.0 / 12.0);
                    h.run_steps(3);
                    h.render().expect("rendered");
                    let t = std::time::Instant::now();
                    for _ in 0..20 {
                        h.run_steps(1);
                    }
                    h.render().expect("rendered");
                    eprintln!("  a frame of the window, turning: {:?}", t.elapsed() / 20);
                    let Some(Dialog::GrowTrees(f)) = &mut h.state_mut().dialog else { unreachable!() };
                    f.seat = Default::default();
                }
            }
        }
    }
}
