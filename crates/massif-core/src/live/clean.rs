//! What of a map is one computer's own, taken out of what is shared: where
//! files lie on its disk.
//!
//! A node of a graph, a structure's recipe or a village's pack may name a
//! file by its path. Sent as it is, it would tell the others how one's
//! folders are called; taken in as it is, it would have one's computer read
//! any file another names, or a file of another computer over the network
//! (which on Windows gives that computer one's password's fingerprint). So
//! every path that is not simply under the map's folder is brought to its
//! file name, before it leaves and again as it comes in. One's own map keeps
//! the path it had.

use crate::hydro::tool::Made;
use crate::settlements::{Building, BuildingSource, Village};
use crate::structures::Structure;
use serde_json::Value;
use std::sync::Arc;

/// `path` without what is before its file name, when it leads out of the
/// folder it is read from; `None`: it may stay.
pub(super) fn path(path: &str) -> Option<String> {
    let b = path.trim_start().as_bytes();
    let rooted = matches!(b.first(), Some(b'/' | b'\\' | b'~')) || (b.len() > 1 && b[1] == b':' && b[0].is_ascii_alphabetic()) || path.contains("://");
    let parts = || path.split(['/', '\\']);
    if !rooted && !parts().any(|p| p.trim() == "..") && !path.contains('\0') {
        return None;
    }
    let last = parts().next_back().unwrap_or("");
    let last = if last.len() > 1 && last.as_bytes()[1] == b':' { &last[2..] } else { last };
    Some(if matches!(last.trim(), "." | ".." | "~") { String::new() } else { last.replace('\0', "") })
}

/// The keys of a graph's document that are read by people alone.
const WORDS: [&str; 6] = ["name", "title", "note", "text", "label", "description"];

/// The paths of a document brought to their file names.
pub(super) fn paths(v: &mut Value) {
    match v {
        Value::String(s) => {
            if let Some(new) = path(s) {
                *s = new;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(paths),
        Value::Object(o) => o.iter_mut().filter(|(k, v)| !(v.is_string() && WORDS.contains(&k.as_str()))).for_each(|(_, v)| paths(v)),
        _ => {}
    }
}

/// The numbers of a document with 15 digits: written and read again, on any
/// computer, they are the same (serde_json may read the last bits of one of
/// 17 digits otherwise).
pub(super) fn digits(v: &mut Value) {
    match v {
        Value::Number(n) if n.is_f64() => {
            if let Some(new) = n.as_f64().map(digits_of).and_then(serde_json::Number::from_f64) {
                *n = new;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(digits),
        Value::Object(o) => o.values_mut().for_each(digits),
        _ => {}
    }
}

fn digits_of(x: f64) -> f64 {
    if x.abs() < 1e-7 { 0.0 } else { format!("{x:.14e}").parse().unwrap_or(x) }
}

fn pack(p: &str) -> Option<String> {
    match p.strip_prefix("folder:") {
        Some(folder) => path(folder).map(|f| format!("folder:{f}")),
        None => path(p),
    }
}

pub(super) fn village(v: &Village) -> Village {
    let mut v = v.clone();
    for p in std::iter::once(&mut v.pack).chain(v.districts.iter_mut().map(|d| &mut d.pack)) {
        if let Some(new) = p.as_deref().and_then(pack) {
            *p = Some(new);
        }
    }
    v
}

pub(super) fn building(b: &Building) -> Building {
    let mut b = b.clone();
    let name = match &mut b.source {
        BuildingSource::Architecture { pack, .. } => pack,
        BuildingSource::Structure { asset } => asset,
    };
    if let Some(new) = pack(name) {
        *name = new;
    }
    b
}

pub(super) fn structure(s: &Arc<Structure>) -> Arc<Structure> {
    let recipe = s.recipe.as_ref().and_then(|r| {
        let mut v: Value = serde_json::from_str(r).ok()?;
        let before = v.clone();
        paths(&mut v);
        (v != before).then(|| v.to_string())
    });
    // What a path took names layers and trees by this map's own numbers.
    let took = s.laid.as_ref().is_some_and(|l| !(l.took.plants.is_empty() && l.took.stacked.is_empty() && l.took.trees.is_empty()));
    let style = s.laid.as_ref().map(|l| l.spec.style.clone().checked()).filter(|c| s.laid.as_ref().is_some_and(|l| l.spec.style != *c));
    let moved = s.entities.iter().any(|e| e.pos.iter().any(|&p| digits_of(p) != p));
    if recipe.is_none() && !moved && !took && style.is_none() {
        return s.clone();
    }
    let mut new = (**s).clone();
    if recipe.is_some() {
        new.recipe = recipe;
    }
    if let Some(l) = &mut new.laid {
        (l.took.plants, l.took.stacked, l.took.trees) = Default::default();
        if let Some(style) = style {
            l.spec.style = style;
        }
    }
    new.entities.iter_mut().flat_map(|e| &mut e.pos).for_each(|p| *p = digits_of(*p));
    Arc::new(new)
}

/// A river: the tool's settings kept with it.
pub(super) fn river(r: &Arc<Made>) -> Arc<Made> {
    let mut settings = r.settings.clone();
    paths(&mut settings);
    digits(&mut settings);
    if settings == r.settings {
        return r.clone();
    }
    let mut new = (**r).clone();
    new.settings = settings;
    Arc::new(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_out_of_the_maps_folder_is_brought_to_its_file_name() {
        for (from, to) in [("/Users/a/x.png", "x.png"), ("C:\\Users\\a\\x.png", "x.png"), ("\\\\host\\share\\x.png", "x.png"), ("//host/x.png", "x.png"), ("a/../../x.png", "x.png"), ("~/x.png", "x.png"), ("C:x.png", "x.png"), ("/a/..", ""), ("file:///etc/passwd", "passwd"), ("\\\\?\\C:\\x.png", "x.png")] {
            assert_eq!(path(from).as_deref(), Some(to), "{from}");
            assert_eq!(path(to), None, "{to} may stay");
        }
        for stays in ["x.png", "images/x.png", "", "massif:river", "minecraft:oak_log[axis=y]"] {
            assert_eq!(path(stays), None, "{stays}");
        }
    }

    #[test]
    fn numbers_read_again_as_they_were_written() {
        let mut seed = 7u64;
        for _ in 0..200_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let x = digits_of((seed >> 11) as f64 / (1u64 << 53) as f64 * 10f64.powi((seed % 16) as i32 - 5));
            let read: f64 = serde_json::from_str(&serde_json::to_string(&x).unwrap()).unwrap();
            assert_eq!(read.to_bits(), x.to_bits(), "{x}");
        }
    }
}
