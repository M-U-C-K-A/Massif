//! Massif updating itself (the work is `massif-update`'s): what this build
//! can do, the new version fetched in the background, and put in place when
//! Massif quits. The user is asked before anything is downloaded, unless
//! Settings ▸ Updates says otherwise; unsaved work is asked about as by any
//! quit; and only a release's own build replaces itself.

use crate::update::{RUNNING, Release};
use massif_update::swap::{self, AtStart, FINISH_FLAG, Failure, VERSION_FLAG};
use massif_update::{Cannot, Fail, Install, Kind, Source, fetch, locks};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Whether release.yml built this for a release.
pub const RELEASE: bool = option_env!("MASSIF_RELEASE").is_some();

/// The port of the server that builds of the tests of whole updates ask in
/// place of GitHub (tools/update_check.py). Set when the program is built,
/// never read from its surroundings; a test keeps it out of release.yml.
pub fn test_port() -> Option<u16> {
    option_env!("MASSIF_UPDATE_TEST_PORT").and_then(|p| p.parse().ok())
}

/// What such a build is told to do by itself, in a file beside its log:
/// `restart`, `save` (as restart, with changes that are saved first), `quit`
/// or `crash 1.6.0`, which that version does as it starts; anything else as `restart`.
///
/// A published build does the two that the user's own clicks do, `restart`
/// and `quit`, when `MASSIF_UPDATE_DRIVE` says so: what is downloaded and how
/// it is checked is the same. So the real files are tried from one release to
/// the next (tools/update_check.py published).
fn test_drive() -> Option<String> {
    if test_port().is_none() {
        return std::env::var("MASSIF_UPDATE_DRIVE").ok().filter(|d| d == "restart" || d == "quit");
    }
    std::fs::read_to_string(crate::startup::log_dir()?.join("update-test.txt")).ok().map(|s| s.trim().to_owned())
}

fn source() -> Source {
    test_port().map_or_else(|| Source::github(crate::update::REPOSITORY), Source::loopback)
}

/// What the start of this process found, for the app it opens.
struct Begun {
    install: Result<Install, Cannot>,
    /// Held for as long as this Massif runs.
    running: Mutex<Option<locks::Running>>,
    found: AtStart,
}

static BEGUN: OnceLock<Begun> = OnceLock::new();

/// First thing of all: answer the version asked by an older Massif about to
/// be replaced, be the helper that replaces it, or look at what an update
/// left. `false` when this process has nothing more to do.
pub fn begin() -> bool {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.first() {
        Some(a) if a == VERSION_FLAG => {
            use std::io::Write;
            let _ = writeln!(std::io::stdout(), "Massif {RUNNING}");
            return false;
        }
        Some(a) if a == FINISH_FLAG => {
            swap::finish(&args[1..]);
            return false;
        }
        _ => {}
    }
    let install = if crate::preview::is() {
        Err(Cannot::Preview)
    } else if !RELEASE && test_port().is_none() {
        Err(Cannot::Development)
    } else {
        Install::here()
    };
    let (mut running, mut found) = (None, AtStart::Nothing);
    if let (Ok(install), Some(state)) = (&install, crate::startup::log_dir()) {
        running = locks::Running::hold(&state);
        let map = args.first().and_then(|p| std::path::absolute(p).ok());
        found = swap::at_start(install, &state, RUNNING, map.as_deref());
        if found == AtStart::Leave || test_drive() == Some(format!("crash {RUNNING}")) {
            return false;
        }
    }
    let _ = BEGUN.set(Begun { install, running: Mutex::new(running), found });
    true
}

/// The first frame was shown: a version new here works once it has stayed a
/// few seconds, and the one before is let go of.
pub fn started() {
    if let Some(Begun { install: Ok(install), found: AtStart::New { .. }, .. }) = BEGUN.get() {
        let _ = std::thread::Builder::new().name("massif update done".into()).spawn(|| {
            // Explorer or an antivirus may hold the old files a while.
            for _ in 0..20 {
                std::thread::sleep(Duration::from_secs(3));
                if FETCHES.load(Ordering::SeqCst) || !install.work.is_dir() {
                    return;
                }
                swap::works(install, Duration::ZERO);
            }
        });
    }
}

/// An update is being fetched, or was: the working folder is its.
static FETCHES: AtomicBool = AtomicBool::new(false);

/// How far a download is, told from its thread.
#[derive(Default)]
struct Progress {
    done: AtomicU64,
    /// It came whole: being checked and unpacked.
    checking: AtomicBool,
    stop: AtomicBool,
}

type Fetched = Result<(Release, Option<PathBuf>), Fail>;

/// Where the update is.
#[derive(Default)]
pub enum Step {
    #[default]
    Idle,
    Fetching(Fetching),
    /// Waiting for Massif to quit: its version.
    Ready(String),
    /// A package, for the system to install.
    Package(PathBuf),
    Failed(Fail),
}

pub struct Fetching {
    version: String,
    total: u64,
    progress: Arc<Progress>,
    answer: Receiver<Fetched>,
}

impl Fetching {
    /// The share come so far; none once it is being checked.
    pub fn share(&self) -> Option<f32> {
        (!self.progress.checking.load(Ordering::Relaxed)).then(|| self.done() as f32 / self.total.max(1) as f32)
    }

    pub fn done(&self) -> u64 {
        self.progress.done.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total
    }
}

/// What replaces this Massif, or why nothing does.
pub struct Installer {
    install: Result<Install, Cannot>,
    /// Whether its folder can be written was looked at.
    looked: bool,
    state: Option<PathBuf>,
    pub step: Step,
    /// The last update that did not work out here.
    pub failure: Option<Failure>,
    /// The version this one took the place of, once: to tell
    /// (see `whats_new`).
    pub new_from: Option<String>,
    /// Restart to Update was asked: Massif opens again once it is in place.
    restart: bool,
    /// The system is shutting down: not the moment.
    pub hold: bool,
    /// It was fetched by itself in this run: once is enough.
    by_itself: bool,
}

impl Default for Installer {
    /// One that replaces nothing: that of a build from the source.
    fn default() -> Self {
        Self { install: Err(Cannot::Development), looked: true, state: None, step: Step::Idle, failure: None, new_from: None, restart: false, hold: false, by_itself: false }
    }
}

impl Installer {
    /// That of the program running, as [`begin`] found it.
    pub fn of_this_start() -> Self {
        let Some(begun) = BEGUN.get() else { return Self::default() };
        let state = crate::startup::log_dir();
        let failure = state.as_deref().and_then(Failure::read).filter(|f| crate::update::Version::parse(&f.version) > crate::update::Version::parse(RUNNING));
        Self {
            install: begun.install.clone(),
            looked: false,
            step: if let AtStart::Ready(version) = &begun.found { Step::Ready(version.clone()) } else { Step::Idle },
            new_from: if let AtStart::New { from } = &begun.found { Some(from.clone()) } else { None },
            failure,
            state,
            ..Self::default()
        }
    }

    /// The kind of build this is, if it can be replaced.
    pub fn can(&mut self) -> Result<Kind, Cannot> {
        if !std::mem::replace(&mut self.looked, true)
            && let Ok(install) = &self.install
            && install.kind != Kind::Deb
            && !matches!(self.step, Step::Ready(_))
            && let Err(cannot) = install.writable()
        {
            self.install = Err(cannot);
        }
        self.install.as_ref().map(|i| i.kind).map_err(|c| *c)
    }

    /// The size of `release`'s file for this build, in bytes.
    pub fn size(&self, release: &Release) -> Option<u64> {
        let kind = self.install.as_ref().ok()?.kind;
        fetch::asset_for(&release.assets, kind, &release.version()?.to_string()).map(|a| a.size)
    }

    /// Whether `release` is waiting for Massif to quit.
    pub fn is_ready(&self, release: &Release) -> bool {
        matches!(&self.step, Step::Ready(v) if release.version().is_some_and(|r| r.to_string() == *v))
    }

    /// Fetch `release` in the background, and make it ready.
    pub fn fetch(&mut self, ctx: &egui::Context, release: &Release) {
        if matches!(self.step, Step::Fetching(_)) || self.can().is_err() {
            return;
        }
        let (Ok(install), Some(state)) = (self.install.clone(), self.state.clone()) else { return };
        FETCHES.store(true, Ordering::SeqCst);
        let progress = Arc::new(Progress::default());
        let (tx, answer) = std::sync::mpsc::channel();
        let version = release.version().map(|v| v.to_string()).unwrap_or_default();
        let (release, told, ctx) = (release.clone(), progress.clone(), ctx.clone());
        let total = self.size(&release).unwrap_or(0);
        let spawned = std::thread::Builder::new().name("massif update".into()).spawn(move || {
            let result = fetch_release(&install, &state, release, &told, &ctx);
            match &result {
                Ok((release, _)) => swap::note(&state, &format!("{} is ready", release.tag_name)),
                Err(e) => swap::note(&state, &format!("not ready: {e}")),
            }
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.step = match spawned {
            Ok(_) => Step::Fetching(Fetching { version, total, progress, answer }),
            Err(e) => Step::Failed(Fail::Disk(e.to_string())),
        };
    }

    /// Settings ▸ Updates ▸ Download it: once a run, and never again a
    /// version that did not start here.
    pub fn fetch_by_itself(&mut self, ctx: &egui::Context, release: &Release) {
        let version = release.version().map(|v| v.to_string());
        let failed = self.failure.as_ref().is_some_and(|f| Some(&f.version) == version.as_ref());
        if self.by_itself || failed || self.is_ready(release) || !matches!(self.step, Step::Idle | Step::Ready(_)) || !matches!(self.can(), Ok(k) if k != Kind::Deb) {
            return;
        }
        self.by_itself = true;
        self.fetch(ctx, release);
    }

    /// Stop the download; what came of it is deleted.
    pub fn stop(&mut self) {
        if let Step::Fetching(f) = &self.step {
            f.progress.stop.store(true, Ordering::Relaxed);
            self.step = Step::Idle;
        }
    }

    /// Let go of what is ready or coming (the version is skipped).
    pub fn forget(&mut self) {
        self.stop();
        if matches!(self.step, Step::Ready(_))
            && let Ok(install) = &self.install
        {
            swap::discard(install);
        }
        self.step = Step::Idle;
    }

    /// Take the download's end, once it came: the release fetched, which may
    /// be a newer one than the one told of.
    pub fn poll(&mut self) -> Option<Release> {
        let Step::Fetching(f) = &self.step else { return None };
        let (release, step) = match f.answer.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => (None, Step::Failed(Fail::Disk("the update stopped".into()))),
            Ok(Err(Fail::Stopped)) => (None, Step::Idle),
            Ok(Err(fail)) => (None, Step::Failed(fail)),
            Ok(Ok((release, file))) => {
                let version = release.version().map_or_else(|| f.version.clone(), |v| v.to_string());
                (Some(release), file.map_or(Step::Ready(version), Step::Package))
            }
        };
        self.step = step;
        release
    }

    /// Whether another Massif is open, under which nothing is replaced.
    pub fn others(&self) -> bool {
        BEGUN.get().and_then(|b| b.running.lock().ok().map(|r| r.as_ref().is_some_and(locks::Running::others))).unwrap_or(false)
    }

    /// Open again once quit.
    pub fn restart(&mut self) {
        self.restart = true;
    }

    /// Massif quits: what is ready is put in place by the helper, which waits
    /// for this process to end; then Massif opens again with `map` if that
    /// was asked.
    pub fn at_exit(&mut self, map: Option<&Path>) {
        self.stop();
        if let Some(Begun { install: Ok(install), found: AtStart::New { .. }, .. }) = BEGUN.get()
            && !matches!(self.step, Step::Ready(_))
        {
            // Closed by the user in its first seconds: it works.
            swap::works(install, Duration::ZERO);
        }
        if let (Step::Ready(_), Ok(install), Some(state), false) = (&self.step, &self.install, &self.state, self.hold)
            && let Err(e) = swap::finish_after_quit(install, state, self.restart, map)
        {
            swap::note(state, &format!("the helper did not start: {e}"));
        }
    }

    /// The failure of an update, told once.
    pub fn failure_to_tell(&mut self) -> Option<Failure> {
        let failure = self.failure.as_mut().filter(|f| !f.told)?;
        failure.told = true;
        if let Some(state) = &self.state {
            failure.write(state);
        }
        Some(failure.clone())
    }

    /// What the tests of whole updates have this Massif do next.
    pub fn driven(&mut self, offered: Option<&Release>) -> Option<Drive> {
        let what = test_drive()?;
        if offered.is_some() && let Err(cannot) = self.can() {
            if !std::mem::replace(&mut self.by_itself, true) && let Some(state) = &self.state {
                swap::note(state, &format!("cannot: {cannot:?}"));
            }
            return None;
        }
        match (&self.step, what.as_str()) {
            (Step::Idle, _) if offered.is_some_and(|r| self.failure.as_ref().is_none_or(|f| r.version().is_none_or(|v| v.to_string() != f.version))) => Some(Drive::Fetch),
            (Step::Ready(_), "quit") => Some(Drive::Quit),
            (Step::Ready(_), "save") => Some(Drive::Save),
            (Step::Ready(_), _) => Some(Drive::Restart),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn for_tests(install: Result<Install, Cannot>, step: Step) -> Self {
        Self { install, step, ..Self::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    Fetch,
    Restart,
    Save,
    Quit,
}

#[cfg(test)]
impl Fetching {
    pub fn for_tests(version: &str, done: u64, total: u64) -> Self {
        let progress = Arc::new(Progress::default());
        progress.done.store(done, Ordering::Relaxed);
        // Never answers: the sender lives on.
        let (tx, answer) = std::sync::mpsc::channel();
        std::mem::forget(tx);
        Self { version: version.to_owned(), total, progress, answer }
    }
}

/// On its thread: ask GitHub again for the release as it is now, bring its
/// file, and make it ready.
fn fetch_release(install: &Install, state: &Path, known: Release, progress: &Progress, ctx: &egui::Context) -> Fetched {
    if matches!(BEGUN.get(), Some(Begun { found: AtStart::New { .. }, .. })) {
        // A version new here is first known to work: what is kept of the one
        // before it goes, and its working folder is free.
        std::thread::sleep(Duration::from_secs(3));
        swap::works(install, Duration::ZERO);
    }
    let _alone = locks::fetching(state).ok_or(Fail::Busy)?;
    let cache = state.join("update.json");
    // The answer kept may be a day old, or an older Massif's, without files.
    let release = crate::update::check(crate::update::fetch_github, &cache, crate::update::now_secs()).filter(|r| r.is_newer_than(RUNNING)).unwrap_or(known);
    let file_of = |r: &Release| fetch::asset_for(&r.assets, install.kind, &r.version()?.to_string());
    let (release, asset) = match file_of(&release) {
        Some(asset) => (release, asset),
        None => {
            let other = crate::update::elsewhere(crate::update::fetch_github).ok_or(Fail::NoFile)?;
            let asset = file_of(&other).ok_or(Fail::NoFile)?;
            (other, asset)
        }
    };
    let version = release.version().ok_or(Fail::NoFile)?.to_string();
    let source = match &release.files {
        Some(files) => Source::elsewhere(files).ok_or(Fail::NoFile)?,
        None => source(),
    };
    let last = AtomicU64::new(0);
    let tell = |n: u64| {
        progress.done.store(n, Ordering::Relaxed);
        // A frame for each half per cent, not for each packet.
        if n - last.load(Ordering::Relaxed) > asset.size / 200 {
            last.store(n, Ordering::Relaxed);
            ctx.request_repaint();
        }
    };
    let agent = format!("Massif/{RUNNING}");
    if install.kind == Kind::Deb {
        let file = downloads().join(&asset.name);
        let part = file.with_extension("deb.part");
        fetch::download(&source, &release.tag_name, &asset, &part, &agent, &tell, &progress.stop)?;
        std::fs::rename(&part, &file).map_err(|e| Fail::at(&file, &e))?;
        return Ok((release, Some(file)));
    }
    let download = swap::begin(install)?;
    let result = fetch::download(&source, &release.tag_name, &asset, &download, &agent, &tell, &progress.stop).and_then(|()| {
        progress.checking.store(true, Ordering::Relaxed);
        ctx.request_repaint();
        swap::stage(install, &download, RUNNING, &version, &progress.stop)
    });
    // Stopped as it ended: nothing stays ready unasked.
    if result.is_err() || progress.stop.load(Ordering::Relaxed) {
        swap::discard(install);
    }
    result?;
    if progress.stop.load(Ordering::Relaxed) { Err(Fail::Stopped) } else { Ok((release, None)) }
}

/// The user's folder of downloads, where a package is found again.
fn downloads() -> PathBuf {
    let said = std::process::Command::new("xdg-user-dir").arg("DOWNLOAD").output().ok().filter(|o| o.status.success()).map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    let home = std::env::home_dir().unwrap_or_default();
    // The home folder is its answer when none was chosen.
    said.filter(|p| p.is_absolute() && p.is_dir() && *p != home).or_else(|| Some(home.join("Downloads")).filter(|p| p.is_dir())).unwrap_or(home)
}

/// Hand the package to the system, whose installer asks for the
/// administrator itself.
pub fn open_package(file: &Path) -> bool {
    std::process::Command::new("xdg-open").arg(file).stdin(std::process::Stdio::null()).spawn().is_ok()
}

/// Where the user was, to find it again after the restart: the map, what
/// each map area shows, and the 3D cameras. (The workspace is kept anyway.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub map: PathBuf,
    /// Each map area's middle and zoom.
    pub areas: Vec<(u64, [f64; 2], f32)>,
    pub cameras: std::collections::BTreeMap<String, massif_core::world::SavedCamera>,
}

impl Place {
    fn file() -> Option<PathBuf> {
        crate::startup::log_dir().map(|d| d.join("update-place.json"))
    }

    pub fn write(&self) {
        if let (Some(file), Ok(bytes)) = (Self::file(), serde_json::to_vec(self)) {
            let _ = std::fs::write(file, bytes);
        }
    }

    /// Read once: a later start is not one after an update.
    pub fn take() -> Option<Self> {
        let file = Self::file()?;
        let bytes = std::fs::read(&file).ok()?;
        let _ = std::fs::remove_file(file);
        serde_json::from_slice(&bytes).ok()
    }
}

/// Why this Massif does not replace itself, in the user's words.
pub fn cannot(why: Cannot) -> &'static str {
    match why {
        Cannot::Development => tr!("This Massif was built from its source: it does not replace itself."),
        Cannot::Preview => tr!("Massif Preview does not replace itself."),
        Cannot::Packaged => tr!("This Massif came from a package manager, which updates it."),
        Cannot::Translocated => tr!("macOS runs this Massif from a temporary place: move Massif to your Applications folder, open it from there, and it can update itself."),
        Cannot::ReadOnly => tr!("Massif cannot write in the folder it is in (a disk image, or a folder kept for the administrator): move it to a folder of yours, and it can update itself."),
        Cannot::Alone => tr!("Massif is not in the folder it came in, and cannot replace itself there."),
        Cannot::Disk => tr!("The disk Massif is on cannot replace an app safely: on the Mac's own disk, it can update itself."),
    }
}

/// Why the update stopped, in the user's words.
pub fn failed(why: &Fail) -> String {
    match why {
        Fail::Stopped => String::new(),
        Fail::Offline(_) => tr!("GitHub could not be reached, or stopped answering. Check your connection and try again.").into(),
        Fail::Refused(status) => tr!("GitHub refused the download (status {status}). Try again later.", status),
        Fail::NoFile => tr!("This version has no file for your Massif yet. Try again later, or open its page.").into(),
        Fail::NotTheFile(_) | Fail::BadArchive(_) => tr!("What came is not the file GitHub describes: it was deleted, and your Massif was not changed.").into(),
        Fail::DoesNotRun(why) => tr!("The new version does not run on this computer ({why}). Your Massif was not changed.", why),
        Fail::DiskFull => tr!("There is not enough room on the disk: an update needs about 1 GB while it is made. Your Massif was not changed.").into(),
        Fail::Disk(why) => tr!("A file could not be written ({why}). Your Massif was not changed.", why),
        Fail::Busy => tr!("Another Massif is downloading the update already.").into(),
    }
}
