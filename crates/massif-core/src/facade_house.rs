//! A building of cells drawn by the facades' rules ([`crate::facade::Cells`])
//! in place of the game's timber-framed house ([`crate::house`]): one whose
//! blocks are Conquest Reforged's and that has a style.

use crate::facade::{Cells, Home, Kind, STYLES, Unit};
use crate::house::rule_key;
use crate::settlements::{Building, BuildingSource, Cell, CellKind, Id};
use std::collections::HashMap;

/// The mod whose blocks the rules are written in.
pub const MOD: &str = "conquest";

/// The setting of a building that says its style, by its number in
/// [`STYLES`] (none, or 0: the blocks of the game swapped for the mod's).
pub const STYLE: &str = "facade";

/// The setting of a house a village laid by its town's rules: the bits of
/// `Cells::rule` ([`crate::facade::homes`]).
pub const RULE: &str = "facade rule";

/// The style a building is drawn in, if it is.
pub fn style(b: &Building) -> Option<u8> {
    let modded = b.materials.as_ref().and_then(|m| m.modded.as_deref());
    let style = b.params.get(STYLE).copied().unwrap_or_default() as u8;
    (modded == Some(MOD) && !b.cells.is_empty() && STYLES.iter().any(|s| s.0 == style)).then_some(style)
}

/// Draw `b` in the mod's blocks and `style`, or (None) in the game's.
pub fn set_style(b: &mut Building, style: Option<u8>) {
    let mut m = b.materials.take().unwrap_or_default();
    match style {
        Some(s) => {
            m.modded = Some(MOD.to_owned());
            b.params.insert(STYLE.into(), s as f32);
        }
        None => {
            m.modded = None;
            b.params.remove(STYLE);
        }
    }
    b.materials = Some(m).filter(|m| !m.is_pack());
}

/// Its blocks from its corner, before it is turned and without its
/// foundation, if it has a style.
pub fn blocks(b: &Building) -> Option<HashMap<[i32; 3], String>> {
    let mut out: HashMap<_, _> = cells(b)?.build().into_iter().collect();
    let (lo, _) = b.cell_bounds();
    let (dx, dz) = (lo[0] * (b.cell[0] - 1).max(2), lo[2] * (b.cell[2] - 1).max(2));
    if (dx, dz) != (0, 0) {
        out = out.into_iter().map(|([x, y, z], s)| ([x - dx, y, z - dz], s)).collect();
    }
    Some(out)
}

/// What its foundation is of, if it has a style.
pub fn foundation(b: &Building) -> Option<String> {
    cells(b).map(|c| c.foundation())
}

/// House `h` of a village as a building numbered `id`: its plan, which the
/// Building Designer opens, and the same blocks from it.
pub fn of_home(h: &Home, id: Id) -> Building {
    let mut b = Building::new(id, h.origin, BuildingSource::Architecture { pack: "massif:preview".into(), style: "House".into() });
    b.turns = h.turns;
    b.cell = h.cells.size;
    b.seed = h.cells.seed;
    b.cells = h.cells.at.iter().map(|(at, u)| Cell { at: *at, kind: match u.kind {
        Kind::Room => CellKind::Room,
        Kind::Canopy => CellKind::Canopy,
        Kind::Arch => CellKind::Arch,
        Kind::Garden => CellKind::Garden,
        Kind::Terrace => CellKind::Terrace,
    } }).collect();
    for (at, u) in &h.cells.at {
        for (key, v) in [("wall", u.wall), ("windows", u.windows), ("roof", u.roof), ("use", u.room)] {
            if v > 0 {
                b.params.insert(rule_key(*at, key), v as f32);
            }
        }
    }
    for (key, v) in [("wealth", h.cells.wealth), ("jetty", f32::from(u8::from(h.cells.jetty))), ("dormer", f32::from(u8::from(h.cells.dormer))), ("foundation", h.foundation as f32), (RULE, h.cells.rule as f32), ("pack house", 1.0)] {
        b.params.insert(key.into(), v);
    }
    set_style(&mut b, Some(h.cells.style));
    b
}

fn cells(b: &Building) -> Option<Cells> {
    let style = style(b)?;
    let rule = |at: [i32; 3], key: &str| b.params.get(&rule_key(at, key)).or_else(|| b.params.get(key)).copied().unwrap_or_default() as u8;
    let (lo, _) = b.cell_bounds();
    let at = b
        .cells
        .iter()
        .map(|c| {
            let kind = match c.kind {
                CellKind::Room => Kind::Room,
                CellKind::Canopy => Kind::Canopy,
                CellKind::Arch => Kind::Arch,
                CellKind::Garden => Kind::Garden,
                CellKind::Terrace => Kind::Terrace,
            };
            let [x, y, z] = c.at;
            ([x, y - lo[1], z], Unit { kind, wall: rule(c.at, "wall"), windows: rule(c.at, "windows"), roof: rule(c.at, "roof"), room: rule(c.at, "use") })
        })
        .collect();
    let on = |key: &str| b.params.get(key).is_some_and(|v| *v >= 0.5);
    let stone = matches!(&b.source, BuildingSource::Architecture { style, .. } if style == "Chapel" || style == "Tower");
    let wealth = b.params.get("wealth").copied().unwrap_or(2.0);
    Some(Cells { at, size: b.cell, style, wealth, jetty: on("jetty"), dormer: on("dormer") || !b.params.contains_key("dormer") && wealth >= 2.5, stone, seed: b.seed, rule: b.params.get(RULE).copied().unwrap_or_default() as u32 })
}
