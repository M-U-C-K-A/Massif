//! Undo and redo in the views: a stroke's draws its own tiles again and no
//! other, and the picture is the one a whole redraw gives.

use super::*;
use massif_core::voxel::{SculptMode, sculpt};
use massif_core::{Brush, TILE_AREA};

/// The window's width.
const W: usize = 1100;

type H = egui_kittest::Harness<'static, MassifApp>;

/// Until every view shows the map as it is, the word of the last step gone.
fn settle(h: &mut H) {
    let started = std::time::Instant::now();
    let mut quiet = 0;
    while quiet < 12 {
        assert!(started.elapsed().as_secs() < 240, "the views come up to date");
        h.state_mut().status = None;
        h.state_mut().view3d.forget_timing();
        h.step();
        let s = h.state();
        quiet = if s.map_cache.busy() || s.view3d.is_building() { 0 } else { quiet + 1 };
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The window (the map, the panels), and the image of the 3D View, once
/// neither changes any more (a fade, the 3D View's smooth edges a moment
/// after it stops, the heights read away from the frames).
fn pictures(h: &mut H) -> (Vec<u8>, Vec<u8>) {
    let mut last = (Vec::new(), Vec::new());
    for _ in 0..60 {
        settle(h);
        let window = h.render().expect("rendered").into_raw();
        let now = (window, h.state().view3d.read_back().expect("the 3D View is shown").2);
        if now == last {
            return now;
        }
        last = now;
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    panic!("the picture never settles");
}

/// The pixels that differ, and the rectangle they lie in, of images `w` wide.
fn differing(a: &[u8], b: &[u8], w: usize) -> (usize, [usize; 4]) {
    assert_eq!(a.len(), b.len());
    let at: Vec<usize> = a.chunks(4).zip(b.chunks(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
    let range = |f: &dyn Fn(usize) -> usize| (at.iter().map(|&i| f(i)).min().unwrap_or(0), at.iter().map(|&i| f(i)).max().unwrap_or(0));
    let ((x0, x1), (y0, y1)) = (range(&|i| i % w), range(&|i| i / w));
    (at.len(), [x0, y0, x1, y1])
}

#[test]
fn undo_shows_what_a_whole_redraw_shows() {
    let mut h: H = egui_kittest::Harness::builder().with_size(vec2(1100.0, 700.0)).with_pixels_per_point(1.0).with_step_dt(1.0 / 60.0).with_accessibility_check(false).wgpu().build_eframe(move |cc| {
        theme::install(&cc.egui_ctx);
        MassifApp::for_tests(generate(&GenParams { tiles_x: 6, tiles_z: 6, ..GenParams::default() }))
    });
    h.run_steps(3);
    h.state_mut().layout.activate(0);
    let cover = h.state_mut().doc.world.registry.add_cover(massif_core::registry::CoverDef::new("Red", [220, 30, 30], &[("minecraft:poppy", 1)], 0.8));
    h.state_mut().redraw_all();
    // The tile whose corner the edits meet, near the middle of the map.
    let bounds = h.state().doc.dimension().bounds().unwrap();
    let mid = TilePos::new((bounds.0.x + bounds.1.x) / 2, (bounds.0.z + bounds.1.z) / 2);
    let (x0, z0) = mid.origin();
    let ground = h.state().doc.dimension().ground().view(mid).unwrap().top.get(0);
    let on_tile = |doc: &mut Document, f: &(dyn Fn(usize, &mut massif_core::Tile) + Sync)| {
        doc.history.edit(&mut doc.world, 0).par_tiles([mid], mid.rect(), false, |_, _, tile| (0..TILE_AREA).for_each(|i| f(i, tile)));
    };
    type Edit<'a> = (&'a str, bool, &'a dyn Fn(&mut Document));
    let edits: [Edit; 7] = [
        ("raise", true, &|d| on_tile(d, &|i, t| t.top.set(i, t.top.get(i) + 25.0))),
        ("terrain", true, &|d| on_tile(d, &|i, t| t.terrain.set(i, 6))),
        ("cover", true, &|d| on_tile(d, &|i, t| t.cover.set(i, cover))),
        ("water", true, &|d| on_tile(d, &|i, t| t.fluid.set(i, t.top.get(i) as i16 + 12))),
        ("sculpture", true, &|d| {
            let mut edit = d.history.edit(&mut d.world, 0);
            assert!(sculpt(&mut edit, &Brush { radius: 22.0, ..Brush::default() }, [x0 as f32 + 4.0, ground + 20.0, z0 as f32 + 4.0], 1.0, SculptMode::Add) > 0);
        }),
        // Those draw the whole map again.
        ("the registry", false, &|d| {
            let mut reg = d.world.registry.clone();
            reg.terrains.iter_mut().for_each(|t| t.color = [t.color[2], t.color[0], t.color[1]]);
            d.history.set_settings(&mut d.world, None, Some(reg));
        }),
        ("a cave layer", false, &|d| {
            on_tile(d, &|i, t| t.top.set(i, t.top.get(i) - 9.0));
            d.history.edit(&mut d.world, 0).set_caves(massif_core::caves::CaveLayers::new(vec![massif_core::caves::CaveDef::vanilla("Caves", 3, -64, 320, 63)]));
        }),
    ];
    for (name, in_place, edit) in edits {
        let first = pictures(&mut h);
        {
            let doc = &mut h.state_mut().doc;
            doc.history.begin(name, 0);
            edit(doc);
            doc.commit();
        }
        if !in_place {
            h.state_mut().redraw_all();
        }
        let edited = pictures(&mut h);
        if name != "a cave layer" {
            assert!(differing(&first.0, &edited.0, W).0 > 20, "{name} shows");
        }
        for (redo, then) in [(false, &first), (true, &edited), (false, &first)] {
            assert_eq!(h.state().doc.history.next_is_in_place(redo, 0), in_place, "{name}");
            let ctx = h.ctx.clone();
            h.state_mut().map_history(&ctx, redo);
            h.step();
            let shown = pictures(&mut h);
            h.state_mut().redraw_all();
            let whole = pictures(&mut h);
            let what = if redo { "redone" } else { "undone" };
            if shown != whole
                && let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from)
            {
                for (kind, image) in [("shown", &shown.0), ("whole", &whole.0)] {
                    image::save_buffer(dir.join(format!("undo-{kind}.png")), image, W as u32, (image.len() / 4 / W) as u32, image::ColorType::Rgba8).unwrap();
                }
            }
            let wide = h.state().view3d.read_back().unwrap().0 as usize;
            assert_eq!(differing(&shown.0, &whole.0, W).0, 0, "{name} {what}: the window, {:?}", differing(&shown.0, &whole.0, W));
            assert_eq!(differing(&shown.1, &whole.1, wide).0, 0, "{name} {what}: the 3D View");
            assert_eq!(differing(&shown.1, &then.1, wide).0, 0, "{name} {what}: the 3D View as it was");
        }
    }
}

/// Of a map larger than the view, a stroke undone leaves the tiles away from
/// it as they are drawn.
#[test]
fn undoing_a_stroke_leaves_the_rest_of_the_map_drawn() {
    let mut h: H = egui_kittest::Harness::builder().with_size(vec2(1100.0, 700.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |cc| {
        theme::install(&cc.egui_ctx);
        MassifApp::for_tests(generate(&GenParams { tiles_x: 10, tiles_z: 10, ..GenParams::default() }))
    });
    settle(&mut h);
    let corner = h.state().doc.dimension().bounds().unwrap().0;
    let far: Vec<TilePos> = h.state().doc.dimension().ground().positions().filter(|t| (t.x - corner.x).max(t.z - corner.z) > 1).collect();
    let doc = &mut h.state_mut().doc;
    doc.history.begin("Raise", 0);
    doc.history.edit(&mut doc.world, 0).par_tiles([corner], corner.rect(), false, |_, _, t| t.top.fill(90.0));
    doc.commit();
    settle(&mut h);
    for redo in [false, true] {
        let ctx = h.ctx.clone();
        let read = h.state().map_cache.read_tiles();
        assert!(!read.is_empty(), "tiles are kept read");
        h.state_mut().map_history(&ctx, redo);
        let dirty = h.state_mut().doc.take_dirty();
        assert_eq!(dirty, [corner]);
        let s = h.state_mut();
        s.map_cache.invalidate(&dirty);
        let kept = s.map_cache.read_tiles();
        assert!(far.iter().filter(|t| read.contains(t)).all(|t| kept.contains(t)), "the rest is not read again");
        settle(&mut h);
    }
}
