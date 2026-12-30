
//! The live link with Minecraft: Massif's mod for Fabric opens Massif on
//! the land around the player, or on all of its world, and every change
//! made to the map then shows in the game as it is made, written into the
//! world being played or shown there as a preview. In a world one plays
//! alone, on the computer Massif runs on. After Archietect's work in
//! Prometheus-Laboratories/Matlas.
//!
//! The game and Massif talk through a folder of the game's
//! (`massif-link`). G in the game writes `request.massiflink` there and
//! opens Massif on it, or a Massif linked already sees the file change.
//! Massif imports the area as File ▸ Import Minecraft World does, keeping
//! what stands on the ground and lies under it block for block. Each change
//! of the map is then exported to `sent-<seq>-<n>`: only the tiles it
//! changed and those around them it reaches, with, in `base-<seq>-<n>`, the
//! land as imported of those the game is sent for the first time. The
//! send's `send.json`, also written as `sent.json` to tell the game, names
//! both and the chunks to compare (see [`ToSend`]). The game takes each send
//! in turn, and only the blocks and biomes that differ from what it was
//! sent before: the changes made in Massif, whatever tool made them, and
//! never what an import and an export round off on their way.
//!
//! Massif also tells the game where it looks (`view.json`, see [`Pov`]):
//! the game shows it as an eye over its land. The game's Undo and Redo step
//! Massif's history (`history.json`, see [`History`]), whose change then
//! goes to the game as any other.
//!
//! The files the game writes are read as those of a stranger: no more than
//! [`MOST_READ`] bytes of each, and a request names nothing outside of its
//! own folder (see [`Request::read`]).

use massif_anvil::{ExportError, ExportOptions, ExportStats, Progress, Target};
use massif_core::TilePos;
use massif_core::versions::SavePoint;
use massif_core::registry::Registry;
use massif_core::world::{DimensionKind, World, WorldMeta};
use massif_legacy::minecraft::{Above, McWorld, Options};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The extension of the file the game writes.
pub const EXTENSION: &str = "massiflink";

/// The most read of a file the game writes: each is a few lines.
const MOST_READ: u64 = 64 * 1024;

/// The chunks a Minecraft world reaches from its middle, each way.
const FARTHEST: u32 = 1_875_000;

/// The steps of the history one press of the game's Undo or Redo may ask
/// for, all those since last read added up.
const MOST_STEPS: i64 = 100;

/// A file the game writes, whole; an error past [`MOST_READ`].
pub fn read_small(file: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    std::fs::File::open(file)?.take(MOST_READ + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MOST_READ { Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "too long")) } else { Ok(out) }
}

/// What the game asks for, each time G is pressed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Request {
    /// Counted up by the game at each G.
    pub seq: u64,
    /// The world's save folder.
    pub world: PathBuf,
    /// The dimension the player is in: `overworld`, `the_nether` or `the_end`.
    pub dimension: String,
    /// The chunks around the player, `[x0, z0, x1, z1]` inclusive.
    pub area: [i32; 4],
    /// The game's version, as Massif names releases (`26.3`).
    pub version: String,
}

/// What Massif tells the game of a send once it is written, in the send's
/// folder (`send.json`) and as `sent.json`: the game takes each send in
/// turn, reading those it did not see told in their folders.
#[derive(Serialize)]
struct Told<'a> {
    seq: u64,
    n: u64,
    /// The land as imported of the chunks the game is sent for the first
    /// time; `None` when there are none.
    base: Option<&'a Path>,
    sent: &'a Path,
    /// The chunks to compare, `[x0, z0, x1, z1]` inclusive each; `None`:
    /// all those of the area.
    chunks: Option<&'a [[i32; 4]]>,
    /// The chunks taken from the game since the last send (see
    /// `game_sync`): compared from then on with the land as taken in, in
    /// `base` when compared, no longer with what they were sent before.
    rebased: &'a [(i32, i32)],
}

/// The chunks of a tile, a side.
const TILE_CHUNKS: i32 = massif_core::TILE_SIZE / 16;

fn tile_of((x, z): (i32, i32)) -> TilePos {
    TilePos::new(x.div_euclid(TILE_CHUNKS), z.div_euclid(TILE_CHUNKS))
}

/// Whether two maps' settings make the same land. Every field is named, so
/// that one added later has to be put on its side: those the export reads,
/// and those it does not (the cameras, how a view flies, the looks and the
/// animation of the Render side, the path styles, the graphs, which change
/// the land only once applied…), which a change of never sends the map for.
fn same_land(a: &WorldMeta, b: &WorldMeta) -> bool {
    let WorldMeta {
        seed,
        sea_level,
        lava,
        ores,
        palette,
        smooth,
        cover_steep,
        name: _,
        spawn: _,
        graph: _,
        terrain_graph: _,
        area_graphs: _,
        gradients: _,
        path_styles: _,
        fill: _,
        paint_rules: _,
        animation: _,
        render_traced: _,
        render_style: _,
        fly: _,
        cameras: _,
        references: _,
        map_id: _,
        head: _,
        region: _,
        export_rules: _,
        export_choices: _,
        import_report: _,
    } = a;
    (seed, sea_level, lava, ores, palette, smooth, cover_steep) == (&b.seed, &b.sea_level, &b.lava, &b.ores, &b.palette, &b.smooth, &b.cover_steep)
}

/// Whether what the tiles of both maps name is the same thing in both: the
/// lists the tiles name by number hold the same entries as far as the
/// shorter goes, as what one adds no tile sent before names. The lists of
/// the panels (their groups, their order, what is hidden) are not the land,
/// nor are the colours the views draw them in, which the game's blocks give
/// once they are read.
fn same_blocks(a: &Registry, b: &Registry) -> bool {
    fn starts<T: PartialEq>(a: &[T], b: &[T]) -> bool {
        a.iter().zip(b).all(|(a, b)| a == b)
    }
    fn plain<T: Clone + PartialEq>(a: &[T], b: &[T], plain: impl Fn(&mut T)) -> bool {
        a.iter().zip(b).all(|(a, b)| {
            a == b || {
                let (mut a, mut b) = (a.clone(), b.clone());
                plain(&mut a);
                plain(&mut b);
                a == b
            }
        })
    }
    let Registry {
        blocks,
        terrains,
        biomes,
        well_known,
        covers,
        objects,
        object_layers,
        pockets,
        wp_terrains,
        tree_sizes,
        streams,
        solo: _,
        combined: _,
        palettes: _,
        terrain_groups: _,
        hidden_terrains: _,
        terrain_order: _,
        terrain_colors: _,
        annotations: _,
        vegetation_groups: _,
        species: _,
        species_version: _,
    } = a;
    well_known == &b.well_known
        && wp_terrains == &b.wp_terrains
        && blocks.iter().zip(&b.blocks).all(|(a, b)| a.state == b.state)
        && biomes.iter().zip(&b.biomes).all(|(a, b)| a.id == b.id)
        && plain(terrains, &b.terrains, |t| (t.color, t.group) = Default::default())
        && plain(covers, &b.covers, |c| (c.color, c.opacity, c.hidden, c.locked, c.palette) = Default::default())
        && plain(object_layers, &b.object_layers, |l| (l.color, l.hidden, l.locked, l.palette) = Default::default())
        && plain(pockets, &b.pockets, |p| (p.color, p.locked, p.palette) = Default::default())
        && plain(streams, &b.streams, |s| (s.color, s.palette) = Default::default())
        && starts(objects, &b.objects)
        && starts(tree_sizes, &b.tree_sizes)
}

/// The tiles of dimension `dim` whose land may differ between the maps `a`
/// and `b`: those changed, and those under a structure placed, taken away
/// or put in another order (a village's houses and streets and a path are
/// structures). `None` when the change reaches all of the map: a setting
/// its land is made with, a block or a layer changed, its levels, the
/// dimension's height, its cave layers.
pub fn changed(a: &World, b: &World, dim: usize) -> Option<BTreeSet<TilePos>> {
    let (da, db) = (a.dims.get(dim)?, b.dims.get(dim)?);
    let levels = |d: &massif_core::Dimension| d.levels.iter().map(|l| (l.id, l.kind)).collect::<Vec<_>>();
    // A cave layer added is painted nowhere yet but in the tiles changed.
    let caves = da.caves.defs().iter().zip(db.caves.defs()).all(|(a, b)| a == b);
    if !same_land(&a.meta, &b.meta) || !same_blocks(&a.registry, &b.registry) || (da.kind, da.min_y, da.max_y) != (db.kind, db.min_y, db.max_y) || levels(da) != levels(db) || !caves {
        return None;
    }
    let mut tiles: BTreeSet<TilePos> = SavePoint::changed_tiles(a, b, dim).into_iter().collect();
    // Those both have at the start and at the end of their lists are the
    // same: one placed or taken away moves none of the others.
    let (sa, sb) = (&da.structures[..], &db.structures[..]);
    let start = sa.iter().zip(sb).take_while(|(a, b)| a == b).count();
    let end = sa[start..].iter().rev().zip(sb[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    for s in sa[start..sa.len() - end].iter().chain(&sb[start..sb.len() - end]) {
        let (lo, hi) = (TilePos::containing(s.min[0], s.min[2]), TilePos::containing(s.max[0], s.max[2]));
        tiles.extend((lo.z..=hi.z).flat_map(|z| (lo.x..=hi.x).map(move |x| TilePos::new(x, z))));
    }
    Some(tiles)
}

/// A send to make, away from the frames: the map now, and what the game
/// has of it.
pub struct ToSend {
    seq: u64,
    n: u64,
    dir: PathBuf,
    map: World,
    last: World,
    imported: World,
    known: HashSet<(i32, i32)>,
    rebased: Vec<(i32, i32)>,
    options: ExportOptions,
}

/// A send made.
pub struct Sent {
    seq: u64,
    n: u64,
    /// The map as sent.
    map: World,
    /// What was written; `None`: nothing of the land changed, and the game
    /// was told nothing.
    pub stats: Option<ExportStats>,
    /// The chunks the game compares for it.
    compared: Vec<(i32, i32)>,
}

impl ToSend {
    /// Exports the tiles changed since the last send, and those around them
    /// they change too (their neighbours, whose edges are smoothed with
    /// theirs, and as far as their objects reach), with the land as
    /// imported of the chunks the game compares for the first time; then
    /// tells the game.
    pub fn run(self, progress: &Progress) -> Result<Sent, String> {
        let ToSend { seq, n, dir, map, last, imported, known, rebased, options } = self;
        let changed = changed(&last, &map, options.dimension);
        let mut done = Sent { seq, n, map, stats: None, compared: Vec::new() };
        if changed.as_ref().is_some_and(BTreeSet::is_empty) {
            return Ok(done);
        }
        let reach = massif_anvil::chunk::object_reach(&done.map.registry);
        let ring = ((reach + massif_core::TILE_SIZE - 1) / massif_core::TILE_SIZE).max(1);
        let tiles = changed.as_ref().map(|t| t.iter().flat_map(|p| (-ring..=ring).flat_map(move |dz| (-ring..=ring).map(move |dx| p.offset(dx, dz)))).collect());
        let sent = dir.join(format!("sent-{seq}-{n}"));
        // What a send that failed left there is not this one's.
        let _ = std::fs::remove_dir_all(&sent);
        let stats = match massif_anvil::export(&done.map, &sent, &ExportOptions { tiles, ..options.clone() }, progress) {
            Ok(stats) => stats,
            // The tiles changed are gone from the map: nothing to write.
            Err(ExportError::Empty) => return Ok(done),
            Err(e) => return Err(tr!("Export failed: {e}", e)),
        };
        // The chunks to compare: those of the tiles changed, and as far
        // around as their objects reach (a chunk at least, for the edges),
        // of the tiles written.
        let written: HashSet<TilePos> = stats.tiles.iter().copied().collect();
        // Caves are dug as far from their columns as they are wide: with
        // some, the whole ring.
        let caved = !done.map.dims[options.dimension].caves.is_empty();
        let margin = if caved { ring * TILE_CHUNKS } else { (reach.max(1) + 15) / 16 };
        let rects: Option<Vec<[i32; 4]>> = changed.map(|t| t.iter().map(|p| [p.x * TILE_CHUNKS - margin, p.z * TILE_CHUNKS - margin, (p.x + 1) * TILE_CHUNKS - 1 + margin, (p.z + 1) * TILE_CHUNKS - 1 + margin]).collect());
        let compared: HashSet<(i32, i32)> = match &rects {
            Some(rects) => rects.iter().flat_map(|&[x0, z0, x1, z1]| (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (x, z)))).filter(|&c| written.contains(&tile_of(c))).collect(),
            None => written.iter().flat_map(|p| (0..TILE_CHUNKS).flat_map(move |z| (0..TILE_CHUNKS).map(move |x| (p.x * TILE_CHUNKS + x, p.z * TILE_CHUNKS + z)))).collect(),
        };
        // The land as imported of the chunks met for the first time, which
        // the game compares the send with.
        let first: BTreeSet<TilePos> = compared.iter().filter(|c| !known.contains(c)).map(|&c| tile_of(c)).collect();
        let base = dir.join(format!("base-{seq}-{n}"));
        let _ = std::fs::remove_dir_all(&base);
        let based = !first.is_empty()
            && match massif_anvil::export(&imported, &base, &ExportOptions { tiles: Some(first), ..options }, &Progress::default()) {
                Ok(_) => true,
                // Land made in Massif: the game takes nothing of what it has
                // no land as imported of.
                Err(ExportError::Empty) => false,
                Err(e) => return Err(tr!("Export failed: {e}", e)),
            };
        let told = Told { seq, n, base: based.then_some(base.as_path()), sent: &sent, chunks: rects.as_deref(), rebased: &rebased };
        let json = serde_json::to_vec_pretty(&told).map_err(|e| e.to_string())?;
        massif_core::atomic::write(&sent.join("send.json"), &json, false).map_err(|e| massif_core::atomic::describe(&e, &sent))?;
        massif_core::atomic::write(&dir.join("sent.json"), &json, false).map_err(|e| massif_core::atomic::describe(&e, &dir))?;
        done.stats = Some(stats);
        done.compared = compared.into_iter().collect();
        Ok(done)
    }
}

/// Where Massif looks, shown in the game as an eye over its land: above the
/// middle of the 2D map, looking at the block under the pointer, or a 3D
/// view's camera. In blocks, the game's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pov {
    pub eye: [f64; 3],
    /// The point looked at: the block under the pointer, or what the view
    /// is turned to.
    pub target: [f64; 3],
    /// The blocks the 2D map shows, `[x0, z0, x1, z1]`.
    pub area: Option<[f64; 4]>,
    /// The point in the middle of a 3D view, which the game draws what the
    /// view sees towards; none for the 2D map.
    pub center: Option<[f64; 3]>,
    /// How the game sends back what changes (Settings ▸ Minecraft Sync):
    /// no sooner than this many milliseconds apart (0: at once), and this
    /// many chunks at most every 5 s.
    pub every: u32,
    pub limit: u32,
}

/// The land the game is receiving from its server for Massif, as it says
/// in `progress.json` while it comes: the request's `seq`, the chunks in,
/// of `total`. The game removes the file once all is in.
#[derive(Deserialize)]
struct Receiving {
    seq: u64,
    sent: usize,
    total: usize,
}

/// The game says how far the land is four times a second: unsaid for
/// longer, it is gone.
const RECEIVING_ALIVE: Duration = Duration::from_secs(10);

fn receiving(dir: &Path) -> Option<Receiving> {
    let file = dir.join("progress.json");
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?.elapsed().unwrap_or_default();
    let r: Receiving = serde_json::from_slice(&read_small(&file).ok()?).ok()?;
    (age < RECEIVING_ALIVE && r.sent < r.total).then_some(r)
}

/// Follows the land the game receives until all is in, `progress` saying
/// how far; cancelled (`progress.cancel`), asks the game to stop
/// (`cancel.json`) and says so. Blocks: on a thread of its own.
pub fn follow_receiving(dir: &Path, progress: &Progress) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    while let Some(r) = receiving(dir) {
        progress.total.store(r.total, Relaxed);
        progress.done.store(r.sent, Relaxed);
        if progress.cancel.load(Relaxed) {
            let _ = massif_core::atomic::write(&dir.join("cancel.json"), format!(r#"{{"seq": {}}}"#, r.seq).as_bytes(), false);
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

/// How often at most where Massif looks goes to the game, and how often it
/// goes all the same: older, the game takes Massif for gone.
const VIEW_EVERY: Duration = Duration::from_millis(100);
const VIEW_ALIVE: Duration = Duration::from_secs(2);

pub fn is_request(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

impl Request {
    /// The request the game wrote in `file`. The world it names is the land
    /// the game put beside it (`world-<seq>`), never a folder elsewhere.
    pub fn read(file: &Path) -> Result<Request, String> {
        let request: Request = serde_json::from_slice(&read_small(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let whole = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
        let beside = whole(file)?.parent().map(|d| d.join(format!("world-{}", request.seq)));
        if Some(whole(&request.world)?) != beside {
            return Err(tr!("it names a world outside of the link's folder").to_owned());
        }
        let [x0, z0, x1, z1] = request.area;
        if x0 > x1 || z0 > z1 || request.area.iter().any(|c| c.unsigned_abs() > FARTHEST) {
            return Err(tr!("its area is not one of a world").to_owned());
        }
        if !matches!(request.dimension.as_str(), "overworld" | "the_nether" | "the_end") {
            return Err(tr!("Massif opens the Overworld, the Nether and the End only").to_owned());
        }
        Ok(request)
    }

    pub fn kind(&self) -> DimensionKind {
        match self.dimension.as_str() {
            "the_nether" => DimensionKind::Nether,
            "the_end" => DimensionKind::End,
            _ => DimensionKind::Overworld,
        }
    }

    /// What of the world to import: the area, with what stands on the
    /// ground and lies under it kept block for block, so that it comes back
    /// as it was.
    pub fn import_options(&self, world: &McWorld) -> Options {
        let mut opts = Options::new(world, self.kind());
        opts.area = Some(self.area);
        opts.above = Above::Keep;
        (opts.caves, opts.whole) = (true, true);
        opts
    }

    /// The export of the imported dimension for the game's version, from the
    /// options of the export dialog (the blocks of the mods read, the
    /// extensions' hooks).
    pub fn export_options(&self, world: &World, base: ExportOptions) -> Result<ExportOptions, String> {
        let target = Target::release(&self.version).ok_or_else(|| tr!("Massif cannot write worlds for Minecraft {version}", version = self.version.clone()).to_owned())?;
        let kind = self.kind();
        let dimension = world.dims.iter().position(|d| d.kind == kind).unwrap_or(0);
        Ok(ExportOptions { dimension, target, overwrite: true, ..base })
    }
}

/// The game Massif is linked with: its request, and the sends made for it.
#[derive(Debug, Clone)]
pub struct Link {
    pub file: PathBuf,
    pub request: Request,
    modified: Option<SystemTime>,
    checked: Instant,
    /// Sends made for this request.
    pub sends: u64,
    /// The map's generation and revision as last sent (or imported): a new
    /// request replaces the map without asking to save it then.
    pub sent: Option<(u64, u64)>,
    /// The revision a send was last made of, whether it went or failed: not
    /// made again until the map changes.
    pub tried: Option<u64>,
    /// Its land is being imported: the map that comes in is the game's.
    pub importing: bool,
    /// A send is being exported.
    pub sending: bool,
    /// The revision the map was last seen at, and since when: sent once it
    /// rests.
    pub seen: Option<(u64, Instant)>,
    /// Where Massif looked as last told to the game, and when.
    shown: Option<(Pov, Instant)>,
    /// The steps back the game asked for ([`History`]) as last read, and
    /// when its file was written then.
    back: (i64, Option<SystemTime>),
    /// The map as imported: the land the game compares the chunks it is
    /// sent for the first time with.
    imported: Option<World>,
    /// The map as last sent: what changed since goes with the next send.
    last: Option<World>,
    /// The chunks the game compared already, each with the last send that
    /// compared it.
    known: HashMap<(i32, i32), u64>,
    /// The chunks taken from the game since the last send told (see
    /// [`Told::rebased`]).
    rebased: BTreeSet<(i32, i32)>,
    /// A job follows the land the game receives (see [`Link::incoming`]),
    /// and when that was last looked for.
    following: std::sync::Arc<std::sync::atomic::AtomicBool>,
    incoming_checked: Instant,
}

/// The game's Undo and Redo, in `history.json`: how many steps back they
/// asked of Massif's map in all, for the request `seq` (an undo counts one,
/// a redo takes one off).
#[derive(Deserialize)]
struct History {
    seq: u64,
    back: i64,
}

impl Link {
    pub fn new(file: PathBuf, request: Request) -> Link {
        let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let mut link = Link { file, request, modified, checked: Instant::now(), sends: 0, sent: None, tried: None, importing: false, sending: false, seen: None, shown: None, back: (0, None), imported: None, last: None, known: HashMap::new(), rebased: BTreeSet::new(), following: Default::default(), incoming_checked: Instant::now() };
        // Asked of a Massif before, opened again on the same request: done
        // then, and its sends go on after those it made.
        link.history_steps();
        let made = format!("sent-{}-", link.request.seq);
        link.sends = std::fs::read_dir(link.dir()).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_prefix(&made)?.parse().ok()).max().unwrap_or(0);
        link
    }

    /// The map as imported, which the game has: sends are of what changes
    /// of it.
    pub fn imported(&mut self, map: World) {
        self.last = Some(map.clone());
        self.imported = Some(map);
        self.known.clear();
        self.rebased.clear();
    }

    /// The map with the chunks `taken` from the game come in (see
    /// `game_sync`), everything before sent: the game has it all, so
    /// nothing of it is sent back, and the chunks met for the first time,
    /// and those taken, are compared with it. Compared with what was sent
    /// before, a chunk taken would send back what its import and export
    /// round off, over what the game built.
    pub fn synced(&mut self, map: World, taken: &[(i32, i32)]) {
        self.last = Some(map.clone());
        self.imported = Some(map);
        for c in taken {
            self.known.remove(c);
            self.rebased.insert(*c);
        }
    }

    /// The last send that compared chunk `c`; 0 for none: what the game
    /// writes of it before it had that send is older than the map.
    pub fn sent_to(&self, c: (i32, i32)) -> u64 {
        self.known.get(&c).copied().unwrap_or(0)
    }

    /// The next send, of the map as it is now, once its land is imported.
    pub fn send(&self, map: World, options: ExportOptions) -> Option<ToSend> {
        Some(ToSend { seq: self.request.seq, n: self.sends + 1, dir: self.dir().to_owned(), last: self.last.clone()?, imported: self.imported.clone()?, known: self.known.keys().copied().collect(), rebased: self.rebased.iter().copied().collect(), map, options })
    }

    /// A send made: the next is of what changes since.
    pub fn done(&mut self, sent: Sent) {
        if sent.seq != self.request.seq {
            return;
        }
        if sent.stats.is_some() {
            self.sends = sent.n;
            // Told: no sync comes in while a send is made, so these are the ones it named.
            self.rebased.clear();
        }
        self.known.extend(sent.compared.into_iter().map(|c| (c, sent.n)));
        self.last = Some(sent.map);
    }

    /// The steps of the map's history the game asked for since last read:
    /// as many undos when more than zero, redos when less.
    pub fn history_steps(&mut self) -> i64 {
        let file = self.dir().join("history.json");
        let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        if modified == self.back.1 {
            return 0;
        }
        self.back.1 = modified;
        let Some(asked) = read_small(&file).ok().and_then(|b| serde_json::from_slice::<History>(&b).ok()).filter(|h| h.seq == self.request.seq) else { return 0 };
        let steps = asked.back.saturating_sub(self.back.0);
        self.back.0 = asked.back;
        steps.clamp(-MOST_STEPS, MOST_STEPS)
    }

    /// The game started receiving land for Massif, looked for once a
    /// second while no job follows it: its folder, and the flag the job
    /// clears once over.
    pub fn incoming(&mut self) -> Option<(PathBuf, std::sync::Arc<std::sync::atomic::AtomicBool>)> {
        use std::sync::atomic::Ordering::Relaxed;
        if self.following.load(Relaxed) || self.incoming_checked.elapsed() < Duration::from_secs(1) {
            return None;
        }
        self.incoming_checked = Instant::now();
        receiving(self.dir())?;
        self.following.store(true, Relaxed);
        Some((self.dir().to_owned(), self.following.clone()))
    }

    fn dir(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    /// How long until where Massif looks may go to the game again; `None`:
    /// now.
    pub fn view_wait(&self) -> Option<Duration> {
        let since = self.shown?.1.elapsed();
        (since < VIEW_EVERY).then(|| VIEW_EVERY - since)
    }

    /// Asks the game to send its player to the column at `x`, `z`
    /// (`teleport.json`, which the game takes and removes).
    pub fn teleport(&self, x: i32, z: i32) {
        // shortcut: a failed write (the game's folder gone) is not said; the menu item would simply do nothing.
        let _ = massif_core::atomic::write(&self.dir().join("teleport.json"), format!(r#"{{"x": {x}, "z": {z}}}"#).as_bytes(), false);
    }

    /// Tells the game where Massif looks, in `view.json`, when it moved or
    /// to say Massif is still there; how long until it is to be told again.
    pub fn show(&mut self, pov: Pov) -> Duration {
        if let Some((p, at)) = self.shown
            && p == pov
            && at.elapsed() < VIEW_ALIVE
        {
            return VIEW_ALIVE - at.elapsed();
        }
        // shortcut: a write that fails (the game's folder gone) is tried again at the next move, unsaid.
        if let Ok(json) = serde_json::to_vec(&pov) {
            let _ = massif_core::atomic::write(&self.dir().join("view.json"), &json, false);
        }
        self.shown = Some((pov, Instant::now()));
        VIEW_ALIVE
    }

    /// A new request the game wrote since (G pressed again), looked for
    /// once a second; the same `seq` over a wider area when the game's Whole
    /// world sent only the chunks new or changed into the land already here.
    pub fn poll(&mut self) -> Option<(PathBuf, Request)> {
        if self.checked.elapsed() < Duration::from_secs(1) {
            return None;
        }
        self.checked = Instant::now();
        let modified = std::fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        if modified == self.modified {
            return None;
        }
        self.modified = modified;
        let request = Request::read(&self.file).ok()?;
        (request.seq != self.request.seq || request.area != self.request.area).then(|| (self.file.clone(), request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link's folder of its own for a test, with the land of the request
    /// `seq` and that request.
    fn linked(name: &str, seq: u64, area: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("massif-link-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("request.massiflink");
        ask(&file, seq, "overworld", area);
        (dir, file)
    }

    fn ask(file: &Path, seq: u64, dimension: &str, area: &str) {
        let world = file.with_file_name(format!("world-{seq}"));
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(file, serde_json::to_vec(&serde_json::json!({"seq": seq, "world": world, "dimension": dimension, "area": serde_json::from_str::<serde_json::Value>(area).unwrap(), "version": "26.3"})).unwrap()).unwrap();
    }

    #[test]
    fn a_request_reads_and_a_new_one_is_seen() {
        let (dir, file) = linked("test", 1, "[-16, -16, 15, 15]");
        let write = |seq: u64| ask(&file, seq, "the_nether", "[-16, -16, 15, 15]");
        write(1);
        assert!(is_request(&file));
        let request = Request::read(&file).unwrap();
        assert_eq!((request.seq, request.kind(), request.area), (1, DimensionKind::Nether, [-16, -16, 15, 15]));
        // Sends a Massif made before on the same request: the next goes on
        // after them.
        std::fs::create_dir_all(dir.join("sent-1-4")).unwrap();
        std::fs::create_dir_all(dir.join("sent-12-9")).unwrap();
        let mut link = Link::new(file.clone(), request);
        assert_eq!(link.sends, 4);
        // Written again by the game: seen once a second has gone by.
        write(2);
        link.checked -= Duration::from_secs(2);
        link.modified = None;
        assert_eq!(link.poll().map(|(_, r)| r.seq), Some(2));
        // Nothing new: nothing seen.
        link.checked -= Duration::from_secs(2);
        assert_eq!(link.poll(), None);
        // Where Massif looks: written, then not again until it moves and a
        // tenth of a second has gone by.
        let pov = Pov { eye: [-800.5, 300.0, -400.5], target: [-790.5, 70.0, -380.5], area: Some([-1000.0, -600.0, -600.0, -200.0]), center: None, every: 0, limit: 200 };
        assert_eq!(link.view_wait(), None);
        assert_eq!(link.show(pov), VIEW_ALIVE);
        let seen: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("view.json")).unwrap()).unwrap();
        assert_eq!((seen["eye"][1].as_f64(), seen["area"][3].as_f64()), (Some(300.0), Some(-200.0)));
        assert!(link.view_wait().is_some());
        assert!(link.show(pov) < VIEW_ALIVE);
        // The game's Undo and Redo: the steps asked since last read, once.
        let history = |seq: u64, back: i64| std::fs::write(dir.join("history.json"), format!(r#"{{"seq": {seq}, "back": {back}}}"#)).unwrap();
        history(1, 2);
        assert_eq!(link.history_steps(), 2);
        assert_eq!(link.history_steps(), 0);
        history(1, 1);
        link.back.1 = None;
        assert_eq!(link.history_steps(), -1);
        // Another request's, or asked before Massif opened on it again:
        // nothing to do.
        history(7, 5);
        link.back.1 = None;
        assert_eq!(link.history_steps(), 0);
        history(1, 3);
        assert_eq!(Link::new(file.clone(), link.request.clone()).history_steps(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The land the game receives is seen once, followed, and cancelled
    /// with `cancel.json` naming its request.
    #[test]
    fn the_land_coming_in_is_followed_and_cancelled() {
        let (dir, file) = linked("progress", 3, "[0, 0, 31, 31]");
        let mut link = Link::new(file.clone(), Request::read(&file).unwrap());
        link.incoming_checked -= Duration::from_secs(2);
        assert!(link.incoming().is_none(), "nothing coming");
        std::fs::write(dir.join("progress.json"), r#"{"seq": 5, "sent": 64, "total": 1089}"#).unwrap();
        link.incoming_checked -= Duration::from_secs(2);
        let (at, following) = link.incoming().unwrap();
        link.incoming_checked -= Duration::from_secs(2);
        assert!(link.incoming().is_none(), "followed once");
        let progress = Progress::default();
        progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(follow_receiving(&at, &progress));
        assert_eq!(progress.done.load(std::sync::atomic::Ordering::Relaxed), 64);
        assert_eq!(std::fs::read_to_string(dir.join("cancel.json")).unwrap(), r#"{"seq": 5}"#);
        following.store(false, std::sync::atomic::Ordering::Relaxed);
        // All in: the game removed the file, nothing to follow.
        std::fs::remove_file(dir.join("progress.json")).unwrap();
        assert!(!follow_receiving(&at, &Progress::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A send writes the tiles changed since the last and their neighbours,
    /// names the chunks to compare, and the land as imported of those the
    /// game meets for the first time only.
    #[test]
    fn a_send_writes_what_changed_and_the_land_as_imported_once() {
        use massif_core::generate::{GenParams, generate};
        let (dir, file) = linked("send", 3, "[0, 0, 31, 31]");
        let mut link = Link::new(file.clone(), Request::read(&file).unwrap());
        let mut map = generate(&GenParams { tiles_x: 4, tiles_z: 4, seed: 5, ..GenParams::default() });
        let options = link.request.export_options(&map, ExportOptions { settle_water: false, ..ExportOptions::default() }).unwrap();
        let read = |p: &Path| serde_json::from_slice::<serde_json::Value>(&std::fs::read(p).unwrap()).unwrap();
        let cold = map.snapshot();
        assert!(link.send(cold.clone(), options.clone()).is_none(), "nothing imported yet");
        link.imported(cold.clone());
        // Nothing changed: nothing written, nothing told.
        let sent = link.send(cold, options.clone()).unwrap().run(&Progress::default()).unwrap();
        assert!(sent.stats.is_none());
        link.done(sent);
        assert_eq!(link.sends, 0);
        assert!(!dir.join("sent.json").exists());
        // A tile raised: it and its neighbours written; its chunks and those
        // around compared, with the land as imported of all of them.
        let corner = map.dims[0].ground().positions().min_by_key(|p| (p.z, p.x)).unwrap();
        let pos = corner.offset(1, 1);
        let raise = |map: &mut World, h: f32| {
            let tile = map.dims[0].ground_mut().tile_mut(pos).unwrap();
            (0..massif_core::TILE_AREA).for_each(|i| tile.top.set(i, h));
        };
        raise(&mut map, 90.0);
        let sent = link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap();
        assert_eq!(sent.stats.as_ref().map(|s| s.tiles.len()), Some(9));
        link.done(sent);
        assert_eq!(link.sends, 1);
        let told = read(&dir.join("sent.json"));
        assert_eq!(told, read(&dir.join("sent-3-1/send.json")));
        let m = (massif_anvil::chunk::object_reach(&map.registry).max(1) + 15) / 16;
        let (x, z) = (pos.x * TILE_CHUNKS, pos.z * TILE_CHUNKS);
        assert_eq!(told["chunks"], serde_json::json!([[x - m, z - m, x + 7 + m, z + 7 + m]]));
        assert_eq!(told["base"].as_str().map(PathBuf::from), Some(dir.join("base-3-1")));
        // The same tile again: the game knows its land already.
        raise(&mut map, 91.0);
        link.done(link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap());
        let told = read(&dir.join("sent.json"));
        assert_eq!(told["n"], 2);
        assert!(told["base"].is_null());
        assert_eq!(told["rebased"], serde_json::json!([]));
        // A chunk of it synced from the game: compared again from the land as taken in, which the next send names.
        assert_eq!(link.sent_to((x, z)), 2);
        link.synced(map.snapshot(), &[(x, z)]);
        assert_eq!(link.sent_to((x, z)), 0, "what the game writes of it from then on is newer than the map");
        raise(&mut map, 92.0);
        link.done(link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap());
        let told = read(&dir.join("sent.json"));
        assert_eq!((told["n"].as_u64(), &told["rebased"]), (Some(3), &serde_json::json!([[x, z]])));
        assert!(!told["base"].is_null(), "the chunk synced compared with the land as taken in");
        raise(&mut map, 93.0);
        link.done(link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap());
        assert_eq!(read(&dir.join("sent.json"))["rebased"], serde_json::json!([]), "named once");
        // The map's settings changed: all of it sent, compared in full.
        map.meta.sea_level += 1;
        link.done(link.send(map.snapshot(), options).unwrap().run(&Progress::default()).unwrap());
        let told = read(&dir.join("sent.json"));
        assert!(told["chunks"].is_null());
        assert!(!told["base"].is_null(), "the tiles not compared yet");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the game writes is read as a stranger's: a request that names a
    /// world elsewhere, an area no world has or a dimension Massif has not,
    /// or that never ends, is refused.
    #[test]
    fn a_request_names_nothing_but_the_land_beside_it() {
        let (dir, file) = linked("strange", 4, "[0, 0, 7, 7]");
        assert!(Request::read(&file).is_ok());
        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let said = |world: &Path, dimension: &str, area: [i32; 4]| {
            std::fs::write(&file, serde_json::to_vec(&serde_json::json!({"seq": 4, "world": world, "dimension": dimension, "area": area, "version": "26.3"})).unwrap()).unwrap();
            Request::read(&file)
        };
        let own = dir.join("world-4");
        assert!(said(&own, "overworld", [0, 0, 7, 7]).is_ok());
        assert!(said(&elsewhere, "overworld", [0, 0, 7, 7]).is_err());
        assert!(said(&own.join("../elsewhere"), "overworld", [0, 0, 7, 7]).is_err());
        assert!(said(&own, "overworld", [8, 0, 7, 7]).is_err());
        assert!(said(&own, "overworld", [0, 0, i32::MAX, 7]).is_err());
        assert!(said(&own, "overworld", [i32::MIN, 0, 7, 7]).is_err());
        assert!(said(&own, "aether", [0, 0, 7, 7]).is_err());
        std::fs::write(&file, vec![b' '; MOST_READ as usize + 1]).unwrap();
        assert!(Request::read(&file).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Looking around, flying, the looks of the Render side, path styles
    /// and the panels' lists are not the land: nothing is sent for them.
    /// What is added to the lists the tiles name sends no more than the
    /// tiles painted with it; a layer changed, all of the map.
    #[test]
    fn what_is_not_the_land_sends_nothing() {
        use massif_core::generate::{GenParams, generate};
        let mut map = generate(&GenParams { tiles_x: 2, tiles_z: 2, seed: 5, ..GenParams::default() });
        let was = map.snapshot();
        let none = Some(BTreeSet::new());
        map.meta.cameras.insert("3d".into(), massif_core::world::SavedCamera { target: [1.0, 2.0, 3.0], yaw: 0.0, pitch: 0.0, distance: 9.0, lens: None });
        assert_eq!(changed(&was, &map.snapshot(), 0), none, "a camera moved");
        map.meta.fly.insert("render".into(), Default::default());
        (map.meta.render_traced, map.meta.animation) = (true, Some(Default::default()));
        map.meta.path_styles.push(massif_core::path::Style::default());
        map.meta.terrain_graph = Some(serde_json::json!({"nodes": []}));
        map.meta.name = "Another".into();
        map.registry.terrain_order = vec![1, 0];
        map.registry.palettes.push("Mine".into());
        // The game's blocks read: their real colours.
        map.registry.blocks[1].color = [1, 2, 3];
        map.registry.terrains[0].color = [1, 2, 3];
        map.registry.biomes[1].grass = Some([1, 2, 3]);
        map.registry.covers[1].hidden = true;
        assert_eq!(changed(&was, &map.snapshot(), 0), none, "nothing of the land");
        // A terrain added, and painted on one tile.
        let mut def = map.registry.terrains[0].clone();
        def.name = "Mine".into();
        map.registry.terrains.push(def);
        let mine = massif_core::registry::TerrainId(map.registry.terrains.len() as u16 - 1);
        assert_eq!(changed(&was, &map.snapshot(), 0), none, "painted nowhere yet");
        let pos = map.dims[0].ground().positions().next().unwrap();
        map.dims[0].ground_mut().tile_mut(pos).unwrap().terrain.set(9, mine.0);
        assert_eq!(changed(&was, &map.snapshot(), 0), Some(BTreeSet::from([pos])));
        assert_eq!(changed(&map.snapshot(), &was, 0), Some(BTreeSet::from([pos])), "undone");
        // What the tiles name changed: all of the map.
        map.registry.terrains[0].strata.reverse();
        let more = map.registry.terrains[1].strata[0].clone();
        map.registry.terrains[0].strata.push(more);
        assert_eq!(changed(&was, &map.snapshot(), 0), None);
        let mut map = was.clone();
        map.meta.cover_steep = !map.meta.cover_steep;
        assert_eq!(changed(&was, &map.snapshot(), 0), None);
    }

    /// A structure placed sends the tiles under it, and those only; taken
    /// away from among others, the same, though the others move up the list.
    #[test]
    fn a_structure_sends_the_tiles_under_it() {
        use massif_core::generate::{GenParams, generate};
        use massif_core::structures::Structure;
        let map = generate(&GenParams { tiles_x: 4, tiles_z: 4, seed: 5, ..GenParams::default() });
        let at = |id: u32, x: i32| std::sync::Arc::new(structure(id, [x, 70, 0], [x + 3, 75, 3]));
        fn structure(id: u32, min: [i32; 3], max: [i32; 3]) -> Structure {
            Structure { id, min, max, ..serde_json::from_value(serde_json::json!({"id": 0, "name": "House", "seed": 0, "palette": ["minecraft:stone"], "sections": [], "min": [0, 0, 0], "max": [0, 0, 0]})).unwrap() }
        }
        let with = |all: Vec<std::sync::Arc<Structure>>| {
            let mut m = map.clone();
            m.dims[0].structures = all;
            m
        };
        let (a, b, c) = (at(1, -200), at(2, 0), at(3, 126));
        assert_eq!(changed(&with(vec![]), &with(vec![b.clone()]), 0), Some(BTreeSet::from([TilePos::new(0, 0)])));
        assert_eq!(changed(&with(vec![a.clone(), b.clone(), c.clone()]), &with(vec![b.clone(), c.clone()]), 0), Some(BTreeSet::from([TilePos::new(-2, 0)])));
        assert_eq!(changed(&with(vec![a.clone(), c.clone()]), &with(vec![a, b, c]), 0), Some(BTreeSet::from([TilePos::new(0, 0)])));
    }

    /// A world's blocks, by chunk and section, each its number in `names`.
    type Land = HashMap<(i32, i32), HashMap<i32, Vec<u32>>>;

    fn land(world: &Path, names: &mut Vec<String>) -> Land {
        use massif_legacy::minecraft::{chunk, region};
        let mut out = Land::new();
        for r in region::region_files(&world.join("dimensions/minecraft/overworld/region")) {
            let file = region::Region::open(&r).unwrap();
            for i in 0..1024 {
                let Some(nbt) = file.chunk(i % 32, i / 32).unwrap() else { continue };
                let c = chunk::decode(&nbt, &|_, _| None, &|_| String::new()).map_err(|_| "a chunk").unwrap();
                let ids: Vec<u32> = c.states.iter().map(|s| {
                    names.iter().position(|n| n == s).unwrap_or_else(|| {
                        names.push(s.clone());
                        names.len() - 1
                    }) as u32
                }).collect();
                let sections = c.sections.iter().map(|(sy, b)| (*sy, (0..4096).map(|i| ids[b.get(i) as usize]).collect())).collect();
                out.insert((r.x * 32 + (i % 32) as i32, r.z * 32 + (i / 32) as i32), sections);
            }
        }
        out
    }

    /// The blocks of a section, air where the chunk has none.
    fn section(land: &Land, c: (i32, i32), sy: i32) -> Vec<u32> {
        land.get(&c).and_then(|s| s.get(&sy)).cloned().unwrap_or_else(|| vec![0; 4096])
    }

    /// The whole loop, the game's part played as its mod does (`Diff`): the
    /// land around a player imported; ground raised, a terrain made and
    /// painted, a hollow dug underground, a path built with its bridge and
    /// lamps; each send's blocks written in the world. Each time the world
    /// holds what a whole export of the map changes of it, block for block,
    /// and everything else as it was; all undone, it is as it was.
    #[test]
    fn what_is_made_goes_to_the_game_and_undone_comes_back() {
        use massif_core::History;
        use massif_core::generate::{GenParams, Landform, generate};
        use massif_core::path::{self, CurveKind, PathPoint, PathSpec};
        use massif_core::registry::TerrainId;
        let (dir, file) = linked("loop", 5, "[-8, -8, 7, 7]");
        let request = Request::read(&file).unwrap();
        let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 3, ..GenParams::default() });
        let grass = world.registry.cover_by_name("Grass").unwrap();
        let oaks = massif_core::treepack::TreeKind::BigOak.install(&mut world.registry);
        for p in world.dims[0].ground().positions().collect::<Vec<_>>() {
            let t = world.dims[0].ground_mut().tile_mut(p).unwrap();
            for i in 0..massif_core::TILE_AREA {
                t.cover.set(i, grass);
                t.objects.set(i, if i % 5 == 0 { oaks } else { 0 });
            }
        }
        let target = Target::release("26.3").unwrap();
        massif_anvil::export(&world.snapshot(), &request.world, &ExportOptions { target, overwrite: true, ..ExportOptions::default() }, &Progress::default()).unwrap();
        let scanned = massif_legacy::minecraft::scan(std::slice::from_ref(&request.world)).unwrap();
        let (mut map, _) = massif_legacy::minecraft::import(&scanned, &request.import_options(&scanned), None).unwrap();
        let options = request.export_options(&map, ExportOptions { settle_water: false, ..ExportOptions::default() }).unwrap();
        let mut names = vec!["minecraft:air".to_owned()];
        let was = land(&request.world, &mut names);
        assert_eq!(was.len(), 256, "the chunks of the land");
        let whole = |map: &World, name: &str, names: &mut Vec<String>| {
            let to = dir.join(name);
            massif_anvil::export(map, &to, &options, &Progress::default()).unwrap();
            land(&to, names)
        };
        let imported = whole(&map.snapshot(), "whole-0", &mut names);
        let mut link = Link::new(file.clone(), request);
        link.imported(map.snapshot());
        let (mut game, mut known) = (was.clone(), Land::new());
        // Where the world did not hold what Massif had there: what each had
        // (the mod's `Back`).
        type Place = ((i32, i32), i32, usize);
        let mut backs: HashMap<Place, (u32, u32)> = HashMap::new();
        // The map now sent, and its blocks that differ written in the game.
        let mut play = |map: &mut World, names: &mut Vec<String>, game: &mut Land| -> (usize, usize) {
            let sent = link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap();
            let tiles = sent.stats.as_ref().map_or(0, |s| s.tiles.len());
            link.done(sent);
            let told: serde_json::Value = serde_json::from_slice(&std::fs::read(link.dir().join("sent.json")).unwrap()).unwrap();
            let base = told["base"].as_str().map(|b| land(Path::new(b), names)).unwrap_or_default();
            let now = land(Path::new(told["sent"].as_str().unwrap()), names);
            let boxes: Option<Vec<[i32; 4]>> = serde_json::from_value(told["chunks"].clone()).unwrap();
            let mut blocks = 0;
            for (c, sections) in now {
                if boxes.as_ref().is_some_and(|b| !b.iter().any(|&[x0, z0, x1, z1]| (x0..=x1).contains(&c.0) && (z0..=z1).contains(&c.1))) {
                    continue;
                }
                let Some(before) = known.get(&c).or_else(|| base.get(&c)).cloned() else { continue };
                let known_as = Land::from([(c, before)]);
                let sent = Land::from([(c, sections)]);
                for sy in -4..20 {
                    let (a, b) = (section(&known_as, c, sy), section(&sent, c, sy));
                    if a != b {
                        let world = game.get_mut(&c).unwrap().entry(sy).or_insert_with(|| vec![0; 4096]);
                        (0..4096).filter(|&i| a[i] != b[i]).for_each(|i| {
                            let place = (c, sy, i);
                            match backs.get(&place) {
                                Some(&(told, held)) if told == b[i] => {
                                    world[i] = held;
                                    backs.remove(&place);
                                }
                                back => {
                                    if back.is_none() && world[i] != a[i] {
                                        backs.insert(place, (a[i], world[i]));
                                    }
                                    world[i] = b[i];
                                }
                            }
                            blocks += 1;
                        });
                    }
                }
                known.extend(sent);
            }
            (tiles, blocks)
        };
        let mut history = History::default();
        let mut check = |what: &str, map: &mut World, names: &mut Vec<String>, game: &mut Land| {
            let (tiles, blocks) = play(map, names, game);
            let now = whole(&map.snapshot(), &format!("whole-{what}"), names);
            let mut wrong = Vec::new();
            for &c in was.keys() {
                for sy in -4..20 {
                    let (w, i, n, g) = (section(&was, c, sy), section(&imported, c, sy), section(&now, c, sy), section(game, c, sy));
                    (0..4096).for_each(|k| {
                        let should = if n[k] == i[k] { w[k] } else { n[k] };
                        if g[k] != should {
                            wrong.push((c, sy, k, names[g[k] as usize].clone(), names[should as usize].clone()));
                        }
                    });
                }
            }
            eprintln!("{what}: {tiles} tiles sent, {blocks} blocks");
            assert!(blocks > 0, "{what}: nothing came");
            assert!(wrong.is_empty(), "{what}: {} blocks are not as exported whole: {:?}", wrong.len(), &wrong[..wrong.len().min(8)]);
        };

        // Ground raised round a corner of four tiles.
        history.begin("Raise", 0);
        let brush = |radius: f32| massif_core::brush::Brush { radius, profile: massif_core::brush::Profile::Constant, ..Default::default() };
        massif_core::ops::raise(&mut history.edit(&mut map, 0), &brush(20.0), 0.0, 0.0, 9.0, massif_core::ops::Surface::Top);
        history.commit();
        check("raised", &mut map, &mut names, &mut game);

        // A terrain made, and painted.
        history.begin("Paint", 0);
        let mut registry = map.registry.clone();
        let mut def = registry.terrains.iter().find(|t| !t.strata.is_empty()).unwrap().clone();
        def.name = "Mine".into();
        registry.terrains.push(def);
        let gold = registry.blocks.len() as u16;
        registry.blocks.push(massif_core::registry::BlockDef { state: "minecraft:gold_block".into(), ..registry.blocks[1].clone() });
        let mine = TerrainId(registry.terrains.len() as u16 - 1);
        registry.terrains[mine.0 as usize].strata[0].blocks = vec![(massif_core::registry::BlockId(gold), 1)];
        history.set_settings(&mut map, None, Some(registry));
        massif_core::ops::paint_terrain(&mut history.edit(&mut map, 0), &brush(15.0), -60.0, -60.0, mine, 1);
        massif_core::ops::paint_sculpted(&mut history.edit(&mut map, 0), &brush(15.0), -60.0, -60.0, |_, _| Some(mine));
        history.commit();
        check("painted", &mut map, &mut names, &mut game);
        assert!(game.values().flat_map(|s| s.values()).any(|s| s.iter().any(|&b| names[b as usize] == "minecraft:gold_block")), "the gold is in the game");

        // A path across the land.
        let exists = |b: &str| Target::release("26.3").unwrap().has_block(b.trim_start_matches("minecraft:"));
        let st = path::style("town").unwrap();
        let spec = PathSpec { style: st.resolved(&exists), width: st.width, curve: CurveKind::Smooth, edges: st.edges, decoration: 1.0, lamps: 14, bridges: true, avoid_trees: true, banks: 5.0, grade: 0.4, seed: 5, works: Default::default() };
        let points = [(-90.0, 45.0), (0.0, 60.0), (90.0, 35.0)].map(PathPoint::new);
        let plan = path::plan_path(&map, 0, &points, &spec);
        history.begin("Path", 0);
        path::build_path(&mut history, &mut map, 0, &plan, &spec, &exists, &|_| {});
        history.commit();
        assert!(!map.dims[0].structures.is_empty());
        check("path", &mut map, &mut names, &mut game);

        // A hollow dug under the ground.
        history.begin("Dig", 0);
        massif_core::voxel::sculpt(&mut history.edit(&mut map, 0), &brush(7.0), [40.0, 20.0, -60.0], 1.0, massif_core::voxel::SculptMode::Remove);
        history.commit();
        check("dug", &mut map, &mut names, &mut game);

        // All undone, sent once: the land as it was.
        while history.undo(&mut map).is_some() {}
        play(&mut map, &mut names, &mut game);
        let mut left = 0;
        for &c in was.keys() {
            (-4..20).for_each(|sy| left += section(&was, c, sy).iter().zip(&section(&game, c, sy)).filter(|(a, b)| a != b).count());
        }
        assert_eq!(left, 0, "blocks undone left as they were made");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
