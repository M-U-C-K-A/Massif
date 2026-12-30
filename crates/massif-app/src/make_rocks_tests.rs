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
    h.get_by_label("Boulder").click();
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

/// Spikes of any material: one ready-made brings the shape that suits it, the
/// shape can then be another, and the rocks made keep both.
#[test]
fn spikes_of_any_material_and_shape() {
    use massif_core::rock::boulder::Shape;
    let mut h = open(ThemeChoice::Dark, 1.0);
    h.get_by_label("Spikes").click();
    h.run_steps(3);
    for (name, material, shape) in [("Basalt columns", Material::Basalt, Shape::Columns), ("Sandstone needles", Material::Sandstone, Shape::Needles), ("Granite fangs", Material::PinkGranite, Shape::Blunt)] {
        h.get_by_label(name).click();
        h.run_steps(4);
        let r = form(&mut h).set().recipe.clone();
        assert_eq!((r.kind, r.material, r.shape.unwrap_or(r.material.shape())), (Kind::Needle, material, shape), "{name}");
    }
    form(&mut h).set().recipe.shape = Some(Shape::Columns);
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
            h.get_by_label(name).click();
            h.run_steps(6);
            h.render().expect("rendered").save(dir.join(format!("make-rocks-{look}-{}.png", name.to_lowercase().replace(' ', "-")))).unwrap();
        }
        for name in ["Basalt columns", "Sandstone needles", "Granite fangs"].into_iter().filter(|_| look == "dark") {
            h.get_by_label("Spikes").click();
            h.run_steps(3);
            h.get_by_label(name).click();
            h.run_steps(6);
            h.render().expect("rendered").save(dir.join(format!("make-rocks-{}.png", name.to_lowercase().replace(' ', "-")))).unwrap();
        }
        // (Of blocks picked: what the list and the pickers do.)
        if look == "dark" {
            let of = |b: &str| Family { block: format!("minecraft:{b}"), slab: Some(format!("minecraft:{b}_slab")), stairs: Some(format!("minecraft:{b}_stairs")), parts: None };
            form(&mut h).set().recipe.blocks = Some(own_blocks(of("prismarine"), of("dark_prismarine")));
            h.run_steps(6);
            h.render().expect("rendered").save(dir.join("make-rocks-any-block.png")).unwrap();
        }
        h.get_by_label("Boulder").click();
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
