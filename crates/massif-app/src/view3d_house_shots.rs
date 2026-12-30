//! Every house of the Medieval pack up close in the 3D view: each built at
//! its four turns on flat land, each turn seen from its four sides, a sheet
//! of sixteen views a house (with MASSIF_SNAPSHOT_DIR, needs the game's
//! jar). The sheet's rows are the turns (0, 1, 2, 3 quarters), its columns
//! the sides the camera stands on (north, east, south, west).

use super::tests::harness_with;
use super::*;
use massif_core::generate::{GenParams, Landform, generate};

/// A house's blocks turned `turn` quarters, standing on `floor` with its
/// middle at `(cx, cz)`: a structure of its own.
fn house_at(id: u32, blocks: &[([i32; 3], String)], turn: u8, cx: i32, cz: i32, floor: i32) -> massif_core::structures::Structure {
    use massif_core::structures::{Section, Structure};
    let turned: Vec<([i32; 3], String)> = blocks.iter().map(|(p, s)| (massif_structures::geom::place(*p, [0, 0, 0], turn), massif_core::objects::transform_state(s, turn, false))).collect();
    let lo = [0, 2].map(|a| turned.iter().map(|(p, _)| p[a]).min().unwrap_or(0));
    let hi = [0, 2].map(|a| turned.iter().map(|(p, _)| p[a]).max().unwrap_or(0));
    let (ox, oz) = (cx - (lo[0] + hi[0]) / 2, cz - (lo[1] + hi[1]) / 2);
    // The grammar's ground floor is y 0, its foundation two below.
    let mut palette: Vec<String> = Vec::new();
    let mut sections: std::collections::BTreeMap<[i32; 3], Vec<(u16, u16)>> = std::collections::BTreeMap::new();
    for (p, state) in &turned {
        let (x, y, z) = (p[0] + ox, p[1] + floor - 3, p[2] + oz);
        let k = palette.iter().position(|q| q == state).unwrap_or_else(|| {
            palette.push(state.clone());
            palette.len() - 1
        });
        sections.entry([x.div_euclid(16), y.div_euclid(16), z.div_euclid(16)]).or_default().push((Section::index(x, y, z), k as u16));
    }
    let mut st = Structure {
        id,
        name: format!("House {id}"),
        kind: "test".into(),
        seed: 0,
        palette,
        sections: sections.into_iter().map(|(pos, mut blocks)| {
            blocks.sort();
            blocks.dedup_by_key(|b| b.0);
            Section { pos, blocks }
        }).collect(),
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
        min: [0; 3],
        max: [0; 3],
        waterlog: false,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: massif_core::structures::StructureSource::User,
        recipe: None,
        ground: Vec::new(),
        owner: None,
        wild: Vec::new(),
        way: Vec::new(), link: None, wet: Vec::new(), laid: None,
    };
    st.finish();
    st
}

#[test]
fn every_medieval_house_at_every_turn_from_every_side() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("houses")) else {
        return;
    };
    if massif_assets::find_jars().is_empty() {
        eprintln!("needs Minecraft: skipping");
        return;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let only = std::env::var("MASSIF_HOUSES").ok();
    // The grammar's houses, then the user's own, read as the pack reads
    // them (their panes joined to their walls).
    let mut all = massif_structures::village::medieval::house_variants();
    let theirs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../massif-structures/assets/medieval/house");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&theirs).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "schem")).collect();
    files.sort();
    for path in files {
        let f = path.file_stem().unwrap().to_string_lossy().into_owned();
        let plan = massif_structures::village::pack::plan_of(&path).unwrap();
        all.push((format!("user_{f}"), plan.blocks.into_iter().filter(|b| !b.1.ends_with(":air") && !b.1.contains("structure_void")).map(|b| (b.0, b.1)).collect()));
    }
    let variants: Vec<_> = all.into_iter().filter(|(n, _)| only.as_deref().is_none_or(|o| o.split(',').any(|w| n.contains(w)))).collect();
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.set_size(egui::vec2(1600.0, 900.0));
    h.run_steps(3);
    let spacing = 40;
    let floor;
    let base;
    {
        let app = h.state_mut();
        let mut world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Flat, ..GenParams::default() });
        let (lo, _) = world.dims[0].bounds().unwrap();
        base = [lo.x * 128 + 48, lo.z * 128 + 48];
        floor = world.dims[0].ground().view(TilePos::containing(0, 0)).map_or(64, |v| v.top.get(massif_core::coords::local_index(0, 0)).floor() as i32);
        for (i, (_, blocks)) in variants.iter().enumerate() {
            for turn in 0..4u8 {
                let (cx, cz) = (base[0] + (i % 5) as i32 * spacing * 4 + turn as i32 * spacing, base[1] + (i / 5) as i32 * spacing);
                let st = house_at(10_000 + (i * 4) as u32 + turn as u32, blocks, turn, cx, cz, floor);
                world.dims[0].structures.push(std::sync::Arc::new(st));
            }
        }
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        let id = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
        app.layout.current_mut().maximized = Some(id);
    }
    h.run_steps(5);
    // The game's textures (a resource pack's with MASSIF_TEXTURE_PACK).
    super::view3d_structure_shots::load_blocks(&mut h, crate::textures::test_pack());
    {
        let app = h.state_mut();
        app.view3d.mode = crate::map_render::MapMode::TrueColour;
        app.view3d.invalidate_all();
        let areas: Vec<_> = app.slots3d.keys().copied().collect();
        for id in areas {
            app.slot3d(id).mode = crate::map_render::MapMode::TrueColour;
            app.slot3d(id).invalidate_all();
            app.layout.view3d.insert(id, crate::layout::View3dLook { mode: crate::map_render::MapMode::TrueColour, water: true });
        }
    }
    h.run_steps(8);
    let (tw, th) = (640u32, 360u32);
    for (i, (name, blocks)) in variants.iter().enumerate() {
        // Far enough to see the whole house, its roof too.
        let extent = (0..3).map(|a| blocks.iter().map(|(p, _)| p[a]).max().unwrap_or(0) - blocks.iter().map(|(p, _)| p[a]).min().unwrap_or(0)).max().unwrap_or(10) as f32;
        let mut sheet = image::RgbaImage::new(tw * 4, th * 4);
        for turn in 0..4u32 {
            let (cx, cz) = (base[0] + (i % 5) as i32 * spacing * 4 + turn as i32 * spacing, base[1] + (i / 5) as i32 * spacing);
            for side in 0..4u32 {
                {
                    let app = h.state_mut();
                    let doc = &app.doc;
                    for v in std::iter::once(&mut app.view3d).chain(app.extra3d.iter_mut()) {
                        v.go_to(doc, cx as f64 + 0.5, cz as f64 + 0.5, false);
                        v.camera.target[1] = floor as f64 + std::env::var("MASSIF_HOUSE_LIFT").ok().and_then(|d| d.parse().ok()).unwrap_or((extent * 0.3).max(4.0) as f64);
                        v.camera.yaw = side as f32 * std::f32::consts::FRAC_PI_2;
                        v.camera.pitch = std::env::var("MASSIF_HOUSE_PITCH").ok().and_then(|d| d.parse().ok()).unwrap_or(0.28);
                        v.camera.distance = std::env::var("MASSIF_HOUSE_DISTANCE").ok().and_then(|d| d.parse().ok()).unwrap_or((extent * 1.55).max(19.0));
                    }
                }
                let busy = |app: &MassifApp| [&app.view3d].into_iter().chain(&app.extra3d).any(|v| v.pending() > 0 || v.building());
                let mut waited = 0;
                while (waited < 30 || busy(h.state())) && waited < 6000 {
                    h.step();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    waited += 1;
                }
                h.run_steps(4);
                let img = h.render().unwrap();
                // The 3D view, under the app's bars.
                let (w, hh) = (img.width(), img.height());
                let top = 110.min(hh / 4);
                let crop = image::imageops::crop_imm(&img, 0, top, w, hh - top - 10).to_image();
                if std::env::var_os("MASSIF_HOUSE_FULL").is_some() {
                    crop.save(dir.join(format!("{name}-turn{turn}-side{side}.png"))).unwrap();
                }
                let small = image::imageops::resize(&crop, tw, th, image::imageops::FilterType::Triangle);
                image::imageops::overlay(&mut sheet, &small, (side * tw) as i64, (turn * th) as i64);
            }
        }
        sheet.save(dir.join(format!("{name}.png"))).unwrap();
        eprintln!("{name}");
    }
}
