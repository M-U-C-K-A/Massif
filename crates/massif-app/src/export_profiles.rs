//! The export profiles (where a world goes, for which version, played how),
//! and what the export dialog finds out before exporting: whether the folder
//! is there, the room on its disk, the world it would replace, and the size
//! and time of the export, measured on a few tiles of the map
//! ([`massif_anvil::estimate`]). The dialog's side is `export_ui`.

use massif_anvil::estimate::Estimate;
use massif_anvil::{ExportOptions, Progress};
use massif_assets::instance::GameFolder;
use massif_core::World;
use massif_core::rules::GameRules;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime};

/// The settings of an export kept under a name: what does not depend on the
/// map. Its name, spawn point, ores and selection stay the map's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportProfile {
    pub name: String,
    /// The folder of the worlds (`saves`).
    pub folder: PathBuf,
    /// The launcher's instance the folder is in, to name it once it is gone.
    pub instance: Option<InstanceRef>,
    /// The version of Minecraft (`1.21.11`).
    pub version: String,
    /// As the game numbers them: see [`massif_core::world::ExportRules`].
    pub game_mode: u8,
    pub difficulty: u8,
    pub hardcore: bool,
    pub allow_cheats: bool,
    pub structures: bool,
    /// Nothing around the map, rather than the game's land.
    pub void: bool,
    pub rules: GameRules,
    pub border: Border,
    pub datapacks: Vec<PathBuf>,
}

impl Default for ExportProfile {
    fn default() -> Self {
        Self {
            name: String::new(),
            folder: PathBuf::new(),
            instance: None,
            version: String::new(),
            game_mode: 1,
            difficulty: 2,
            hardcore: false,
            allow_cheats: true,
            structures: true,
            void: false,
            rules: GameRules::default(),
            border: Border::None,
            datapacks: Vec::new(),
        }
    }
}

/// The world border of a profile.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Border {
    /// The game's own, as far as it goes.
    None,
    /// Just around the map, whichever it is.
    Map,
    At { center: [f64; 2], size: f64 },
}

/// A launcher's instance: its game folder and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceRef {
    pub dir: PathBuf,
    pub name: String,
}

/// The instance the folder of worlds `folder` is of.
pub fn instance_of(folder: &Path) -> Option<InstanceRef> {
    let game = folder.parent().filter(|_| folder.file_name().is_some_and(|n| n == "saves"))?;
    GameFolder::instance(game).map(|g| InstanceRef { dir: g.dir, name: g.name })
}

/// `name`, or `name 2`, `name 3`… the first no profile has.
pub fn free_name(profiles: &[ExportProfile], name: &str) -> String {
    let taken = |n: &str| profiles.iter().any(|p| p.name == n);
    if !taken(name) {
        return name.to_owned();
    }
    (2..).map(|k| format!("{name} {k}")).find(|n| !taken(n)).unwrap_or_default()
}

/// Why worlds cannot be written to a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// The drive it is on, by name, is not connected.
    Drive(String),
    /// The instance it is in, by name, is gone.
    Instance(String),
    /// The folder alone.
    Folder,
}

/// What of `folder` is missing; `None` when worlds can go there: it is
/// there, or it is the `saves` of a game that has none yet.
pub fn missing(folder: &Path, instance: Option<&InstanceRef>) -> Option<Missing> {
    // The guide's pictures show a home that is none of this computer's.
    if folder.is_dir() || cfg!(test) && folder.starts_with("/Users/me") {
        return None;
    }
    if let Some((name, root)) = drive_of(folder)
        && !root.exists()
    {
        return Some(Missing::Drive(name));
    }
    if folder.file_name().is_some_and(|n| n == "saves") && folder.parent().is_some_and(Path::is_dir) {
        return None;
    }
    match instance {
        Some(i) if !i.dir.is_dir() => Some(Missing::Instance(i.name.clone())),
        _ => Some(Missing::Folder),
    }
}

/// The removable or second drive a path is on: its name, and the folder that
/// is there while it is connected. `None` on the computer's own disk (always
/// said on Windows, by its letter).
pub fn drive_of(path: &Path) -> Option<(String, PathBuf)> {
    use std::path::Component;
    let mut parts = path.components();
    if let Some(Component::Prefix(p)) = path.components().next() {
        let name = p.as_os_str().to_string_lossy().into_owned();
        return Some((name.trim_start_matches(r"\\?\").to_owned(), [Component::Prefix(p), Component::RootDir].iter().collect()));
    }
    let names: Vec<String> = parts.by_ref().filter_map(|c| if let Component::Normal(n) = c { Some(n.to_string_lossy().into_owned()) } else { None }).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let depth = match names[..] {
        ["Volumes" | "mnt", _, ..] => 2,
        ["media", _, _, ..] => 3,
        ["run", "media", _, _, ..] => 4,
        _ => return None,
    };
    Some((names[depth - 1].to_owned(), Path::new("/").join(names[..depth].iter().collect::<PathBuf>())))
}

/// The room left to the user on the disk of `path`, or of the nearest folder
/// over it that is there.
pub fn free_space(path: &Path) -> Option<u64> {
    let dir = path.ancestors().find(|p| p.exists())?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        // Sizes of other widths on other systems.
        #[allow(clippy::unnecessary_cast)]
        (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        None
    }
}

/// The world a folder holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Existing {
    /// Its region files, those an export replaces, and their bytes.
    pub regions: usize,
    pub bytes: u64,
    /// The data version of its `level.dat`; `None` without one that reads.
    pub data_version: Option<i32>,
    /// It has a `level.dat`: it is a world of the game.
    pub world: bool,
    pub saved: Option<SystemTime>,
}

/// What the disk says of an export's folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub free: Option<u64>,
    /// The size of the data packs copied into the world.
    pub packs: u64,
    /// What is already in the world's folder.
    pub there: Option<Existing>,
}

/// What to look at: the world's folder, where its region files would be, and
/// the data packs.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub world: PathBuf,
    pub region_dir: String,
    pub datapacks: Vec<PathBuf>,
}

impl Place {
    pub fn look(&self) -> Facts {
        let there = self.world.is_dir().then(|| {
            let mut e = Existing { regions: 0, bytes: 0, data_version: None, world: false, saved: None };
            let regions = Path::new(&self.region_dir);
            for dir in [regions.to_path_buf(), regions.with_file_name("entities")] {
                for file in std::fs::read_dir(self.world.join(&dir)).into_iter().flatten().flatten() {
                    if file.path().extension().is_some_and(|x| x == "mca") && !file.file_name().as_encoded_bytes().starts_with(b"._") {
                        e.regions += (dir == regions) as usize;
                        e.bytes += file.metadata().map_or(0, |m| m.len());
                    }
                }
            }
            let level = self.world.join("level.dat");
            e.saved = std::fs::metadata(&level).and_then(|m| m.modified()).ok();
            e.world = level.is_file();
            e.data_version = std::fs::read(&level).ok().and_then(|b| crate::world_export::data_version(&b));
            e
        });
        Facts { free: free_space(&self.world), packs: self.datapacks.iter().map(|p| size_of(p)).sum(), there }
    }
}

/// The bytes of a file, or of all those in a folder.
fn size_of(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| size_of(&e.path())).sum()
}

/// A value worked out away from the interface, for what it was asked of.
struct Asked<K, T> {
    of: K,
    rx: Option<Receiver<T>>,
    got: Option<T>,
    at: Instant,
}

impl<K, T: Send + 'static> Asked<K, T> {
    fn new(ctx: &egui::Context, of: K, work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        Self { of, rx: Some(rx), got: None, at: Instant::now() }
    }

    fn poll(&mut self) {
        if let Some(got) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            (self.got, self.rx, self.at) = (Some(got), None, Instant::now());
        }
    }
}

/// What the dialog knows of the export it would make. Dropped, what is being
/// measured stops.
#[derive(Default)]
pub struct Forecast {
    place: Option<Asked<Place, Facts>>,
    /// The place looked at again: the disk's room and its files change while
    /// the dialog is open.
    again: Option<Asked<Place, Facts>>,
    measure: Option<Asked<String, Option<Estimate>>>,
    progress: Arc<Progress>,
}

impl Drop for Forecast {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }
}

/// How long what the disk said holds.
const FRESH: Duration = Duration::from_secs(3);

impl Forecast {
    /// What the disk says of `place`: looked at when it changes, and again
    /// after a while. `None` while it is not known.
    pub fn facts(&mut self, ctx: &egui::Context, place: Place) -> Option<&Facts> {
        if self.place.as_ref().is_none_or(|p| p.of != place) {
            let look = place.clone();
            self.again = None;
            self.place = Some(Asked::new(ctx, place, move || look.look()));
        } else if let Some(p) = &mut self.place {
            p.poll();
            if let Some(again) = &mut self.again {
                again.poll();
                if again.got.is_some() {
                    self.place = self.again.take();
                }
            } else if p.got.is_some() && p.at.elapsed() > FRESH {
                let look = p.of.clone();
                self.again = Some(Asked::new(ctx, p.of.clone(), move || look.look()));
            }
        }
        self.place.as_ref()?.got.as_ref()
    }

    /// The size and time of the export of `key`, whose map and options
    /// `what` gives, measured once for a key: `None` while it is, `Some(None)`
    /// when it could not be.
    pub fn estimate(&mut self, ctx: &egui::Context, key: &str, what: impl FnOnce() -> (World, ExportOptions)) -> Option<&Option<Estimate>> {
        if self.measure.as_ref().is_none_or(|m| m.of != key) {
            self.progress.cancel.store(true, Ordering::Relaxed);
            self.progress = Arc::default();
            let progress = self.progress.clone();
            let (world, options) = what();
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let scratch = std::env::temp_dir().join(format!("massif-measure-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
            self.measure = Some(Asked::new(ctx, key.to_owned(), move || {
                massif_anvil::estimate::estimate(&world, &options, &scratch, &progress).inspect_err(|e| log::info!("the export could not be measured: {e}")).ok()
            }));
        }
        let m = self.measure.as_mut()?;
        m.poll();
        m.got.as_ref()
    }

    /// The estimate, when it is known.
    pub fn known(&self) -> Option<&Estimate> {
        self.measure.as_ref()?.got.as_ref()?.as_ref()
    }
}

/// The instances installed here, looked for once the dialog opens.
pub struct Games(Asked<(), Vec<GameFolder>>);

impl Games {
    pub fn find(ctx: &egui::Context) -> Self {
        Self(Asked::new(ctx, (), || {
            // As `blocks`: no test depends on what its computer has.
            if cfg!(test) { massif_assets::instance::games_in(std::env::var_os("MASSIF_INSTANCES_DIR").map(PathBuf::from)) } else { massif_assets::instance::find_games() }
        }))
    }

    pub fn list(&mut self) -> &[GameFolder] {
        self.0.poll();
        self.0.got.as_deref().unwrap_or_default()
    }

    #[cfg(test)]
    pub fn of(list: Vec<GameFolder>) -> Self {
        Self(Asked { of: (), rx: None, got: Some(list), at: Instant::now() })
    }
}

/// How long the last export to a disk took, over what had been measured for
/// it: the measure is made on the computer's own disk, which a drive on a
/// cable does not follow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pace {
    /// The drive's name, empty for the computer's own disk.
    pub disk: String,
    pub ratio: f32,
}

/// The disk of `path`, as [`Pace`] names it.
pub fn disk_name(path: &Path) -> String {
    drive_of(path).map(|d| d.0).unwrap_or_default()
}

/// An export under way whose time was measured before.
#[derive(Debug, Clone)]
pub struct Paced {
    pub dir: PathBuf,
    pub measured: Duration,
}

/// Exports shorter than this say nothing of a disk.
const TELLING: Duration = Duration::from_secs(3);

/// Keep how the export to `dir` went (`took`) against its measure.
pub fn note_pace(paces: &mut Vec<Pace>, of: &Paced, took: Duration) {
    if took < TELLING || of.measured.is_zero() {
        return;
    }
    let ratio = (took.as_secs_f32() / of.measured.as_secs_f32()).clamp(0.25, 10.0);
    let disk = disk_name(&of.dir);
    paces.retain(|p| p.disk != disk);
    paces.push(Pace { disk, ratio });
    let extra = paces.len().saturating_sub(8);
    paces.drain(..extra);
}

/// What the last export to the disk of `dir` says the time is multiplied by.
pub fn pace(paces: &[Pace], dir: &Path) -> Option<f32> {
    let disk = disk_name(dir);
    paces.iter().find(|p| p.disk == disk).map(|p| p.ratio)
}

/// A time as a person rounds it: 12 s, 40 s, 3 min.
pub fn about(time: Duration) -> Duration {
    let s = time.as_secs_f64();
    let step = match s {
        ..20.0 => 1.0,
        ..60.0 => 5.0,
        ..300.0 => 30.0,
        _ => 60.0,
    };
    Duration::from_secs_f64((s / step).ceil() * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("massif-export-profiles-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_drive_a_folder_is_on() {
        let of = |p: &str| drive_of(Path::new(p));
        if cfg!(windows) {
            assert_eq!(of(r"E:\Games\saves"), Some(("E:".into(), PathBuf::from(r"E:\"))));
            return;
        }
        assert_eq!(of("/Volumes/T7 Shield/minecraft/saves"), Some(("T7 Shield".into(), "/Volumes/T7 Shield".into())));
        assert_eq!(of("/media/ann/Backup/saves"), Some(("Backup".into(), "/media/ann/Backup".into())));
        assert_eq!(of("/run/media/ann/Backup/saves"), Some(("Backup".into(), "/run/media/ann/Backup".into())));
        assert_eq!(of("/Users/ann/Library/saves"), None);
        assert_eq!(missing(Path::new("/Volumes/No such drive/saves"), None), Some(Missing::Drive("No such drive".into())), "never made on the computer's own disk");
    }

    /// A folder that is there, the saves a new game has not made, a folder
    /// gone, an instance gone.
    #[test]
    fn what_is_missing_of_a_folder() {
        let root = temp("missing");
        let game = root.join("Fabulously Optimized").join(".minecraft");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(root.join("Fabulously Optimized").join("instance.cfg"), "name=Fabulously Optimized\nIntendedVersion=1.21.11\n").unwrap();
        let saves = game.join("saves");
        let instance = instance_of(&saves).expect("the instance of the folder");
        assert_eq!((instance.name.as_str(), &instance.dir), ("Fabulously Optimized", &game));
        assert_eq!(missing(&saves, Some(&instance)), None, "its saves will be made");
        assert_eq!(missing(&game, None), None);
        assert_eq!(missing(&root.join("gone"), None), Some(Missing::Folder));
        std::fs::remove_dir_all(root.join("Fabulously Optimized")).unwrap();
        assert_eq!(missing(&saves, Some(&instance)), Some(Missing::Instance("Fabulously Optimized".into())));
        assert_eq!(instance_of(&saves), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// What is in the world's folder, its version read from its level.dat,
    /// the data packs' size and the disk's room.
    #[test]
    fn a_place_says_what_it_holds() {
        let root = temp("place");
        let world = root.join("Hills");
        let place = |region_dir: &str| Place { world: world.clone(), region_dir: region_dir.into(), datapacks: vec![root.join("pack")] };
        std::fs::create_dir_all(root.join("pack").join("data")).unwrap();
        std::fs::write(root.join("pack").join("data").join("a.json"), [0; 300]).unwrap();
        let facts = place("region").look();
        assert_eq!((facts.there, facts.packs), (None, 300));
        assert!(facts.free.is_some_and(|f| f > 0), "the room of the disk");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::create_dir_all(world.join("entities")).unwrap();
        for f in ["region/r.0.0.mca", "region/r.0.-1.mca", "region/._r.0.0.mca", "region/notes.txt", "entities/r.0.0.mca"] {
            std::fs::write(world.join(f), [0; 100]).unwrap();
        }
        let there = place("region").look().there.unwrap();
        assert_eq!((there.regions, there.bytes, there.world), (2, 300, false));
        std::fs::write(world.join("level.dat"), b"not read").unwrap();
        let there = place("dimensions/minecraft/overworld/region").look().there.unwrap();
        assert_eq!((there.regions, there.world, there.data_version), (0, true, None), "26.1 keeps its regions elsewhere");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_slow_disk_is_remembered() {
        let mut paces = Vec::new();
        let paced = Paced { dir: "/Volumes/Slow/saves/Hills".into(), measured: Duration::from_secs(10) };
        note_pace(&mut paces, &paced, Duration::from_secs(1));
        assert!(paces.is_empty(), "too short to say");
        note_pace(&mut paces, &paced, Duration::from_secs(25));
        note_pace(&mut paces, &paced, Duration::from_secs(20));
        assert_eq!(paces.len(), 1);
        assert_eq!(pace(&paces, &paced.dir), Some(2.0));
        assert_eq!(pace(&paces, Path::new("/home/ann/saves")), None, "the computer's own disk is another");
        assert_eq!([0.4, 12.2, 41.0, 170.0, 400.0].map(|s| about(Duration::from_secs_f64(s)).as_secs()), [1, 13, 45, 180, 420]);
    }

    /// Settings are kept as eframe keeps them (RON), and those of before the
    /// profiles read.
    #[test]
    fn profiles_are_kept_in_the_settings() {
        let p = ExportProfile { name: "Server".into(), folder: "/x/saves".into(), border: Border::At { center: [8.0, -8.0], size: 512.0 }, instance: Some(InstanceRef { dir: "/x".into(), name: "X".into() }), ..Default::default() };
        let w = crate::world_export::WorldExport { profiles: vec![p.clone(), ExportProfile { border: Border::Map, name: free_name(std::slice::from_ref(&p), "Server"), ..p.clone() }], profile: Some("Server".into()), ..Default::default() };
        assert_eq!(w.profiles[1].name, "Server 2");
        let text = serde_json::to_string(&w).unwrap();
        assert_eq!(serde_json::from_str::<crate::world_export::WorldExport>(&text).unwrap(), w);
        let old: crate::world_export::WorldExport = serde_json::from_str(r#"{"folder":"/x","version":"1.21.11","detect":true,"template":"{name}"}"#).unwrap();
        assert!(old.profiles.is_empty() && old.default_rules.is_none());
    }
}
