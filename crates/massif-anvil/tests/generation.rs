//! What the steps that make a map cost, one after the other as somebody
//! makes one: the land, its ground painted by the rules, Populate, a layer of
//! caves, the export. Run by hand, on every thread:
//!
//! ```text
//! cargo test --release -p massif-anvil --test generation -- --ignored --nocapture
//! ```
//!
//! MASSIF_TILES (16) is the map's side, in tiles of 128 blocks;
//! MASSIF_WP_WORLD a `.world` of WorldPainter to import, and export, too.
//! Each line: the wall and processor time, the billions of instructions (on
//! a Mac), the most memory held so far, and a digest of the map or of the
//! region files, the same for two builds that make the same thing.

#![cfg(unix)]

use massif_anvil::{ExportOptions, Progress, Target, export};
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::history::History;
use massif_core::{World, auto, populate};
use std::hash::{DefaultHasher, Hasher};
use std::path::Path;
use std::time::Instant;

/// Processor seconds, billions of instructions, the most memory (MB).
fn usage() -> (f64, f64, f64) {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    let time = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    let cpu = time(u.ru_utime) + time(u.ru_stime);
    #[cfg(target_os = "macos")]
    {
        let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
        unsafe { libc::proc_pid_rusage(std::process::id() as i32, libc::RUSAGE_INFO_V4, (&raw mut info).cast()) };
        (cpu, info.ri_instructions as f64 / 1e9, info.ri_lifetime_max_phys_footprint as f64 / 1048576.0)
    }
    #[cfg(not(target_os = "macos"))]
    (cpu, 0.0, u.ru_maxrss as f64 / 1024.0)
}

/// Runs `f`, and says what it took and the digest it gives of what it made.
fn step<T>(name: &str, f: impl FnOnce() -> T, digest: impl FnOnce(&T) -> u64) -> T {
    let (t, before) = (Instant::now(), usage());
    let made = f();
    let (wall, after) = (t.elapsed().as_secs_f64(), usage());
    let digest = digest(&made);
    eprintln!("{name:<34} {wall:>7.2} s wall {:>7.2} s CPU {:>8.2} G {:>6.0} MB  {digest:016x}", after.0 - before.0, after.1 - before.1, after.2);
    made
}

/// Every tile of every level of the map, as kept, by place.
fn tiles(world: &World) -> u64 {
    let mut h = DefaultHasher::new();
    for level in world.dims.iter().flat_map(|d| &d.levels) {
        let mut at: Vec<_> = level.positions().collect();
        at.sort_unstable_by_key(|p| (p.z, p.x));
        for p in at {
            h.write_i32(p.x);
            h.write_i32(p.z);
            h.write(&level.view(p).unwrap().encode());
        }
    }
    h.finish()
}

/// The region files of `dir`, by name, but for the time they were written.
fn regions(dir: &Path) -> u64 {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "mca")).collect();
    names.sort();
    let mut h = DefaultHasher::new();
    for path in names {
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[4096..8192].fill(0);
        h.write(path.file_name().unwrap().as_encoded_bytes());
        h.write(&bytes);
    }
    h.finish()
}

fn export_it(name: &str, world: &World) {
    let dir = std::env::temp_dir().join(format!("massif-generation-{}", std::process::id()));
    for version in ["1.21.11", "1.12.2"] {
        let options = ExportOptions { target: Target::release(version).unwrap(), overwrite: true, ..ExportOptions::default() };
        step(&format!("{name}, for {version}"), || export(world, &dir, &options, &Progress::default()).unwrap(), |_| regions(&dir.join(options.target.region_dir())));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore]
fn a_map_from_end_to_end() {
    let n: i32 = std::env::var("MASSIF_TILES").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    for landform in [Landform::Mountains, Landform::Islands] {
        eprintln!("{landform:?}, {0} × {0} blocks", n * 128);
        let mut world = step("the land", || generate(&GenParams { tiles_x: n, tiles_z: n, landform, seed: 7, ..GenParams::default() }), tiles);
        let sea = world.meta.sea_level;
        let mut history = History::new(4);
        step(
            "painted by the rules",
            || {
                history.begin("paint", 0);
                let base = auto::base_terrain(&world.dims[0], &world.registry);
                let rules = auto::AutoRules::default();
                let reg = world.registry.clone();
                let reader = auto::Reader::new(&rules, &reg, sea).with_base(base);
                auto::paint_over_the_map(&mut history.edit(&mut world, 0), &reader);
                history.commit();
            },
            |_| 0,
        );
        eprintln!("  {:016x}", tiles(&world));
        step(
            "Populate",
            || {
                history.begin("populate", 0);
                let reg = world.registry.clone();
                let laid = populate::lay(&mut history.edit(&mut world, 0), &reg, &auto::AutoRules::default(), sea, &populate::Settings::default(), None, &Default::default());
                history.commit();
                if let Some(r) = laid.registry {
                    world.registry = r;
                }
            },
            |_| 0,
        );
        eprintln!("  {:016x}", tiles(&world));
        drop(history);
        export_it("exported", &world);
        let dim = &mut world.dims[0];
        dim.caves = massif_core::caves::CaveLayers::new(vec![massif_core::caves::CaveDef::vanilla("Caves", 3, dim.min_y, dim.max_y, sea)]);
        let mut history = History::new(1);
        history.begin("caves", 0);
        massif_core::ops::fill_caves(&mut history.edit(&mut world, 0), 1);
        history.commit();
        drop(history);
        export_it("exported with caves", &world);
    }
}

/// A tree of each species, at each of its sizes, grown and laid.
#[test]
#[ignore]
fn trees_grown() {
    use massif_core::treegen::{TreePreset, TreeScale, grow};
    for scale in TreeScale::ALL {
        for preset in TreePreset::ALL {
            step(
                &format!("8 {} {}", preset.name(), scale.name()),
                || (0..8u64).map(|seed| grow(&massif_core::treegen::TreeParams { seed, ..preset.params_at(scale) }, "t")).collect::<Vec<_>>(),
                |made| {
                    let mut h = DefaultHasher::new();
                    for d in made {
                        d.blocks.iter().for_each(|&k| h.write(d.palette[k as usize].as_bytes()));
                    }
                    h.finish()
                },
            );
        }
    }
}

#[test]
#[ignore]
fn a_worldpainter_map() {
    let Some(path) = std::env::var_os("MASSIF_WP_WORLD") else { return };
    let (world, _) = step("imported", || massif_legacy::import_world(Path::new(&path), None).unwrap(), |w| tiles(&w.0));
    if std::env::var_os("MASSIF_NO_EXPORT").is_none() {
        export_it("exported", &world);
    }
}
