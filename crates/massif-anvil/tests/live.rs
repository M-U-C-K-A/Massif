//! A map several people worked on together exports the same from every copy,
//! byte for byte, but for the time of the export.

#[path = "../../massif-core/tests/live_harness/mod.rs"]
mod live_harness;

use live_harness::*;
use massif_anvil::{export, ExportOptions, Progress};
use std::collections::BTreeMap;
use std::path::Path;

/// A `level.dat` unpacked, the moment it was written left out.
fn without_its_time(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(bytes), &mut out).unwrap();
    let key = b"LastPlayed";
    let at = out.windows(key.len()).position(|w| w == key).expect("it says when") + key.len();
    out[at..at + 8].fill(0);
    out
}

fn files(dir: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for e in std::fs::read_dir(at).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(dir, &p, out);
        } else {
            let mut bytes = std::fs::read(&p).unwrap();
            if p.file_name().is_some_and(|n| n == "level.dat") {
                bytes = without_its_time(&bytes);
            }
            // The second sector of a region is when each chunk was written.
            if p.extension().is_some_and(|e| e == "mca") && !bytes.is_empty() {
                bytes[4096..8192].fill(0);
            }
            out.insert(p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), bytes);
        }
    }
}

#[test]
fn copies_worked_on_together_export_the_same() {
    let base = std::env::temp_dir().join(format!("massif-live-{}", std::process::id()));
    let runs = std::env::var("MASSIF_LIVE_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    for seed in 0..runs {
        let mut room = Room::new(small_map(), 3);
        at_random(&mut room, 7000 + seed, 150);
        room.same().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let mut first: Option<BTreeMap<String, Vec<u8>>> = None;
        for (i, p) in room.0.iter_mut().enumerate() {
            let dir = base.join(format!("{seed}-{i}"));
            export(&p.world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
            let mut all = BTreeMap::new();
            files(&dir, &dir, &mut all);
            assert!(all.keys().any(|k| k.ends_with(".mca")), "it holds land");
            match &first {
                None => first = Some(all),
                Some(f) => {
                    assert!(f.keys().eq(all.keys()), "seed {seed}, person {i}: files");
                    for (k, v) in f {
                        assert!(all[k] == *v, "seed {seed}, person {i}: {k} differs");
                    }
                }
            }
        }
    }
    std::fs::remove_dir_all(&base).ok();
}
