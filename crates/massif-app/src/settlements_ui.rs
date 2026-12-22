//! The Village, Building and Selection tools of World (1.6, a preview):
//! villages drawn on the map with their districts, buildings placed one by
//! one or a random type of a list, walls along a line, and a Selection
//! tool that picks them — one, a box of them, Shift for more — moves,
//! turns and spreads them with a transform box, copies, pastes and deletes
//! them. Every change is one step of World's history. Tool Settings shows
//! the active tool's settings or the selection's; the Building Designer
//! edits one building's cells.
//!
//! What the buildings are made of is a placeholder: Massif's Preview
//! Architecture Pack lays plain walls, floors, windows, a door and a roof
//! per cell (see `massif_core::settlements`), until the Luau Architecture
//! Packs come. The interface says so ("Preview").

use crate::doc::Document;
use crate::panels::{hint, section};
use crate::theme::{self, Icon, Palette};
use crate::tools::{Feedback, Tool, ToolState};
use crate::widgets::{self, Field, button};
use egui::{Color32, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use massif_core::settlements::{Building, BuildingSource, Cell, CellKind, District, Footprint, Id, Item, Settlements, Village, Wall, bounds, inside};
use serde::{Deserialize, Serialize};

/// Massif's own Architecture Pack, until Luau packs come: its blocks are
/// a placeholder.
pub const PREVIEW_PACK: &str = "massif:preview";
/// The building types of the Preview pack.
pub const STYLES: [&str; 6] = ["House", "Farmhouse", "Tower", "Chapel", "Workshop", "Market stall"];
/// The game's own villages, Massif's built-in Village Packs.
pub const GAME_VILLAGES: [&str; 5] = ["Plains", "Desert", "Savanna", "Taiga", "Snowy"];

/// How a village's area is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AreaMode {
    #[default]
    Rectangle,
    Lasso,
}

/// What the Village tool draws: a village, or a district of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Draws {
    #[default]
    Village,
    District,
}

/// What the Building tool places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Places {
    #[default]
    Building,
    Wall,
}

/// A gesture of the pointer under way.
#[derive(Debug, Clone, PartialEq)]
pub enum Gesture {
    /// A rectangle drawn, from one corner to the pointer.
    Area { from: [f64; 2], to: [f64; 2] },
    /// An outline drawn freehand.
    Lasso(Vec<[i32; 2]>),
    /// A box of selection, `add`: to the selection there was.
    Pick { from: [f64; 2], to: [f64; 2], add: bool },
    /// The selection moved.
    Move { from: [f64; 2], to: [f64; 2] },
    /// The selection spread from (or drawn to) its centre.
    Spread { centre: [f64; 2], from: f64, now: f64 },
    /// The selection turned about its centre.
    Rotate { centre: [f64; 2], from: f64, now: f64 },
    /// A zone of a village's layout painted (or, `erase`, rubbed out):
    /// the cells the brush went over, from where it was last.
    Paint { erase: bool, cells: std::collections::BTreeSet<[i32; 2]>, last: [f64; 2] },
}

/// The three tools' settings and state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettleState {
    pub area: AreaMode,
    pub draws: Draws,
    /// The Village Pack new villages are made with.
    pub village_pack: String,
    pub places: Places,
    /// The Architecture Pack and type of the next building.
    pub arch_pack: String,
    pub style: String,
    /// A random type of `styles` for each building placed.
    pub random: bool,
    pub styles: Vec<String>,
    /// Its size in cells: across, deep, floors.
    pub across: i32,
    pub deep: i32,
    pub floors: i32,
    pub wealth: f32,
    /// Quarter turns of the next building.
    pub turns: u8,
    pub wall_height: i32,
    pub wall_thickness: i32,
    /// What the Selection tool holds.
    #[serde(skip)]
    pub selected: Vec<Item>,
    #[serde(skip)]
    pub gesture: Option<Gesture>,
    /// A wall's points clicked so far.
    #[serde(skip)]
    pub points: Vec<[i32; 3]>,
    /// What was copied.
    #[serde(skip)]
    pub clipboard: (Vec<Building>, Vec<Wall>),
    /// A structure placed with the Structures tool, copied: its recipe.
    #[serde(skip)]
    pub structure_clip: Option<massif_structures::placed::Recipe>,
    /// A building to open in the Building Designer.
    #[serde(skip)]
    pub open_designer: Option<Id>,
    /// The villages moved, grown or turned, being built again, and the
    /// step of that gesture, which each one's building joins.
    #[serde(skip)]
    pub join: Vec<(Id, u64)>,
    /// The building the Building Designer is open on (set by the app).
    #[serde(skip)]
    pub designing: Option<Id>,
    /// The layout step of the selected village's pack in hand, by its id.
    #[serde(skip)]
    pub step: Option<String>,
    /// The points of the road or wall of a layout step clicked so far.
    #[serde(skip)]
    pub line: Vec<[i32; 2]>,
    /// The radius in blocks of the brush zones are painted with.
    pub zone_radius: f32,
    /// Whether the Structures tool lays out a village of `village_pack`
    /// (a pack picked in its list), drawing its steps on the map.
    #[serde(skip)]
    pub laying: bool,
    /// The road, wall, square or gate of a village selected with the
    /// Selection tool: the village and the mark's index.
    #[serde(skip)]
    pub mark: Option<(Id, usize)>,
    /// The draw of the next random type.
    #[serde(skip)]
    pub draw: u64,
    /// The village of a Village Pack the steps drawn go to, as the
    /// Villages panel shows it.
    #[serde(skip)]
    pub active: Option<Id>,
    /// Whether the Villages panel has been opened once by itself, when a
    /// Village Pack was first picked.
    pub panel_shown: bool,
    /// Whether this workspace already has a visible Villages panel.
    #[serde(skip)]
    pub panel_visible: bool,
    /// The Villages panel to open (taken by the app).
    #[serde(skip)]
    pub open_panel: bool,
    /// Blocks for the map to glide to (taken by the app).
    #[serde(skip)]
    pub glide: Option<[i32; 4]>,
    /// The village being renamed in the Villages panel, and its new name.
    #[serde(skip)]
    pub renaming: Option<(Id, String)>,
    /// Whether the Villages panel lists the packs to start a village of.
    #[serde(skip)]
    pub choosing_pack: bool,
    /// The village whose menu (Rename, Delete) is unfolded.
    #[serde(skip)]
    pub village_menu: Option<Id>,
}

impl Default for SettleState {
    fn default() -> Self {
        Self {
            area: AreaMode::Rectangle,
            draws: Draws::Village,
            village_pack: String::new(),
            places: Places::Building,
            arch_pack: PREVIEW_PACK.into(),
            style: STYLES[0].into(),
            random: false,
            styles: vec!["House".into(), "Farmhouse".into(), "Workshop".into()],
            across: 2,
            deep: 1,
            floors: 1,
            wealth: 2.0,
            turns: 0,
            wall_height: 5,
            wall_thickness: 1,
            selected: Vec::new(),
            gesture: None,
            points: Vec::new(),
            clipboard: Default::default(),
            structure_clip: None,
            open_designer: None,
            join: Vec::new(),
            designing: None,
            step: None,
            line: Vec::new(),
            zone_radius: 10.0,
            laying: false,
            mark: None,
            draw: 0,
            active: None,
            panel_shown: false,
            panel_visible: false,
            open_panel: false,
            glide: None,
            renaming: None,
            choosing_pack: false,
            village_menu: None,
        }
    }
}

/// Whether `tool` is one of the three.
pub fn is_settle(tool: Tool) -> bool {
    matches!(tool, Tool::Selection | Tool::Building | Tool::VillagePlan | Tool::BuildingPlace)
}

/// Whether the tool in hand goes through this module: the Selection tool,
/// or the Structures tool laying a village out by its pack's steps.
pub fn settles(tools: &ToolState) -> bool {
    is_settle(tools.tool) || laying(tools)
}

/// Whether the Structures tool lays a village out.
pub fn laying(tools: &ToolState) -> bool {
    tools.tool == Tool::Structure && tools.settle.laying && !tools.settle.village_pack.is_empty()
}

/// The village the Structures tool lays out: the one selected, if it is
/// of the pack picked. None: the next step drawn starts a new one.
pub fn laying_village(doc: &Document, tools: &ToolState) -> Option<Id> {
    let vid = tools.settle.active.filter(|v| doc.dimension().settlements.village(*v).is_some()).or_else(|| village_of(doc, &tools.settle.selected))?;
    (doc.dimension().settlements.village(vid)?.pack.as_deref() == Some(tools.settle.village_pack.as_str())).then_some(vid)
}

/// How much a new village's roads drawn are rounded at their corners (its
/// Curves); one saved before has none, its roads as drawn.
const CURVES: f32 = 0.5;

/// How much of the open land round its houses a village works, unless its
/// Fields say otherwise.
const FIELDS: f32 = 0.8;

/// A village of the pack picked, not drawn yet: what the steps are
/// checked against before the first is drawn.
fn blank_village(tools: &ToolState) -> Village {
    Village { id: 0, name: String::new(), outline: Vec::new(), districts: Vec::new(), pack: Some(tools.settle.village_pack.clone()), seed: 0, locked: false, built: false, streets: Vec::new(), walls: None, marks: Vec::new(), settings: massif_core::settlements::Settings { curves: Some(CURVES), ..Default::default() }, built_with: None, built_marks: None }
}

/// The village laid out, made in `s` if there is none yet (selected).
fn laid_village(doc: &Document, tools: &mut ToolState, s: &mut Settlements) -> Id {
    if let Some(vid) = laying_village(doc, tools) {
        return vid;
    }
    let id = s.take_id();
    let name = format!("{} {}", tr!("Village"), s.villages.len() + 1);
    s.villages.push(Village { id, name, seed: id as u64, ..blank_village(tools) });
    tools.settle.selected = vec![Item::Village(id)];
    tools.settle.active = Some(id);
    id
}

/// A village's outline fitted round what is drawn for its steps, 16
/// blocks out: a village spreads over its roads and zones.
fn fit_outline(v: &mut Village, reach: i32) {
    // Its area painted: the outline of its largest patch.
    let painted = v.marks.iter().find(|m| m.step == massif_structures::village::layout::AREA).and_then(|m| match &m.shape {
        massif_core::settlements::Shape::Cells { size, cells } => Some(massif_core::settlements::cells_outline(cells, *size)),
        _ => None,
    });
    if let Some(outline) = painted.filter(|o| o.len() >= 4) {
        v.outline = outline;
        return;
    }
    let mut lo = [i32::MAX; 2];
    let mut hi = [i32::MIN; 2];
    for (a, b) in v.marks.iter().filter_map(|m| m.shape.bounds()) {
        lo = [lo[0].min(a[0]), lo[1].min(a[1])];
        hi = [hi[0].max(b[0]), hi[1].max(b[1])];
    }
    if lo[0] > hi[0] {
        return;
    }
    let (x0, z0, x1, z1) = (lo[0] - reach, lo[1] - reach, hi[0] + reach + 1, hi[1] + reach + 1);
    v.outline = vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
}

/// The cells of a building of type `style`, `across` × `deep` cells,
/// `floors` high.
pub fn style_cells(style: &str, across: i32, deep: i32, floors: i32) -> Vec<Cell> {
    let (across, deep, floors) = (across.clamp(1, 6), deep.clamp(1, 6), floors.clamp(1, 6));
    let mut out = Vec::new();
    let mut put = |at: [i32; 3], kind: CellKind| out.push(Cell { at, kind });
    match style {
        "Tower" => {
            for y in 0..floors + 2 {
                put([0, y, 0], CellKind::Room);
            }
        }
        "Market stall" => {
            for x in 0..across {
                put([x, 0, 0], CellKind::Canopy);
            }
        }
        "Chapel" => {
            for z in 0..deep.max(3) {
                put([0, 0, z], CellKind::Room);
            }
            put([0, 1, deep.max(3) - 1], CellKind::Room);
            put([0, 2, deep.max(3) - 1], CellKind::Room);
        }
        _ => {
            // A house stands on two cells at least, and rises a storey
            // above its narrow side at most.
            let (across, floors) = if matches!(style, "House" | "Farmhouse") {
                let across = if across * deep < 2 { 2 } else { across };
                (across, floors.min(across.min(deep) + 1))
            } else {
                (across, floors)
            };
            for y in 0..floors {
                for x in 0..across {
                    for z in 0..deep {
                        put([x, y, z + 1], CellKind::Room);
                    }
                }
            }
            match style {
                "Farmhouse" => {
                    for x in 0..across {
                        put([x, 0, 0], CellKind::Garden);
                    }
                }
                "Workshop" => put([0, 0, 0], CellKind::Canopy),
                _ => {}
            }
            // A house's front starts at its first row of rooms.
            if !matches!(style, "Farmhouse" | "Workshop") {
                for c in &mut out {
                    c.at[2] -= 1;
                }
            }
        }
    }
    out
}

/// A number drawn from three: the same three, the same number.
fn hash(a: i32, b: i32, c: i32) -> u32 {
    let mut h = (a as u32 as u64) ^ ((b as u32 as u64) << 21) ^ ((c as u32 as u64) << 42) ^ 0x9e37_79b9_7f4a_7c15;
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (h ^ (h >> 31)) as u32
}

/// The height of the land's top at column `(x, z)`: where a building's
/// floor goes.
pub(crate) fn ground(doc: &Document, x: i32, z: i32) -> i32 {
    massif_core::ops::height_at(doc.dimension(), 0, x, z, massif_core::ops::Surface::Top).map_or(64, |h| h.floor() as i32 - 1)
}

/// The settlements of the dimension shown.
fn current(doc: &Document) -> Settlements {
    (*doc.dimension().settlements).clone()
}

/// Make `s` the dimension's settlements, as one step to undo `label`.
pub fn commit(doc: &mut Document, label: &str, s: Settlements) -> bool {
    if *doc.dimension().settlements == s {
        return false;
    }
    // A building its village built, moved or turned by hand (not with its
    // village), is kept where it is when the village is built again; a
    // house of cells whose type, wealth, seed or rooms are changed by hand
    // is a house of its own, kept as it is.
    let mut s = s;
    let before = &doc.dimension().settlements;
    let still: Vec<Id> = s.villages.iter().filter(|v| before.village(v.id).is_some_and(|b| b.outline == v.outline)).map(|v| v.id).collect();
    fn own(b: &Building) -> Vec<(&String, &f32)> {
        b.params.iter().filter(|(k, _)| k.as_str() != "pack house").collect()
    }
    for b in s.buildings.iter_mut().filter(|b| b.of_pack() && b.village.is_some_and(|v| still.contains(&v))) {
        let Some(o) = before.building(b.id) else { continue };
        if !b.moved && (o.origin != b.origin || o.turns != b.turns) {
            b.moved = true;
        }
        if b.model.is_none() && (o.cells != b.cells || o.cell != b.cell || o.seed != b.seed || o.source != b.source || own(o) != own(b)) {
            b.params.remove("pack house");
        }
    }
    let dim = doc.dim;
    doc.history.begin(label.to_owned(), dim);
    {
        let mut edit = doc.history.edit(&mut doc.world, 0);
        edit.set_settlements(s);
    }
    doc.commit();
    true
}

/// The building the Building tool would place at column `(x, z)` (its
/// footprint's middle there).
pub fn next_building(doc: &Document, tools: &ToolState, id: Id, x: i32, z: i32) -> Building {
    let st = &tools.settle;
    let style = if st.random && !st.styles.is_empty() {
        let k = (hash(st.draw as i32, id as i32, 77) % st.styles.len() as u32) as usize;
        st.styles[k].clone()
    } else {
        st.style.clone()
    };
    let source = if st.arch_pack.starts_with("structure:") {
        BuildingSource::Structure { asset: st.arch_pack.trim_start_matches("structure:").to_owned() }
    } else {
        BuildingSource::Architecture { pack: st.arch_pack.clone(), style: style.clone() }
    };
    let mut b = Building::new(id, [x, 0, z], source);
    b.cells = style_cells(&style, st.across, st.deep, st.floors);
    b.turns = st.turns % 4;
    b.seed = hash(x, z, id as i32) as u64;
    b.params.insert("wealth".into(), st.wealth);
    let f = b.footprint();
    b.origin[0] -= (f.max[0] - f.min[0] + 1) / 2;
    b.origin[2] -= (f.max[1] - f.min[1] + 1) / 2;
    let c = b.footprint().centre();
    b.origin[1] = ground(doc, c[0] as i32, c[1] as i32);
    b
}

/// The pointer pressed on the map at `at` (blocks; `pointer` on the
/// screen).
pub fn press(doc: &mut Document, tools: &mut ToolState, at: (f64, f64), pointer: Pos2, screen: &dyn Fn(f64, f64) -> Pos2, shift: bool, secondary: bool) -> Feedback {
    let p = [at.0, at.1];
    let s = current(doc);
    match tools.tool {
        Tool::Structure => {
            // A step of the pack's layout in hand: it draws.
            let (vid, step, layout) = step_in_hand(doc, tools)?;
            layout_press(doc, tools, s, vid, &step, &layout, at, pointer, screen, shift, secondary)
        }
        Tool::VillagePlan => {
            if secondary {
                return None;
            }
            // A click on a village or district selects it, for its tree.
            if let Some(item) = s.hit(at.0, at.1).filter(|i| matches!(i, Item::Village(_) | Item::District(_)))
                && (tools.settle.draws == Draws::Village || matches!(item, Item::District(_)))
            {
                tools.settle.selected = vec![item];
            }
            tools.settle.gesture = Some(match tools.settle.area {
                AreaMode::Rectangle => Gesture::Area { from: p, to: p },
                AreaMode::Lasso => Gesture::Lasso(vec![[at.0.floor() as i32, at.1.floor() as i32]]),
            });
            None
        }
        Tool::BuildingPlace => match tools.settle.places {
            Places::Building if !secondary => {
                let mut s = s;
                let id = s.take_id();
                let b = next_building(doc, tools, id, at.0.floor() as i32, at.1.floor() as i32);
                let name = b.source.label().to_owned();
                if let Some(o) = s.buildings.iter().find(|o| o.footprint().overlaps(&b.footprint())) {
                    let other = if o.name.is_empty() { o.source.label().to_owned() } else { o.name.clone() };
                    return Some(tr!("Not placed: it would stand on {other}", other));
                }
                s.buildings.push(b);
                s.settle(id);
                tools.settle.draw = tools.settle.draw.wrapping_add(1);
                commit(doc, &tr!("Place {name}", name = name.clone()), s);
                tools.settle.selected = vec![Item::Building(id)];
                Some(tr!("{name} placed", name))
            }
            Places::Building => None,
            Places::Wall => {
                let (x, z) = (at.0.floor() as i32, at.1.floor() as i32);
                let near_last = tools.settle.points.last().is_some_and(|l| screen(l[0] as f64 + 0.5, l[2] as f64 + 0.5).distance(pointer) < 8.0);
                if secondary || near_last {
                    return finish_wall(doc, tools);
                }
                tools.settle.points.push([x, ground(doc, x, z) + 1, z]);
                None
            }
        },
        Tool::Selection | Tool::Building => {
            if secondary {
                return None;
            }
            // The Building tool: Selection for buildings alone.
            let only_buildings = tools.tool == Tool::Building;
            // A village's name over its outline: the whole village, to drag.
            if !only_buildings
                && let Some(v) = s.villages.iter().rev().find(|v| label_rect(v, screen, vec2(7.0 * v.name.chars().count() as f32 + 4.0, 15.0)).is_some_and(|r| r.expand(2.0).contains(pointer)))
            {
                tools.settle.mark = None;
                tools.building.selected = None;
                tools.structure.selected = None;
                tools.settle.selected = vec![Item::Village(v.id)];
                tools.settle.gesture = Some(Gesture::Move { from: p, to: p });
                return None;
            }
            // The transform box's handles first.
            if let Some(f) = selection_bounds(&s, &tools.settle.selected) {
                let r = screen_rect(screen, f);
                let c = f.centre();
                // The handles stand on the box drawn 4 points out: inside
                // the footprints, a press takes what is there instead.
                let r = r.expand(4.0);
                let corner = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().any(|q| q.distance(pointer) < 11.0);
                if rotate_handle(r).distance(pointer) < 11.0 {
                    let a = (at.1 - c[1]).atan2(at.0 - c[0]);
                    tools.settle.gesture = Some(Gesture::Rotate { centre: c, from: a, now: a });
                    return None;
                }
                if corner {
                    let d = ((at.0 - c[0]).powi(2) + (at.1 - c[1]).powi(2)).sqrt().max(1.0);
                    tools.settle.gesture = Some(Gesture::Spread { centre: c, from: d, now: d });
                    return None;
                }
            }
            // One thing selected at a time: a piece of a village of this
            // module, a road or step drawn, a building of a structure, a
            // structure.
            let hit = s.hit(at.0, at.1).filter(|i| !only_buildings || matches!(i, Item::Building(_)));
            let piece = matches!(hit, Some(Item::Building(_) | Item::Wall(_)));
            if !shift {
                tools.settle.mark = None;
                tools.building.selected = None;
                tools.structure.selected = None;
            }
            if !piece && !shift {
                // A road, wall, square or gate drawn for a village's steps.
                let marked = s.villages.iter().filter(|_| !only_buildings).find_map(|v| crate::layout_ui::mark_at(v, v.pack.as_deref().and_then(|p| layout_in(tools, p)).as_ref(), p, 3.0).map(|k| (v.id, k)));
                if let Some(m) = marked {
                    tools.settle.selected.clear();
                    tools.settle.mark = Some(m);
                    // Dragged, it moves.
                    tools.settle.gesture = Some(Gesture::Move { from: p, to: p });
                    return Some(tr!("Selected: drag to move it, Delete deletes it; double-click selects the whole village").into());
                }
                // A building of a village placed as a structure, or a
                // structure.
                let (xi, zi) = (at.0.floor() as i32, at.1.floor() as i32);
                if crate::building_tool::hit(doc, xi, zi).is_some() {
                    tools.settle.selected.clear();
                    return crate::building_tool::press(doc, tools, at);
                }
                if hit.is_none() && !only_buildings && let Some(id) = crate::structure_tool::hit(doc, None, xi, zi) {
                    tools.settle.selected.clear();
                    return crate::structure_tool::grab(doc, tools, id, at);
                }
            }
            // A building of the village selected as a whole moves it all.
            let whole = |i: Item| match i {
                Item::Building(b) => s.building(b).and_then(|b| b.village),
                Item::Wall(w) => s.wall(w).and_then(|w| w.village),
                _ => None,
            };
            let hit = hit.map(|i| match whole(i) {
                Some(v) if !shift && !only_buildings && tools.settle.selected.contains(&Item::Village(v)) => Item::Village(v),
                _ => i,
            });
            match hit {
                Some(item) => {
                    if shift {
                        if let Some(k) = tools.settle.selected.iter().position(|i| *i == item) {
                            tools.settle.selected.remove(k);
                        } else {
                            tools.settle.selected.push(item);
                        }
                    } else if !tools.settle.selected.contains(&item) {
                        tools.settle.selected = vec![item];
                    }
                    if tools.settle.selected.contains(&item) {
                        tools.settle.gesture = Some(Gesture::Move { from: p, to: p });
                    }
                }
                None => {
                    if !shift {
                        tools.settle.selected.clear();
                    }
                    if !only_buildings {
                        tools.settle.gesture = Some(Gesture::Pick { from: p, to: p, add: shift });
                    }
                }
            }
            None
        }
        _ => None,
    }
}

/// How far above the box the turning handle stands, in points.
const ROTATE_OFF: f32 = 22.0;

fn rotate_handle(r: Rect) -> Pos2 {
    r.center_top() - vec2(0.0, ROTATE_OFF)
}

fn screen_rect(screen: &dyn Fn(f64, f64) -> Pos2, f: Footprint) -> Rect {
    Rect::from_two_pos(screen(f.min[0] as f64, f.min[1] as f64), screen(f.max[0] as f64 + 1.0, f.max[1] as f64 + 1.0))
}

/// The box of the items selected.
pub fn selection_bounds(s: &Settlements, items: &[Item]) -> Option<Footprint> {
    let corners: Vec<[i32; 2]> = items.iter().filter_map(|i| s.bounds_of(*i)).flat_map(|f| [f.min, f.max]).collect();
    bounds(&corners)
}

/// A gesture under way.
pub fn dragging(tools: &ToolState) -> bool {
    tools.settle.gesture.is_some()
}

/// A double-click with the Selection tool: the piece selected grows to
/// the whole it belongs to, a house or road to its village, a building
/// of a village placed as a structure to that structure.
pub fn double_click(doc: &Document, tools: &mut ToolState) -> Feedback {
    let s = &doc.dimension().settlements;
    let village = tools.settle.mark.map(|m| m.0).or_else(|| tools.settle.selected.iter().find_map(|i| match *i {
        Item::Building(b) => s.building(b).and_then(|b| b.village),
        Item::Wall(w) => s.wall(w).and_then(|w| w.village),
        Item::District(d) => s.district(d).map(|(v, _)| v.id),
        Item::Village(_) => None,
    }));
    if let Some(vid) = village {
        tools.settle.mark = None;
        tools.settle.selected = vec![Item::Village(vid)];
        let name = s.village(vid).map(|v| v.name.clone()).unwrap_or_default();
        return Some(tr!("{name} selected as a whole", name));
    }
    if let Some(key) = tools.building.selected
        && let Some((st, _)) = crate::building_tool::find(doc, key)
    {
        let (id, name) = (st.id, crate::i18n::tr_name(&st.name).to_owned());
        tools.building.selected = None;
        // A house of a village built from its steps: the village.
        if let Some(Item::Village(vid)) = st.owner
            && let Some(v) = s.village(vid)
        {
            tools.settle.selected = vec![Item::Village(vid)];
            return Some(tr!("{name} selected as a whole", name = v.name.clone()));
        }
        tools.structure.selected = Some(id);
        return Some(tr!("{name} selected as a whole", name));
    }
    None
}

/// The pointer, held, at `at`.
pub fn drag(tools: &mut ToolState, at: (f64, f64)) {
    let p = [at.0, at.1];
    match &mut tools.settle.gesture {
        Some(Gesture::Area { to, .. } | Gesture::Pick { to, .. } | Gesture::Move { to, .. }) => *to = p,
        Some(Gesture::Lasso(points)) => {
            let q = [at.0.floor() as i32, at.1.floor() as i32];
            if points.last().is_none_or(|l| (l[0] - q[0]).abs() + (l[1] - q[1]).abs() >= 3) {
                points.push(q);
            }
        }
        Some(Gesture::Spread { centre, now, .. }) => *now = ((at.0 - centre[0]).powi(2) + (at.1 - centre[1]).powi(2)).sqrt().max(1.0),
        Some(Gesture::Rotate { centre, now, .. }) => *now = (at.1 - centre[1]).atan2(at.0 - centre[0]),
        Some(Gesture::Paint { cells, last, .. }) => {
            // The brush's discs along the way, half its radius apart.
            let r = tools.settle.zone_radius as f64;
            let d = (p[0] - last[0]).hypot(p[1] - last[1]);
            let n = (d / (r / 2.0).max(1.0)).ceil().max(1.0) as usize;
            for k in 1..=n {
                let t = k as f64 / n as f64;
                cells.extend(crate::layout_ui::disc([last[0] + (p[0] - last[0]) * t, last[1] + (p[1] - last[1]) * t], r));
            }
            *last = p;
        }
        None => {}
    }
}

/// The selected village, its layout and the step of it in hand, if a
/// step is.
/// Read the Village Pack picked, if it is not read yet: its layout is
/// what the steps drawn on the map follow.
pub fn read_picked(tools: &mut ToolState) {
    let pack = tools.settle.village_pack.clone();
    if !pack.is_empty() {
        theme_of(tools, &pack);
    }
}

fn step_in_hand(doc: &Document, tools: &ToolState) -> Option<(Option<Id>, massif_structures::village::layout::Step, massif_structures::village::layout::Layout)> {
    if !laying(tools) {
        return None;
    }
    let id = tools.settle.step.as_deref()?;
    let layout = layout_in(tools, &tools.settle.village_pack)?;
    let step = layout.step(id)?.clone();
    Some((laying_village(doc, tools), step, layout))
}

/// A press with a step of village `vid`'s layout in hand: a point of a
/// road or wall (on the last, or on the first of a wall, it ends it; the
/// right button ends it, or with none under way deletes the one under
/// the pointer), a square or gate placed (the right button deletes it), a
/// zone painted (with Shift or the right button, rubbed out).
#[allow(clippy::too_many_arguments)]
fn layout_press(doc: &mut Document, tools: &mut ToolState, mut s: Settlements, vid: Option<Id>, step: &massif_structures::village::layout::Step, layout: &massif_structures::village::layout::Layout, at: (f64, f64), pointer: Pos2, screen: &dyn Fn(f64, f64) -> Pos2, shift: bool, secondary: bool) -> Feedback {
    use massif_structures::village::layout::Kind;
    let p = [at.0, at.1];
    let v = vid.and_then(|vid| s.village(vid).cloned()).unwrap_or_else(|| blank_village(tools));
    let delete_near = |doc: &mut Document, mut s: Settlements| -> Feedback {
        let k = crate::layout_ui::nearest(&v, layout, &step.id, p, 6.0)?;
        let v = s.village_mut(vid?)?;
        v.marks.remove(k);
        fit_outline(v, layout.reach);
        commit(doc, &tr!("Delete {step}", step = step.name.clone()), s);
        Some(tr!("{step}: one deleted", step = step.name.clone()))
    };
    match step.kind {
        Kind::Road | Kind::Enclosure => {
            let line = &tools.settle.line;
            if secondary {
                return if line.is_empty() { delete_near(doc, s) } else { end_layout_line(doc, tools) };
            }
            let near = |q: Option<&[i32; 2]>| q.is_some_and(|q| screen(q[0] as f64 + 0.5, q[1] as f64 + 0.5).distance(pointer) < 8.0);
            if near(line.last()) || (step.kind == Kind::Enclosure && line.len() >= 3 && near(line.first())) {
                return end_layout_line(doc, tools);
            }
            let q = crate::layout_ui::snap(&v, layout, p);
            tools.settle.line.push(q);
            None
        }
        Kind::Point => {
            if secondary {
                return delete_near(doc, s);
            }
            let q = crate::layout_ui::snap(&v, layout, p);
            let vid = laid_village(doc, tools, &mut s);
            let v = s.village_mut(vid)?;
            // A step that takes only so many, all placed: the nearest moves
            // here (the rallying point picked again and clicked elsewhere).
            let full = step.ideal.count.is_some_and(|c| v.marks.iter().filter(|m| m.step == step.id).count() as u32 >= c[1].max(1));
            if full {
                let near = v.marks.iter().enumerate().filter(|(_, m)| m.step == step.id).min_by_key(|(_, m)| match m.shape {
                    massif_core::settlements::Shape::Point(a) => (a[0] - q[0]).abs() + (a[1] - q[1]).abs(),
                    _ => i32::MAX,
                });
                if let Some((k, _)) = near {
                    v.marks[k].shape = massif_core::settlements::Shape::Point(q);
                    fit_outline(v, layout.reach);
                    commit(doc, &tr!("Move {step}", step = step.name.clone()), s);
                    let built = doc.dimension().structures.iter().any(|st| st.owner == Some(Item::Village(vid)));
                    if built {
                        build_village(doc, tools, vid);
                    }
                    return Some(tr!("{step} moved", step = step.name.clone()));
                }
            }
            v.marks.push(massif_core::settlements::Mark { step: step.id.clone(), shape: massif_core::settlements::Shape::Point(q) });
            fit_outline(v, layout.reach);
            // A step that takes one, placed: the next one to draw in hand.
            let placed = v.marks.iter().filter(|m| m.step == step.id).count() as u32;
            if step.ideal.count.is_some_and(|c| placed >= c[1]) {
                tools.settle.step = next_step(layout, &v.marks);
            }
            commit(doc, &tr!("Place {step}", step = step.name.clone()), s);
            Some(tr!("{step} placed", step = step.name.clone()))
        }
        Kind::Zone => {
            let cells = crate::layout_ui::disc(p, tools.settle.zone_radius as f64).into_iter().collect();
            tools.settle.gesture = Some(Gesture::Paint { erase: shift || secondary, cells, last: p });
            None
        }
    }
}

/// The step to draw next: the first required one short of its marks, else
/// the first other with none yet (a main road to add).
pub fn next_step(layout: &massif_structures::village::layout::Layout, marks: &[massif_core::settlements::Mark]) -> Option<String> {
    use massif_structures::village::layout::Need;
    let count = |id: &str| marks.iter().filter(|m| m.step == id).count() as u32;
    let least = |st: &massif_structures::village::layout::Step| st.ideal.count.map_or(1, |c| c[0].max(1));
    layout
        .steps
        .iter()
        .find(|st| st.need == Need::Required && count(&st.id) < least(st))
        // (Its area is painted when picked, never next in hand.)
        .or_else(|| layout.steps.iter().find(|st| st.need != Need::Required && count(&st.id) == 0 && st.role != massif_structures::village::layout::AREA))
        .map(|st| st.id.clone())
}

/// The road or wall of the step in hand clicked so far, ended: kept as
/// one of the village's marks if it is long enough.
fn end_layout_line(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let points = std::mem::take(&mut tools.settle.line);
    let (_, step, layout) = step_in_hand(doc, tools)?;
    let mut s = current(doc);
    let mut probe = blank_village(tools);
    if !crate::layout_ui::end_line(&mut probe, &step, &points) {
        return Some(if step.kind == massif_structures::village::layout::Kind::Enclosure { tr!("A wall needs three points or more") } else { tr!("A road needs two points or more") }.to_owned());
    }
    let vid = laid_village(doc, tools, &mut s);
    let v = s.village_mut(vid)?;
    v.marks.extend(probe.marks);
    fit_outline(v, layout.reach);
    commit(doc, &tr!("Draw {step}", step = step.name.clone()), s);
    Some(tr!("{step} drawn", step = step.name))
}

/// Quarter turns of a turn by `from` → `now` radians.
fn quarter_turns(from: f64, now: f64) -> u8 {
    let d = (now - from).to_degrees();
    ((d / 90.0).round() as i32).rem_euclid(4) as u8
}

/// The villages among the items.
fn villages_of(items: &[Item]) -> Vec<Id> {
    items.iter().filter_map(|i| match i {
        Item::Village(v) => Some(*v),
        _ => None,
    }).collect()
}

/// The box of village `v`'s name, drawn over the top of its outline.
fn label_rect(v: &Village, screen: &dyn Fn(f64, f64) -> Pos2, size: Vec2) -> Option<Rect> {
    let pts: Vec<Pos2> = v.outline.iter().map(|p| screen(p[0] as f64, p[1] as f64)).collect();
    let top = pts.iter().min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal))?;
    Some(Rect::from_min_size(*top - vec2(0.0, size.y + 8.0), size + vec2(12.0, 4.0)))
}

/// The buildings of the items: those named, and those of the villages and
/// districts named.
fn buildings_of(s: &Settlements, items: &[Item]) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    for i in items {
        match *i {
            Item::Building(id) => out.push(id),
            Item::Village(v) => out.extend(s.buildings.iter().filter(|b| b.village == Some(v)).map(|b| b.id)),
            Item::District(d) => out.extend(s.buildings.iter().filter(|b| b.district == Some(d)).map(|b| b.id)),
            Item::Wall(_) => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The settlements as the gesture under way would leave them.
pub fn transformed(doc: &Document, tools: &ToolState) -> Option<Settlements> {
    let mut s = current(doc);
    let sel = &tools.settle.selected;
    match tools.settle.gesture.as_ref()? {
        Gesture::Move { from, to } => {
            let (dx, dz) = ((to[0] - from[0]).round() as i32, (to[1] - from[1]).round() as i32);
            let movable: Vec<Item> = sel.iter().copied().filter(|i| !s.is_locked(*i)).collect();
            s.translate_with(&movable, dx, dz, |x, z| Some(ground(doc, x, z)));
            // A step drawn for a village (its rallying point, a road), moved
            // (not that of a village locked).
            if let Some((vid, k)) = tools.settle.mark
                && !s.is_locked(Item::Village(vid))
                && let Some(m) = s.village_mut(vid).and_then(|v| v.marks.get_mut(k))
            {
                shift_mark(m, dx, dz);
            }
        }
        Gesture::Spread { from, now, .. } => turn_and_spread(&mut s, sel, 0, (now / from).clamp(0.25, 4.0)),
        Gesture::Rotate { from, now, .. } => turn_and_spread(&mut s, sel, quarter_turns(*from, *now), 1.0),
        _ => return None,
    }
    // Moved buildings sit on the land where they land, their foundation
    // in it as their village laid it.
    let ids = buildings_of(&s, sel);
    for id in ids {
        let c = s.building(id).map(|b| b.footprint().centre());
        if let (Some(c), Some(b)) = (c, s.building_mut(id)) {
            b.origin[1] = ground(doc, c[0] as i32, c[1] as i32) - b.model.as_ref().map_or(0, |m| m.sunk);
        }
    }
    Some(s)
}

/// The selection `sel` turned `turns` quarters about its centre and spread
/// from it by `f` (1: as it is), by the box's handles, a key or a button
/// alike: a village selected, its outline, steps and buildings (built
/// again where it now is, see `commit_moved`); buildings alone otherwise.
fn turn_and_spread(s: &mut Settlements, sel: &[Item], turns: u8, f: f64) {
    let villages: Vec<Id> = villages_of(sel).into_iter().filter(|v| !s.is_locked(Item::Village(*v))).collect();
    for &v in &villages {
        if (f - 1.0).abs() > 1e-9 {
            s.scale_village(v, f);
        }
        if !turns.is_multiple_of(4) {
            s.turn_village(v, turns);
        }
    }
    // (Not twice those of a village turned with it.)
    let alone: Vec<Item> = sel.iter().copied().filter(|i| !matches!(i, Item::Village(_))).collect();
    let ids: Vec<Id> = buildings_of(s, &alone).into_iter().filter(|id| s.building(*id).is_none_or(|b| b.village.is_none_or(|v| !villages.contains(&v)))).collect();
    if (f - 1.0).abs() > 1e-9 {
        s.spread(&ids, f);
    }
    if !turns.is_multiple_of(4) {
        s.rotate(&ids, turns);
    }
}

/// Make `after` the dimension's settlements, as one step to undo `label`:
/// each village built from its pack whose outline or steps it moves is
/// built again where it now is, its building joining that step.
fn commit_moved(doc: &mut Document, tools: &mut ToolState, label: &str, after: Settlements) -> bool {
    let before = doc.dimension().settlements.clone();
    let moved: Vec<Id> = after.villages.iter().filter(|v| before.village(v.id).is_some_and(|b| b.outline != v.outline || b.marks != v.marks)).map(|v| v.id).collect();
    let done = commit(doc, label, after);
    for vid in moved {
        if doc.dimension().structures.iter().any(|st| st.owner == Some(Item::Village(vid))) {
            if let Some(step) = doc.history.last_id() {
                tools.settle.join.retain(|(v, _)| *v != vid);
                tools.settle.join.push((vid, step));
            }
            build_village(doc, tools, vid);
        }
    }
    done
}

/// Mark `m` moved by `dx`, `dz` blocks.
fn shift_mark(m: &mut massif_core::settlements::Mark, dx: i32, dz: i32) {
    use massif_core::settlements::Shape;
    match &mut m.shape {
        Shape::Point(q) => *q = [q[0] + dx, q[1] + dz],
        Shape::Line(points) => points.iter_mut().for_each(|q| *q = [q[0] + dx, q[1] + dz]),
        Shape::Cells { .. } => {}
    }
}

/// The pointer let go.
pub fn release(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let gesture = tools.settle.gesture.clone()?;
    let after = transformed(doc, tools);
    tools.settle.gesture = None;
    let mut s = current(doc);
    if let Gesture::Paint { erase, cells, .. } = &gesture {
        let (vid, step, layout) = step_in_hand(doc, tools)?;
        if vid.is_none() && *erase {
            return None;
        }
        let vid = laid_village(doc, tools, &mut s);
        let v = s.village_mut(vid)?;
        crate::layout_ui::paint(v, &layout, &step.id, cells, *erase);
        fit_outline(v, layout.reach);
        commit(doc, &if *erase { tr!("Rub out {step}", step = step.name.clone()) } else { tr!("Paint {step}", step = step.name.clone()) }, s);
        return None;
    }
    match gesture {
        Gesture::Area { from, to } => {
            let (x0, z0) = (from[0].min(to[0]).floor() as i32, from[1].min(to[1]).floor() as i32);
            let (x1, z1) = (from[0].max(to[0]).floor() as i32, from[1].max(to[1]).floor() as i32);
            if x1 - x0 < 8 || z1 - z0 < 8 {
                return None;
            }
            new_area(doc, tools, &mut s, vec![[x0, z0], [x1 + 1, z0], [x1 + 1, z1 + 1], [x0, z1 + 1]])
        }
        Gesture::Lasso(points) => {
            if points.len() < 3 || bounds(&points).is_none_or(|f| f.max[0] - f.min[0] < 8 || f.max[1] - f.min[1] < 8) {
                return None;
            }
            new_area(doc, tools, &mut s, points)
        }
        Gesture::Pick { from, to, add } => {
            let a = Footprint { min: [from[0].min(to[0]).floor() as i32, from[1].min(to[1]).floor() as i32], max: [from[0].max(to[0]).floor() as i32, from[1].max(to[1]).floor() as i32] };
            if a.max[0] - a.min[0] < 2 && a.max[1] - a.min[1] < 2 {
                return None;
            }
            let found: Vec<Item> = s.buildings.iter().filter(|b| b.footprint().overlaps(&a)).map(|b| Item::Building(b.id)).chain(s.walls.iter().filter(|w| w.footprint().is_some_and(|f| f.overlaps(&a))).map(|w| Item::Wall(w.id))).collect();
            if !add {
                tools.settle.selected.clear();
            }
            for i in found {
                if !tools.settle.selected.contains(&i) {
                    tools.settle.selected.push(i);
                }
            }
            let n = tools.settle.selected.len();
            Some(tr!("{n} selected", n))
        }
        Gesture::Move { .. } | Gesture::Spread { .. } | Gesture::Rotate { .. } | Gesture::Paint { .. } => {
            let mut after = after?;
            // A step of a village moved (its rallying point, a road): its
            // outline fitted again round what is drawn, built there.
            if matches!(gesture, Gesture::Move { .. })
                && let Some((vid, _)) = tools.settle.mark
            {
                let reach = after.village(vid).and_then(|v| v.pack.clone()).and_then(|p| layout_in(tools, &p)).map_or(16, |l| l.reach);
                if let Some(v) = after.village_mut(vid) {
                    fit_outline(v, reach);
                }
            }
            let label = match gesture {
                Gesture::Move { .. } => tr!("Move"),
                Gesture::Spread { .. } => tr!("Spread"),
                _ => tr!("Turn"),
            };
            // A village built from its pack and moved is built again where
            // it now is.
            commit_moved(doc, tools, label, after).then(|| label.to_owned())
        }
    }
}

/// A village, or a district of the village selected (or the one it lies
/// in), of outline `outline`.
fn new_area(doc: &mut Document, tools: &mut ToolState, s: &mut Settlements, outline: Vec<[i32; 2]>) -> Feedback {
    match tools.settle.draws {
        Draws::Village => {
            let id = s.take_id();
            let n = s.villages.len() + 1;
            let name = format!("{} {n}", tr!("Village"));
            s.villages.push(Village { id, name: name.clone(), outline, districts: Vec::new(), pack: Some(tools.settle.village_pack.clone()).filter(|p| !p.is_empty()).or_else(|| village_packs(tools).into_iter().find(|p| p.0 != EXAMPLE_PACK && p.0 != MEDIEVAL_PACK && p.0 != JAPANESE_PACK).map(|p| p.0)), seed: id as u64, locked: false, built: false, streets: Vec::new(), walls: None, marks: Vec::new(), settings: massif_core::settlements::Settings { curves: Some(CURVES), ..Default::default() }, built_with: None, built_marks: None });
            // Buildings already there join it.
            let ids: Vec<Id> = s.buildings.iter().map(|b| b.id).collect();
            for b in ids {
                s.settle(b);
            }
            commit(doc, &tr!("Add {name}", name = name.clone()), s.clone());
            tools.settle.selected = vec![Item::Village(id)];
            Some(tr!("{name} drawn: lay it out by its pack's steps in Tool Settings, then build it", name))
        }
        Draws::District => {
            let mid = bounds(&outline).map(|f| f.centre()).unwrap_or_default();
            let target = tools.settle.selected.iter().find_map(|i| match *i {
                Item::Village(v) => Some(v),
                Item::District(d) => s.district(d).map(|(v, _)| v.id),
                _ => None,
            });
            let Some(vid) = target.or_else(|| s.village_at(mid[0], mid[1]).map(|v| v.id)) else {
                return Some(tr!("Draw a district inside a village").into());
            };
            let id = s.take_id();
            let v = s.village_mut(vid)?;
            let name = format!("{} {}", tr!("District"), v.districts.len() + 1);
            v.districts.push(District::new(id, name.clone(), outline));
            let ids: Vec<Id> = s.buildings.iter().map(|b| b.id).collect();
            for b in ids {
                s.settle(b);
            }
            commit(doc, &tr!("Add {name}", name = name.clone()), s.clone());
            tools.settle.selected = vec![Item::District(id)];
            Some(tr!("{name} drawn", name))
        }
    }
}

/// Lay the wall clicked so far.
fn finish_wall(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let points = std::mem::take(&mut tools.settle.points);
    if points.len() < 2 {
        return None;
    }
    let mut s = current(doc);
    let id = s.take_id();
    let village = s.place_of(points[0][0] as f64, points[0][2] as f64).0;
    let mut wall = Wall { id, village, points, height: tools.settle.wall_height, thickness: tools.settle.wall_thickness, locked: false };
    // Each point a block below the land's top, so that it stands on it.
    for p in &mut wall.points {
        p[1] -= 1;
    }
    let n = wall.columns().len();
    s.walls.push(wall);
    commit(doc, tr!("Lay a wall"), s);
    tools.settle.selected = vec![Item::Wall(id)];
    Some(tr!("A wall of {n} blocks laid", n))
}

/// The theme Village Pack `pack` names, as the village brush finds it,
/// `(its pack, its name)`: one of the game's villages by its name, else the
/// first theme of the Workshop package installed with that id, or of the
/// pack in folder `folder:<path>` (its folder added to the packs the brush
/// reads).
fn theme_of(tools: &mut ToolState, pack: &str) -> Option<(String, String)> {
    if GAME_VILLAGES.contains(&pack) {
        return Some((String::new(), pack.to_owned()));
    }
    let dir = pack_dir(pack)?;
    // The folders of Massif's own packs of before are dropped: a project
    // built with them rebuilds with the current ones.
    tools.village.packs.retain(|p| !is_stale_builtin(p));
    if !tools.village.packs.contains(&dir) {
        tools.village.packs.push(dir.clone());
    }
    tools.village.rt.themes(&tools.village.packs).into_iter().find(|t| t.dir.starts_with(&dir)).map(|t| (t.pack, t.name))
}

/// Its area in blocks (the shoelace formula).
fn area_of(outline: &[[i32; 2]]) -> f64 {
    let n = outline.len();
    (0..n).map(|i| {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64
    }).sum::<f64>().abs() / 2.0
}

/// Build village `vid` from its Village Pack: its squares, roads, plots,
/// buildings facing the roads and props, inside its outline, the land
/// under them levelled (the village brush's six stages, on another
/// thread). It replaces what the village had built before.
pub fn build_village(doc: &Document, tools: &mut ToolState, vid: Id) -> Feedback {
    let s = &doc.dimension().settlements;
    let v = s.village(vid)?.clone();
    if v.locked {
        return Some(tr!("{name} is locked", name = v.name));
    }
    let f = bounds(&v.outline)?;
    if f.max[0] - f.min[0] < 31 || f.max[1] - f.min[1] < 31 {
        return Some(tr!("Draw a larger village to build it: 32 × 32 blocks at least").to_owned());
    }
    // Nothing is built on the buildings it keeps (placed by hand, locked or
    // moved by hand), a little round them.
    let kept: Vec<Footprint> = s.buildings.iter().filter(|b| b.village == Some(vid) && !rebuilt(b)).map(|b| b.footprint()).collect();
    // The districts of a pack of their own are built apart, the rest of
    // the village with its own.
    let own: Vec<&District> = v.districts.iter().filter(|d| d.pack.is_some()).collect();
    let holes: Vec<Vec<[i32; 2]>> = own.iter().map(|d| d.outline.clone()).collect();
    let owned = |item: Item| doc.dimension().structures.iter().find(|st| st.owner == Some(item)).map(|st| st.id);
    // What was drawn for the steps of its pack's layout, which it is built
    // from once it has a main road.
    // A village of the example pack, no longer offered, is built again
    // with Medieval (what it built stays until then).
    let pack = match v.pack.as_deref() {
        Some(EXAMPLE_PACK) if !cfg!(test) => MEDIEVAL_PACK,
        p => p.unwrap_or(GAME_VILLAGES[0]),
    };
    if pack == MEDIEVAL_PACK || pack == JAPANESE_PACK {
        theme_of(tools, pack);
    }
    let plan = layout_in(tools, pack).map(|l| massif_structures::village::layout::plan(&l, &v.marks)).filter(|p| p.usable()).map(|mut p| {
        p.curves = v.settings.curves.unwrap_or(0.0);
        p
    });
    let main = match part(tools, &v, pack, &v.outline, None, true, &holes, &kept, v.walls.as_deref(), plan) {
        Ok(p) => p,
        Err(e) => return Some(e),
    };
    let mut parts = Vec::new();
    for d in &own {
        let df = bounds(&d.outline)?;
        if df.max[0] - df.min[0] < 23 || df.max[1] - df.min[1] < 23 {
            return Some(tr!("{name} is too small to be built with a pack of its own: 24 × 24 blocks at least", name = d.name.clone()));
        }
        match part(tools, &v, d.pack.as_deref().unwrap_or_default(), &d.outline, d.density, false, &[], &kept, None, None) {
            Ok((recipe, mask)) => parts.push(crate::structure_tool::VillagePart { district: d.id, recipe, mask: Some(std::sync::Arc::new(mask)), replace: owned(Item::District(d.id)) }),
            Err(e) => return Some(e),
        }
    }
    // What its districts built with a pack they no longer have goes.
    let remove: Vec<u32> = v.districts.iter().filter(|d| d.pack.is_none()).filter_map(|d| owned(Item::District(d.id))).collect();
    tools.structure.selected = None;
    tools.village.rt.ask(crate::structure_tool::VillageJob { recipe: main.0, mask: Some(std::sync::Arc::new(main.1)), replace: owned(Item::Village(vid)), village: Some(vid), parts, remove });
    Some(tr!("Building {name}…", name = v.name))
}

/// Whether building `b` of a village is laid again when its village is
/// built again: one it built, neither locked nor moved by hand.
fn rebuilt(b: &Building) -> bool {
    b.of_pack() && !b.locked && !b.moved
}

/// The recipe and the mask of a part of village `v` built with `pack`:
/// inside `outline`, outside `holes` and a little off the buildings
/// `kept`; `density` and `walls` (an enclosure) as given; built from
/// `plan`, what was drawn for its pack's layout, if any.
#[allow(clippy::too_many_arguments)]
fn part(tools: &mut ToolState, v: &Village, pack: &str, outline: &[[i32; 2]], density: Option<f32>, main: bool, holes: &[Vec<[i32; 2]>], kept: &[Footprint], walls: Option<&str>, plan: Option<massif_structures::village::plan::Plan>) -> Result<(massif_structures::placed::Recipe, massif_core::selection::Selection), String> {
    let Some((pack_dir, theme)) = theme_of(tools, pack) else {
        return Err(tr!("The village's pack is not installed: pick another in Pack").to_owned());
    };
    let f = bounds(outline).ok_or_else(String::new)?;
    let rect = massif_core::BlockRect::new(f.min[0], f.min[1], f.max[0] + 1, f.max[1] + 1);
    let mut recipe = tools.village.recipe(rect);
    if let massif_structures::placed::Recipe::Village { pack: p, theme: t, centre, size, params, seed } = &mut recipe {
        *p = pack_dir;
        *t = theme;
        *centre = [(rect.x0 + rect.x1) / 2, (rect.z0 + rect.z1) / 2];
        *size = [rect.x1 - rect.x0 + 2, rect.z1 - rect.z0 + 2];
        // A district's density, else the village's own.
        if let Some(d) = density.or(v.settings.density) {
            params.density = d;
        }
        // Its Wealth, −1 to 1, as the mean prosperity, 0 to 1.
        if let Some(w) = v.settings.wealth {
            params.wealth = (0.5 + w * 0.5).clamp(0.0, 1.0);
        }
        if let Some(w) = v.settings.road_width {
            params.street_width = Some(w);
        }
        params.gardens = v.settings.gardens;
        params.fields = v.settings.fields.unwrap_or(FIELDS);
        // Its pack's own roads (the Medieval pack's of gravel), not the
        // Structures tool's road type.
        params.road = massif_structures::village::RoadType::Theme;
        // Its houses editable (of cells, the pack's grammar), built by
        // hand (the pack's models) or both, where its pack has both.
        params.house_kind = Some(v.settings.houses.clone().unwrap_or_else(|| "editable".into()));
        // As many houses as the outline holds, not its bounds.
        if !params.houses_by_hand {
            let area = area_of(outline) - holes.iter().map(|h| area_of(h)).sum::<f64>();
            params.houses = Some(((area.max(0.0) * params.density.clamp(0.2, 1.0) as f64 / 1800.0).round() as u32).clamp(3, 120));
        }
        let enclosure = walls.and_then(massif_structures::village::walls::Enclosure::parse);
        params.walls = enclosure.is_some();
        if let Some(e) = enclosure {
            params.enclosure = e;
        }
        // Drawn, it is as large as its roads make it, walled if walls
        // were drawn (with the pack's ramparts, unless told otherwise).
        if let Some(pl) = &plan {
            if !params.houses_by_hand {
                params.houses = None;
            }
            if pl.walls.len() >= 3 {
                params.walls = true;
                params.enclosure = enclosure.unwrap_or(massif_structures::village::walls::Enclosure::before());
            }
        }
        params.plan = plan.map(Box::new);
        // As many buildings as the village was set to have; a district
        // keeps its own count, never the whole village's.
        if let Some(n) = v.settings.buildings.filter(|_| main) {
            params.houses = Some(n.clamp(3, 120));
            params.houses_by_hand = true;
        }
        *seed = v.seed;
    }
    let (outline, holes, kept) = (outline.to_vec(), holes.to_vec(), kept.to_vec());
    let mask = massif_core::selection::Selection::rasterize(rect, move |z, x0, row| {
        for (i, w) in row.iter_mut().enumerate() {
            let x = x0 + i as i32;
            let (cx, cz) = (x as f64 + 0.5, z as f64 + 0.5);
            if inside(&outline, cx, cz) && !holes.iter().any(|h| inside(h, cx, cz)) && !kept.iter().any(|k| x >= k.min[0] - 2 && x <= k.max[0] + 2 && z >= k.min[1] - 2 && z <= k.max[1] + 2) {
                *w = 255;
            }
        }
    });
    Ok((recipe, mask))
}

/// Whether piece `template` of a village built is a building (rather than
/// a street, a prop or a field): one of the game's houses or town centres,
/// or any of a pack's that is not a prop.
fn is_building(template: &str) -> bool {
    if template.contains("village/") {
        return template.contains("/houses/") || template.contains("/town_centers/");
    }
    !template.is_empty() && !template.starts_with("prop:")
}

/// A building's name from its piece: `plains_small_house_1` → "Small house 1".
fn piece_name(template: &str) -> String {
    let last = template.rsplit('/').next().unwrap_or(template);
    let last = ["plains_", "desert_", "savanna_", "taiga_", "snowy_"].iter().find_map(|p| last.strip_prefix(p)).unwrap_or(last);
    let words = last.replace('_', " ");
    let mut c = words.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A building of a village built, before it is one of the map's.
pub struct Piece {
    pub template: String,
    pub min: [i32; 3],
    pub model: massif_core::settlements::Model,
}

/// Take the buildings out of village `built`: their blocks each a model of
/// its own, the village keeping its streets, props, fields, villagers and
/// what grows under the eaves.
pub fn take_buildings(built: &mut massif_structures::vanilla::Built) -> Vec<Piece> {
    let s = &mut built.structure;
    let found: Vec<(String, [i32; 3], [i32; 3])> = s.pieces.iter().filter(|p| is_building(&p.template)).map(|p| (p.template.clone(), p.min, p.max)).collect();
    s.pieces.retain(|p| !is_building(&p.template));
    let boxes: Vec<([i32; 3], [i32; 3])> = found.iter().map(|f| (f.1, f.2)).collect();
    let models = massif_core::settlements::take_models(s, &boxes, &built.land);
    found.into_iter().zip(models).filter(|(_, m)| !m.blocks.is_empty()).map(|((template, min, max), mut model)| {
        // The land under its middle, as the village levelled it.
        let mid = ((min[0] + max[0]) / 2, (min[2] + max[2]) / 2);
        model.sunk = built.heights.get(&mid).map_or(0, |h| (h - min[1]).clamp(0, model.size[1]));
        Piece { template, min, model }
    }).collect()
}

/// The middle lines of the streets of village structure `st` (its paths
/// seen from above), spurs of less than 4 columns cut.
pub fn streets_of(st: &massif_core::structures::Structure) -> Vec<[i32; 2]> {
    let kinds: Vec<u8> = st.palette.iter().map(|p| massif_core::settlements::street_kind(p)).collect();
    let cells: std::collections::HashSet<(i32, i32)> = st.tops().into_iter().filter(|(_, (_, k))| kinds[*k as usize] == 1).map(|(c, _)| c).collect();
    massif_core::settlements::street_lines(&cells, 4)
}

/// The houses of the Medieval pack's grammar at each of their four turns:
/// each one's name, turn, size and blocks from the corner of their box,
/// and that corner as the house lays it from its origin.
type Shapes = Vec<(String, u8, [i32; 3], std::collections::HashSet<[i32; 3]>, [i32; 3])>;

fn grammar_shapes() -> &'static Shapes {
    static SHAPES: std::sync::OnceLock<Shapes> = std::sync::OnceLock::new();
    SHAPES.get_or_init(|| {
        let mut out = Vec::new();
        for (name, mut b) in massif_structures::village::medieval::grammar_houses() {
            for turns in 0..4 {
                b.turns = turns;
                let at = b.world_blocks();
                let lo = [0, 1, 2].map(|a| at.iter().map(|(q, _)| q[a]).min().unwrap_or(0));
                let hi = [0, 1, 2].map(|a| at.iter().map(|(q, _)| q[a]).max().unwrap_or(0));
                let set = at.iter().map(|(q, _)| [q[0] - lo[0], q[1] - lo[1], q[2] - lo[2]]).collect();
                out.push((name.clone(), turns, [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1], set, lo));
            }
        }
        out
    })
}

/// Piece `p` as a house of cells, if its pack drew it from the Medieval
/// pack's house grammar: the same blocks, which the Building Designer and
/// Reroll then work on. The grammar's house that lays every block it has
/// where the piece has one (a piece may hold a block of path at its door
/// too), at one of its four turns, else it stays a model.
fn cell_house(p: &Piece) -> Option<Building> {
    if p.template != "house" {
        return None;
    }
    let want: std::collections::HashSet<[i32; 3]> = p.model.blocks.iter().map(|k| [k[0] as i32, k[1] as i32, k[2] as i32]).collect();
    let size = [0, 1, 2].map(|a| want.iter().map(|q| q[a]).max().unwrap_or(0) + 1);
    let (name, turns, _, _, lo) = grammar_shapes().iter().filter(|(_, _, s, set, _)| *s == size && set.len() * 10 >= want.len() * 9).find(|(_, _, _, set, _)| set.is_subset(&want))?;
    let mut b = massif_structures::village::medieval::grammar_house(name)?;
    b.turns = *turns;
    b.origin = [p.min[0] - lo[0], p.min[1] - lo[1], p.min[2] - lo[2]];
    b.params.insert("pack house".into(), 1.0);
    Some(b)
}

/// The first building of `after` changed from `before` (its cells, type,
/// turn or place) so as to run into another it did not run into, and that
/// other.
pub fn runs_into(before: &Settlements, after: &Settlements) -> Option<(Id, Id)> {
    after.buildings.iter().filter(|b| before.building(b.id).is_none_or(|o| o.cells != b.cells || o.turns != b.turns || o.origin[0] != b.origin[0] || o.origin[2] != b.origin[2] || o.source != b.source || o.model != b.model)).find_map(|b| {
        let o = after.clash(b.id)?;
        (before.clash(b.id) != Some(o)).then_some((b.id, o))
    })
}

/// Building `id`'s name, else its type's.
fn name_of(s: &Settlements, id: Id) -> String {
    s.building(id).map_or_else(String::new, |b| if b.name.is_empty() { b.source.label().to_owned() } else { b.name.clone() })
}

/// Make `pieces` buildings of village `vid` in `s` (each in its district),
/// in place of those it had built before but for those locked; the village
/// marked built, its streets' lines `streets`.
pub fn settle_built(s: &mut Settlements, vid: Id, district: Option<Id>, pieces: Vec<Piece>, streets: Vec<[i32; 2]>) {
    let own: Vec<Id> = s.village(vid).map(|v| v.districts.iter().filter(|d| d.pack.is_some()).map(|d| d.id).collect()).unwrap_or_default();
    let of_part = |b: &Building| match district {
        Some(d) => b.district == Some(d),
        None => b.district.is_none_or(|d| !own.contains(&d)),
    };
    s.buildings.retain(|b| b.village != Some(vid) || !rebuilt(b) || !of_part(b));
    for p in pieces {
        let id = s.take_id();
        let b = match cell_house(&p) {
            Some(mut c) => {
                c.id = id;
                c.name = tr!("House").to_owned();
                c
            }
            None => {
                let mut b = Building::new(id, p.min, BuildingSource::Structure { asset: p.template.clone() });
                b.name = piece_name(&p.template);
                b.cells.clear();
                b.model = Some(Box::new(p.model));
                b
            }
        };
        s.buildings.push(b);
        s.settle(id);
        if let Some(b) = s.building_mut(id)
            && b.village != Some(vid)
        {
            (b.village, b.district) = (Some(vid), None);
        }
        if let Some(d) = district
            && let Some(b) = s.building_mut(id)
        {
            b.district = Some(d);
        }
    }
    if let Some(v) = s.village_mut(vid) {
        v.built = true;
        v.built_with = Some((v.settings.clone(), v.seed));
        v.built_marks = Some(v.marks.clone());
        match district.and_then(|d| v.districts.iter_mut().find(|x| x.id == d)) {
            Some(d) => d.streets = streets,
            None => v.streets = streets,
        }
    }
}

/// Fill village `vid` with buildings of the preview, on a grid, around
/// those there are.
#[cfg(test)]
pub fn fill_village(doc: &mut Document, tools: &mut ToolState, vid: Id) -> Feedback {
    let mut s = current(doc);
    let v = s.village(vid)?.clone();
    let f = bounds(&v.outline)?;
    let step = 16;
    let mut added = 0;
    let saved = (tools.settle.random, tools.settle.styles.clone(), tools.settle.turns);
    tools.settle.random = true;
    if tools.settle.styles.is_empty() {
        tools.settle.styles = vec!["House".into()];
    }
    let mut z = f.min[1] + step / 2;
    while z < f.max[1] {
        let mut x = f.min[0] + step / 2;
        while x < f.max[0] {
            let h = hash(x, z, v.seed as i32);
            let (jx, jz) = ((h % 5) as i32 - 2, (h / 5 % 5) as i32 - 2);
            let (bx, bz) = (x + jx, z + jz);
            if inside(&v.outline, bx as f64, bz as f64) {
                tools.settle.turns = (h / 25 % 4) as u8;
                let id = s.take_id();
                let b = next_building(doc, tools, id, bx, bz);
                let fp = b.footprint();
                let corners_in = [fp.min, fp.max, [fp.min[0], fp.max[1]], [fp.max[0], fp.min[1]]].iter().all(|c| inside(&v.outline, c[0] as f64 + 0.5, c[1] as f64 + 0.5));
                if corners_in && !s.buildings.iter().any(|o| o.footprint().grown(2).overlaps(&fp)) {
                    s.buildings.push(b);
                    s.settle(id);
                    added += 1;
                }
                tools.settle.draw = tools.settle.draw.wrapping_add(1);
            }
            x += step;
        }
        z += step;
    }
    (tools.settle.random, tools.settle.styles, tools.settle.turns) = saved;
    commit(doc, &tr!("Fill {name}", name = v.name.clone()), s);
    Some(tr!("{n} buildings placed in {name} (preview)", n = added, name = v.name))
}

/// Keys over the map: R turns, Delete deletes, copy and paste, Escape lets
/// go, Enter ends a wall.
pub fn keys(ctx: &egui::Context, doc: &mut Document, tools: &mut ToolState, hover: Option<(f64, f64)>) -> Feedback {
    if ctx.memory(|m| m.focused().is_some()) {
        return None;
    }
    let turn = if crate::keymap::take(ctx, crate::keymap::Action::ObjectTurn).is_some() {
        1
    } else if crate::keymap::take(ctx, crate::keymap::Action::ObjectTurnBack).is_some() {
        3
    } else {
        0
    };
    let (del, esc, enter, copy, cut, paste) = ctx.input(|i| {
        let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
        let cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
        let paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
        (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace), i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::Enter), copy, cut, paste)
    });
    let r_key = ctx.input(|i| i.key_pressed(egui::Key::R) && !i.modifiers.any());
    match tools.tool {
        Tool::BuildingPlace => {
            if turn > 0 || r_key {
                tools.settle.turns = (tools.settle.turns + if turn > 0 { turn } else { 1 }) % 4;
            }
            if esc {
                tools.settle.points.clear();
            }
            if enter {
                return finish_wall(doc, tools);
            }
            None
        }
        Tool::Structure if !tools.settle.line.is_empty() && (esc || enter) => {
            if esc {
                tools.settle.line.clear();
                return None;
            }
            end_layout_line(doc, tools)
        }
        Tool::Selection if tools.settle.mark.is_some() && (esc || del) => {
            let (vid, k) = tools.settle.mark.take()?;
            if esc {
                return None;
            }
            let mut s = current(doc);
            let reach = s.village(vid).and_then(|v| v.pack.clone()).and_then(|p| layout_in(tools, &p)).map_or(16, |l| l.reach);
            let v = s.village_mut(vid)?;
            let step = v.marks.get(k)?.step.clone();
            v.marks.remove(k);
            fit_outline(v, reach);
            commit(doc, &tr!("Delete {step}", step = step.clone()), s);
            Some(tr!("{step}: one deleted", step))
        }
        Tool::Selection | Tool::Building | Tool::VillagePlan => {
            if esc {
                if tools.settle.gesture.take().is_none() {
                    tools.settle.selected.clear();
                }
                return None;
            }
            if tools.tool == Tool::VillagePlan {
                return if del { delete(doc, tools) } else { None };
            }
            // A structure placed with the Structures tool, selected alone:
            // turned, copied, pasted or deleted as a building is.
            if tools.settle.selected.is_empty()
                && let Some(id) = tools.structure.selected
                && let Some(st) = doc.dimension().structures.iter().find(|s| s.id == id)
                && let Some(recipe) = crate::structure_tool::recipe_of(st)
            {
                let name = crate::i18n::tr_name(&st.name).to_owned();
                if turn > 0 || r_key {
                    let now = match &recipe {
                        massif_structures::placed::Recipe::Game { turn, seed, .. } | massif_structures::placed::Recipe::Schematic { turn, seed, .. } => crate::structure_tool::schematic_turn(*turn, *seed),
                        massif_structures::placed::Recipe::Village { .. } => return None,
                    };
                    crate::structure_tool::redo(tools, id, recipe.turned(now, if turn > 0 { turn } else { 1 }));
                    return Some(tr!("Turned a quarter").into());
                }
                if copy || cut {
                    tools.settle.structure_clip = Some(recipe);
                    tools.settle.clipboard = Default::default();
                    if cut {
                        return crate::structure_tool::remove(doc, tools, id);
                    }
                    return Some(tr!("{name} copied", name));
                }
                if del {
                    return crate::structure_tool::remove(doc, tools, id);
                }
            }
            if paste && tools.settle.clipboard.0.is_empty() && tools.settle.clipboard.1.is_empty()
                && let Some(recipe) = tools.settle.structure_clip.clone()
            {
                return crate::structure_tool::paste(tools, recipe, hover);
            }
            if (turn > 0 || r_key) && !tools.settle.selected.is_empty() {
                let mut s = current(doc);
                let sel = tools.settle.selected.clone();
                turn_and_spread(&mut s, &sel, if turn > 0 { turn } else { 1 }, 1.0);
                commit_moved(doc, tools, tr!("Turn"), s);
                return Some(tr!("Turned a quarter").into());
            }
            if copy || cut {
                let s = current(doc);
                let ids = buildings_of(&s, &tools.settle.selected);
                tools.settle.structure_clip = None;
                let walls: Vec<Wall> = tools.settle.selected.iter().filter_map(|i| if let Item::Wall(w) = i { s.wall(*w).cloned() } else { None }).collect();
                tools.settle.clipboard = (ids.iter().filter_map(|id| s.building(*id).cloned()).collect(), walls);
                let n = tools.settle.clipboard.0.len() + tools.settle.clipboard.1.len();
                if cut {
                    return delete(doc, tools);
                }
                return Some(tr!("{n} copied", n));
            }
            if paste {
                return paste_at(doc, tools, hover);
            }
            if del {
                return delete(doc, tools);
            }
            None
        }
        _ => None,
    }
}

/// Paste what was copied, its middle at `at` (or beside where it was).
pub fn paste_at(doc: &mut Document, tools: &mut ToolState, at: Option<(f64, f64)>) -> Feedback {
    let (bs, ws) = tools.settle.clipboard.clone();
    if bs.is_empty() && ws.is_empty() {
        return None;
    }
    let corners: Vec<[i32; 2]> = bs.iter().map(|b| b.footprint()).chain(ws.iter().filter_map(|w| w.footprint())).flat_map(|f| [f.min, f.max]).collect();
    let f = bounds(&corners)?;
    let c = f.centre();
    let (dx, dz) = match at {
        Some((x, z)) => ((x - c[0]).round() as i32, (z - c[1]).round() as i32),
        None => (f.max[0] - f.min[0] + 4, 0),
    };
    let mut s = current(doc);
    let items = s.duplicate(&bs, &ws, dx, dz);
    for i in &items {
        if let Item::Building(id) = *i {
            let c = s.building(id).map(|b| b.footprint().centre());
            if let (Some(c), Some(b)) = (c, s.building_mut(id)) {
                b.origin[1] = ground(doc, c[0] as i32, c[1] as i32) - b.model.as_ref().map_or(0, |m| m.sunk);
            }
        }
    }
    let n = items.len();
    commit(doc, tr!("Paste"), s);
    tools.settle.selected = items;
    Some(tr!("{n} pasted", n))
}

/// Delete what is selected (locked items stay).
pub fn delete(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    if tools.settle.selected.is_empty() {
        return None;
    }
    let mut s = current(doc);
    let n = s.remove(&tools.settle.selected);
    let kept = tools.settle.selected.len() - n;
    tools.settle.selected.retain(|i| s.is_locked(*i));
    if n > 0 {
        // What the villages deleted had built goes with them, the land it
        // levelled given back.
        let gone: Vec<Id> = doc.dimension().settlements.villages.iter().filter(|v| s.village(v.id).is_none()).map(|v| v.id).collect();
        let gone_d: Vec<Id> = doc.dimension().settlements.villages.iter().flat_map(|v| &v.districts).filter(|d| s.district(d.id).is_none()).map(|d| d.id).collect();
        if *doc.dimension().settlements != s {
            let dim = doc.dim;
            doc.history.begin(tr!("Delete").to_owned(), dim);
            {
                let mut edit = doc.history.edit(&mut doc.world, 0);
                while let Some(k) = edit.dim().structures.iter().position(|st| match st.owner {
                    Some(Item::Village(v)) => gone.contains(&v),
                    Some(Item::District(d)) => gone_d.contains(&d),
                    _ => false,
                }) {
                    let ground = edit.dim().structures[k].ground.clone();
                    massif_core::structures::restore_ground(&mut edit, &ground);
                    edit.structures_mut().remove(k);
                }
                edit.set_settlements(s);
            }
            doc.commit();
        }
    }
    Some(if kept > 0 { tr!("{n} deleted, {kept} locked kept", n, kept) } else { tr!("{n} deleted", n) })
}

// ------------------------------------------------------------- drawing --

/// The villages, districts, buildings and walls over the 2D map, the
/// selection and its transform box, and what the tool in hand would do.
pub fn draw(ui: &Ui, painter: &egui::Painter, screen: &dyn Fn(f64, f64) -> Pos2, hover: Option<(f64, f64)>, doc: &Document, tools: &ToolState) {
    let pal = Palette::of(ui);
    let s = &doc.dimension().settlements;
    let active = is_settle(tools.tool);
    let accent = pal.accent;
    let line = |pts: &[[i32; 2]]| -> Vec<Pos2> { pts.iter().map(|p| screen(p[0] as f64, p[1] as f64)).collect() };
    let font = egui::FontId::proportional(12.0);
    let selected = |i: Item| tools.settle.selected.contains(&i) && active;
    // The settlements as the gesture under way would leave them: the
    // villages' frames follow a move, a resize or a turn.
    let moved = transformed(doc, tools);
    let shown: &Settlements = moved.as_ref().unwrap_or(s);
    // The streets of the built villages, ribbons three blocks wide in one
    // flat track colour along their middle lines, cased in a darker one so
    // they stand out of sand, under the outlines.
    let cell = |c: &[i32; 2], r: f64| egui::Rect::from_two_pos(screen(c[0] as f64 - r, c[1] as f64 - r), screen(c[0] as f64 + 1.0 + r, c[1] as f64 + 1.0 + r));
    for (r, col) in [(1.6, egui::Color32::from_rgb(132, 110, 78)), (1.0, egui::Color32::from_rgb(238, 226, 194))] {
        for v in &s.villages {
            for c in v.streets.iter().chain(v.districts.iter().flat_map(|d| &d.streets)) {
                painter.rect_filled(cell(c, r), 0.0, col);
            }
        }
    }
    for v in &shown.villages {
        let pts = line(&v.outline);
        let width = if selected(Item::Village(v.id)) { 2.5 } else { 1.5 };
        let col = if active { accent } else { accent.gamma_multiply(0.6) };
        painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(width, col)));
        for d in &v.districts {
            let dp = line(&d.outline);
            let w = if selected(Item::District(d.id)) { 2.0 } else { 1.0 };
            painter.add(egui::Shape::dashed_line(&[dp.clone(), vec![dp[0]]].concat(), Stroke::new(w, col.gamma_multiply(0.8)), 6.0, 4.0));
            if let Some(f) = bounds(&d.outline) {
                let c = f.centre();
                painter.text(screen(c[0], c[1]), egui::Align2::CENTER_CENTER, &d.name, egui::FontId::proportional(11.0), col.gamma_multiply(0.9));
            }
        }
        {
            let mut name = v.name.clone();
            if v.locked {
                name = format!("{} {name}", theme::glyph(Icon::Lock));
            }
            let galley = painter.layout_no_wrap(name, font.clone(), pal.text);
            let Some(r) = label_rect(v, screen, galley.size()) else { continue };
            painter.rect_filled(r, theme::MIN_RADIUS, pal.panel.gamma_multiply(0.9));
            painter.galley(r.min + vec2(6.0, 2.0), galley, pal.text);
        }
    }
    // What was drawn for the steps of the villages' layouts, while a
    // village is laid out or with the Selection tool.
    if laying(tools) || tools.tool == Tool::Selection {
        let hot = laying_village(doc, tools).filter(|_| laying(tools));
        for v in shown.villages.iter().filter(|v| !v.marks.is_empty()) {
            if let Some(layout) = v.pack.as_deref().and_then(|p| layout_in(tools, p)) {
                crate::layout_ui::draw_marks(painter, screen, v, &layout, tools.settle.step.as_deref().filter(|_| hot == Some(v.id)));
            }
        }
        // The road, wall or point selected.
        if let Some((vid, k)) = tools.settle.mark
            && let Some(v) = s.village(vid)
        {
            crate::layout_ui::draw_selected(painter, screen, v, v.pack.as_deref().and_then(|p| layout_in(tools, p)).as_ref(), k, Palette::of(ui).accent);
        }
        // What the step in hand is drawing: the road or wall clicked so
        // far and on to the pointer, the zone's brush and its strokes.
        if let Some((vid, step, layout)) = step_in_hand(doc, tools) {
            let blank = blank_village(tools);
            let v = vid.and_then(|vid| s.village(vid)).unwrap_or(&blank);
            crate::layout_ui::draw_in_hand(painter, screen, v, &layout, &step, &tools.settle.line, hover, tools.settle.zone_radius as f64, match &tools.settle.gesture {
                Some(Gesture::Paint { erase, cells, .. }) => Some((*erase, cells)),
                _ => None,
            });
        }
    }
    // Buildings and walls as the gesture would leave them.
    for b in &shown.buildings {
        let f = b.footprint();
        let r = Rect::from_two_pos(screen(f.min[0] as f64, f.min[1] as f64), screen(f.max[0] as f64 + 1.0, f.max[1] as f64 + 1.0));
        let sel = selected(Item::Building(b.id));
        painter.rect(r, 1.0, accent.gamma_multiply(if sel { 0.45 } else { 0.18 }), Stroke::new(if sel { 2.0 } else { 1.0 }, accent), StrokeKind::Inside);
        // Its front: where the door is (the cells' north side before turning).
        let (lo, _) = b.cell_bounds();
        if let Some(c) = b.cells.iter().filter(|c| c.at[1] == lo[1] && c.kind == CellKind::Room).min_by_key(|c| (c.at[2], c.at[0])) {
            // Cells share their walls: they are a cell less one apart. The
            // door in the middle of the front of its row of rooms.
            let row = |x: i32| b.cells.iter().any(|o| o.at == [x, c.at[1], c.at[2]] && o.kind == CellKind::Room);
            let (mut a, mut e) = (c.at[0], c.at[0]);
            while row(a - 1) {
                a -= 1;
            }
            while row(e + 1) {
                e += 1;
            }
            let lx = ((a - lo[0]) * (b.cell[0] - 1) + (e + 1 - lo[0]) * (b.cell[0] - 1)) / 2;
            let lz = (c.at[2] - lo[2]) * (b.cell[2] - 1);
            let [x, z] = b.to_world(lx, lz);
            painter.circle_filled(screen(x as f64 + 0.5, z as f64 + 0.5), (r.width().min(r.height()) * 0.08).clamp(2.0, 5.0), pal.text);
        }
        if b.locked && r.width() > 18.0 {
            painter.text(r.center(), egui::Align2::CENTER_CENTER, theme::glyph(Icon::Lock), egui::FontId::proportional(11.0), pal.text);
        }
    }
    for w in &shown.walls {
        let pts: Vec<Pos2> = w.points.iter().map(|p| screen(p[0] as f64 + 0.5, p[2] as f64 + 0.5)).collect();
        let sel = selected(Item::Wall(w.id));
        painter.add(egui::Shape::line(pts, Stroke::new(if sel { 5.0 } else { 3.5 }, if sel { accent } else { pal.text.gamma_multiply(0.75) })));
    }
    if !active {
        return;
    }
    // The transform box.
    if matches!(tools.tool, Tool::Selection | Tool::Building) && let Some(f) = selection_bounds(shown, &tools.settle.selected) {
        let r = screen_rect(screen, f).expand(4.0);
        painter.rect_stroke(r, theme::MIN_RADIUS, Stroke::new(1.0, accent), StrokeKind::Outside);
        for q in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()] {
            let h = Rect::from_center_size(q, vec2(8.0, 8.0));
            painter.rect(h, 2.0, pal.panel, Stroke::new(1.5, accent), StrokeKind::Inside);
        }
        let rh = rotate_handle(r);
        painter.line_segment([r.center_top(), rh], Stroke::new(1.0, accent));
        painter.circle(rh, 5.5, pal.panel, Stroke::new(1.5, accent));
        if let Some(Gesture::Rotate { from, now, .. }) = &tools.settle.gesture {
            painter.text(rh - vec2(0.0, 14.0), egui::Align2::CENTER_CENTER, format!("{}°", quarter_turns(*from, *now) as u32 * 90), font.clone(), pal.text);
        }
    }
    match &tools.settle.gesture {
        Some(Gesture::Area { from, to } | Gesture::Pick { from, to, .. }) => {
            let r = Rect::from_two_pos(screen(from[0], from[1]), screen(to[0], to[1]));
            painter.rect(r, 0.0, accent.gamma_multiply(0.08), Stroke::new(1.5, accent), StrokeKind::Inside);
        }
        Some(Gesture::Lasso(points)) => {
            painter.add(egui::Shape::line(line(points), Stroke::new(1.5, accent)));
        }
        _ => {}
    }
    // The building in hand, under the pointer.
    if tools.tool == Tool::BuildingPlace {
        match tools.settle.places {
            Places::Building => {
                if let Some((x, z)) = hover {
                    let b = next_building(doc, tools, u32::MAX, x.floor() as i32, z.floor() as i32);
                    let f = b.footprint();
                    let clash = s.buildings.iter().any(|o| o.footprint().overlaps(&f));
                    let col = if clash { pal.danger } else { accent };
                    let r = screen_rect(screen, f);
                    painter.rect(r, 1.0, col.gamma_multiply(0.25), Stroke::new(1.5, col), StrokeKind::Inside);
                    // Its cells' grid.
                    let [cw, _, cd] = b.cell;
                    let (w, d) = ((f.max[0] - f.min[0] + 1) / cw.max(1), (f.max[1] - f.min[1] + 1) / cd.max(1));
                    let (w, d) = if b.turns % 2 == 1 { ((f.max[0] - f.min[0] + 1) / cd.max(1), (f.max[1] - f.min[1] + 1) / cw.max(1)) } else { (w, d) };
                    for i in 1..w {
                        let xx = r.left() + r.width() * i as f32 / w as f32;
                        painter.line_segment([pos2(xx, r.top()), pos2(xx, r.bottom())], Stroke::new(0.5, col.gamma_multiply(0.6)));
                    }
                    for i in 1..d {
                        let zz = r.top() + r.height() * i as f32 / d as f32;
                        painter.line_segment([pos2(r.left(), zz), pos2(r.right(), zz)], Stroke::new(0.5, col.gamma_multiply(0.6)));
                    }
                    let label = format!("{} · {}×{}", b.source.label(), f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1);
                    painter.text(r.center_bottom() + vec2(0.0, 10.0), egui::Align2::CENTER_CENTER, label, font, pal.text);
                }
            }
            Places::Wall => {
                let mut pts: Vec<Pos2> = tools.settle.points.iter().map(|p| screen(p[0] as f64 + 0.5, p[2] as f64 + 0.5)).collect();
                if let (Some((x, z)), false) = (hover, pts.is_empty()) {
                    pts.push(screen(x.floor() + 0.5, z.floor() + 0.5));
                }
                for p in &pts {
                    painter.circle_filled(*p, 3.0, accent);
                }
                painter.add(egui::Shape::line(pts, Stroke::new(3.0, accent.gamma_multiply(0.8))));
            }
        }
    }
}

// ------------------------------------------------------- tool settings --

/// "Preview": what the engine does behind this is a placeholder.
pub fn preview_chip(ui: &mut Ui) {
    let pal = Palette::of(ui);
    egui::Frame::new().fill(pal.header).corner_radius(theme::MIN_RADIUS).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new(tr!("Preview")).size(10.5).color(pal.weak));
    });
}

fn heading(ui: &mut Ui, icon: Icon, title: &str) {
    ui.horizontal_wrapped(|ui| {
        section(ui, icon, title);
        preview_chip(ui);
    });
}

/// The Architecture Packs installed, Massif's Preview pack first.
fn arch_packs() -> Vec<(String, String)> {
    let mut out = vec![(PREVIEW_PACK.to_owned(), tr!("Massif Preview").to_owned())];
    out.extend(crate::workshop::installed(massif_core::package::Kind::ArchitecturePack).into_iter().map(|i| (i.id.to_string(), i.name)));
    out
}

/// The custom Village Packs, `(id, name)`: those installed from the
/// Workshop, then the folders added. The game's villages are not among
/// them: they are structures of the Structure tool.
pub fn village_packs(tools: &ToolState) -> Vec<(String, String)> {
    let installed = crate::workshop::installed(massif_core::package::Kind::VillagePack);
    // Massif's own first: Medieval (the example only in the tests, which
    // build its plain boxes).
    let mut out: Vec<(String, String)> = vec![(MEDIEVAL_PACK.to_owned(), tr!("Medieval").to_owned()), (JAPANESE_PACK.to_owned(), tr!("Japanese").to_owned())];
    if cfg!(test) {
        out.push((EXAMPLE_PACK.to_owned(), tr!("Bourg (example)").to_owned()));
    }
    out.extend(installed.iter().map(|i| (i.id.to_string(), i.name.clone())));
    let themes = tools.village.rt.themes(&tools.village.packs);
    let own = [example_pack_root(), medieval_pack_root(), japanese_pack_root()];
    for d in tools.village.packs.iter().filter(|d| !installed.iter().any(|i| i.dir == **d) && !own.contains(d) && !is_stale_builtin(d)) {
        let name = themes.iter().find(|t| t.dir.starts_with(d) && !t.pack.is_empty()).map_or_else(|| d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), |t| t.pack.clone());
        out.push((format!("folder:{}", d.display()), name));
    }
    out
}

fn pack_label(list: &[(String, String)], id: &str) -> String {
    if id.is_empty() {
        return tr!("None").to_owned();
    }
    if GAME_VILLAGES.contains(&id) {
        return format!("{id} ({})", tr!("game"));
    }
    list.iter().find(|p| p.0 == id).map_or_else(|| id.to_owned(), |p| p.1.clone())
}

/// The Village Pack Massif comes with: a village grown round a rallying
/// point, with a main road if one wants (its buildings plain boxes until
/// the community's are in).
pub const EXAMPLE_PACK: &str = "builtin:bourg";

/// Massif's Medieval pack: the village grown round its square, a church
/// facing it and the town hall beside it, the user's builds.
pub const MEDIEVAL_PACK: &str = "builtin:medieval";

/// Massif's Japanese pack: the village grown round a temple's forecourt,
/// the sandō its main road, the user's builds.
pub const JAPANESE_PACK: &str = "builtin:japanese";

/// The folder of the example pack, written into Massif's own folder the
/// first time it is used (again when Massif's version of it changes).
fn example_pack_dir() -> Option<std::path::PathBuf> {
    let root = example_pack_root();
    if !root.join("village.json").exists() {
        massif_structures::village::testpack::write_centre_pack(root.parent()?).ok()?;
    }
    Some(root)
}

/// The folder of the Medieval pack, written as the example's.
fn medieval_pack_dir() -> Option<std::path::PathBuf> {
    let root = medieval_pack_root();
    if !root.join("village.json").exists() {
        massif_structures::village::medieval::write_medieval_pack(root.parent()?).ok()?;
    }
    Some(root)
}

/// The folder of the Japanese pack, written as the example's.
fn japanese_pack_dir() -> Option<std::path::PathBuf> {
    let root = japanese_pack_root();
    if !root.join("village.json").exists() {
        massif_structures::village::japanese::write_japanese_pack(root.parent()?).ok()?;
    }
    Some(root)
}

/// Where Massif's own packs are written.
fn builtin_packs() -> std::path::PathBuf {
    match std::env::var_os("MASSIF_BUILTIN_PACKS_DIR") {
        Some(d) => std::path::PathBuf::from(d),
        None => crate::preview::storage_dir().unwrap_or_else(std::env::temp_dir).join("builtin-packs"),
    }
}

/// Whether `dir` is an older version of one of Massif's own packs
/// (`builtin-packs/medieval-1`, written by an earlier Massif): its pack and
/// theme bear the same names as the current one's, which must win, so it
/// is never read.
pub fn is_stale_builtin(dir: &std::path::Path) -> bool {
    let current = [medieval_pack_root(), example_pack_root(), japanese_pack_root()];
    dir.starts_with(builtin_packs()) && !current.iter().any(|c| c.parent().is_some_and(|p| dir.starts_with(p)))
}

/// Where the example pack's folder is, written or not.
fn example_pack_root() -> std::path::PathBuf {
    builtin_packs().join("bourg-1").join("Bourg")
}

/// Where the Medieval pack's folder is, written or not (its version in
/// the name: a new one is written when the pack changes). The name holds a
/// fingerprint of its grammar's houses too: a copy written before the
/// house grammar changed lays houses that are not the cells' any more, and
/// they would stay models, out of the Building Designer's reach.
fn medieval_pack_root() -> std::path::PathBuf {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let name = NAME.get_or_init(|| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        massif_structures::village::medieval::house_variants().hash(&mut h);
        format!("medieval-11-{:08x}", h.finish() as u32)
    });
    builtin_packs().join(name).join("Medieval")
}

/// Where the Japanese pack's folder is, written or not.
fn japanese_pack_root() -> std::path::PathBuf {
    builtin_packs().join("japanese-2").join("Japanese")
}

/// The folder of Village Pack `pack` (an installed package's id, Massif's
/// example, or `folder:<path>`).
fn pack_dir(pack: &str) -> Option<std::path::PathBuf> {
    if pack == EXAMPLE_PACK {
        return example_pack_dir();
    }
    if pack == MEDIEVAL_PACK {
        return medieval_pack_dir();
    }
    if pack == JAPANESE_PACK {
        return japanese_pack_dir();
    }
    match pack.strip_prefix("folder:") {
        Some(path) => Some(std::path::PathBuf::from(path)),
        None => crate::workshop::installed(massif_core::package::Kind::VillagePack).into_iter().find(|i| i.id.to_string() == pack).map(|i| i.dir),
    }
}

/// The layout steps of Village Pack `pack`, if it declares them and is
/// read already (see [`theme_of`], which reads it).
pub fn layout_in(tools: &ToolState, pack: &str) -> Option<massif_structures::village::layout::Layout> {
    let dir = pack_dir(pack)?;
    tools.village.rt.themes(&tools.village.packs).into_iter().find(|t| t.dir.starts_with(&dir)).and_then(|t| t.layout)
}

/// Tool Settings of the Village, Building and Selection tools.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    match tools.tool {
        Tool::VillagePlan => village_settings(ui, tools, doc),
        Tool::BuildingPlace => building_settings(ui, tools, doc),
        _ => selection_settings(ui, tools, doc),
    }
}

fn village_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    heading(ui, Icon::Castle, tr!("Village"));
    let mut note = None;
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Draw"), |ui| {
            let on = [tools.settle.draws == Draws::Village, tools.settle.draws == Draws::District];
            if let Some(k) = widgets::button_group(ui, "village draws", &[tr!("Village"), tr!("District")], &on) {
                tools.settle.draws = [Draws::Village, Draws::District][k];
            }
        });
        widgets::row(ui, tr!("Area"), |ui| {
            let on = [tools.settle.area == AreaMode::Rectangle, tools.settle.area == AreaMode::Lasso];
            if let Some(k) = widgets::button_group(ui, "village area", &[tr!("Rectangle"), tr!("Lasso")], &on) {
                tools.settle.area = [AreaMode::Rectangle, AreaMode::Lasso][k];
            }
        });
        widgets::row(ui, tr!("Pack"), |ui| {
            let packs = village_packs(tools);
            widgets::combo("village pack").selected_text(pack_label(&packs, &tools.settle.village_pack)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 170.0)).truncate().show_ui(ui, |ui| {
                for (id, name) in &packs {
                    ui.selectable_value(&mut tools.settle.village_pack, id.clone(), name);
                }
            });
        });
    });
    hint(ui, match (tools.settle.draws, tools.settle.area) {
        (Draws::Village, AreaMode::Rectangle) => tr!("Drag on the map to draw a village's outline, then lay it out by its pack's steps below."),
        (Draws::Village, AreaMode::Lasso) => tr!("Draw the village's outline, holding the button."),
        (Draws::District, _) => tr!("Draw a district inside the village selected."),
    });
    let vid = village_of(doc, &tools.settle.selected);
    if let Some(vid) = vid {
        // The steps of its pack's layout, if it declares them.
        let v = doc.dimension().settlements.village(vid).cloned();
        let layout = v.as_ref().and_then(|v| v.pack.clone()).and_then(|p| {
            theme_of(tools, &p)?;
            layout_in(tools, &p)
        });
        let mut ready = true;
        match (&v, &layout) {
            (Some(v), Some(layout)) => {
                if tools.settle.step.as_ref().is_some_and(|s| layout.step(s).is_none()) {
                    tools.settle.step = None;
                }
                let dim = doc.dimension();
                let before = tools.settle.step.clone();
                let checks = crate::layout_ui::checklist(ui, &mut tools.settle.step, v, layout, &|x, z| massif_core::ops::water_at(dim, x, z).is_some());
                if tools.settle.step != before {
                    tools.settle.line.clear();
                }
                // The brush of a zone in hand.
                if tools.settle.step.as_deref().and_then(|id| layout.step(id)).is_some_and(|s| s.kind == massif_structures::village::layout::Kind::Zone) {
                    widgets::well(ui, |ui| {
                        widgets::row(ui, tr!("Brush"), |ui| {
                            ui.add(Field::new(&mut tools.settle.zone_radius, 4.0..=48.0).suffix(tr!(" blocks")));
                        });
                    });
                }
                ready = massif_structures::village::layout::buildable(&checks);
            }
            _ => tools.settle.step = None,
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let busy = tools.village.rt.is_busy();
            let build = ui.add_enabled(!busy && ready, egui::Button::new(theme::with_icon(Icon::House, tr!("Build the village"))).truncate());
            let build = if ready { build.on_hover_text(tr!("Lays its roads, buildings and props from its pack, inside its outline, the land under them levelled")) } else { build.on_disabled_hover_text(tr!("Draw the steps in red first")) };
            if build.clicked() {
                note = build_village(doc, tools, vid);
            }
            if button(ui, theme::with_icon(Icon::Trash2, tr!("Delete"))).clicked() {
                tools.settle.selected = vec![Item::Village(vid)];
                note = delete(doc, tools);
            }
        });
    }
    ui.add_space(6.0);
    if let Some(n) = outline_tree(ui, tools, doc) {
        note = Some(n);
    }
    note
}


/// Whether village `v` is one of a Village Pack's (laid out by its
/// steps), not one of the game's.
fn of_a_pack(v: &Village) -> bool {
    v.pack.as_deref().is_some_and(|p| !p.is_empty() && !GAME_VILLAGES.contains(&p))
}

/// Make village `vid` the active one: selected, its pack picked in the
/// Structures tool, the map gliding to it.
fn activate(doc: &Document, tools: &mut ToolState, vid: Id) {
    let Some(v) = doc.dimension().settlements.village(vid) else { return };
    tools.settle.active = Some(vid);
    tools.settle.selected = vec![Item::Village(vid)];
    if let Some(p) = &v.pack {
        if tools.settle.village_pack != *p {
            tools.settle.step = None;
        }
        tools.settle.village_pack = p.clone();
    }
    tools.settle.line.clear();
    if let Some(f) = bounds(&v.outline) {
        tools.settle.glide = Some([f.min[0], f.min[1], f.max[0], f.max[1]]);
    }
}

/// The Villages panel, flat in one well: a row for each village of a
/// Village Pack on the map (its name; its pack and where it stands), the
/// active one highlighted with its steps as rows under it, the step in
/// hand's line, then Build and its menu; New village above the well, which
/// picks the pack.
pub fn villages_panel(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    // A village selected on the map becomes the active one.
    if let Some(v) = village_of(doc, &tools.settle.selected)
        && tools.settle.active != Some(v)
        && doc.dimension().settlements.village(v).is_some_and(of_a_pack)
    {
        tools.settle.active = Some(v);
    }
    read_picked(tools);
    let villages: Vec<Village> = doc.dimension().settlements.villages.iter().filter(|v| of_a_pack(v)).cloned().collect();
    let packs = village_packs(tools);
    let pal = theme::Palette::of(ui);
    let mut note = None;
    // A new village: its pack picked from a list that unfolds under the
    // button (the last used first), Add a pack… at its end.
    let open = tools.settle.choosing_pack;
    if ui.add(egui::Button::selectable(open, theme::with_icon(Icon::Plus, tr!("New village")))).clicked() {
        tools.settle.choosing_pack = !open;
    }
    if tools.settle.choosing_pack {
        let mut list = packs.clone();
        if let Some(k) = list.iter().position(|p| p.0 == tools.settle.village_pack) {
            let last = list.remove(k);
            list.insert(0, last);
        }
        widgets::well(ui, |ui| {
            for (id, name) in &list {
                if ui.add(egui::Button::selectable(false, theme::with_icon(Icon::Castle, name)).frame_when_inactive(false).truncate()).clicked() {
                    tools.settle.choosing_pack = false;
                    note = new_village(doc, tools, id);
                }
            }
            if ui.add(egui::Button::selectable(false, theme::with_icon(Icon::FolderPlus, tr!("Add a pack…"))).frame_when_inactive(false)).on_hover_text(tr!("A folder of schematics by type, with its village.json: see Village packs in the guide")).clicked() {
                tools.settle.choosing_pack = false;
                if let Some(dir) = rfd::FileDialog::new().set_title(tr!("A village pack")).pick_folder() {
                    if !tools.village.packs.contains(&dir) {
                        tools.village.packs.push(dir.clone());
                    }
                    note = new_village(doc, tools, &format!("folder:{}", dir.display()));
                }
            }
        });
    }
    ui.add_space(6.0);
    if villages.is_empty() {
        hint(ui, tr!("Choose a pack, then place the first point on the map."));
    } else {
        widgets::well(ui, |ui| {
            for (k, v) in villages.iter().enumerate() {
                let on = tools.settle.active == Some(v.id);
                let pack = v.pack.clone().unwrap_or_default();
                theme_of(tools, &pack);
                let layout = layout_in(tools, &pack);
                let dim = doc.dimension();
                let water = |x: i32, z: i32| massif_core::ops::water_at(dim, x, z).is_some();
                let checks = layout.as_ref().map(|l| massif_structures::village::layout::check_on(l, &v.marks, &v.outline, &water));
                let ready = checks.as_ref().is_none_or(|c| massif_structures::village::layout::buildable(c));
                let built = dim.settlements.buildings.iter().filter(|b| b.village == Some(v.id)).count();
                let (state, colour) = if v.built || built > 0 {
                    (tr!("Built · {n} buildings", n = built), pal.success)
                } else if ready && !v.marks.is_empty() {
                    (tr!("Ready to build").to_owned(), pal.success)
                } else {
                    (tr!("Steps missing").to_owned(), pal.danger)
                };
                // The village's row.
                let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
                if k > 0 {
                    ui.painter().hline(r.x_range().expand(12.0), r.top(), egui::Stroke::new(1.0, pal.border));
                }
                let back = r.expand2(egui::vec2(6.0, -2.0));
                if on {
                    ui.painter().rect(back, theme::MIN_RADIUS, pal.accent_soft, egui::Stroke::new(1.0, pal.accent), egui::StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(back, theme::MIN_RADIUS, widgets::menu_row_fill(ui, false, true));
                }
                let name = ui.painter().layout_no_wrap(v.name.clone(), egui::FontId::proportional(13.0), pal.text);
                ui.painter().galley(egui::pos2(r.left() + 2.0, r.top() + 5.0), name, pal.text);
                ui.painter().circle_filled(egui::pos2(r.left() + 6.0, r.top() + 29.0), 3.5, colour);
                let sub = ui.painter().layout_no_wrap(format!("{state} · {}", pack_label(&packs, &pack)), egui::FontId::proportional(11.0), pal.weak);
                ui.painter().galley(egui::pos2(r.left() + 16.0, r.top() + 22.0), sub, pal.weak);
                let row = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if row.clicked() && !on {
                    activate(doc, tools, v.id);
                }
                // Accessible as a button, for keyboards and the tests.
                row.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &v.name));
                if !on {
                    continue;
                }
                // Renaming it.
                if let Some((rid, name)) = &mut tools.settle.renaming
                    && *rid == v.id
                {
                    let edit = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    if edit.lost_focus() {
                        let (rid, name) = tools.settle.renaming.take().unwrap_or_default();
                        let mut s = current(doc);
                        if let Some(v) = s.village_mut(rid).filter(|_| !name.trim().is_empty()) {
                            v.name = name.trim().to_owned();
                            commit(doc, tr!("Rename village"), s);
                        }
                    } else {
                        edit.request_focus();
                    }
                }
                // Its steps, flat under it.
                match &layout {
                    Some(layout) => {
                        if tools.settle.step.as_ref().is_some_and(|s| layout.step(s).is_none()) {
                            tools.settle.step = None;
                        }
                        if !laying(tools) {
                            tools.settle.step = None;
                        }
                        let before = tools.settle.step.clone();
                        let dim = doc.dimension();
                        crate::layout_ui::step_rows(ui, &mut tools.settle.step, v, layout, &|x, z| massif_core::ops::water_at(dim, x, z).is_some());
                        if tools.settle.step != before {
                            tools.settle.line.clear();
                            // A step taken in hand is drawn with the
                            // Structures tool, laying this village out.
                            if tools.settle.step.is_some() {
                                tools.select(Tool::Structure);
                                tools.settle.laying = true;
                                tools.settle.village_pack = pack.clone();
                                tools.structure.village = false;
                                tools.structure.selected = None;
                            }
                        }
                        if tools.settle.step.as_deref().and_then(|id| layout.step(id)).is_some_and(|s| s.kind == massif_structures::village::layout::Kind::Zone) {
                            widgets::row(ui, tr!("Brush"), |ui| {
                                ui.add(Field::new(&mut tools.settle.zone_radius, 4.0..=48.0).suffix(tr!(" blocks")));
                            });
                        }
                    }
                    None => hint(ui, tr!("This pack declares no steps: draw its main road, and Massif lays the rest.")),
                }
                // Build and its menu, on one line.
                let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
                ui.painter().hline(r.x_range().expand(12.0), r.top(), egui::Stroke::new(1.0, pal.border));
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    let busy = tools.village.rt.is_busy();
                    let label = if v.built || built > 0 { tr!("Build it again") } else { tr!("Build the village") };
                    let build = ui.add_enabled(!busy && ready, egui::Button::new(theme::with_icon(Icon::House, label)).truncate());
                    let build = if ready { build.on_hover_text(tr!("Lays its roads, buildings and props from its pack, the land under them levelled")) } else { build.on_disabled_hover_text(tr!("Draw the steps in red first")) };
                    if build.clicked() {
                        note = build_village(doc, tools, v.id);
                    }
                    // Its menu, unfolded on the same line.
                    let more = tools.settle.village_menu == Some(v.id);
                    if ui.add(egui::Button::selectable(more, egui::RichText::new(theme::glyph(Icon::Ellipsis).to_string()).size(14.0).color(pal.weak))).clicked() {
                        tools.settle.village_menu = if more { None } else { Some(v.id) };
                    }
                    if more {
                        if button(ui, tr!("Rename")).clicked() {
                            tools.settle.renaming = Some((v.id, v.name.clone()));
                            tools.settle.village_menu = None;
                        }
                        if button(ui, tr!("Delete")).clicked() {
                            tools.settle.selected = vec![Item::Village(v.id)];
                            note = delete(doc, tools);
                            tools.settle.active = None;
                            tools.settle.village_menu = None;
                        }
                    }
                });
                ui.add_space(5.0);
            }
        });
    }
    ui.add_space(6.0);
    note
}

/// A new, empty village of Village Pack `pack`, made active, the
/// Structures tool laying it out.
fn new_village(doc: &mut Document, tools: &mut ToolState, pack: &str) -> Feedback {
    tools.settle.village_pack = pack.to_owned();
    tools.settle.active = None;
    tools.settle.selected.clear();
    tools.settle.step = None;
    tools.settle.line.clear();
    theme_of(tools, pack);
    let mut s = current(doc);
    let vid = laid_village(doc, tools, &mut s);
    let name = s.village(vid).map(|v| v.name.clone()).unwrap_or_default();
    commit(doc, tr!("New village"), s);
    tools.select(Tool::Structure);
    tools.settle.laying = true;
    tools.structure.village = false;
    tools.structure.selected = None;
    // Its first step in hand, ready for a click on the map.
    tools.settle.step = layout_in(tools, pack).and_then(|l| next_step(&l, &[]));
    Some(tr!("{name}: draw its steps on the map", name))
}

/// The village of the first village or district selected, or of the
/// building selected.
fn village_of(doc: &Document, items: &[Item]) -> Option<Id> {
    let s = &doc.dimension().settlements;
    items.iter().find_map(|i| match *i {
        Item::Village(v) => Some(v),
        Item::District(d) => s.district(d).map(|(v, _)| v.id),
        Item::Building(b) => s.building(b).and_then(|b| b.village),
        Item::Wall(w) => s.wall(w).and_then(|w| w.village),
    })
}

/// The villages of the map as a tree: village → district → building,
/// buildings on their own last. A row clicked selects it.
pub fn outline_tree(ui: &mut Ui, tools: &mut ToolState, doc: &Document) -> Feedback {
    let s = doc.dimension().settlements.clone();
    section(ui, Icon::ListTree, tr!("Villages"));
    if s.is_empty() {
        hint(ui, tr!("No village or building on this map yet."));
        return None;
    }
    let pal = Palette::of(ui);
    let mut pick: Option<(Item, bool)> = None;
    let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command);
    let mut row = |ui: &mut Ui, depth: usize, icon: Icon, text: String, detail: String, item: Item| {
        let on = tools.settle.selected.contains(&item);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), egui::Sense::click());
        if on || resp.hovered() {
            ui.painter().rect_filled(r, theme::MIN_RADIUS, widgets::menu_row_fill(ui, on, resp.hovered()));
        }
        let x = r.left() + 6.0 + depth as f32 * 14.0;
        ui.painter().text(pos2(x, r.center().y), egui::Align2::LEFT_CENTER, theme::glyph(icon), egui::FontId::proportional(12.0), pal.weak);
        ui.painter().text(pos2(x + 18.0, r.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.5), pal.text);
        ui.painter().text(pos2(r.right() - 6.0, r.center().y), egui::Align2::RIGHT_CENTER, detail, egui::FontId::proportional(11.0), pal.weak);
        if resp.clicked() {
            pick = Some((item, shift));
        }
    };
    let name_of = |b: &Building| if b.name.is_empty() { b.source.label().to_owned() } else { b.name.clone() };
    for v in &s.villages {
        let n = s.buildings.iter().filter(|b| b.village == Some(v.id)).count();
        row(ui, 0, Icon::Castle, v.name.clone(), tr!("{n} buildings", n), Item::Village(v.id));
        for d in &v.districts {
            let n = s.buildings.iter().filter(|b| b.district == Some(d.id)).count();
            row(ui, 1, Icon::Landmark, d.name.clone(), n.to_string(), Item::District(d.id));
            for b in s.buildings.iter().filter(|b| b.district == Some(d.id)) {
                row(ui, 2, Icon::House, name_of(b), size_text(b), Item::Building(b.id));
            }
        }
        for b in s.buildings.iter().filter(|b| b.village == Some(v.id) && b.district.is_none()) {
            row(ui, 1, Icon::House, name_of(b), size_text(b), Item::Building(b.id));
        }
        for w in s.walls.iter().filter(|w| w.village == Some(v.id)) {
            row(ui, 1, Icon::BrickWall, tr!("Wall").to_owned(), tr!("{n} blocks", n = w.columns().len()), Item::Wall(w.id));
        }
    }
    let alone: Vec<&Building> = s.buildings.iter().filter(|b| b.village.is_none()).collect();
    let walls: Vec<&Wall> = s.walls.iter().filter(|w| w.village.is_none()).collect();
    if !alone.is_empty() || !walls.is_empty() {
        ui.label(RichText::new(tr!("On their own")).size(11.0).color(pal.weak));
        for b in alone {
            row(ui, 0, Icon::House, name_of(b), size_text(b), Item::Building(b.id));
        }
        for w in walls {
            row(ui, 0, Icon::BrickWall, tr!("Wall").to_owned(), tr!("{n} blocks", n = w.columns().len()), Item::Wall(w.id));
        }
    }
    let (item, add) = pick?;
    if add {
        if let Some(k) = tools.settle.selected.iter().position(|i| *i == item) {
            tools.settle.selected.remove(k);
        } else {
            tools.settle.selected.push(item);
        }
    } else {
        tools.settle.selected = vec![item];
    }
    None
}

fn size_text(b: &Building) -> String {
    let f = b.footprint();
    format!("{}×{}", f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1)
}

fn building_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    heading(ui, Icon::House, tr!("Building"));
    let st = &mut tools.settle;
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Place"), |ui| {
            let on = [st.places == Places::Building, st.places == Places::Wall];
            if let Some(k) = widgets::button_group(ui, "building places", &[tr!("Building"), tr!("Wall")], &on) {
                st.places = [Places::Building, Places::Wall][k];
                st.points.clear();
            }
        });
    });
    ui.add_space(4.0);
    if st.places == Places::Wall {
        widgets::well(ui, |ui| {
            widgets::row(ui, tr!("Height"), |ui| {
                ui.add(Field::new(&mut st.wall_height, 2..=24).suffix(" blocks"));
            });
            widgets::row(ui, tr!("Thickness"), |ui| {
                ui.add(Field::new(&mut st.wall_thickness, 1..=5).suffix(" blocks"));
            });
        });
        hint(ui, tr!("Click the wall's points on the map; click the last again, right-click or press Enter to lay it. Escape drops it."));
        return None;
    }
    let packs = arch_packs();
    let structures: Vec<(String, String)> = crate::workshop::installed(massif_core::package::Kind::Structure).into_iter().map(|i| (format!("structure:{}", i.id), i.name)).collect();
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Pack"), |ui| {
            let all: Vec<(String, String)> = packs.iter().chain(structures.iter()).cloned().collect();
            widgets::combo("arch pack").selected_text(pack_label(&all, &st.arch_pack)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 170.0)).truncate().show_ui(ui, |ui| {
                for (id, name) in &packs {
                    ui.selectable_value(&mut st.arch_pack, id.clone(), name);
                }
                if !structures.is_empty() {
                    ui.separator();
                    for (id, name) in &structures {
                        ui.selectable_value(&mut st.arch_pack, id.clone(), name);
                    }
                }
            });
        });
        widgets::row(ui, tr!("Type"), |ui| {
            let on = [!st.random, st.random];
            if let Some(k) = widgets::button_group(ui, "building type mode", &[tr!("One"), tr!("Random")], &on) {
                st.random = k == 1;
            }
        });
        if !st.random {
            widgets::row(ui, "", |ui| {
                widgets::combo("building style").selected_text(tr_style(&st.style)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 170.0)).truncate().show_ui(ui, |ui| {
                    for s in STYLES {
                        ui.selectable_value(&mut st.style, s.to_owned(), tr_style(s));
                    }
                });
            });
        }
    });
    if st.random {
        ui.add_space(4.0);
        hint(ui, tr!("Each building placed takes one of these types at random:"));
        ui.horizontal_wrapped(|ui| {
            for s in STYLES {
                let mut on = st.styles.iter().any(|x| x == s);
                if widgets::checkbox(ui, &mut on, tr_style(s)).changed() {
                    if on {
                        st.styles.push(s.to_owned());
                    } else {
                        st.styles.retain(|x| x != s);
                    }
                }
            }
        });
    }
    ui.add_space(4.0);
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Across"), |ui| {
            ui.add(Field::new(&mut st.across, 1..=6).suffix(tr!(" cells")));
        });
        widgets::row(ui, tr!("Deep"), |ui| {
            ui.add(Field::new(&mut st.deep, 1..=6).suffix(tr!(" cells")));
        });
        widgets::row(ui, tr!("Floors"), |ui| {
            ui.add(Field::new(&mut st.floors, 1..=6));
        });
        widgets::row(ui, tr!("Wealth"), |ui| {
            ui.add(Field::new(&mut st.wealth, 1.0..=5.0).max_decimals(0));
        });
        widgets::row(ui, tr!("Turn"), |ui| {
            ui.label(format!("{}°", st.turns as u32 * 90));
            if button(ui, theme::with_icon(Icon::RotateCw, "")).on_hover_text(tr!("A quarter turn (R)")).clicked() {
                st.turns = (st.turns + 1) % 4;
            }
        });
    });
    hint(ui, tr!("Click the map to place it; R turns it. A building placed inside a village joins it, and its district."));
    ui.add_space(6.0);
    outline_tree(ui, tools, doc)
}

/// A Preview type's name, translated.
pub fn tr_style(s: &str) -> &'static str {
    match s {
        "House" => tr!("House"),
        "Farmhouse" => tr!("Farmhouse"),
        "Tower" => tr!("Tower"),
        "Chapel" => tr!("Chapel"),
        "Workshop" => tr!("Workshop"),
        "Market stall" => tr!("Market stall"),
        _ => tr!("Building"),
    }
}

fn selection_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    let s = current(doc);
    tools.settle.selected.retain(|i| s.bounds_of(*i).is_some() || matches!(i, Item::Village(_) | Item::District(_)) && s.bounds_of(*i).is_some());
    let sel = tools.settle.selected.clone();
    // A building of a village placed as a structure, or a structure.
    if tools.building.selected.is_some() {
        crate::building_tool::settings(ui, tools, doc);
        return None;
    }
    if tools.structure.selected.is_some() {
        crate::structure_tool::selected_settings(ui, tools, doc);
        return None;
    }
    let mut note = None;
    // A road, wall, square or gate drawn for a village's steps.
    if let Some((vid, k)) = tools.settle.mark {
        let Some(v) = s.village(vid) else {
            tools.settle.mark = None;
            return None;
        };
        let step = v.marks.get(k).map(|m| m.step.clone()).unwrap_or_default();
        let name = v.pack.as_deref().and_then(|p| layout_in(tools, p)).and_then(|l| l.step(&step).map(|s| s.name.clone())).unwrap_or(step);
        ui.label(RichText::new(format!("{name} · {}", v.name)).size(11.5).color(Palette::of(ui).weak));
        hint(ui, tr!("Drag it to move it; Delete removes it."));
        return None;
    }
    if sel.is_empty() {
        hint(ui, tr!("Click to select, drag to move. R turns, ⌘C and ⌘V copy and paste, Delete removes. Shift adds to the selection; a drag on free land draws a box; a double-click takes the whole village."));
        ui.add_space(6.0);
        return outline_tree(ui, tools, doc);
    }
    let mut next = s.clone();
    let mut label: Option<&str> = None;
    // (Turned or spread: its villages built again where they now are.)
    let mut regrow = false;
    if let [item] = sel[..] {
        match item {
            Item::Building(id) => {
                let b = next.building_mut(id)?;
                let place = match (b.village.and_then(|v| s.village(v)), b.district.and_then(|d| s.district(d))) {
                    (Some(v), Some((_, d))) => format!("{} · {}", v.name, d.name),
                    (Some(v), None) => v.name.clone(),
                    _ => tr!("On its own").to_owned(),
                };
                ui.label(RichText::new(&place).size(11.5).color(Palette::of(ui).weak));
                let locked = b.locked;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Name"), |ui| {
                        let mut name = b.name.clone();
                        if ui.add_enabled(!locked, egui::TextEdit::singleline(&mut name).hint_text(b.source.label().to_owned()).desired_width(160.0)).changed() {
                            b.name = name;
                            label = Some(tr!("Rename"));
                        }
                    });
                    let designing = tools.settle.designing == Some(b.id);
                    if !designing {
                        widgets::row(ui, tr!("Type"), |ui| {
                            if let BuildingSource::Architecture { style, .. } = &mut b.source {
                                let mut chosen = style.clone();
                                ui.add_enabled_ui(!locked, |ui| {
                                    widgets::combo("selected style").selected_text(tr_style(&chosen)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 150.0)).truncate().show_ui(ui, |ui| {
                                        for s in STYLES {
                                            ui.selectable_value(&mut chosen, s.to_owned(), tr_style(s));
                                        }
                                    });
                                });
                                if chosen != *style {
                                    *style = chosen.clone();
                                    let (lo, hi) = b.cell_bounds();
                                    b.cells = style_cells(&chosen, hi[0] - lo[0] + 1, (hi[2] - lo[2] + 1).max(1), hi[1] - lo[1] + 1);
                                    label = Some(tr!("Change type"));
                                }
                            } else {
                                ui.label(b.source.label().to_owned());
                            }
                        });
                    }
                    // A building of a village built from its pack is its
                    // schematic: no cells, Wealth or draw of its own. Its
                    // type, wealth and draw are the Building Designer's while
                    // it is open on it.
                    let cells = b.model.is_none();
                    if cells && !designing {
                        widgets::row(ui, tr!("Wealth"), |ui| {
                            let mut w = b.params.get("wealth").copied().unwrap_or(2.0);
                            if ui.add_enabled(!locked, Field::new(&mut w, 1.0..=5.0).max_decimals(0)).changed() {
                                b.params.insert("wealth".into(), w);
                                label = Some(tr!("Wealth"));
                            }
                        });
                        widgets::row(ui, tr!("Seed"), |ui| {
                            let mut seed = b.seed as u32;
                            ui.add_enabled_ui(!locked, |ui| {
                                if widgets::seed(ui, &mut seed, u32::MAX, 120.0) {
                                    b.seed = seed as u64;
                                    label = Some(tr!("Reroll"));
                                }
                            });
                        });
                    }
                    widgets::row(ui, tr!("Locked"), |ui| {
                        let mut on = b.locked;
                        if widgets::switch(ui, &mut on).changed() {
                            b.locked = on;
                            label = Some(if on { tr!("Lock") } else { tr!("Unlock") });
                        }
                    });
                });
                let f = b.footprint();
                let cells = b.model.is_none();
                if cells {
                    hint(ui, &tr!("{w} × {d} blocks, {n} cells · floor at {y}", w = f.max[0] - f.min[0] + 1, d = f.max[1] - f.min[1] + 1, n = b.cells.len(), y = b.origin[1]));
                } else {
                    hint(ui, &tr!("{w} × {d} blocks, from its village's pack", w = f.max[0] - f.min[0] + 1, d = f.max[1] - f.min[1] + 1));
                }
                ui.horizontal_wrapped(|ui| {
                    if cells && button(ui, theme::with_icon(Icon::Building2, tr!("Building Designer…"))).clicked() {
                        tools.settle.open_designer = Some(id);
                    }
                    if cells && button(ui, theme::with_icon(Icon::Dices, tr!("Reroll"))).clicked() && !locked {
                        b.seed = hash(b.seed as i32, 91, id as i32) as u64;
                        b.params.remove("pack house");
                        label = Some(tr!("Reroll"));
                    }
                    if b.village.is_some() && button(ui, tr!("Leave the village")).clicked() && !locked {
                        (b.village, b.district) = (None, None);
                        label = Some(tr!("Leave the village"));
                    }
                });
            }
            Item::Wall(id) => {
                let w = next.walls.iter_mut().find(|w| w.id == id)?;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Height"), |ui| {
                        if ui.add_enabled(!w.locked, Field::new(&mut w.height, 2..=24).suffix(" blocks")).changed() {
                            label = Some(tr!("Wall height"));
                        }
                    });
                    widgets::row(ui, tr!("Thickness"), |ui| {
                        if ui.add_enabled(!w.locked, Field::new(&mut w.thickness, 1..=5).suffix(" blocks")).changed() {
                            label = Some(tr!("Wall thickness"));
                        }
                    });
                    widgets::row(ui, tr!("Locked"), |ui| {
                        if widgets::switch(ui, &mut w.locked).changed() {
                            label = Some(tr!("Lock"));
                        }
                    });
                });
            }
            Item::Village(id) | Item::District(id) => {
                let is_village = matches!(item, Item::Village(_));
                let vid = if is_village { id } else { s.district(id).map(|(v, _)| v.id).unwrap_or(id) };
                let v = next.village_mut(vid)?;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Name"), |ui| {
                        let name = if is_village { &mut v.name } else { match v.districts.iter_mut().find(|d| d.id == id) { Some(d) => &mut d.name, None => &mut v.name } };
                        if ui.add(egui::TextEdit::singleline(name).desired_width(160.0)).changed() {
                            label = Some(tr!("Rename"));
                        }
                    });
                    if is_village {
                        widgets::row(ui, tr!("Pack"), |ui| {
                            let packs = village_packs(tools);
                            let mut pack = v.pack.clone().unwrap_or_default();
                            widgets::combo("selected village pack").selected_text(pack_label(&packs, &pack)).width(160.0).show_ui(ui, |ui| {
                                for (pid, name) in &packs {
                                    ui.selectable_value(&mut pack, pid.clone(), name);
                                }
                            });
                            if Some(&pack) != v.pack.as_ref() {
                                v.pack = Some(pack);
                                label = Some(tr!("Village Pack"));
                            }
                        });
                        widgets::row(ui, tr!("Walls"), |ui| {
                            use massif_structures::village::walls::Enclosure;
                            let mut walls = v.walls.clone();
                            let shown = walls.as_deref().and_then(Enclosure::parse).map_or(tr!("None"), |e| crate::i18n::tr(e.name()));
                            widgets::combo("selected village walls").selected_text(shown).width(160.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut walls, None, tr!("None"));
                                for e in Enclosure::ALL {
                                    ui.selectable_value(&mut walls, Some(e.key()), crate::i18n::tr(e.name()));
                                }
                            });
                            if walls != v.walls {
                                v.walls = walls;
                                label = Some(tr!("Walls"));
                            }
                        });
                        widgets::row(ui, tr!("Locked"), |ui| {
                            if widgets::switch(ui, &mut v.locked).changed() {
                                label = Some(tr!("Lock"));
                            }
                        });
                    } else if let Some(d) = v.districts.iter_mut().find(|d| d.id == id) {
                        widgets::row(ui, tr!("Pack"), |ui| {
                            let packs = village_packs(tools);
                            let mut pack = d.pack.clone();
                            let shown = pack.as_ref().map_or_else(|| tr!("The village's").to_owned(), |p| pack_label(&packs, p));
                            widgets::combo("selected district pack").selected_text(shown).width(160.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut pack, None, tr!("The village's"));
                                for (pid, name) in &packs {
                                    ui.selectable_value(&mut pack, Some(pid.clone()), name);
                                }
                            });
                            if pack != d.pack {
                                d.pack = pack;
                                label = Some(tr!("District Pack"));
                            }
                        });
                        if d.pack.is_some() {
                            widgets::row(ui, tr!("Density"), |ui| {
                                let mut density = (d.density.unwrap_or(0.7) * 100.0).round() as i32;
                                if ui.add(Field::new(&mut density, 20..=100).suffix(" %")).changed() {
                                    d.density = Some(density as f32 / 100.0);
                                    label = Some(tr!("Density"));
                                }
                            });
                        }
                    }
                });
                if is_village {
                    hint(ui, tr!("A locked village keeps its whole area when a terrain is applied, the land between its houses too."));
                } else {
                    hint(ui, tr!("A district with a pack of its own is built with it, apart from the rest of its village."));
                }
                // The village's own settings, over its pack's.
                if is_village {
                    ui.add_space(6.0);
                    let had = s.buildings.iter().filter(|b| b.village == Some(vid)).count() as u32;
                    let st = &mut v.settings;
                    widgets::well(ui, |ui| {
                        widgets::row(ui, tr!("Density"), |ui| {
                            let mut d = (st.density.unwrap_or(0.6) * 100.0).round() as i32;
                            if ui.add(Field::new(&mut d, 20..=100).suffix(" %")).changed() {
                                st.density = Some(d as f32 / 100.0);
                                label = Some(tr!("Density"));
                            }
                            if st.density.is_some() && button(ui, theme::with_icon(Icon::RotateCcw, "")).on_hover_text(tr!("Back to its pack's")).clicked() {
                                st.density = None;
                                label = Some(tr!("Density"));
                            }
                        });
                        widgets::row(ui, tr!("Buildings"), |ui| {
                            let mut n = st.buildings.unwrap_or(if had > 0 { had } else { 30 }).clamp(3, 120);
                            if ui.add(Field::new(&mut n, 3..=120)).changed() {
                                st.buildings = Some(n);
                                label = Some(tr!("Buildings"));
                            }
                            if st.buildings.is_some() && button(ui, theme::with_icon(Icon::RotateCcw, "")).on_hover_text(tr!("As many as its land and roads hold")).clicked() {
                                st.buildings = None;
                                label = Some(tr!("Buildings"));
                            }
                        });
                        widgets::row(ui, tr!("Wealth"), |ui| {
                            let w = st.wealth.unwrap_or(0.0);
                            let on = [w < -0.2, (-0.2..=0.2).contains(&w), w > 0.2];
                            if let Some(k) = widgets::button_group(ui, "village wealth", &[tr!("Poor"), tr!("Mixed"), tr!("Rich")], &on) {
                                st.wealth = [Some(-0.7), None, Some(0.7)][k];
                                label = Some(tr!("Wealth"));
                            }
                        });
                        widgets::row(ui, tr!("Roads"), |ui| {
                            let widths = [None, Some(3), Some(5), Some(7)];
                            let on = widths.map(|w| w == st.road_width);
                            if let Some(k) = widgets::button_group(ui, "village road width", &[tr!("Pack"), "3", "5", "7"], &on) {
                                st.road_width = widths[k];
                                label = Some(tr!("Roads"));
                            }
                        });
                        widgets::row(ui, tr!("Curves"), |ui| {
                            let mut c = (st.curves.unwrap_or(0.0) * 100.0).round() as i32;
                            if ui.add(Field::new(&mut c, 0..=100).suffix(" %")).on_hover_text(tr!("Rounds the corners of the roads drawn: 0 % keeps them as drawn")).changed() {
                                st.curves = Some(c as f32 / 100.0);
                                label = Some(tr!("Curves"));
                            }
                        });
                        widgets::row(ui, tr!("Gardens"), |ui| {
                            let kinds = [None, Some(true), Some(false)];
                            let on = kinds.map(|g| g == st.gardens);
                            if let Some(k) = widgets::button_group(ui, "village gardens", &[tr!("Pack"), tr!("On"), tr!("Off")], &on) {
                                st.gardens = kinds[k];
                                label = Some(tr!("Gardens"));
                            }
                        });
                        widgets::row(ui, tr!("Fields"), |ui| {
                            let mut f = (st.fields.unwrap_or(FIELDS) * 100.0).round() as i32;
                            if ui.add(Field::new(&mut f, 0..=100).suffix(" %")).on_hover_text(tr!("How much of the open land round the houses is worked")).changed() {
                                st.fields = Some(f as f32 / 100.0);
                                label = Some(tr!("Fields"));
                            }
                        });
                        // Houses of cells (the Building Designer's), its
                        // pack's built by hand, or both.
                        widgets::row(ui, tr!("Houses"), |ui| {
                            let kinds = [None, Some("hand-built"), Some("mixed")];
                            let on = kinds.map(|k| k == st.houses.as_deref());
                            if let Some(k) = widgets::button_group(ui, "village houses", &[tr!("Editable"), tr!("Hand-built"), tr!("Mixed")], &on) {
                                st.houses = kinds[k].map(str::to_owned);
                                label = Some(tr!("Houses"));
                            }
                        });
                        widgets::row(ui, tr!("Draw"), |ui| {
                            if crate::widgets::drag(ui, egui::DragValue::new(&mut v.seed).speed(1.0)).changed() {
                                label = Some(tr!("Draw"));
                            }
                            if button(ui, theme::with_icon(Icon::Dices, "")).on_hover_text(tr!("Another draw: other houses, another layout")).clicked() {
                                v.seed = v.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1) % 1_000_000;
                                label = Some(tr!("Draw"));
                            }
                        });
                    });
                    if v.to_rebuild() {
                        hint(ui, tr!("Changed since it was built: build it again to see it."));
                    } else {
                        hint(ui, tr!("Roads: the width of its main roads, in blocks. Draw: the same number gives the same village."));
                    }
                }
                ui.horizontal(|ui| {
                    let text = if v.built { tr!("Build it again") } else { tr!("Build the village") };
                    if button(ui, theme::with_icon(Icon::House, text)).clicked() {
                        note = Some(vid);
                    }
                });
            }
        }
    } else {
        let n = sel.len();
        ui.label(RichText::new(tr!("{n} selected", n)).strong());
        let ids = buildings_of(&next, &sel);
        ui.horizontal_wrapped(|ui| {
            if button(ui, theme::with_icon(Icon::RotateCw, tr!("Turn"))).clicked() {
                turn_and_spread(&mut next, &sel, 1, 1.0);
                (label, regrow) = (Some(tr!("Turn")), true);
            }
            if button(ui, theme::with_icon(Icon::Expand, tr!("Spread"))).on_hover_text(tr!("Further apart; the box's corners spread them by hand")).clicked() {
                turn_and_spread(&mut next, &sel, 0, 1.25);
                (label, regrow) = (Some(tr!("Spread")), true);
            }
            if button(ui, theme::with_icon(Icon::Scaling, tr!("Gather"))).clicked() {
                turn_and_spread(&mut next, &sel, 0, 0.8);
                (label, regrow) = (Some(tr!("Gather")), true);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if button(ui, theme::with_icon(Icon::Lock, tr!("Lock all"))).clicked() {
                for id in &ids {
                    if let Some(b) = next.building_mut(*id) {
                        b.locked = true;
                    }
                }
                label = Some(tr!("Lock"));
            }
            if button(ui, theme::with_icon(Icon::LockOpen, tr!("Unlock all"))).clicked() {
                for id in &ids {
                    if let Some(b) = next.building_mut(*id) {
                        b.locked = false;
                    }
                }
                label = Some(tr!("Unlock"));
            }
        });
        // The type they share, or "Mixed".
        let styles: Vec<String> = ids.iter().filter_map(|id| next.building(*id)).filter_map(|b| if let BuildingSource::Architecture { style, .. } = &b.source { Some(style.clone()) } else { None }).collect();
        let shared = styles.first().filter(|f| styles.iter().all(|s| s == *f)).cloned();
        widgets::well(ui, |ui| {
            widgets::row(ui, tr!("Type"), |ui| {
                let mut chosen = shared.clone().unwrap_or_default();
                widgets::combo("selection style").selected_text(shared.as_deref().map_or(tr!("Mixed"), tr_style)).width(150.0).show_ui(ui, |ui| {
                    for s in STYLES {
                        ui.selectable_value(&mut chosen, s.to_owned(), tr_style(s));
                    }
                });
                if !chosen.is_empty() && Some(&chosen) != shared.as_ref() {
                    for id in &ids {
                        if let Some(b) = next.building_mut(*id).filter(|b| !b.locked) {
                            let (lo, hi) = b.cell_bounds();
                            if let BuildingSource::Architecture { style, .. } = &mut b.source {
                                *style = chosen.clone();
                            }
                            b.cells = style_cells(&chosen, hi[0] - lo[0] + 1, hi[2] - lo[2] + 1, hi[1] - lo[1] + 1);
                        }
                    }
                    label = Some(tr!("Change type"));
                }
            });
        });
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if button(ui, theme::with_icon(Icon::Copy, tr!("Copy"))).clicked() {
            let ids = buildings_of(&s, &sel);
            let walls: Vec<Wall> = sel.iter().filter_map(|i| if let Item::Wall(w) = i { s.wall(*w).cloned() } else { None }).collect();
            tools.settle.clipboard = (ids.iter().filter_map(|id| s.building(*id).cloned()).collect(), walls);
        }
        if button(ui, theme::with_icon(Icon::ClipboardPaste, tr!("Paste"))).clicked() {
            label = Some("paste");
        }
        if button(ui, theme::with_icon(Icon::Trash2, tr!("Delete"))).clicked() {
            label = Some("delete");
        }
    });
    let mut said: Feedback = None;
    match label {
        Some("delete") => said = delete(doc, tools),
        Some("paste") => said = paste_at(doc, tools, None),
        Some(l) => {
            // Buildings that changed sit on the land again.
            for b in &mut next.buildings {
                let c = b.footprint().centre();
                if s.building(b.id) != Some(b) {
                    b.origin[1] = ground(doc, c[0] as i32, c[1] as i32) - b.model.as_ref().map_or(0, |m| m.sunk);
                }
            }
            // A building changed so as to run into another (its type, its
            // cells, its turn) stays as it was.
            match runs_into(&s, &next) {
                Some((a, o)) => said = Some(tr!("No room: {a} would run into {b}", a = name_of(&next, a), b = name_of(&next, o))),
                None if regrow => {
                    commit_moved(doc, tools, l, next);
                }
                None => {
                    commit(doc, l, next);
                }
            }
        }
        None => {}
    }
    if let Some(vid) = note {
        said = build_village(doc, tools, vid);
    }
    ui.add_space(6.0);
    let tree = outline_tree(ui, tools, doc);
    said.or(tree)
}

// ------------------------------------------------- Building Designer --

/// What a click in the Building Designer's view does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignTool {
    /// A click on a face of the house adds a cell there (on a roof, a
    /// storey), a right-click takes the cell away, a roof dragged up
    /// raises its column storey by storey.
    Build,
    /// A click picks a cell, its settings beside the view.
    Select,
}

/// The Building Designer: one building's cells and settings, edited in a
/// view of its blocks apart from the map until Apply (see [`DesignTool`]).
/// With no cell picked, the settings beside the view are the house's:
/// where to start from, its style, a new roof, facade or interior.
pub struct Designer {
    pub building: Building,
    /// What Build adds beside the house (a storey takes after the room
    /// under it).
    pub kind: CellKind,
    pub tool: DesignTool,
    /// What it was before each change, to undo, and what was undone.
    pub undo: Vec<Building>,
    pub redo: Vec<Building>,
    pub selected: Option<[i32; 3]>,
    pub view: crate::tree_view::View,
    /// The cell at the view's origin: the house stays where it is in the
    /// view as it grows west or north.
    home: [i32; 3],
    preview: Option<Preview>,
    raise: Option<Raise>,
    /// Where the view was last drawn (for the tests to click in it).
    #[cfg(test)]
    shown: Rect,
}

/// The house's blocks as the view draws them, and the building they are of.
struct Preview {
    of: Building,
    model: crate::tree_view::Model,
}

/// A roof dragged up: the building before, the top cell of the column, the
/// pointer's height when the drag began and the points a storey takes.
struct Raise {
    before: Building,
    column: [i32; 3],
    from: f32,
    step: f32,
}

/// What the Designer's buttons asked for.
pub enum DesignerAction {
    Keep,
    Close,
    Apply,
}

/// The settings of a room of its own, each kept under [`massif_core::house::rule_key`].
const RULES: [&str; 4] = ["wall", "windows", "roof", "use"];

/// The highest storey (the ground's is 0).
const TOP_STOREY: i32 = 7;

/// The houses to start from: their cells, rooms all (see [`preset_name`]).
const PRESETS: [&[[i32; 3]]; 6] = [
    &[[0, 0, 0], [1, 0, 0]],
    &[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]],
    &[[0, 0, 0], [1, 0, 0], [2, 0, 0], [0, 1, 0], [1, 1, 0], [2, 1, 0]],
    &[[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 1, 0], [1, 1, 0], [0, 1, 1]],
    &[[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 2, 0], [1, 2, 0]],
    &[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1], [0, 1, 0], [1, 1, 0], [0, 1, 1], [1, 1, 1]],
];

fn preset_name(k: usize) -> &'static str {
    [tr!("Small"), tr!("Medium"), tr!("Long"), tr!("Corner"), tr!("Tall"), tr!("Large")][k]
}

/// A number mixed from `x`: a new draw.
fn scramble(x: u64) -> u64 {
    let x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn add3(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The settings `keys` of the room at `from` given to the cell at `at`.
fn inherit(b: &mut Building, at: [i32; 3], from: [i32; 3], keys: &[&str]) {
    for key in keys {
        if let Some(v) = b.params.get(&massif_core::house::rule_key(from, key)).copied() {
            b.params.insert(massif_core::house::rule_key(at, key), v);
        }
    }
}

impl Designer {
    pub fn new(b: Building) -> Self {
        let home = b.cell_bounds().0;
        let view = crate::tree_view::View { yaw: 0.65, pitch: 0.42, zoom: 1.35, pan: [0.0, 0.0] };
        Self { building: b, kind: CellKind::Room, tool: DesignTool::Build, undo: Vec::new(), redo: Vec::new(), selected: None, view, home, preview: None, raise: None, #[cfg(test)] shown: Rect::NOTHING }
    }

    fn kind_at(&self, at: [i32; 3]) -> Option<CellKind> {
        self.building.cells.iter().find(|c| c.at == at).map(|c| c.kind)
    }

    fn has(&self, at: [i32; 3]) -> bool {
        self.kind_at(at).is_some()
    }

    fn change(&mut self, f: impl FnOnce(&mut Building)) {
        let before = self.building.clone();
        f(&mut self.building);
        if self.building != before {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    fn step_back(&mut self) {
        if let Some(b) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.building, b));
            self.forget();
        }
    }

    fn step_forward(&mut self) {
        if let Some(b) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.building, b));
            self.forget();
        }
    }

    /// A cell picked that is no more is let go.
    fn forget(&mut self) {
        if self.selected.is_some_and(|at| !self.has(at)) {
            self.selected = None;
        }
    }

    /// What Build lays at `at`: on the ground what it is set to (no
    /// terrace), over a room a room, a covered area or a terrace (a garden
    /// up there is one).
    fn kind_for(&self, at: [i32; 3]) -> Option<CellKind> {
        match (at[1] > 0, self.kind) {
            (false, CellKind::Terrace) => None,
            (false, k) => Some(k),
            (true, CellKind::Canopy) => Some(CellKind::Canopy),
            (true, CellKind::Terrace | CellKind::Garden) => Some(CellKind::Terrace),
            (true, _) => Some(CellKind::Room),
        }
    }

    /// Whether a cell can stand at `at`: on the ground beside another, up
    /// on what carries it (a room, a covered area, an arch).
    fn can_add(&self, [x, y, z]: [i32; 3]) -> bool {
        if self.has([x, y, z]) || !(0..=TOP_STOREY).contains(&y) || self.kind_for([x, y, z]).is_none() {
            return false;
        }
        if y > 0 {
            matches!(self.kind_at([x, y - 1, z]), Some(CellKind::Room | CellKind::Canopy | CellKind::Arch))
        } else {
            [[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]].into_iter().any(|a| self.has(a))
        }
    }

    /// Adds a cell at `at` from `from`, the cell whose face was clicked: a
    /// storey takes after the room under it (its walls, windows and use),
    /// a cell beside after the one it is added to (walls and windows).
    fn add(&mut self, at: [i32; 3], from: [i32; 3]) {
        if !self.can_add(at) {
            return;
        }
        let Some(kind) = self.kind_for(at) else { return };
        let keys: &[&str] = if at[1] > from[1] { &["wall", "windows", "use"] } else { &["wall", "windows"] };
        self.change(|b| {
            inherit(b, at, from, keys);
            b.cells.push(Cell { at, kind });
        });
    }

    /// Whether the cell at `at` can go: the house stays in one piece on the
    /// ground, nothing left over it.
    fn removable(&self, at: [i32; 3]) -> bool {
        let mut left: std::collections::BTreeSet<_> = self.building.cells.iter().filter(|c| c.at != at).map(|c| c.at).collect();
        if left.contains(&[at[0], at[1] + 1, at[2]]) {
            return false;
        }
        let Some(&first) = left.iter().find(|a| a[1] == 0) else {
            return false;
        };
        let mut stack = vec![first];
        while let Some(p @ [x, y, z]) = stack.pop() {
            if left.remove(&p) {
                stack.extend([[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1], [x, y + 1, z]]);
            }
        }
        left.is_empty()
    }

    fn remove(&mut self, at: [i32; 3]) {
        if !self.has(at) || !self.removable(at) {
            return;
        }
        self.change(|b| {
            b.cells.retain(|c| c.at != at);
            for key in RULES {
                b.params.remove(&massif_core::house::rule_key(at, key));
            }
        });
        self.forget();
    }

    /// The column of the drag `n` storeys higher than it was, each a room
    /// that takes after the one under it.
    fn raise_to(&mut self, n: i32) {
        let Some(r) = &self.raise else { return };
        let mut b = r.before.clone();
        let [x, top, z] = r.column;
        for k in 1..=n {
            let at = [x, top + k, z];
            if at[1] > TOP_STOREY || b.cells.iter().any(|c| c.at == at) {
                break;
            }
            inherit(&mut b, at, [x, top + k - 1, z], &["wall", "windows", "use"]);
            b.cells.push(Cell { at, kind: CellKind::Room });
        }
        self.building = b;
    }

    /// The house as preset `cells` lays it out, its style and draw kept.
    fn preset(&mut self, cells: &[[i32; 3]]) {
        self.change(|b| {
            b.cells = cells.iter().map(|&at| Cell { at, kind: CellKind::Room }).collect();
            b.params.retain(|k, _| !k.starts_with("cell."));
        });
        self.home = self.building.cell_bounds().0;
        self.selected = None;
        // (The view frames the new house.)
        self.preview = None;
    }

    /// The house's blocks drawn again if it changed; the view stays where
    /// it is, drawing back if the house outgrows it.
    fn refresh(&mut self, ctx: &egui::Context, cat: Option<&massif_assets::Catalogue>) {
        if self.preview.as_ref().is_some_and(|p| p.of == self.building) {
            return;
        }
        let mut model = house_model(ctx, &self.building, self.home, cat);
        if let Some(old) = &self.preview {
            let (c, r, h) = old.model.framing();
            let (c2, r2, h2) = model.framing();
            model.frame_as((c, r.max(r2 + (c2[0] - c[0]).hypot(c2[2] - c[2])), h.max(h2 + (c2[1] - c[1]).abs())));
        }
        self.preview = Some(Preview { of: self.building.clone(), model });
    }

    /// Where a point of the view's space showed when the view was last
    /// drawn (a cell's corners as [`cell_box`] gives them).
    #[cfg(test)]
    pub fn screen_of(&self, p: [f32; 3]) -> Option<Pos2> {
        let preview = self.preview.as_ref()?;
        preview.model.projector(self.shown, self.view)(p).map(|(q, _)| q)
    }

    /// The middle of the roof over cell `at`, a block and a half over its
    /// walls, in the view's space: where a click adds a storey.
    #[cfg(test)]
    pub fn roof_of(&self, at: [i32; 3]) -> [f32; 3] {
        let (lo, hi) = cell_box(&self.building, self.home, at);
        [(lo[0] + hi[0]) / 2.0, hi[1] + 1.5, (lo[2] + hi[2]) / 2.0]
    }

    fn keys(&mut self, ui: &mut Ui) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let (back, forward) = ui.input_mut(|i| {
            let forward = i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) || i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Y));
            (i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Z)), forward)
        });
        if back {
            self.step_back();
        }
        if forward {
            self.step_forward();
        }
    }

    /// The window's content.
    pub fn ui(&mut self, ui: &mut Ui, cat: Option<&massif_assets::Catalogue>) -> DesignerAction {
        let pal = Palette::of(ui);
        let mut action = DesignerAction::Keep;
        self.keys(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new(theme::glyph(Icon::Building2).to_string()).size(17.0).color(pal.accent));
            ui.label(RichText::new(tr!("Building Designer")).strong().size(15.0));
            preview_chip(ui);
        });
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(640.0);
                self.toolbar(ui);
                ui.add_space(4.0);
                self.view_ui(ui, cat);
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.set_width(320.0);
                match self.selected.filter(|&at| self.has(at)) {
                    Some(at) => self.cell_panel(ui, at),
                    None => self.house_panel(ui),
                }
                if self.building.locked {
                    hint(ui, tr!("This building is locked: unlock it in Tool Settings to apply changes."));
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(theme::with_icon(Icon::Undo2, tr!("Undo")))).clicked() {
                self.step_back();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(theme::with_icon(Icon::Redo2, tr!("Redo")))).clicked() {
                self.step_forward();
            }
            let [w, _, d] = self.building.size();
            let storeys = self.building.cells.iter().map(|c| c.at[1] + 1).max().unwrap_or(1);
            ui.add_space(8.0);
            ui.label(RichText::new(trn!("{w} × {d} blocks, {n} storey", "{w} × {d} blocks, {n} storeys", n = storeys, w, d)).color(pal.weak));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!self.building.locked, egui::Button::new(tr!("Apply to the building"))).clicked() {
                    action = DesignerAction::Apply;
                }
                if button(ui, tr!("Close")).clicked() {
                    action = DesignerAction::Close;
                }
            });
        });
        action
    }

    /// Build or Select, and what Build adds.
    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (build, select) = (theme::with_icon(Icon::Hammer, tr!("Build")), theme::with_icon(Icon::MousePointer2, tr!("Select")));
            let on = [self.tool == DesignTool::Build, self.tool == DesignTool::Select];
            if let Some(k) = widgets::button_group(ui, "designer tool", &[build.as_str(), select.as_str()], &on) {
                self.tool = [DesignTool::Build, DesignTool::Select][k];
            }
            if self.tool == DesignTool::Build {
                ui.add_space(10.0);
                let names: Vec<&str> = CellKind::ALL.iter().map(|&k| kind_name(k)).collect();
                let on: Vec<bool> = CellKind::ALL.iter().map(|&k| k == self.kind).collect();
                if let Some(k) = widgets::button_group(ui, "designer kind", &names, &on) {
                    self.kind = CellKind::ALL[k];
                }
            }
        });
        hint(
            ui,
            match self.tool {
                DesignTool::Build => tr!("Click the house to add a room there, on a roof a storey. Right-click takes one away; drag a roof up to add several storeys."),
                DesignTool::Select => tr!("Click a room to change it. Right-click takes one away."),
            },
        );
    }

    /// The house in 3D, and what the pointer does in it.
    fn view_ui(&mut self, ui: &mut Ui, cat: Option<&massif_assets::Catalogue>) {
        let pal = Palette::of(ui);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 470.0), egui::Sense::click_and_drag());
        #[cfg(test)]
        {
            self.shown = rect;
        }
        ui.painter().rect_filled(rect, theme::TILE_RADIUS, pal.canvas);
        self.refresh(ui.ctx(), cat);
        let Some(preview) = &self.preview else { return };
        let painter = ui.painter_at(rect);
        preview.model.paint(&painter, rect, self.view, false);
        let project = preview.model.projector(rect, self.view);
        let picks = picks(&self.building, self.home);
        let hovered = resp.hover_pos().and_then(|p| hit(&picks, &self.building, &project, p));
        // What the pointer is over: the cell a right-click takes away, and
        // where a click adds one; the cell picked.
        if self.raise.is_none()
            && let Some((k, out)) = hovered
        {
            let cell = picks[k].cell;
            let (lo, hi) = cell_box(&self.building, self.home, cell);
            outline(&painter, &project, lo, hi, Color32::TRANSPARENT, Stroke::new(1.0, pal.text.gamma_multiply(0.55)));
            let at = add3(cell, out);
            if self.tool == DesignTool::Build && self.can_add(at) {
                let (lo, hi) = cell_box(&self.building, self.home, at);
                outline(&painter, &project, lo, hi, pal.accent.gamma_multiply(0.28), Stroke::new(1.5, pal.accent));
            }
        }
        if let Some(at) = self.selected.filter(|&at| self.has(at)) {
            let (lo, hi) = cell_box(&self.building, self.home, at);
            outline(&painter, &project, lo, hi, pal.accent.gamma_multiply(0.14), Stroke::new(2.0, pal.accent));
        }
        // (On a backdrop of its own, over the grass as well.)
        let caption = painter.layout_no_wrap(tr!("Drag to turn the view, right-drag to move it, scroll to zoom.").to_owned(), egui::FontId::proportional(11.0), pal.weak);
        let at = rect.left_bottom() + vec2(10.0, -10.0 - caption.size().y);
        painter.rect_filled(Rect::from_min_size(at, caption.size()).expand2(vec2(6.0, 3.0)), theme::MIN_RADIUS, pal.canvas.gamma_multiply(0.85));
        painter.galley(at, caption, pal.weak);
        // A roof dragged up in Build raises its column.
        let shift = ui.input(|i| i.modifiers.shift);
        if resp.drag_started_by(egui::PointerButton::Primary)
            && !shift
            && self.tool == DesignTool::Build
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some((k, [0, 1, 0])) = hit(&picks, &self.building, &project, origin)
            && matches!(self.kind_at(picks[k].cell), Some(CellKind::Room | CellKind::Canopy | CellKind::Arch))
        {
            let cell = picks[k].cell;
            let (lo, hi) = cell_box(&self.building, self.home, cell);
            let mid = [(lo[0] + hi[0]) / 2.0, hi[1], (lo[2] + hi[2]) / 2.0];
            if let (Some((a, _)), Some((b, _))) = (project(mid), project([mid[0], mid[1] + self.building.cell[1] as f32, mid[2]])) {
                self.raise = Some(Raise { before: self.building.clone(), column: cell, from: origin.y, step: (a.y - b.y).abs().max(8.0) });
            }
        }
        if let Some(r) = &self.raise {
            let (from, step) = (r.from, r.step);
            if resp.dragged()
                && let Some(p) = resp.interact_pointer_pos()
            {
                self.raise_to(((from - p.y) / step + 0.5).floor().max(0.0) as i32);
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            if resp.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                let before = self.raise.take().map(|r| r.before);
                if let Some(b) = before.filter(|b| *b != self.building) {
                    self.undo.push(b);
                    self.redo.clear();
                }
            }
        } else if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) || (shift && resp.dragged_by(egui::PointerButton::Primary)) {
            self.view = self.view.panned(resp.drag_delta(), rect.height());
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            self.view = self.view.dragged(resp.drag_delta());
        }
        if resp.clicked() {
            match (self.tool, hovered) {
                (DesignTool::Build, Some((k, out))) => self.add(add3(picks[k].cell, out), picks[k].cell),
                (DesignTool::Select, Some((k, _))) => self.selected = Some(picks[k].cell),
                (DesignTool::Select, None) => self.selected = None,
                (DesignTool::Build, None) => {}
            }
        }
        if resp.secondary_clicked()
            && let Some((k, _)) = hovered
        {
            self.remove(picks[k].cell);
        }
        if resp.hovered() {
            let scroll = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y)) + ui.input(|i| (i.zoom_delta() - 1.0) * 250.0);
            if scroll != 0.0 {
                self.view = self.view.scrolled(scroll);
            }
            if self.raise.is_none() {
                let adds = self.tool == DesignTool::Build && hovered.is_some_and(|(k, out)| self.can_add(add3(picks[k].cell, out)));
                ui.ctx().set_cursor_icon(if resp.dragged() {
                    egui::CursorIcon::Grabbing
                } else if adds || (self.tool == DesignTool::Select && hovered.is_some()) {
                    egui::CursorIcon::PointingHand
                } else {
                    egui::CursorIcon::Grab
                });
            }
        }
    }

    /// The settings of the cell at `at`.
    fn cell_panel(&mut self, ui: &mut Ui, at: [i32; 3]) {
        let pal = Palette::of(ui);
        let Some(kind) = self.kind_at(at) else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new(cell_label(kind)).strong());
            ui.label(RichText::new(if at[1] == 0 { tr!("ground floor").to_owned() } else { tr!("floor {n}", n = at[1]) }).color(pal.weak));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, theme::glyph(Icon::X).to_string()).on_hover_text(tr!("Back to the house")).clicked() {
                    self.selected = None;
                }
            });
        });
        ui.add_space(4.0);
        let above = self.has([at[0], at[1] + 1, at[2]]);
        // What the cell can be where it is: what carries a storey if it has
        // one, a terrace only up, a garden or an arch only on the ground.
        let kinds: Vec<CellKind> = CellKind::ALL
            .into_iter()
            .filter(|&k| match k {
                CellKind::Room | CellKind::Canopy => true,
                CellKind::Arch => at[1] == 0,
                CellKind::Garden => at[1] == 0 && !above,
                CellKind::Terrace => at[1] > 0 && !above,
            })
            .collect();
        widgets::well(ui, |ui| {
            widgets::row(ui, tr!("Kind"), |ui| {
                let names: Vec<&str> = kinds.iter().map(|&k| kind_name(k)).collect();
                let on: Vec<bool> = kinds.iter().map(|&k| k == kind).collect();
                if let Some(i) = widgets::button_group(ui, "designer cell kind", &names, &on) {
                    let k = kinds[i];
                    self.change(|b| {
                        if let Some(c) = b.cells.iter_mut().find(|c| c.at == at) {
                            c.kind = k;
                        }
                    });
                }
            });
            if kind == CellKind::Room {
                for (key, label, options) in [
                    ("wall", tr!("Wall"), vec![tr!("Auto"), tr!("Oak"), tr!("Calcite"), tr!("Stone")]),
                    ("windows", tr!("Windows"), vec![tr!("Auto"), tr!("None"), tr!("Short"), tr!("Tall")]),
                    ("use", tr!("Room"), vec![tr!("Auto"), tr!("Kitchen"), tr!("Bedroom")]),
                ] {
                    widgets::row(ui, label, |ui| self.rule_choice(ui, at, key, &options));
                }
            }
        });
        // (The roof's four choices in a row of their own: too wide beside
        // a label.)
        if kind == CellKind::Room && !above {
            ui.add_space(8.0);
            ui.label(RichText::new(tr!("Roof")).strong());
            ui.add_space(2.0);
            self.rule_choice(ui, at, "roof", &[tr!("Auto"), tr!("Side gable"), tr!("Front gable"), tr!("Half hip")]);
        }
        ui.add_space(8.0);
        if ui.add_enabled(self.removable(at), egui::Button::new(theme::with_icon(Icon::Trash2, tr!("Take away")))).clicked() {
            self.remove(at);
        }
    }

    /// The choice of the room at `at`'s setting `key` (its first option:
    /// as the house has it).
    fn rule_choice(&mut self, ui: &mut Ui, at: [i32; 3], key: &str, options: &[&str]) {
        let name = massif_core::house::rule_key(at, key);
        let pick = self.building.params.get(&name).copied().unwrap_or_default() as usize;
        let on: Vec<_> = (0..options.len()).map(|i| i == pick).collect();
        if let Some(i) = widgets::button_group(ui, key, options, &on) {
            self.change(|b| {
                if i == 0 {
                    b.params.remove(&name);
                } else {
                    b.params.insert(name, i as f32);
                }
            });
        }
    }

    /// The whole house's settings: where to start from, its style, a new
    /// roof, facade or interior, its cells' size, jetty and dormer.
    fn house_panel(&mut self, ui: &mut Ui) {
        let pal = Palette::of(ui);
        ui.label(RichText::new(tr!("Start from")).strong());
        ui.add_space(2.0);
        let mut chosen = None;
        egui::Grid::new("designer presets").spacing(vec2(6.0, 6.0)).show(ui, |ui| {
            for (k, cells) in PRESETS.into_iter().enumerate() {
                if preset_tile(ui, preset_name(k), cells).clicked() {
                    chosen = Some(cells);
                }
                if k % 3 == 2 {
                    ui.end_row();
                }
            }
        });
        if let Some(cells) = chosen {
            self.preset(cells);
        }
        ui.add_space(8.0);
        widgets::well(ui, |ui| {
            widgets::row(ui, tr!("Wealth"), |ui| {
                let w = self.building.params.get("wealth").copied().unwrap_or(2.0);
                let on = [w < 1.75, (1.75..2.5).contains(&w), w >= 2.5];
                if let Some(i) = widgets::button_group(ui, "designer style", &[tr!("Poor"), tr!("Modest"), tr!("Rich")], &on) {
                    self.change(|b| {
                        b.params.insert("wealth".into(), [1.0, 2.0, 3.0][i]);
                    });
                }
            });
            widgets::row(ui, tr!("New"), |ui| {
                let dice = theme::glyph(Icon::Dices);
                let roll = (ui.input(|i| i.time) * 1000.0) as u64;
                // (From the right: Roof, Facade, Interior read left to right.)
                if button(ui, format!("{dice} {}", tr!("Interior"))).on_hover_text(tr!("Its rooms given other uses")).clicked() {
                    self.change(|b| {
                        let rooms: Vec<[i32; 3]> = b.cells.iter().filter(|c| c.kind == CellKind::Room).map(|c| c.at).collect();
                        for (n, at) in rooms.into_iter().enumerate() {
                            let pick = scramble(roll ^ (n as u64).wrapping_mul(0x9e37_79b9)) % 3;
                            let key = massif_core::house::rule_key(at, "use");
                            if pick == 0 {
                                b.params.remove(&key);
                            } else {
                                b.params.insert(key, pick as f32);
                            }
                        }
                    });
                }
                if button(ui, format!("{dice} {}", tr!("Facade"))).on_hover_text(tr!("Other timbers, infill, stone and shutters")).clicked() {
                    self.change(|b| b.seed = scramble(b.seed ^ roll));
                }
                if button(ui, format!("{dice} {}", tr!("Roof"))).on_hover_text(tr!("Another shape of roof over the whole house")).clicked() {
                    self.change(|b| {
                        let now = b.params.get("roof").copied().unwrap_or_default() as u64;
                        let next = (now + 1 + roll % 3) % 4;
                        b.params.retain(|k, _| !(k.starts_with("cell.") && k.ends_with(".roof")));
                        if next == 0 {
                            b.params.remove("roof");
                        } else {
                            b.params.insert("roof".into(), next as f32);
                        }
                    });
                }
            });
            widgets::row(ui, tr!("Cell size"), |ui| {
                let on: Vec<_> = (5..=8).map(|n| n == self.building.cell[0]).collect();
                if let Some(i) = widgets::button_group(ui, "pitch", &["5", "6", "7", "8"], &on) {
                    self.change(|b| {
                        b.cell[0] = 5 + i as i32;
                        b.cell[2] = b.cell[0];
                    });
                    self.preview = None;
                }
            });
            for (key, label) in [("jetty", tr!("Jetty")), ("dormer", tr!("Dormer"))] {
                widgets::row(ui, label, |ui| {
                    let mut on = self.building.params.get(key).map_or(key == "dormer" && self.building.params.get("wealth").is_some_and(|w| *w >= 2.5), |v| *v > 0.0);
                    if widgets::switch(ui, &mut on).changed() {
                        self.change(|b| {
                            b.params.insert(key.into(), if on { 1.0 } else { 0.0 });
                        });
                    }
                });
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new(tr!("Select a room to change its walls, windows and roof.")).size(11.5).color(pal.weak));
    }
}

/// A preset to start from: its cells drawn small in three-quarter view over
/// its name. Clicked: lay it out.
fn preset_tile(ui: &mut Ui, name: &str, cells: &[[i32; 3]]) -> egui::Response {
    let pal = Palette::of(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(92.0, 70.0), egui::Sense::click());
    let fill = if resp.hovered() { pal.header } else { pal.canvas };
    ui.painter().rect(rect, theme::TILE_RADIUS, fill, Stroke::new(1.0, if resp.hovered() { pal.accent } else { pal.border }), StrokeKind::Inside);
    let s = 7.0;
    let (hx, hy) = (s * 0.866, s * 0.5);
    let base = pos2(rect.center().x, rect.top() + 44.0);
    let proj = |x: f32, y: f32, z: f32| pos2(base.x + (x - z) * hx, base.y + (x + z) * hy - y * s * 1.1);
    let mut order: Vec<[i32; 3]> = cells.to_vec();
    order.sort_by_key(|c| (c[0] + c[2], c[1]));
    // (Centred on its middle, from the back to the front.)
    let mx = cells.iter().map(|c| c[0]).max().unwrap_or(0) as f32 + 1.0;
    let mz = cells.iter().map(|c| c[2]).max().unwrap_or(0) as f32 + 1.0;
    let (ox, oz) = (mx / 2.0, mz / 2.0);
    let has = |a: [i32; 3]| cells.contains(&a);
    for c in order {
        let (x, y, z) = (c[0] as f32 - ox, c[1] as f32, c[2] as f32 - oz);
        let side = Stroke::new(1.0, pal.border);
        if !has([c[0], c[1] + 1, c[2]]) {
            ui.painter().add(egui::Shape::convex_polygon(vec![proj(x, y + 1.0, z), proj(x + 1.0, y + 1.0, z), proj(x + 1.0, y + 1.0, z + 1.0), proj(x, y + 1.0, z + 1.0)], pal.accent.gamma_multiply(0.75), side));
        }
        if !has([c[0], c[1], c[2] + 1]) {
            ui.painter().add(egui::Shape::convex_polygon(vec![proj(x, y + 1.0, z + 1.0), proj(x + 1.0, y + 1.0, z + 1.0), proj(x + 1.0, y, z + 1.0), proj(x, y, z + 1.0)], pal.text.gamma_multiply(0.5), side));
        }
        if !has([c[0] + 1, c[1], c[2]]) {
            ui.painter().add(egui::Shape::convex_polygon(vec![proj(x + 1.0, y + 1.0, z), proj(x + 1.0, y + 1.0, z + 1.0), proj(x + 1.0, y, z + 1.0), proj(x + 1.0, y, z)], pal.text.gamma_multiply(0.3), side));
        }
    }
    ui.painter().text(pos2(rect.center().x, rect.bottom() - 6.0), egui::Align2::CENTER_BOTTOM, name, egui::FontId::proportional(11.5), pal.text);
    resp
}

fn cell_label(k: CellKind) -> &'static str {
    match k {
        CellKind::Room => tr!("Room"),
        CellKind::Canopy => tr!("Covered area"),
        CellKind::Arch => tr!("Arch"),
        CellKind::Garden => tr!("Garden"),
        CellKind::Terrace => tr!("Terrace"),
    }
}

/// A kind of cell in a row of choices.
fn kind_name(k: CellKind) -> &'static str {
    match k {
        CellKind::Canopy => tr!("Covered"),
        k => cell_label(k),
    }
}

/// The box cell `at` of `b` takes in the Designer's view: its walls'
/// blocks across, from its floor to the next, the cells of the same column
/// of the grid as `home` at 0 across.
fn cell_box(b: &Building, home: [i32; 3], at: [i32; 3]) -> ([f32; 3], [f32; 3]) {
    let [cw, ch, cd] = b.cell;
    let lo = [((at[0] - home[0]) * (cw - 1)) as f32, (at[1] * ch) as f32, ((at[2] - home[2]) * (cd - 1)) as f32];
    (lo, [lo[0] + cw as f32, lo[1] + ch as f32, lo[2] + cd as f32])
}

/// What the pointer can be over in the view: a cell's box, or the roof's
/// over the top of a column (`roof`: a click there adds a storey).
#[derive(Debug, Clone, Copy)]
struct Pick {
    cell: [i32; 3],
    lo: [f32; 3],
    hi: [f32; 3],
    roof: bool,
}

/// The boxes of `b`'s cells, and over each room or covered area with
/// nothing on it the box its roof stands in, its eaves a block out. Cells
/// side by side share a wall: their boxes meet in its middle.
fn picks(b: &Building, home: [i32; 3]) -> Vec<Pick> {
    let mut out = Vec::new();
    let rise = (b.cell[0].min(b.cell[2]) / 2 + 1) as f32;
    let has = |at: [i32; 3]| b.cells.iter().any(|o| o.at == at);
    for c in &b.cells {
        let (mut lo, mut hi) = cell_box(b, home, c.at);
        let roofed = matches!(c.kind, CellKind::Room | CellKind::Canopy) && !has(add3(c.at, [0, 1, 0]));
        // (Up to the shared walls' middles; out over the eaves elsewhere.)
        let (mut rlo, mut rhi) = (lo, hi);
        for a in [0, 2] {
            let mut d = [0; 3];
            d[a] = 1;
            if has(add3(c.at, d)) {
                hi[a] -= 0.5;
                rhi[a] -= 0.5;
            } else {
                rhi[a] += 1.0;
            }
            d[a] = -1;
            if has(add3(c.at, d)) {
                lo[a] += 0.5;
                rlo[a] += 0.5;
            } else {
                rlo[a] -= 1.0;
            }
        }
        out.push(Pick { cell: c.at, lo, hi, roof: false });
        if roofed {
            out.push(Pick { cell: c.at, lo: [rlo[0], hi[1], rlo[2]], hi: [rhi[0], hi[1] + rise, rhi[2]], roof: true });
        }
    }
    out
}

/// The faces of a box: their corners counter-clockwise seen from outside,
/// and the way out of each (up, down, east, west, south, north).
fn box_faces(lo: [f32; 3], hi: [f32; 3]) -> [([[f32; 3]; 4], [i32; 3]); 6] {
    let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
    [
        ([[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], [0, 1, 0]),
        ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0, -1, 0]),
        ([[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]], [1, 0, 0]),
        ([[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], [-1, 0, 0]),
        ([[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]], [0, 0, 1]),
        ([[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]], [0, 0, -1]),
    ]
}

/// A face's corners on screen if it is turned to the eye, and how near the
/// eye each is.
fn facing(project: &impl Fn([f32; 3]) -> Option<(Pos2, f32)>, corners: &[[f32; 3]; 4]) -> Option<([Pos2; 4], [f32; 4])> {
    let q = [project(corners[0])?, project(corners[1])?, project(corners[2])?, project(corners[3])?];
    let pts = q.map(|(p, _)| p);
    // (Counter-clockwise seen from outside: clockwise in the screen's
    // points, y down, when it faces the eye.)
    let area: f32 = (0..4).map(|i| pts[i].x * pts[(i + 1) % 4].y - pts[(i + 1) % 4].x * pts[i].y).sum();
    (area < 0.0).then(|| (pts, q.map(|(_, d)| d)))
}

/// How near the eye the face `pts`, `depth` is under the point `at` on
/// screen, if `at` is on it: read across the triangle it is in.
fn depth_under(pts: &[Pos2; 4], depth: &[f32; 4], at: Pos2) -> Option<f32> {
    for [i, j, k] in [[0, 1, 2], [0, 2, 3]] {
        let (a, b, c) = (pts[i], pts[j], pts[k]);
        let d = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if d.abs() < 1e-6 {
            continue;
        }
        let u = ((b.x - at.x) * (c.y - at.y) - (c.x - at.x) * (b.y - at.y)) / d;
        let v = ((c.x - at.x) * (a.y - at.y) - (a.x - at.x) * (c.y - at.y)) / d;
        let w = 1.0 - u - v;
        if u >= -1e-4 && v >= -1e-4 && w >= -1e-4 {
            return Some(u * depth[i] + v * depth[j] + w * depth[k]);
        }
    }
    None
}

/// The face the pointer at `at` is over: the nearest of those turned to the
/// eye, but for the faces between two cells. Gives the pick's index and the
/// way out of the face (up for a roof's).
fn hit(picks: &[Pick], b: &Building, project: &impl Fn([f32; 3]) -> Option<(Pos2, f32)>, at: Pos2) -> Option<(usize, [i32; 3])> {
    let mut best: Option<(f32, usize, [i32; 3])> = None;
    for (k, p) in picks.iter().enumerate() {
        for (corners, out) in box_faces(p.lo, p.hi) {
            if out[1] < 0 || (!p.roof && b.cells.iter().any(|c| c.at == add3(p.cell, out))) {
                continue;
            }
            let Some((pts, depths)) = facing(project, &corners) else { continue };
            let Some(depth) = depth_under(&pts, &depths, at) else { continue };
            if best.is_none_or(|(d, ..)| depth > d) {
                best = Some((depth, k, if p.roof { [0, 1, 0] } else { out }));
            }
        }
    }
    best.map(|(_, k, out)| (k, out))
}

/// A box drawn over the view: its faces turned to the eye.
fn outline(painter: &egui::Painter, project: &impl Fn([f32; 3]) -> Option<(Pos2, f32)>, lo: [f32; 3], hi: [f32; 3], fill: Color32, stroke: Stroke) {
    for (corners, _) in box_faces(lo, hi) {
        if let Some((pts, _)) = facing(project, &corners) {
            painter.add(egui::Shape::convex_polygon(pts.to_vec(), fill, stroke));
        }
    }
}

/// The blocks of `b` as the Designer's view draws them, on a plate of grass
/// a block under its floor, in the view's space (see [`cell_box`]), their
/// textures in `cat`.
fn house_model(ctx: &egui::Context, b: &Building, home: [i32; 3], cat: Option<&massif_assets::Catalogue>) -> crate::tree_view::Model {
    let blocks: Vec<([i32; 3], String)> = b.blocks().into_iter().filter(|(q, _)| q[1] >= -1).collect();
    let (lo, _) = b.cell_bounds();
    let [cw, ch, cd] = b.cell;
    let (mut mn, mut mx) = ([0; 3], [0; 3]);
    for (k, (q, _)) in blocks.iter().enumerate() {
        for a in 0..3 {
            mn[a] = if k == 0 { q[a] } else { mn[a].min(q[a]) };
            mx[a] = if k == 0 { q[a] } else { mx[a].max(q[a]) };
        }
    }
    // (Three blocks of grass round it.)
    let (mn, mx) = ([mn[0] - 3, -1, mn[2] - 3], [mx[0] + 3, mx[1].max(0), mx[2] + 3]);
    let size = [0, 1, 2].map(|a| (mx[a] - mn[a] + 1) as usize);
    let index = |q: [i32; 3]| (q[0] - mn[0]) as usize + (q[2] - mn[2]) as usize * size[0] + (q[1] - mn[1]) as usize * size[0] * size[2];
    let mut palette = vec!["minecraft:air".to_owned(), "minecraft:grass_block[snowy=false]".to_owned()];
    let mut states: std::collections::HashMap<&str, u16> = std::collections::HashMap::new();
    let mut cells = vec![0u16; size[0] * size[1] * size[2]];
    for x in mn[0]..=mx[0] {
        for z in mn[2]..=mx[2] {
            cells[index([x, -1, z])] = 1;
        }
    }
    for (q, state) in &blocks {
        let k = *states.entry(state.as_str()).or_insert_with(|| {
            palette.push(state.clone());
            (palette.len() - 1) as u16
        });
        cells[index(*q)] = k;
    }
    let mut def = massif_core::objects::ObjectDef::new("house", size.map(|s| s as u16), palette, cells);
    def.anchor = [0, 1, 0];
    let mut model = crate::tree_view::blocks(ctx, &def, cat);
    // (Its blocks from the plate's corner, the house's floor at 0.)
    model.translate([(mn[0] + (lo[0] - home[0]) * (cw - 1)) as f32, (lo[1] * ch) as f32, (mn[2] + (lo[2] - home[2]) * (cd - 1)) as f32]);
    model
}

/// Put the Designer's building in place of the map's, as one step to undo:
/// what to say, or why the Designer stays open, its work kept.
pub fn apply_designer(doc: &mut Document, d: &Designer) -> Result<Feedback, String> {
    let mut s = current(doc);
    let Some(b) = s.building_mut(d.building.id) else {
        return design_anew(doc, s, d);
    };
    if b.locked {
        return Ok(Some(tr!("Locked: not changed").into()));
    }
    let origin = designed_origin(b, &d.building);
    *b = d.building.clone();
    b.origin = origin;
    // Designed, a house its pack drew is the user's: kept when its village
    // is built again.
    b.params.remove("pack house");
    let name = b.source.label().to_owned();
    commit(doc, &tr!("Design {name}", name = name.clone()), s);
    Ok(Some(tr!("{name} changed", name)))
}

/// Where `designed`, building `was` as designed, stands: a cell both have
/// where it was (its cells grown on any side).
fn designed_origin(was: &Building, designed: &Building) -> [i32; 3] {
    let world = |b: &Building, at: [i32; 3]| {
        let (lo, _) = b.cell_bounds();
        b.to_world((at[0] - lo[0]) * (b.cell[0] - 1), (at[2] - lo[2]) * (b.cell[2] - 1))
    };
    let mut origin = was.origin;
    if let Some(at) = was.cells.iter().find(|c| designed.cells.iter().any(|n| n.at == c.at)).map(|c| c.at) {
        let (old, new) = (world(was, at), world(designed, at));
        origin[0] += old[0] - new[0];
        origin[2] += old[1] - new[1];
    }
    origin
}

/// The Designer's building laid anew where it stood, its own gone meanwhile
/// (its village built again under it): a house of the user's, kept when
/// its village is built again, in place of what the village built there;
/// or, something laid by hand there, why not.
fn design_anew(doc: &mut Document, mut s: Settlements, d: &Designer) -> Result<Feedback, String> {
    let was = d.undo.first().unwrap_or(&d.building);
    let mut b = d.building.clone();
    b.origin = designed_origin(was, &d.building);
    b.id = s.take_id();
    b.params.remove("pack house");
    (b.moved, b.locked) = (true, false);
    let (id, f, name) = (b.id, b.footprint(), b.source.label().to_owned());
    s.buildings.retain(|o| !(o.village.is_some() && rebuilt(o) && o.footprint().overlaps(&f)));
    s.buildings.push(b);
    s.settle(id);
    if let Some((a, o)) = runs_into(&current(doc), &s) {
        return Err(tr!("No room: {a} would run into {b}", a = name_of(&s, a), b = name_of(&s, o)).to_owned());
    }
    commit(doc, &tr!("Design {name}", name = name.clone()), s);
    Ok(Some(tr!("{name} laid again where it stood: its village was built again meanwhile", name)))
}

// ------------------------------------------------------ Asset Library --

/// One entry of the Asset Library's Villages tab.
pub struct AssetEntry {
    pub icon: Icon,
    pub name: String,
    pub detail: String,
}

/// The Village Packs, Architecture Packs and Structures available, by kind,
/// with where they come from.
pub fn assets() -> Vec<(&'static str, crate::asset_library::Source, Vec<AssetEntry>)> {
    use crate::asset_library::Source;
    use massif_core::package::Kind;
    let mut out = Vec::new();
    out.push((tr!("Village Packs"), Source::BuiltIn, GAME_VILLAGES.iter().map(|n| AssetEntry { icon: Icon::Castle, name: n.to_string(), detail: tr!("The game's").to_owned() }).collect()));
    let installed = |kind: Kind, icon: Icon| -> Vec<AssetEntry> { crate::workshop::installed(kind).into_iter().map(|i| AssetEntry { icon, name: i.name, detail: tr!("Workshop").to_owned() }).collect() };
    let v = installed(Kind::VillagePack, Icon::Castle);
    if !v.is_empty() {
        out.push((tr!("Village Packs"), Source::Workshop { id: String::new(), name: tr!("installed").to_owned() }, v));
    }
    out.push((tr!("Architecture Packs"), Source::BuiltIn, vec![AssetEntry { icon: Icon::Building2, name: tr!("Massif Preview").to_owned(), detail: tr!("{n} types", n = STYLES.len()) }]));
    let a = installed(Kind::ArchitecturePack, Icon::Building2);
    if !a.is_empty() {
        out.push((tr!("Architecture Packs"), Source::Workshop { id: String::new(), name: tr!("installed").to_owned() }, a));
    }
    let st = installed(Kind::Structure, Icon::Landmark);
    out.push((tr!("Structures"), Source::Workshop { id: String::new(), name: tr!("installed").to_owned() }, st));
    out
}

#[cfg(test)]
mod cell_editor_tests {
    use super::*;

    fn house() -> Designer {
        Designer::new(Building::new(7, [0; 3], BuildingSource::Architecture { pack: String::new(), style: "House".into() }))
    }

    #[test]
    fn cells_go_beside_on_the_ground_and_up_on_rooms_and_undo_and_redo() {
        let mut d = house();
        let b = d.building.clone();
        let first = b.cells[0].at;
        // Not apart from the house, nor in the air.
        d.add([first[0] + 3, 0, first[2]], first);
        d.add([first[0] + 1, 1, first[2]], first);
        assert_eq!(b, d.building);
        d.add([first[0] - 1, 0, first[2]], first);
        assert_eq!(d.building.size(), [9, 5, 5]);
        // A storey takes after the room under it.
        d.building.params.insert(massif_core::house::rule_key([first[0] - 1, 0, first[2]], "windows"), 2.0);
        d.add([first[0] - 1, 1, first[2]], [first[0] - 1, 0, first[2]]);
        assert_eq!(d.building.params.get(&massif_core::house::rule_key([first[0] - 1, 1, first[2]], "windows")), Some(&2.0));
        assert!(!d.removable([first[0] - 1, 0, first[2]]));
        assert!(d.removable([first[0] - 1, 1, first[2]]));
        assert_eq!(d.undo.len(), 2);
        d.step_back();
        d.step_back();
        assert_eq!(d.building, b);
        d.step_forward();
        assert_eq!(d.building.size(), [9, 5, 5]);
        // A garden carries nothing; a terrace is only up.
        d.kind = CellKind::Garden;
        d.add([first[0], 0, first[2] + 1], first);
        assert_eq!(d.kind_at([first[0], 0, first[2] + 1]), Some(CellKind::Garden));
        assert!(!d.can_add([first[0], 1, first[2] + 1]));
        d.kind = CellKind::Terrace;
        assert!(!d.can_add([first[0] + 1, 0, first[2]]));
        assert!(d.can_add([first[0], 1, first[2]]));
    }

    #[test]
    fn a_roof_dragged_up_raises_its_column_by_storeys() {
        let mut d = house();
        let at = d.building.cells[0].at;
        d.raise = Some(Raise { before: d.building.clone(), column: at, from: 0.0, step: 10.0 });
        d.raise_to(3);
        assert_eq!(d.building.cells.len(), 4);
        d.raise_to(1);
        assert_eq!(d.building.cells.len(), 2, "back down");
        d.raise_to(20);
        assert_eq!(d.building.cells.iter().map(|c| c.at[1]).max(), Some(TOP_STOREY));
    }

    /// Seen from the south-east above (x and z towards the eye), a point
    /// on a face picks it: the roof over a room adds a storey, a wall a
    /// cell beside, and a wall between two cells is inside the house.
    #[test]
    fn the_pointer_picks_the_nearest_face_turned_to_it() {
        let mut d = house();
        let at = d.building.cells[0].at;
        d.add([at[0] + 1, 0, at[2]], at);
        let project = |p: [f32; 3]| Some((pos2((p[0] - p[2]) * 8.66 + 400.0, (p[0] + p[2]) * 5.0 - p[1] * 10.0 + 300.0), p[0] + p[1] + p[2]));
        let picks = picks(&d.building, d.home);
        let pick_at = |p: [f32; 3]| hit(&picks, &d.building, &project, project(p).unwrap().0).map(|(k, out)| (picks[k].cell, out));
        let (lo, hi) = cell_box(&d.building, d.home, at);
        let [cx, cz] = [(lo[0] + hi[0]) / 2.0, (lo[2] + hi[2]) / 2.0];
        assert_eq!(pick_at([lo[0] + 1.0, hi[1] + 2.0, cz]), Some((at, [0, 1, 0])), "its roof");
        assert_eq!(pick_at([cx, 2.0, hi[2]]), Some((at, [0, 0, 1])), "its south wall");
        let (lo2, hi2) = cell_box(&d.building, d.home, [at[0] + 1, 0, at[2]]);
        assert_eq!(pick_at([hi2[0], 2.0, (lo2[2] + hi2[2]) / 2.0]), Some(([at[0] + 1, 0, at[2]], [1, 0, 0])), "the east wall of the cell beside");
    }
}
