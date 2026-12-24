//! The settings of a map ([`WorldMeta`]) as they are shared: one by one,
//! and the terrain graphs node by node and setting by setting, so that two
//! people who change two nodes both keep what they did.

use super::clean;
use crate::world::WorldMeta;
use serde_json::{Map, Value};

/// The settings that are the map's, the same for all.
const SHARED: [&str; 18] = ["name", "seed", "spawn", "sea_level", "lava", "graph", "terrain_graph", "area_graphs", "ores", "gradients", "path_styles", "fill", "paint_rules", "palette", "smooth", "cover_steep", "animation", "export_rules"];

/// Those that are each person's own: how they look at the map, what is on
/// their disk, and their copy's own history.
#[cfg(test)]
const OWN: [&str; 10] = ["render_traced", "render_style", "fly", "cameras", "references", "map_id", "head", "region", "export_choices", "import_report"];

/// Those compared inside.
const GRAPHS: [&str; 3] = ["graph", "terrain_graph", "area_graphs"];

/// Where a graph's editor looks, in its `editor`: each person's own.
const LOOKS: [&str; 5] = ["view", "viewer", "viewers", "graphs", "no_snap"];

/// The graphs in the value of setting `key`.
fn graphs_in<'a>(key: &str, v: &'a mut Value) -> Vec<(String, &'a mut Map<String, Value>)> {
    let Value::Object(o) = v else { return Vec::new() };
    if key == "area_graphs" {
        return o.iter_mut().filter_map(|(k, g)| Some((k.clone(), g.as_object_mut()?))).collect();
    }
    if GRAPHS.contains(&key) { vec![(String::new(), o)] } else { Vec::new() }
}

/// Take where one looks out of the graphs of `v`; what was taken, by graph.
fn take_looks(key: &str, v: &mut Value) -> Vec<(String, Map<String, Value>)> {
    let mut out = Vec::new();
    for (name, g) in graphs_in(key, v) {
        let Some(editor) = g.get_mut("editor").and_then(Value::as_object_mut) else { continue };
        let looks: Map<String, Value> = LOOKS.iter().filter_map(|k| Some(((*k).to_owned(), editor.remove(*k)?))).collect();
        if editor.is_empty() {
            g.remove("editor");
        }
        if !looks.is_empty() {
            out.push((name, looks));
        }
    }
    out
}

fn give_looks(key: &str, v: &mut Value, looks: Vec<(String, Map<String, Value>)>) {
    let mut graphs = graphs_in(key, v);
    for (name, looks) in looks {
        if let Some((_, g)) = graphs.iter_mut().find(|g| g.0 == name)
            && let Some(editor) = g.entry("editor").or_insert_with(|| Value::Object(Map::new())).as_object_mut()
        {
            editor.extend(looks);
        }
    }
}

/// How deep a graph is compared: `area_graphs`, the area, `components`, the
/// component, its `nodes`, the node, its `params`, the setting.
const DEEP: usize = 10;

/// Every setting is one or the other: one added to the map does not compile
/// until it is thought of here.
#[allow(dead_code)]
fn every_setting(m: WorldMeta) {
    let WorldMeta { name: _, seed: _, spawn: _, sea_level: _, lava: _, graph: _, terrain_graph: _, area_graphs: _, ores: _, gradients: _, path_styles: _, fill: _, paint_rules: _, palette: _, smooth: _, cover_steep: _, animation: _, export_rules: _, render_traced: _, render_style: _, fly: _, cameras: _, references: _, map_id: _, head: _, region: _, export_choices: _, import_report: _ } = m;
}

fn raw(meta: &WorldMeta) -> Map<String, Value> {
    match serde_json::to_value(meta) {
        Ok(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

fn cleaned(key: &str, mut v: Value) -> Value {
    if GRAPHS.contains(&key) {
        clean::paths(&mut v);
        take_looks(key, &mut v);
    }
    clean::digits(&mut v);
    v
}

/// The settings shared, as they are sent.
pub(super) fn shared(meta: &WorldMeta) -> Value {
    Value::Object(raw(meta).into_iter().filter(|(k, _)| SHARED.contains(&k.as_str())).map(|(k, v)| { let v = cleaned(&k, v); (k, v) }).collect())
}

/// A setting another may change.
pub(super) fn may(path: &[String]) -> bool {
    path.first().is_some_and(|k| SHARED.contains(&k.as_str())) && path.len() <= DEEP && (path.len() == 1 || GRAPHS.contains(&path[0].as_str()))
}

pub(super) type Changed = (Vec<String>, Option<Value>, Option<Value>);

/// What differs: where, what it was, what it is.
pub(super) fn diff(was: &WorldMeta, is: &WorldMeta) -> Vec<Changed> {
    let mut out = Vec::new();
    let empty = Map::new();
    let (was, is) = (shared(was), shared(is));
    compare(&mut Vec::new(), was.as_object().unwrap_or(&empty), is.as_object().unwrap_or(&empty), &mut out);
    out
}

fn compare(path: &mut Vec<String>, was: &Map<String, Value>, is: &Map<String, Value>, out: &mut Vec<Changed>) {
    for key in was.keys().chain(is.keys().filter(|k| !was.contains_key(*k))) {
        let (a, b) = (was.get(key), is.get(key));
        if a == b {
            continue;
        }
        path.push(key.clone());
        match (a, b) {
            (Some(Value::Object(a)), Some(Value::Object(b))) if path.len() < DEEP && GRAPHS.contains(&path[0].as_str()) => compare(path, a, b, out),
            _ => out.push((path.clone(), a.cloned(), b.cloned())),
        }
        path.pop();
    }
}

/// The value at `path` of the settings `shared` read.
pub(super) fn get(shared: &Value, path: &[String]) -> Option<Value> {
    path.iter().try_fold(shared, |v, k| v.get(k)).cloned()
}

fn set(root: &mut Value, path: &[String], value: Option<Value>) -> bool {
    let Some((last, before)) = path.split_last() else { return false };
    let at = before.iter().try_fold(&mut *root, |v, k| v.get_mut(k)).and_then(Value::as_object_mut);
    let Some(at) = at else { return value.is_none() };
    match value {
        Some(mut v) => {
            if GRAPHS.contains(&path[0].as_str()) {
                clean::paths(&mut v);
            }
            clean::digits(&mut v);
            at.insert(last.clone(), v);
        }
        None => {
            at.remove(last);
        }
    }
    // Wherever they were put in.
    if let Some(v) = root.get_mut(&path[0]) {
        take_looks(&path[0], v);
    }
    true
}

/// Give the settings what `changes` say; the paths of those that could not
/// be: what they are part of is gone, or they do not read.
pub(super) fn apply<'a>(meta: &mut WorldMeta, changes: &[(&'a Vec<String>, Option<Value>)]) -> Vec<&'a Vec<String>> {
    let mut lost = Vec::new();
    let mut root = Value::Object(raw(meta));
    let mut all = root.clone();
    for (path, value) in changes {
        if !may(path) || !set(&mut all, path, value.clone()) {
            lost.push(*path);
        }
    }
    if let Ok(new) = serde_json::from_value(all) {
        *meta = new;
        return lost;
    }
    // One does not read as what it is: each on its own, without it.
    for (path, value) in changes.iter().filter(|(p, _)| may(p)) {
        let mut with = root.clone();
        if !set(&mut with, path, value.clone()) {
            continue;
        }
        match serde_json::from_value(with.clone()) {
            Ok(new) => (*meta, root) = (new, with),
            Err(_) => lost.push(*path),
        }
    }
    lost
}

/// Take the shared settings of `from`, keeping one's own, and the paths of
/// one's own computer where the rest is the same.
pub(super) fn adopt(to: &mut WorldMeta, from: &WorldMeta) {
    let mut mine = raw(to);
    let theirs = raw(from);
    for key in SHARED {
        match theirs.get(key) {
            None => {
                mine.remove(key);
            }
            Some(want) => match mine.get_mut(key) {
                Some(have) => {
                    let looks = take_looks(key, have);
                    keep(have, want, key);
                    give_looks(key, have, looks);
                }
                None => {
                    mine.insert(key.to_owned(), want.clone());
                }
            },
        }
    }
    if let Ok(new) = serde_json::from_value(Value::Object(mine)) {
        *to = new;
    }
}

fn keep(have: &mut Value, want: &Value, key: &str) {
    if have == want || cleaned(key, have.clone()) == *want {
        return;
    }
    match (&mut *have, want) {
        (Value::Object(a), Value::Object(b)) => {
            a.retain(|k, _| b.contains_key(k));
            for (k, v) in b {
                match a.get_mut(k) {
                    Some(old) => keep(old, v, key),
                    None => {
                        a.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        _ => *have = want.clone(),
    }
}

/// The settings a map starts with for someone who joins: the shared ones.
pub(super) fn from_shared(v: &Value) -> Option<WorldMeta> {
    let o = v.as_object()?;
    if !o.keys().all(|k| SHARED.contains(&k.as_str())) {
        return None;
    }
    let mut v = Value::Object(o.iter().map(|(k, v)| (k.clone(), cleaned(k, v.clone()))).collect());
    v.as_object_mut()?.entry("name").or_insert_with(|| "".into());
    serde_json::from_value(v).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_one_looks_in_a_graph_is_ones_own() {
        let graph = |x: i32, folded: &str| Some(serde_json::json!({"nodes": {"a": {"file": "/me/x.png"}}, "editor": {"view": [x, 0, 1], "folded": [folded]}}));
        let mut mine = WorldMeta { terrain_graph: graph(5, "a"), ..WorldMeta::default() };
        mine.area_graphs.insert(3, serde_json::json!({"nodes": {}, "editor": {"viewer": 1}}));
        let mut theirs = WorldMeta { terrain_graph: graph(9, "a"), area_graphs: mine.area_graphs.clone(), ..WorldMeta::default() };
        assert!(diff(&mine, &theirs).is_empty());
        theirs.terrain_graph = graph(9, "b");
        let changes = diff(&mine, &theirs);
        assert_eq!(changes.len(), 1);
        let shared = from_shared(&shared(&theirs)).unwrap();
        assert!(!serde_json::to_string(&shared).unwrap().contains("view"));
        adopt(&mut mine, &shared);
        assert_eq!(mine.terrain_graph, graph(5, "b"));
        assert_eq!(mine.area_graphs[&3]["editor"]["viewer"], 1);
        // Nor does another put theirs in.
        let path = vec!["terrain_graph".to_owned(), "editor".to_owned(), "view".to_owned()];
        let mut all = shared.clone();
        apply(&mut all, &[(&path, Some(serde_json::json!([1, 2, 3])))]);
        assert_eq!(all, shared);
    }

    #[test]
    fn every_setting_is_shared_or_ones_own() {
        for k in raw(&crate::world::World::new(WorldMeta::default()).meta).keys() {
            assert!(SHARED.contains(&k.as_str()) != OWN.contains(&k.as_str()), "{k}");
        }
    }
}
