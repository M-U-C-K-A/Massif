//! Saving over a map by writing only what changed.
//!
//! The container points at every tile and section by its place in the file,
//! so a file saved over needs only its new tiles, the sections that differ
//! and a directory: the header, written last, then points at the new
//! directory. What the old header points at is never written over before
//! that; what no header points at any more is room for the next saves.
//! Nothing of the format changes: any version reads the file.
//!
//! What the file holds is read from the file itself, not remembered: it is
//! known after a map is opened, and right whatever wrote it last. A tile is
//! kept only when the file has its very bytes, read and compared. One is not
//! read: a tile not touched since the file was last written or opened (its
//! allocation is the one [`Held`] keeps from then), for which the length and
//! CRC32C of the file's tile at its place are enough. One save in ten, and
//! every backup, reads all it keeps and checks it: a file the disk damaged
//! is written whole again from memory, not kept damaged for ever.
//!
//! Two ways, by what the disk can do:
//!
//! - **A clone** (APFS, Btrfs, XFS…): the file is cloned beside itself, which
//!   copies nothing, the clone is completed, synced, and renamed over the
//!   file, as a whole save does.
//! - **In place** (NTFS, ext4… on a disk that stays in the machine): what is new goes to room the file
//!   has inside it, and is synced; then the header, 64 bytes at its start,
//!   within one sector of the disk, is replaced, and synced. The file's
//!   length never changes, which readers check: stopped anywhere, by a
//!   crash, a full disk or a drive pulled out, the file is the map as it was
//!   or as it is now. New bytes never share a block of 4 KiB with bytes in
//!   use. A file without enough room is written whole once, as before (to a
//!   temporary file renamed over it), with spare room at its end: a
//!   sixteenth of its size.
//!
//! A stick, a card, a disk on USB or another machine's is written whole, as
//! before: pulled out while the header is written, one could leave neither
//! the old one nor the new, and there is no second header.
//!
//! A small map is always written whole: it is quick, and its file has no
//! room to spare.

use super::*;
use massif_core::thumbnail;
use std::fs::File;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Files under this many bytes are written whole.
pub const WHOLE_BELOW: u64 = 32 << 20;
/// What a write in place never shares with bytes in use.
const BLOCK: u64 = 4096;

/// How to save, besides the map and where.
#[derive(Debug, Clone, Copy, Default)]
pub struct How<'a> {
    /// What files held when they were last written or opened: over one of
    /// them, the tiles not touched since are not read back to compare them.
    pub held: &'a [&'a Held],
    /// A file that holds much of the map already (the map's own, for a
    /// backup or a Save As): cloned when `path` has nothing to start from,
    /// if the disk can.
    pub like: Option<&'a Path>,
    /// More saves will follow over the same file: written whole, a large map
    /// is given its spare room at once.
    pub again: bool,
    /// Set to give up: the save ends with [`FormatError::Cancelled`], the
    /// file as it was.
    pub cancel: Option<&'a AtomicBool>,
    /// Read all that is kept of the file and check it against its
    /// checksums, as one save in ten does.
    pub check: bool,
    /// Write it all, whatever is there.
    pub whole: bool,
}

impl How<'_> {
    fn check(&self) -> Result<()> {
        match self.cancel {
            Some(c) if c.load(Ordering::Relaxed) => Err(FormatError::Cancelled),
            _ => Ok(()),
        }
    }
}

/// The tiles a file held when it was written or opened last. They are kept
/// in memory, so a tile of the same allocation now is that one, untouched.
/// To forget as soon as a save over the file starts, until it succeeds.
#[derive(Debug)]
pub struct Held {
    path: std::path::PathBuf,
    levels: HashMap<(usize, u32), HashMap<TilePos, Blob>>,
}

impl Held {
    /// `world`, as just read from `path` or saved there; `None` when it has
    /// tiles not encoded, which no file holds.
    pub fn of(path: &Path, world: &World) -> Option<Held> {
        let levels = world.dims.iter().enumerate().flat_map(|(d, dim)| dim.levels.iter().map(move |l| Some(((d, l.id.0), l.blobs()?.into_iter().collect()))));
        Some(Held { path: path.to_owned(), levels: levels.collect::<Option<_>>()? })
    }

    fn untouched(&self, dim: usize, level: u32, pos: TilePos, blob: &Blob) -> bool {
        self.levels.get(&(dim, level)).and_then(|tiles| tiles.get(&pos)).is_some_and(|b| std::sync::Arc::ptr_eq(b, blob))
    }
}

/// [`save`], with more said about how.
pub fn save_how(world: &World, path: &Path, how: How) -> Result<Stats> {
    save_from(world, path, how, WHOLE_BELOW)
}

/// [`save_how`], over files of `least` bytes and more.
fn save_from(world: &World, path: &Path, mut how: How, least: u64) -> Result<Stats> {
    let since = files().get(path).map_or(0, |f| f.since);
    how.check |= since + 1 >= CHECK_EVERY;
    let stats = save_over(world, path, how, least)?;
    // Written whole, there was nothing kept to check.
    let checked = how.check || stats.written >= stats.file_len;
    files().insert(path.to_owned(), Known { since: if checked { 0 } else { since + 1 }, broken: false });
    Ok(stats)
}

/// Every so many saves over a file, what is kept of it is checked.
const CHECK_EVERY: u32 = 10;

/// What this run of the program knows of a file it saved.
#[derive(Clone, Copy, Default)]
struct Known {
    /// Saves over it since what it keeps was checked.
    since: u32,
    /// A write in place failed: what the system says is in the file may not
    /// be on the disk, and the next save writes it all.
    broken: bool,
}

fn files() -> std::sync::MutexGuard<'static, HashMap<std::path::PathBuf, Known>> {
    static FILES: std::sync::LazyLock<Mutex<HashMap<std::path::PathBuf, Known>>> = std::sync::LazyLock::new(Mutex::default);
    FILES.lock().unwrap_or_else(|e| e.into_inner())
}

fn save_over(world: &World, path: &Path, how: How, least: u64) -> Result<Stats> {
    let mut spare = 0;
    for like in [Some(path), how.like].into_iter().flatten().filter(|_| !how.whole) {
        match over(world, path, like, how, least)? {
            Done::Saved(stats) => return Ok(stats),
            Done::NoRoom(room) => {
                spare = room;
                break;
            }
            Done::Whole => {}
        }
    }
    if spare == 0 && how.again && in_place(path) {
        let len: usize = world.dims.iter().flat_map(|d| &d.levels).map(|l| l.stats().cold_bytes).sum();
        spare = if len as u64 >= least { spare_for(len as u64) } else { 0 };
    }
    whole(world, path, spare, how)
}

/// The spare room of a file `len` bytes long.
fn spare_for(len: u64) -> u64 {
    (len / 16).clamp(16 << 20, 256 << 20).next_multiple_of(BLOCK)
}

/// Write all of `world` to a temporary file renamed over `path`.
fn whole(world: &World, path: &Path, spare: u64, how: How) -> Result<Stats> {
    struct Watched<'a, 'b> {
        out: &'a mut dyn Write,
        how: How<'b>,
    }
    impl Write for Watched<'_, '_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.how.check().map_err(io::Error::other)?;
            self.out.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.out.flush()
        }
    }
    let written = massif_core::atomic::write_with(path, true, |out| match write_with_room(world, Watched { out, how }, spare) {
        Ok(s) => Ok(s),
        Err(FormatError::Io(e)) => Err(e),
        Err(other) => Err(io::Error::other(other)),
    });
    written.map_err(|e| match e.get_ref().is_some_and(|inner| inner.is::<FormatError>()) {
        true => *e.into_inner().expect("checked").downcast::<FormatError>().expect("checked"),
        false => FormatError::Io(e),
    })
}

/// The map's picture, from the tiles changed since the last one drawn.
pub(super) fn picture(world: &World, prints: HashMap<TilePos, u64>) -> Option<Vec<u8>> {
    static LAST: Mutex<Option<thumbnail::Kept>> = Mutex::new(None);
    // A copy, small: a backup under way neither holds up the save that comes
    // beside it nor leaves it the whole map to draw.
    let mut kept = LAST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let jpeg = thumbnail::jpeg_since(world, prints, &mut kept);
    if kept.is_some() {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = kept;
    }
    jpeg
}

// ---------------------------------------------------------------- room --

/// The parts of a file nothing uses, taken from for what is new.
#[derive(Debug, Clone)]
pub(super) struct Room {
    /// Start and end of each part, in order.
    free: Vec<(u64, u64)>,
    /// What is taken starts at a multiple of this and fills a whole number.
    block: u64,
    /// Something did not fit.
    full: bool,
    /// The end of what was taken last in the file.
    end: u64,
}

impl Room {
    /// All that comes after `start`, one thing right after the other.
    pub(super) fn whole(start: u64) -> Room {
        Room { free: vec![(start, u64::MAX)], block: 1, full: false, end: start }
    }

    /// The parts between `used` (in any order), up to `limit` at blocks'
    /// edges, or, without one, past the end of the file too. `None` when
    /// two of them overlap: not a file to trust.
    fn between(mut used: Vec<(u64, u64)>, limit: Option<u64>) -> Option<Room> {
        used.sort_unstable();
        let block = if limit.is_some() { BLOCK } else { 1 };
        let mut free = Vec::new();
        let mut at = 0;
        for (start, len) in used {
            if start < at {
                return None;
            }
            free.push((at, start));
            at = start.checked_add(len)?;
        }
        free.push((at, limit.unwrap_or(u64::MAX)));
        // The header's own block is never shared.
        let free = free.into_iter().map(|(a, b)| (a.max(HEADER_LEN as u64).next_multiple_of(block), b / block * block)).filter(|(a, b)| a < b).collect();
        Some(Room { free, block, full: false, end: 0 })
    }

    /// A place for `len` bytes: the first part that holds them. Without
    /// one, [`Room::full`] is set and the place means nothing.
    pub(super) fn take(&mut self, len: u64) -> u64 {
        let need = len.next_multiple_of(self.block);
        let Some(k) = self.free.iter().position(|(a, b)| b - a >= need) else {
            self.full = true;
            return 0;
        };
        let at = self.free[k].0;
        self.free[k].0 += need;
        if self.free[k].0 == self.free[k].1 {
            self.free.remove(k);
        }
        self.end = self.end.max(at + need);
        at
    }
}

// ------------------------------------------------------ the file as it is --

/// A section of the file saved over.
#[derive(Debug, Clone)]
pub(super) struct OldSection {
    pub(super) kind: [u8; 4],
    pub(super) id: u32,
    pub(super) flags: u32,
    pub(super) offset: u64,
    pub(super) len: u64,
    pub(super) crc: u32,
}

/// A save point the file saved over holds.
pub(super) struct OldPoint {
    pub(super) dimensions: Vec<DimDoc>,
    pub(super) sections: Vec<OldSection>,
    /// Its tiles, by level: their frames' offsets and lengths.
    pub(super) tiles: Vec<Vec<(TilePos, u64, u32)>>,
}

/// Where a tile lies, its length and its CRC32C.
type Placed = (u64, u32, u32);

/// What the file saved over holds.
pub(super) struct Old<'a> {
    src: FileSource,
    held: Option<&'a Held>,
    sections: Vec<OldSection>,
    /// The map's tiles, by dimension and level.
    levels: HashMap<(usize, u32), HashMap<TilePos, Placed>>,
    /// Every frame, by CRC32C and length.
    frames: HashMap<(u32, u32), Vec<u64>>,
    points: HashMap<Id, OldPoint>,
    /// The parts of the file in use: their offsets and lengths.
    used: Vec<(u64, u64)>,
}

impl<'a> Old<'a> {
    fn read(file: File, held: Option<&'a Held>) -> Result<Old<'a>> {
        let src = FileSource { len: file.metadata()?.len(), file };
        let header = src.bytes(0, HEADER_LEN as u64, "the header")?.into_owned();
        let sections: Vec<OldSection> = {
            let Container { flags, directory, .. } = container(&src)?;
            if flags & FLAG_PATCH != 0 {
                return Err(FormatError::IsPatch);
            }
            let entries = directory.as_chunks::<SECTION_LEN>().0;
            entries.iter().map(|e| OldSection { kind: e[..4].try_into().unwrap(), id: u32_at(e, 4), flags: u32_at(e, 28), offset: u64_at(e, 8), len: u64_at(e, 16), crc: u32_at(e, 24) }).collect()
        };
        let mut used = vec![(0, HEADER_LEN as u64), (u64_at(&header, 0x10), u32_at(&header, 0x18) as u64)];
        // Two sections of one identifier: which one a point means is not
        // known.
        let mut ids = HashSet::new();
        for s in &sections {
            if !ids.insert(s.id) || s.offset.checked_add(s.len).is_none_or(|end| end > src.len) {
                return corrupt("the sections cannot be told apart");
            }
            used.push((s.offset, s.len));
        }
        let payload = |s: &OldSection| -> Result<Vec<u8>> {
            let raw = src.bytes(s.offset, s.len, "a section")?;
            if crc32c::crc32c(&raw) != s.crc {
                return corrupt("a section fails its checksum");
            }
            if s.flags & FLAG_ZSTD != 0 { Ok(codec::zstd_decompress_section(&raw)?) } else { Ok(raw.into_owned()) }
        };
        let of_kind = |kind: [u8; 4]| sections.iter().find(|s| s.kind == kind);
        let Some(meta) = of_kind(KIND_META) else { return corrupt("the metadata section is missing") };
        let meta: MetaDoc = serde_json::from_slice(&payload(meta)?)?;
        let docs: Vec<PointDoc> = match of_kind(KIND_POINTS) {
            Some(s) => serde_json::from_slice(&payload(s)?)?,
            None => Vec::new(),
        };
        let indices: HashMap<u32, Vec<TileEntry>> = sections
            .par_iter()
            .filter(|s| s.kind == KIND_TILE_INDEX || s.kind == KIND_POINT_INDEX)
            .map(|s| Ok((s.id, tile_entries(&payload(s)?, src.len)?)))
            .collect::<Result<_>>()?;
        let mut frames: HashMap<(u32, u32), Vec<u64>> = HashMap::new();
        let mut seen: HashMap<u64, u32> = HashMap::new();
        for e in indices.values().flatten() {
            match seen.insert(e.offset, e.len) {
                None => {
                    frames.entry((e.crc, e.len)).or_default().push(e.offset);
                    used.push((e.offset, e.len as u64));
                }
                Some(len) if len == e.len => {}
                Some(_) => return corrupt("two tiles lie at one place"),
            }
        }
        let index = |id: u32| indices.get(&id).ok_or_else(|| FormatError::Corrupt(format!("tile index {id} is missing")));
        let mut levels = HashMap::new();
        for (d, dim) in meta.dimensions.iter().enumerate() {
            for level in &dim.levels {
                levels.insert((d, level.id), index(level.index)?.iter().map(|e| (e.pos, (e.offset, e.len, e.crc))).collect());
            }
        }
        let mut points = HashMap::new();
        let mut twice = HashSet::new();
        for doc in docs {
            // A point of before versions had identifiers is written again.
            let Some(id) = doc.id else { continue };
            let mut kept = Vec::new();
            let mut tiles = Vec::new();
            let mut section = |id: u32| match sections.iter().find(|s| s.id == id) {
                Some(s) => {
                    kept.push(s.clone());
                    Ok(())
                }
                None => corrupt(format!("the section {id} of a save point is missing")),
            };
            for dim in &doc.dimensions {
                for level in &dim.levels {
                    section(level.index)?;
                    tiles.push(index(level.index)?.iter().map(|e| (e.pos, e.offset, e.len)).collect());
                }
                for id in [dim.voxels, dim.selection, dim.structures, dim.areas].into_iter().flatten() {
                    section(id)?;
                }
            }
            if points.insert(id, OldPoint { dimensions: doc.dimensions, sections: kept, tiles }).is_some() {
                twice.insert(id);
            }
        }
        points.retain(|id, _| !twice.contains(id));
        Ok(Old { src, held, sections, levels, frames, points, used })
    }

    pub(super) fn next_section(&self) -> u32 {
        self.sections.iter().map(|s| s.id).max().unwrap_or(0).saturating_add(1)
    }

    /// Where the file holds the tile `blob`, of CRC32C `crc`, of the map's
    /// level `level`: at its place, untouched, or its bytes compared.
    pub(super) fn tile(&self, dim: usize, level: u32, pos: TilePos, blob: &Blob, crc: u32) -> Option<u64> {
        if self.held.is_some_and(|h| h.untouched(dim, level, pos, blob))
            && let Some(&(at, l, c)) = self.levels.get(&(dim, level)).and_then(|tiles| tiles.get(&pos))
            && (l as usize, c) == (blob.len(), crc)
        {
            return Some(at);
        }
        self.same_frame(blob, crc)
    }

    /// Where the file holds `frame`, of CRC32C `crc`, its bytes compared.
    pub(super) fn same_frame(&self, frame: &[u8], crc: u32) -> Option<u64> {
        let found = self.frames.get(&(crc, u32::try_from(frame.len()).ok()?))?;
        found.iter().copied().find(|&at| self.src.bytes(at, frame.len() as u64, "a tile").is_ok_and(|b| b[..] == *frame))
    }

    /// The file's section that holds `payload`, its bytes compared.
    pub(super) fn same_section(&self, kind: [u8; 4], flags: u32, payload: &[u8]) -> Option<&OldSection> {
        let mut alike = self.sections.iter().filter(|s| (s.kind, s.flags, s.len) == (kind, flags, payload.len() as u64)).peekable();
        alike.peek()?;
        let crc = crc32c::crc32c(payload);
        alike.find(|s| s.crc == crc && self.src.bytes(s.offset, s.len, "a section").is_ok_and(|b| b[..] == *payload))
    }

    /// The save point `point`, if the file holds it: a version's identifier
    /// is its own, and what it holds never changes. But a part of a map has
    /// the points of the map, cut like it: the tiles are compared too, by
    /// their places and lengths.
    pub(super) fn point(&self, point: &SavePoint) -> Option<&OldPoint> {
        let found = self.points.get(&point.id)?;
        let dims = &point.world.dims;
        let same = found.dimensions.len() == dims.len()
            && found.dimensions.iter().zip(dims).all(|(a, b)| a.kind == b.kind && a.levels.len() == b.levels.len() && a.levels.iter().zip(&b.levels).all(|(x, y)| x.id == y.id.0))
            && found.tiles.iter().zip(dims.iter().flat_map(|d| &d.levels)).all(|(tiles, level)| {
                tiles.len() == level.len() && tiles.par_iter().all(|&(pos, _, len)| level.blob_len(pos) == len as usize)
            });
        same.then_some(found)
    }

    /// Whether the parts of the file `kept` still have their CRC32C.
    fn sound(&self, kept: &[(u64, u64, u32)], how: How) -> Result<bool> {
        let sound = kept.par_iter().all(|&(at, len, crc)| how.check().is_ok() && self.src.bytes(at, len, "what is kept").is_ok_and(|b| crc32c::crc32c(&b) == crc));
        how.check()?;
        Ok(sound)
    }
}

// -------------------------------------------------------------- writing --

enum Done {
    Saved(Stats),
    /// Not enough room: to write whole, with this much to spare.
    NoRoom(u64),
    /// Nothing to start from: to write whole.
    Whole,
}

/// What is written, through a file or, in the tests, a disk that fails.
trait Disk {
    fn write_at(&mut self, at: u64, bytes: &[u8]) -> io::Result<()>;
    fn sync(&mut self) -> io::Result<()>;
}

impl Disk for &File {
    fn write_at(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::FileExt::write_all_at(*self, bytes, at)
        }
        #[cfg(windows)]
        {
            let mut done = 0;
            while done < bytes.len() {
                match std::os::windows::fs::FileExt::seek_write(*self, &bytes[done..], at + done as u64)? {
                    0 => return Err(io::ErrorKind::WriteZero.into()),
                    n => done += n,
                }
            }
            Ok(())
        }
    }
    fn sync(&mut self) -> io::Result<()> {
        #[cfg(test)]
        if rig::sync_fails() {
            return Err(io::Error::other("the disk did not answer"));
        }
        self.sync_all()
    }
}

/// A temporary file, removed unless it was renamed.
struct Temporary(std::path::PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Save `world` to `path` from what the file `like` holds of it.
fn over(world: &World, path: &Path, like: &Path, how: How, least: u64) -> Result<Done> {
    how.check()?;
    if std::fs::metadata(like).map_or(0, |m| m.len()) < least {
        return Ok(Done::Whole);
    }
    let held = how.held.iter().copied().find(|h| h.path == like);
    let tmp = Temporary(massif_core::atomic::temp_path(path));
    if clone_file(like, &tmp.0).is_ok() {
        // The clone is read and written: nothing else has it open.
        let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(&tmp.0) else { return Ok(Done::Whole) };
        let Ok(old) = Old::read(file, held) else { return Ok(Done::Whole) };
        let Some(room) = Room::between(old.used.clone(), None) else { return Ok(Done::Whole) };
        let Some(plan) = plan(world, &old, room)? else { return Ok(Done::Whole) };
        // Too much of the file is of no use any more: written whole, small
        // again.
        if plan.file_len - plan.live > (plan.live / 4).max(64 << 20) {
            return Ok(Done::Whole);
        }
        if (how.check || like != path) && !old.sound(&plan.kept, how)? {
            return Ok(Done::Whole);
        }
        let stats = commit(&mut &old.src.file, &plan, false, how)?;
        drop(old);
        massif_core::atomic::replace(&tmp.0, path)?;
        massif_core::atomic::sync_dir(path);
        return Ok(Done::Saved(stats));
    }
    if like != path || !in_place(path) || files().get(path).is_some_and(|f| f.broken) {
        return Ok(Done::Whole);
    }
    let Some(file) = open_alone(path) else { return Ok(Done::Whole) };
    let Ok(old) = Old::read(file, held) else { return Ok(Done::Whole) };
    let len = old.src.len;
    let Some(room) = Room::between(old.used.clone(), Some(len)) else { return Ok(Done::Whole) };
    let Some(plan) = plan(world, &old, room)? else { return Ok(Done::NoRoom(spare_for(len))) };
    if len - plan.live > (plan.live / 2).max(512 << 20) {
        return Ok(Done::Whole);
    }
    let whole = Ok(Done::NoRoom(spare_for(len)));
    if how.check && !old.sound(&plan.kept, how)? {
        return whole;
    }
    match commit(&mut &old.src.file, &plan, true, how) {
        Ok(stats) => {
            #[cfg(test)]
            rig::written();
            // Another program put its own file there meanwhile: what was
            // written went to the one that is gone.
            if disk::still_at(&old.src.file, path) { Ok(Done::Saved(stats)) } else { whole }
        }
        Err(FormatError::Cancelled) => Err(FormatError::Cancelled),
        // Nothing of the file can be counted on: written whole, now or, if
        // that fails too, by the next save.
        Err(_) => {
            files().entry(path.to_owned()).or_default().broken = true;
            whole
        }
    }
}

/// Whether the file at `path` may be written in place (see the module's
/// notes).
fn in_place(path: &Path) -> bool {
    #[cfg(test)]
    if rig::IN_PLACE.get() {
        return true;
    }
    disk::stays(path)
}

/// What the tests make of the disk, on their own thread.
#[cfg(test)]
mod rig {
    use std::cell::{Cell, RefCell};

    thread_local! {
        /// As on a disk that does not clone, and stays in the machine.
        pub static IN_PLACE: Cell<bool> = const { Cell::new(false) };
        /// The sync to fail, counted from the next, 1.
        pub static FAIL_SYNC: Cell<u32> = const { Cell::new(0) };
        /// Done once, after a write in place.
        pub static AFTER: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }

    pub fn written() {
        if let Some(f) = AFTER.take() {
            f();
        }
    }

    pub fn sync_fails() -> bool {
        let n = FAIL_SYNC.get();
        FAIL_SYNC.set(n.saturating_sub(1));
        n == 1
    }
}

/// The file at `path`, to write in place while nothing else writes to it;
/// `None` when it cannot be.
fn open_alone(path: &Path) -> Option<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    // Others may read it meanwhile (a sync service, a file browser), or
    // take it away, not write to it.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0x1 | 0x4);
    let file = options.open(path).ok()?;
    #[cfg(unix)]
    if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
        return None;
    }
    Some(file)
}

/// The writes that make the file saved over the world's.
struct Plan {
    /// In order of their places, but for the header.
    writes: Vec<(u64, Piece)>,
    header: [u8; HEADER_LEN],
    file_len: u64,
    /// The bytes the file uses.
    live: u64,
    /// What is written is filled with zeros up to a multiple of this.
    block: u64,
    /// What is kept of the file: offsets, lengths and CRC32C.
    kept: Vec<(u64, u64, u32)>,
    stats: Stats,
}

enum Piece {
    Frame(Blob),
    Bytes(Vec<u8>),
}

impl Piece {
    fn bytes(&self) -> &[u8] {
        match self {
            Piece::Frame(b) => b,
            Piece::Bytes(b) => b,
        }
    }
}

/// How to write `world` into the room `old` has; `None` when it has not
/// enough.
fn plan(world: &World, old: &Old, room: Room) -> Result<Option<Plan>> {
    let Laid { frames, mut sections, mut room, used, stats } = lay(world, Some(old), room)?;
    check_sections(&sections)?;
    let mut kept: Vec<(u64, u64, u32)> = sections.iter().filter_map(|s| s.kept).collect();
    for (&(crc, len), places) in &old.frames {
        kept.extend(places.iter().filter(|at| used.contains(at)).map(|&at| (at, len as u64, crc)));
    }
    let directory = directory_of(&sections, |s| room.take(s.payload.len() as u64));
    let at = room.take(directory.len() as u64);
    if room.full {
        return Ok(None);
    }
    let file_len = old.src.len.max(room.end);
    let header = header_of(&directory, at, file_len, 0);
    let live = HEADER_LEN as u64 + stats.tile_bytes + directory.len() as u64 + directory.as_chunks::<SECTION_LEN>().0.iter().map(|e| u64_at(e, 16)).sum::<u64>();
    let mut writes: Vec<(u64, Piece)> = frames.into_iter().map(|(at, b)| (at, Piece::Frame(b))).collect();
    for (s, entry) in sections.iter_mut().zip(directory.as_chunks::<SECTION_LEN>().0) {
        if s.kept.is_none() {
            writes.push((u64_at(entry, 8), Piece::Bytes(std::mem::take(&mut s.payload))));
        }
    }
    writes.push((at, Piece::Bytes(directory)));
    writes.sort_by_key(|(at, _)| *at);
    Ok(Some(Plan { writes, header, file_len, live, block: room.block, kept, stats: Stats { file_len, ..stats } }))
}

/// Carry out `plan`: all that is new, then the header. In place
/// (`in_place`), what is new is on the disk before the header is written,
/// and what was read of the file is before anything is: a header written by
/// a run that was killed may not be, while the one on the disk still points
/// at what this one takes for room.
fn commit(disk: &mut dyn Disk, plan: &Plan, in_place: bool, how: How) -> Result<Stats> {
    const AT_ONCE: usize = 1 << 20;
    if in_place {
        disk.sync()?;
    }
    let mut written = 0;
    let mut run: Vec<u8> = Vec::with_capacity(AT_ONCE);
    let mut start = 0;
    for (at, piece) in &plan.writes {
        how.check()?;
        if !run.is_empty() && (start + run.len() as u64 != *at || run.len() >= AT_ONCE) {
            disk.write_at(start, &run)?;
            written += run.len() as u64;
            run.clear();
        }
        if run.is_empty() {
            start = *at;
        }
        run.extend_from_slice(piece.bytes());
        run.resize(run.len().next_multiple_of(plan.block as usize), 0);
    }
    disk.write_at(start, &run)?;
    written += run.len() as u64 + HEADER_LEN as u64;
    if in_place {
        disk.sync()?;
    }
    how.check()?;
    disk.write_at(0, &plan.header)?;
    disk.sync()?;
    Ok(Stats { written, ..plan.stats })
}

/// Make `to` a copy of `from` that shares its bytes on the disk, copying
/// none; an error where the disk cannot.
fn clone_file(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if rig::IN_PLACE.get() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let to_path = to;
        let [from, to] = [from, to].map(|p| std::ffi::CString::new(p.as_os_str().as_bytes()));
        let (from, to) = (from?, to?);
        // SAFETY: two C strings that outlive the call.
        match unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } {
            0 => disk::unlock(to_path),
            _ => Err(io::Error::last_os_error()),
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let from = File::open(from)?;
        let made = File::create(to)?;
        // SAFETY: FICLONE takes the descriptor of the file to share, open
        // for the length of the call.
        match unsafe { libc::ioctl(made.as_raw_fd(), libc::FICLONE as _, from.as_raw_fd()) } {
            0 => Ok(()),
            _ => {
                let e = io::Error::last_os_error();
                drop(made);
                let _ = std::fs::remove_file(to);
                Err(e)
            }
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (from, to);
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use massif_core::generate::{GenParams, Landform, generate};

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("massif-partial-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A map of 8 × 6 tiles, with a level more and two save points.
    fn map() -> World {
        map_of(8)
    }

    /// [`map`], `tiles_x` tiles wide.
    fn map_of(tiles_x: i32) -> World {
        let mut w = generate(&GenParams { tiles_x, tiles_z: 6, landform: Landform::Hills, ..GenParams::default() });
        w.dims[0].add_level("Island", LevelKind::Solid);
        for name in ["one", "two"] {
            let p = SavePoint::new(&mut w, name, 7);
            w.points.push(p);
            change(&mut w, 2, 90.0);
        }
        w
    }

    /// Change `n` tiles, never the same way twice.
    fn change(w: &mut World, n: usize, k: f32) {
        use massif_core::coords::local_index;
        let level = w.dims[0].ground_mut();
        let mut at: Vec<TilePos> = level.positions().collect();
        at.sort_by_key(|p| (p.z, p.x));
        for (i, p) in at.iter().skip(k as usize % 17).step_by(3).take(n).enumerate() {
            let tile = level.tile_mut(*p).unwrap();
            for c in 0..40 {
                tile.top.set(local_index(c, (k as i32 + i as i32) % 128), k + c as f32 * 0.37);
            }
        }
    }

    fn bytes(w: &mut World) -> Vec<u8> {
        let mut out = Vec::new();
        write(&w.snapshot(), &mut out).unwrap();
        out
    }

    /// The map `file` holds is `w`, tile for tile: written whole, the same
    /// bytes.
    fn holds(file: &[u8], w: &mut World) -> bool {
        read(file).is_ok_and(|mut back| bytes(&mut back) == bytes(w))
    }

    /// Saved over again and again, on whatever disk the tests run on: only
    /// what changed is written, and the file reads back as the map.
    #[test]
    fn only_what_changed_is_written() {
        let d = dir("again");
        let path = d.join("map.massif");
        let mut w = map();
        let first = save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
        assert_eq!(first.written, first.file_len);
        for k in 0..12 {
            change(&mut w, 3, 100.0 + k as f32);
            match k {
                // A save point, one renamed, one taken away.
                3 => {
                    let p = SavePoint::new(&mut w, "three", 9);
                    w.points.push(p);
                }
                5 => w.points[0].name = "renamed".into(),
                7 => drop(w.points.remove(1)),
                9 => w.meta.name = "Another name".into(),
                _ => {}
            }
            let stats = save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
            let file = std::fs::read(&path).unwrap();
            assert_eq!(stats.file_len, file.len() as u64);
            assert!(holds(&file, &mut w), "save {k}");
            assert_eq!(verify(&file).unwrap(), read(&file).unwrap().dims[0].levels[0].len() + w.points.iter().flat_map(|p| &p.world.dims[0].levels).map(Level::len).sum::<usize>());
            // The first one in place makes the room, by writing it all.
            if k > 0 {
                assert!(stats.written < first.file_len / 2, "save {k}: {} bytes of {}", stats.written, stats.file_len);
            }
        }
        // Opened and saved with no change: next to nothing.
        let mut back = load(&path).unwrap();
        let stats = save_from(&back.snapshot(), &path, How::default(), 0).unwrap();
        assert!(stats.written < 100 << 10, "{} bytes", stats.written);
        assert!(holds(&std::fs::read(&path).unwrap(), &mut w));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing left beside it");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Two parts of a map have the map's save points, each cut its own way:
    /// one saved over the other keeps none of them.
    #[test]
    fn a_part_over_another_has_its_own_points() {
        use massif_core::region_map::region_copy;
        let d = dir("parts");
        let path = d.join("part.massif");
        let mut w = map();
        let part = |w: &mut World, x: i32| {
            let lo = w.dims[0].bounds().unwrap().0;
            let (x0, z0) = ((lo.x + x) * 128, lo.z * 128);
            region_copy(w, 0, massif_core::BlockRect { x0, z0, x1: x0 + 256, z1: z0 + 256 }, 0)
        };
        for in_place in [false, true] {
            rig::IN_PLACE.set(in_place);
            let _ = std::fs::remove_file(&path);
            for x in [0, 2, 4, 2] {
                let mut region = part(&mut w, x);
                assert_eq!(region.points.len(), 2);
                save_from(&region, &path, How::default(), 0).unwrap();
                assert!(holds(&std::fs::read(&path).unwrap(), &mut region), "the part at {x}, in place: {in_place}");
            }
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A byte the disk changed in a tile never touched again: found by a
    /// save that checks, and by the tenth that does not, and written right.
    #[test]
    fn what_the_disk_damaged_is_written_again() {
        let d = dir("damage");
        for (n, (in_place, check)) in [(false, true), (false, false), (true, true), (true, false)].into_iter().enumerate() {
            rig::IN_PLACE.set(in_place);
            let path = d.join(format!("map{n}.massif"));
            let mut w = map();
            let mut held = None;
            for k in 0..2 {
                change(&mut w, 1, 300.0 + k as f32);
                save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
                held = Held::of(&path, &w.snapshot());
            }
            let (at, len, _) = {
                let old = Old::read(File::open(&path).unwrap(), None).unwrap();
                *old.levels[&(0, w.dims[0].levels[0].id.0)].values().next().unwrap()
            };
            let mut file = std::fs::read(&path).unwrap();
            file[at as usize + len as usize / 2] ^= 0x10;
            std::fs::write(&path, &file).unwrap();
            assert!(verify(&file).is_err());
            let saves = if check { 1 } else { CHECK_EVERY };
            for _ in 0..saves {
                let known = [held.as_ref().unwrap()];
                save_from(&w.snapshot(), &path, How { held: &known, check, ..How::default() }, 0).unwrap();
                held = Held::of(&path, &w.snapshot());
            }
            assert!(holds(&std::fs::read(&path).unwrap(), &mut w), "in place: {in_place}, checked: {check}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Another program replaces the file while it is written in place: the
    /// map is at its path all the same, and so it is when a sync fails.
    #[test]
    fn a_file_replaced_or_a_sync_failed_is_written_whole() {
        let d = dir("replaced");
        let path = d.join("map.massif");
        rig::IN_PLACE.set(true);
        let mut w = map();
        for k in 0..2 {
            change(&mut w, 1, 320.0 + k as f32);
            save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
        }
        change(&mut w, 1, 330.0);
        let (theirs, at) = (d.join("theirs"), path.clone());
        std::fs::write(&theirs, std::fs::read(&path).unwrap()).unwrap();
        rig::AFTER.set(Some(Box::new(move || std::fs::rename(&theirs, &at).unwrap())));
        save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
        assert!(rig::AFTER.take().is_none(), "written in place first");
        assert!(holds(&std::fs::read(&path).unwrap(), &mut w));
        // The three syncs of a write in place, each failing in turn.
        for n in 1..=3 {
            change(&mut w, 1, 340.0 + n as f32);
            rig::FAIL_SYNC.set(n);
            let stats = save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
            assert_eq!(rig::FAIL_SYNC.get(), 0);
            assert_eq!(stats.written, stats.file_len, "written whole after sync {n} failed");
            assert!(holds(&std::fs::read(&path).unwrap(), &mut w));
        }
        // Where the whole write failed too, the next save is whole.
        change(&mut w, 1, 350.0);
        files().entry(path.clone()).or_default().broken = true;
        let stats = save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
        assert!(stats.written == stats.file_len && holds(&std::fs::read(&path).unwrap(), &mut w));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Killed between the header's write and its sync, then saved again by
    /// the next run, then a power cut: the header on the disk may still be
    /// the first one, and what it points at must be there.
    #[test]
    fn a_header_not_synced_is_before_the_next_save_writes() {
        let d = dir("killed");
        let path = d.join("map.massif");
        let mut w = map();
        let mut on_disk = Vec::new();
        write_with_room(&w.snapshot(), &mut on_disk, 1 << 20).unwrap();
        let apply = |disk: &mut Vec<u8>, ops: &[Op]| {
            for op in ops {
                if let Op::Write(at, b) = op {
                    disk[*at as usize..*at as usize + b.len()].copy_from_slice(b);
                }
            }
        };
        for k in 0..5 {
            let mut maps = vec![bytes(&mut read(&on_disk).unwrap())];
            let mut seen = on_disk.clone();
            let mut ops = Vec::new();
            for save in 0..2 {
                change(&mut w, 12, 360.0 + (k * 2 + save) as f32);
                std::fs::write(&path, &seen).unwrap();
                let old = Old::read(File::open(&path).unwrap(), None).unwrap();
                let plan = plan(&w.snapshot(), &old, Room::between(old.used.clone(), Some(seen.len() as u64)).unwrap()).unwrap().expect("room for it");
                let mut fake = Fake::default();
                commit(&mut fake, &plan, true, How::default()).unwrap();
                if save == 0 {
                    // Killed there.
                    assert!(matches!(fake.ops.pop(), Some(Op::Sync)));
                }
                apply(&mut seen, &fake.ops);
                ops.extend(fake.ops);
                maps.push(bytes(&mut w));
            }
            for stop in 0..=ops.len() {
                let synced = ops[..stop].iter().rposition(|op| matches!(op, Op::Sync)).map_or(0, |i| i + 1);
                // Of what is not synced: nothing, or all but the headers.
                for some in [false, true] {
                    let mut left = on_disk.clone();
                    apply(&mut left, &ops[..synced]);
                    for op in ops[synced..stop].iter().filter(|op| some && !matches!(op, Op::Write(0, _))) {
                        apply(&mut left, std::slice::from_ref(op));
                    }
                    let found = bytes(&mut read(&left).unwrap_or_else(|e| panic!("round {k}, stopped at {stop}: {e}")));
                    assert!(maps.contains(&found), "round {k}, stopped at {stop}");
                }
            }
            on_disk = seen;
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A file locked in Finder is refused, as a whole write is, and leaves
    /// nothing beside it; a copy of it is not locked.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_locked_file_is_left_alone() {
        use std::os::unix::ffi::OsStrExt;
        let d = dir("locked");
        let (path, copy) = (d.join("map.massif"), d.join("copy.massif"));
        let mut w = map();
        save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
        let before = std::fs::read(&path).unwrap();
        let lock = |flags| {
            let c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
            // SAFETY: a C string that outlives the call.
            assert_eq!(unsafe { libc::chflags(c.as_ptr(), flags) }, 0);
        };
        lock(libc::UF_IMMUTABLE);
        change(&mut w, 1, 380.0);
        let refused = save_from(&w.snapshot(), &path, How::default(), 0);
        let copied = save_from(&w.snapshot(), &copy, How { like: Some(&path), ..How::default() }, 0);
        let files = std::fs::read_dir(&d).unwrap().count();
        lock(0);
        assert!(refused.is_err() && std::fs::read(&path).unwrap() == before);
        copied.unwrap();
        assert_eq!(files, 2, "nothing left beside them");
        assert!(holds(&std::fs::read(&copy).unwrap(), &mut w));
        std::fs::remove_file(&copy).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A tile edited into one of the same length and the same CRC32C is
    /// written all the same, whether what the file held is known or not.
    #[test]
    fn an_edit_of_the_same_checksum_is_written() {
        let d = dir("twin");
        let path = d.join("map.massif");
        for (known, in_place) in [(true, false), (false, false), (true, true), (false, true)] {
            rig::IN_PLACE.set(in_place);
            let _ = std::fs::remove_file(&path);
            // Narrower than the other tests' maps: the picture kept from the
            // last save (see [`picture`]), which knows a tile by its
            // checksum, would give them this one's damaged tile.
            let mut w = map_of(7);
            w.points.clear();
            // The first save makes the room, on a disk that does not clone.
            for k in 0..2 {
                change(&mut w, 1, 200.0 + k as f32);
                save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
            }
            let snapshot = w.snapshot();
            let held = Held::of(&path, &snapshot).unwrap();
            let level = &mut w.dims[0].levels[0];
            let (pos, blob) = level.blobs().unwrap().into_iter().next().unwrap();
            assert!(held.untouched(0, level.id.0, pos, &blob));
            // CRC32C does not see its own polynomial added to the bytes.
            let mut twin = blob.to_vec();
            let half = twin.len() / 2;
            for (i, b) in (1u64 | (0x82F6_3B78 << 1)).to_le_bytes()[..5].iter().enumerate() {
                twin[half + i] ^= b;
            }
            assert!(twin[..] != blob[..] && crc32c::crc32c(&twin) == crc32c::crc32c(&blob));
            level.insert_blob(pos, twin.clone().into());
            let id = level.id.0;
            let helds = [&held];
            let stats = save_from(&w.snapshot(), &path, How { held: if known { &helds } else { &[] }, ..How::default() }, 0).unwrap();
            assert!(stats.written < stats.file_len / 2);
            let old = Old::read(File::open(&path).unwrap(), None).unwrap();
            let (at, len, _) = old.levels[&(0, id)][&pos];
            assert_eq!(old.src.bytes(at, len as u64, "a tile").unwrap()[..], twin[..], "known: {known}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A backup starts from the map's own file where the disk clones, and
    /// leaves that file alone; a damaged file, or one that is not a map, is
    /// written whole; a save given up leaves the file as it was.
    #[test]
    fn a_file_to_start_from() {
        let d = dir("like");
        let (path, backup) = (d.join("map.massif"), d.join("backup.massif"));
        let mut w = map();
        save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
        let before = std::fs::read(&path).unwrap();
        change(&mut w, 4, 120.0);
        save_from(&w.snapshot(), &backup, How { like: Some(&path), ..How::default() }, 0).unwrap();
        assert!(holds(&std::fs::read(&backup).unwrap(), &mut w));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // Told that more will follow, the next one finds its room.
        let again = d.join("again.massif");
        save_from(&w.snapshot(), &again, How { again: true, ..How::default() }, 0).unwrap();
        change(&mut w, 1, 125.0);
        let stats = save_from(&w.snapshot(), &again, How { again: true, ..How::default() }, 0).unwrap();
        assert!(stats.written < 512 << 10 && holds(&std::fs::read(&again).unwrap(), &mut w));
        std::fs::remove_file(&again).unwrap();
        for broken in [b"not a map".to_vec(), before[..before.len() - 9].to_vec(), Vec::new()] {
            std::fs::write(&path, broken).unwrap();
            save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
            assert!(holds(&std::fs::read(&path).unwrap(), &mut w));
        }
        let before = std::fs::read(&path).unwrap();
        change(&mut w, 4, 130.0);
        let stop = AtomicBool::new(true);
        for least in [0, u64::MAX] {
            assert!(matches!(save_from(&w.snapshot(), &path, How { cancel: Some(&stop), ..How::default() }, least), Err(FormatError::Cancelled)));
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A disk in memory, that remembers what was not synced yet.
    #[derive(Default)]
    struct Fake {
        ops: Vec<Op>,
        fail_at: Option<usize>,
    }
    enum Op {
        Write(u64, Vec<u8>),
        Sync,
    }
    impl Fake {
        fn step(&mut self, op: Op) -> io::Result<()> {
            if self.fail_at == Some(self.ops.len()) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.ops.push(op);
            Ok(())
        }
    }
    impl Disk for Fake {
        fn write_at(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
            self.step(Op::Write(at, bytes.to_vec()))
        }
        fn sync(&mut self) -> io::Result<()> {
            self.step(Op::Sync)
        }
    }

    /// In place, save after save, stopped at every step: of the writes not
    /// synced, none, all, one in two, the last alone, or each cut short at a
    /// sector reached the disk. Whatever it is, the file is the map as it
    /// was, or, once its header is written, as it is now.
    #[test]
    fn stopped_anywhere_the_file_is_the_old_map_or_the_new() {
        let d = dir("crash");
        let path = d.join("map.massif");
        let mut w = map();
        let mut disk = Vec::new();
        write_with_room(&w.snapshot(), &mut disk, 512 << 10).unwrap();
        let (mut stops, mut full) = (0, 0);
        for k in 0..6 {
            let mut was = read(&disk).unwrap();
            assert!(holds(&disk, &mut w));
            change(&mut w, 2 + k, 140.0 + k as f32);
            if k == 2 {
                let p = SavePoint::new(&mut w, "three", 9);
                w.points.push(p);
            }
            std::fs::write(&path, &disk).unwrap();
            let old = Old::read(File::open(&path).unwrap(), None).unwrap();
            let room = Room::between(old.used.clone(), Some(disk.len() as u64)).unwrap();
            let Some(plan) = plan(&w.snapshot(), &old, room).unwrap() else {
                // No room any more: written whole again.
                full += 1;
                disk.clear();
                write_with_room(&w.snapshot(), &mut disk, 512 << 10).unwrap();
                continue;
            };
            let mut fake = Fake::default();
            commit(&mut fake, &plan, true, How::default()).unwrap();
            // A full disk, or one pulled out, at any step: the error is said.
            for at in 0..fake.ops.len() {
                assert!(commit(&mut Fake { fail_at: Some(at), ..Fake::default() }, &plan, true, How::default()).is_err());
            }
            let (was_bytes, now_bytes) = (bytes(&mut was), bytes(&mut w));
            let header = fake.ops.iter().position(|op| matches!(op, Op::Write(0, b) if b.len() == HEADER_LEN)).expect("the header is written");
            assert!(matches!(fake.ops[header - 1], Op::Sync) && matches!(fake.ops[header + 1], Op::Sync) && header + 2 == fake.ops.len());
            let apply = |disk: &mut [u8], at: u64, b: &[u8]| disk[at as usize..at as usize + b.len()].copy_from_slice(b);
            for stop in 0..=fake.ops.len() {
                let synced = fake.ops[..stop].iter().rposition(|op| matches!(op, Op::Sync)).map_or(0, |i| i + 1);
                let mut safe = disk.clone();
                for op in &fake.ops[..synced] {
                    if let Op::Write(at, b) = op {
                        apply(&mut safe, *at, b);
                    }
                }
                let pending: Vec<(u64, &[u8])> = fake.ops[synced..stop].iter().filter_map(|op| if let Op::Write(at, b) = op { Some((*at, &b[..])) } else { None }).collect();
                for how in 0..5 {
                    let mut left = safe.clone();
                    for (i, (at, b)) in pending.iter().enumerate() {
                        let n = match how {
                            0 => 0,
                            1 => b.len(),
                            2 if i % 2 == 0 => b.len(),
                            3 if i + 1 == pending.len() => b.len(),
                            4 if b.len() > 512 => b.len() / 1024 * 512,
                            _ => 0,
                        };
                        apply(&mut left, *at, &b[..n]);
                    }
                    let found = bytes(&mut read(&left).unwrap_or_else(|e| panic!("save {k}, stopped at {stop}, {how}: {e}")));
                    assert!(found == was_bytes || stop > header && found == now_bytes, "save {k}, stopped at {stop}, {how}");
                    stops += 1;
                }
            }
            for op in &fake.ops {
                if let Op::Write(at, b) = op {
                    apply(&mut disk, *at, b);
                }
            }
            assert!(holds(&disk, &mut w));
        }
        assert!(stops > 60 && full < 3, "{stops} stops, {full} written whole");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// What is taken in place keeps off the blocks in use and the header's.
    #[test]
    fn room_keeps_off_what_is_used() {
        let mut room = Room::between(vec![(0, 64), (10_000, 5_000), (40_000, 100)], Some(60_000)).unwrap();
        let taken: Vec<u64> = (0..6).map(|_| room.take(4_000)).collect();
        assert_eq!(taken, [4096, 16_384, 20_480, 24_576, 28_672, 32_768]);
        assert_eq!(room.take(9_000), 40_960);
        assert!(!room.full);
        assert_eq!((room.take(9_000), room.full), (0, true));
        assert!(Room::between(vec![(0, 64), (50, 10)], None).is_none());
    }

    /// Saves over and over in MASSIF_SAVE_DIR until one fails or the process
    /// is killed, to pull the drive out meanwhile and look at what is left.
    #[test]
    #[ignore]
    fn until_stopped() {
        let Some(dir) = std::env::var_os("MASSIF_SAVE_DIR").map(std::path::PathBuf::from) else { return };
        let mut w = map();
        for k in 0.. {
            change(&mut w, 3, 100.0 + (k % 500) as f32 * 0.5);
            match save_from(&w.snapshot(), &dir.join("map.massif"), How::default(), 0) {
                Ok(s) => println!("save {k}: {} bytes", s.written),
                Err(e) => return println!("save {k}: {e}"),
            }
        }
    }

    /// On a real drive given by MASSIF_SAVE_DIR (an exFAT one, say), the way
    /// it allows: saves in a row, then on the full disk.
    #[test]
    #[ignore]
    fn on_another_drive() {
        let Some(dir) = std::env::var_os("MASSIF_SAVE_DIR").map(std::path::PathBuf::from) else { return };
        let path = dir.join("map.massif");
        std::fs::write(dir.join("a"), b"a").unwrap();
        let clones = clone_file(&dir.join("a"), &dir.join("b")).is_ok();
        println!("clones: {clones}, in place: {}", in_place(&path));
        let mut w = map();
        for k in 0..12 {
            change(&mut w, 3, 100.0 + k as f32);
            let stats = save_from(&w.snapshot(), &path, How::default(), 0).unwrap();
            assert!(holds(&std::fs::read(&path).unwrap(), &mut w), "save {k}");
            println!("save {k}: {} bytes written, {} long", stats.written, stats.file_len);
            assert!(k < 2 || !(clones || in_place(&path)) || stats.written < stats.file_len / 2);
        }
        // Filled up: the save fails or fits, the file stays whole.
        let mut was = load(&path).unwrap();
        let mut filler = File::create(dir.join("filler")).unwrap();
        for size in [1 << 20, 4096, 1] {
            while filler.write_all(&vec![1; size]).is_ok() {}
        }
        let _ = filler.sync_all();
        for (n, k) in [(3, 200.0), (48, 201.0)] {
            change(&mut w, n, k);
            let result = save_from(&w.snapshot(), &path, How::default(), 0);
            println!("{n} tiles on the full disk: {:?}", result.as_ref().map(|s| s.written).map_err(|e| describe(e, &path)));
            let file = std::fs::read(&path).unwrap();
            assert!(if result.is_ok() { holds(&file, &mut w) } else { holds(&file, &mut was) });
            if result.is_ok() {
                was = read(&file).unwrap();
            }
        }
    }
}
