//! Make rocks: the dialog opened from the object layers, its picture of the
//! rock, and the rocks added, painted on the map and undone. With
//! MASSIF_SNAPSHOT_DIR, renders of the dialog, light, dark and narrow; with
//! MASSIF_PERF, the time each kind takes.

use super::tests::harness_with;
use super::*;
use crate::make_rocks::own_blocks;
use egui_kittest::kittest::Queryable;
use massif_core::rock::boulder::{Kind, Material, RockRecipe};
use massif_core::rock::masonry::Family;

type Bench = egui_kittest::Harness<'static, crate::app::MassifApp>;

fn open(theme: ThemeChoice, ppp: f32) -> Bench {
    let mut h = harness_with(theme, ppp);
    h.run_steps(3);
    h.state_mut().tools.make_rocks = true;
    h.run_steps(20);
    assert!(matches!(h.state().dialog, Some(Dialog::MakeRocks(_))), "the dialog opens");
    h
}

fn form(h: &mut Bench) -> &mut crate::make_rocks::RockForm {
    match &mut h.state_mut().dialog {
        Some(Dialog::MakeRocks(f)) => f,
        _ => panic!("the dialog is open"),
    }
}

/// Clicks the last of what is called `label`: the dialog's, over the window's.
fn press(h: &Bench, label: &str) {
    h.get_all_by_label(label).last().expect("on the screen").click();
}

/// Until the rocks asked for are made and the dialog closed.
fn wait(h: &mut Bench) {
    let t = std::time::Instant::now();
    while h.state().dialog.is_some() {
        h.run_steps(1);
        assert!(t.elapsed().as_secs() < 300, "the rocks come");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Boulders made in the dialog go to a new layer, are painted on the map,
/// and go again: one undo for the stroke, one for the rocks.
#[test]
fn rocks_made_are_painted_and_undone() {
    use massif_core::{Brush, BrushShape, Profile};
    let mut h = open(ThemeChoice::Dark, 1.0);
    let (layers, objects) = (h.state().doc.world.registry.object_layers.len(), h.state().doc.world.registry.objects.len());
    press(&h, "Boulder");
    h.run_steps(4);
    assert_eq!(form(&mut h).set().recipe.kind, Kind::Boulder);
    // Another seed from under the stage.
    let seed = form(&mut h).set().recipe.seed;
    h.get_by_label(&format!("Seed {}", seed + 2)).click();
    h.run_steps(4);
    assert_eq!(form(&mut h).set().recipe.seed, seed + 2);
    h.get_by_label_contains("to a new layer").click();
    wait(&mut h);
    let n = {
        let s = h.state();
        let reg = &s.doc.world.registry;
        assert_eq!((reg.object_layers.len(), reg.objects.len()), (layers + 1, objects + 6));
        let made: Vec<RockRecipe> = reg.objects[objects..].iter().map(|o| RockRecipe::of(o).expect("its recipe is kept")).collect();
        assert!(made.iter().enumerate().all(|(k, r)| r.seed == seed + 2 + k as u64 && r.material == Material::Granite));
        assert_eq!(s.tools.object_layer as usize, layers + 1, "the new layer is picked");
        s.tools.object_layer
    };
    // Painted on the map.
    let placed = |h: &Bench| {
        let w = &h.state().doc.world;
        let mat = massif_core::compose::Materializer::new(&w.registry, w.meta.seed, w.dims[0].min_y);
        let mut all = 0;
        for x in -1..1 {
            for z in -1..1 {
                let pos = massif_core::TilePos::new(x, z);
                let Some(stack) = massif_core::compose::TileStack::new(&w.dims[0], pos, true) else { continue };
                all += massif_core::objects::tile_placements(&w.registry, &mat, w.meta.seed as u64, false, &stack, pos).iter().filter(|p| p.layer == n).count();
            }
        }
        all
    };
    assert_eq!(placed(&h), 0);
    {
        let doc = &mut h.state_mut().doc;
        doc.history.begin("rocks", 0);
        let brush = Brush { shape: BrushShape::Circle, profile: Profile::Constant, radius: 90.0, strength: 1.0, ..Brush::default() };
        let mut e = doc.history.edit(&mut doc.world, 0);
        massif_core::ops::set_height(&mut e, &brush, 0.0, 0.0, 90.0, massif_core::ops::Surface::Top);
        massif_core::ops::paint_objects(&mut e, &brush, 0.0, 0.0, n, 1);
        doc.history.commit();
    }
    assert!(placed(&h) >= 4, "{} rocks stand", placed(&h));
    h.run_steps(4);
    h.state_mut().doc.undo();
    h.run_steps(2);
    assert_eq!(placed(&h), 0, "one undo takes them off the map");
    h.state_mut().doc.undo();
    h.run_steps(4);
    let reg = &h.state().doc.world.registry;
    assert_eq!((reg.object_layers.len(), reg.objects.len()), (layers, objects), "one more, their layer");
}

/// The ice field comes first: a great burst with smaller ones, spaced by how
/// wide they are. Cancelled while it is made, nothing is added.
#[test]
fn the_ice_field_is_a_layer_of_all_sizes() {
    let mut h = open(ThemeChoice::Light, 1.0);
    let objects = h.state().doc.world.registry.objects.len();
    assert!(form(&mut h).set().mixed && form(&mut h).set().recipe.kind == Kind::Ice);
    h.get_by_label_contains("to a new layer").click();
    h.run_steps(1);
    if h.query_by_label_contains("Making ").is_some() {
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert!(h.state().dialog.is_some() && h.state().doc.world.registry.objects.len() == objects, "cancelled, the dialog stays");
        h.get_by_label_contains("to a new layer").click();
    }
    wait(&mut h);
    let reg = &h.state().doc.world.registry;
    let layer = reg.object_layers.last().unwrap();
    assert_eq!((layer.objects.len(), layer.spacing_mode), (12, massif_core::objects::Spacing::Canopy));
    let wide: Vec<u16> = layer.objects.iter().map(|o| reg.objects[o.0 as usize].size[0]).collect();
    assert!(wide[0] > 2 * wide[1] - 20 && layer.objects[0].1 < layer.objects[9].1, "{wide:?}: the great one the rarest");
}

/// An arrangement keeps the material in hand, a material keeps the
/// arrangement, and the rocks made are of both.
#[test]
fn spikes_of_any_material_and_shape() {
    use massif_core::rock::boulder::Shape;
    let mut h = open(ThemeChoice::Dark, 1.0);
    press(&h, "Spikes");
    h.run_steps(3);
    let pick = |h: &mut Bench, was: &str, now: &str| {
        h.get_by_value(was).click();
        h.run_steps(4);
        h.get_all_by_label(now).last().expect("in the list").click();
        h.run_steps(4);
    };
    let field = form(&mut h).set().clone();
    pick(&mut h, "Ice", "Sandstone");
    let of = |h: &mut Bench| form(h).set().clone();
    let now = of(&mut h);
    assert_eq!(now.recipe.material, Material::Sandstone);
    assert_eq!(now, crate::make_rocks::Set { recipe: RockRecipe { material: Material::Sandstone, snow: 0.0, ..field.recipe.clone() }, ..field.clone() }, "an ice field's burst, made of sandstone");
    pick(&mut h, "Sandstone", "Ice");
    assert_eq!(of(&mut h), field, "and back, snow and all");
    pick(&mut h, "Ice", "Granite");
    for (name, shape) in [("Needles", Shape::Needles), ("Fangs", Shape::Blunt), ("Columns", Shape::Columns)] {
        press(&h, name);
        h.run_steps(4);
        let r = of(&mut h).recipe;
        assert_eq!((r.kind, r.material, r.shape, r.snow), (Kind::Needle, Material::PinkGranite, Some(shape), 0.0), "{name}");
    }
    let objects = h.state().doc.world.registry.objects.len();
    h.get_by_label_contains("to a new layer").click();
    wait(&mut h);
    let reg = &h.state().doc.world.registry;
    assert!(reg.objects.len() > objects);
    for o in &reg.objects[objects..] {
        let r = RockRecipe::of(o).expect("its recipe is kept");
        assert_eq!((r.material, r.shape), (Material::PinkGranite, Some(Shape::Columns)));
    }
}

/// The dialog light, dark and narrow, both kinds (MASSIF_SNAPSHOT_DIR; with
/// the game's textures where they are).
#[test]
fn renders_of_make_rocks() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let _ = std::fs::create_dir_all(&dir);
    let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let catalogue = crate::gradient_ui::shots::catalogues().map(|(vanilla, _)| std::sync::Arc::new(vanilla));
    for (look, theme, size) in [("dark", ThemeChoice::Dark, [1600.0, 900.0]), ("light", ThemeChoice::Light, [1600.0, 900.0]), ("narrow", ThemeChoice::Dark, [900.0, 700.0])] {
        let mut h = harness_with(theme, ppp);
        h.set_size(egui::vec2(size[0], size[1]));
        h.state_mut().blocks.catalogue = catalogue.clone();
        h.run_steps(3);
        h.state_mut().tools.object_layer = 0;
        h.state_mut().tools.make_rocks = true;
        h.run_steps(20);
        for name in ["Spikes", "Boulder"] {
            press(&h, name);
            h.run_steps(6);
            h.render().expect("rendered").save(dir.join(format!("make-rocks-{look}-{}.png", name.to_lowercase().replace(' ', "-")))).unwrap();
        }
        // Every arrangement of spikes, of what it is often seen in, on the
        // grid and on its ground.
        let all = [("Field", Material::Ice), ("Field", Material::Sandstone), ("Great burst", Material::RedSandstone), ("Single", Material::Ice), ("Columns", Material::Basalt), ("Needles", Material::Sandstone), ("Fangs", Material::PinkGranite)];
        for (name, material) in all.into_iter().filter(|_| look == "dark") {
            press(&h, "Spikes");
            h.run_steps(3);
            press(&h, name);
            h.run_steps(3);
            let r = &mut form(&mut h).set().recipe;
            (r.material, r.snow) = (material, if material == Material::Ice { 0.35 } else { 0.0 });
            for on in ["Grid", "Ground"] {
                press(&h, on);
                h.run_steps(6);
                let name = format!("{name} {material:?} {on}").to_lowercase().replace(' ', "-");
                h.render().expect("rendered").save(dir.join(format!("make-rocks-{name}.png"))).unwrap();
            }
        }
        if look == "dark" {
            // From the foot of it, looking up and along the ground, on both.
            for on in ["Ground", "Grid"] {
                press(&h, on);
                h.run_steps(3);
                for (k, pitch) in [-0.5f32, 0.0].into_iter().enumerate() {
                    form(&mut h).seat.at_the_foot(pitch);
                    h.run_steps(4);
                    h.render().expect("rendered").save(dir.join(format!("make-rocks-foot-{}-{k}.png", on.to_lowercase()))).unwrap();
                }
                form(&mut h).seat = Default::default();
                h.run_steps(3);
                // (Turned down as far as it goes, by hand.)
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1116.0, 532.0));
                for k in 0..200 {
                    form(&mut h).seat.step(&crate::nav::Hand { rect, fov: 0.6, dt: 1.0 / 60.0, still: true, ghost: false, pointer: Some(rect.center()), pressed: k == 0, turn: Some(egui::vec2(2.0, -6.0)), slide: None, zoom: 0.0, to_middle: false, forward: 0.0, keys: [0.0; 3], speed: 10.0, map: [-32.0, -32.0, 32.0, 32.0] }, false);
                }
                h.run_steps(3);
                h.render().expect("rendered").save(dir.join(format!("make-rocks-lowest-{}.png", on.to_lowercase()))).unwrap();
                form(&mut h).seat = Default::default();
            }
            // As wide as the slider goes.
            for (name, material) in [("Great burst", Material::Ice), ("Needles", Material::Sandstone), ("Columns", Material::Basalt)] {
                press(&h, name);
                h.run_steps(3);
                let r = &mut form(&mut h).set().recipe;
                (r.material, r.width, r.height) = (material, 256.0, 220.0);
                h.run_steps(6);
                h.render().expect("rendered").save(dir.join(format!("make-rocks-256-{material:?}.png").to_lowercase())).unwrap();
            }
            press(&h, "Field");
            h.run_steps(3);
        }
        // (Of blocks picked: what the list and the pickers do.)
        if look == "dark" {
            let of = |b: &str| Family { block: format!("minecraft:{b}"), slab: Some(format!("minecraft:{b}_slab")), stairs: Some(format!("minecraft:{b}_stairs")), parts: None };
            form(&mut h).set().recipe.blocks = Some(own_blocks(of("prismarine"), of("dark_prismarine")));
            h.run_steps(6);
            h.render().expect("rendered").save(dir.join("make-rocks-any-block.png")).unwrap();
        }
        press(&h, "Boulder");
        h.run_steps(3);
        // (A small one and a great one: how large the person is beside each.)
        for width in [5.0f32, 24.0].into_iter().filter(|_| look == "dark") {
            let r = &mut form(&mut h).set().recipe;
            (r.width, r.height) = (width, (width * 0.5).round());
            h.run_steps(6);
            h.render().expect("rendered").save(dir.join(format!("make-rocks-boulder-{width}.png"))).unwrap();
        }
    }
}

/// The rocks are shown on the ruled studio at first, or on the ground their
/// material belongs on: the choice is kept for the next time.
#[test]
fn what_they_are_shown_on_is_kept() {
    let mut h = open(ThemeChoice::Dark, 1.0);
    assert_eq!(form(&mut h).on_ground, Some(false));
    press(&h, "Ground");
    h.run_steps(3);
    assert_eq!(form(&mut h).on_ground, Some(true));
    h.get_all_by_label("Cancel").last().expect("a way out").click();
    h.run_steps(5);
    assert!(h.state().dialog.is_none());
    // (On its row, not on one of its own that the panel cuts.)
    let at = |l: &str| h.get_all_by_label(l).next().expect("among the tools").rect().center().y;
    assert!((at("Make rocks…") - at("Objects")).abs() < 2.0, "{} {}", at("Make rocks…"), at("Objects"));
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR") {
        h.render().expect("rendered").save(std::path::Path::new(&dir).join("make-rocks-tools.png")).unwrap();
    }
    h.get_all_by_label("Make rocks…").next().expect("among the tools").click();
    h.run_steps(10);
    assert_eq!(form(&mut h).on_ground, Some(true), "opened again from the tools");
}

/// The dialog says why rocks are too large, too many or too tall, and says
/// nothing of those it starts with.
#[test]
fn the_largest_say_why() {
    use massif_core::rock::boulder::LARGEST;
    let mut f = crate::make_rocks::RockForm::default();
    assert!(f.sets.iter().all(|s| s.remarks(257.0).is_empty()));
    let set = f.set();
    (set.recipe.width, set.recipe.height, set.mixed, set.count) = (LARGEST, 200.0, false, 1);
    assert_eq!(set.remarks(257.0).len(), 1, "{:?}", set.remarks(257.0));
    set.recipe.height = 300.0;
    set.count = 32;
    assert_eq!(set.remarks(257.0).len(), 3, "{:?}", set.remarks(257.0));
}

/// How long each size of each kind takes to make, and to put on the stage
/// (MASSIF_PERF).
#[test]
fn rocks_timed() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    use crate::tree_view::stage::{Order, What, set_down};
    let ctx = egui::Context::default();
    let all = [(Kind::Ice, Material::Ice, vec![10.0, 24.0, 40.0, 76.0, 96.0]), (Kind::Needle, Material::Basalt, vec![14.0, 30.0, 56.0]), (Kind::Boulder, Material::Granite, vec![6.0, 15.0, 24.0])];
    for (kind, material, widths) in all {
        for w in widths {
            let r = RockRecipe { fallen: 0.8, snow: 0.35, ..RockRecipe::new(kind, material, w, 3) };
            let (mut made, mut staged) = (f64::MAX, f64::MAX);
            let mut n = 0;
            for _ in 0..3 {
                let t = std::time::Instant::now();
                n = r.make("t").count();
                made = made.min(t.elapsed().as_secs_f64() * 1000.0);
                let o = Order { what: What::Rocks(vec![r.clone()]), shown: Default::default(), catalogue: None, conquest: false, seeds: 0 };
                let t = std::time::Instant::now();
                set_down(&ctx, &r, &o, true);
                staged = staged.min(t.elapsed().as_secs_f64() * 1000.0);
            }
            eprintln!("{kind:?} {w} wide: {n} blocks, made in {made:.1} ms, on the stage in {staged:.1} ms");
        }
    }
}
