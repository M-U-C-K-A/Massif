//! The new program made ready beside the old one, put in its place once
//! Massif has quit, and the old one put back if the new one does not start.
//!
//! In the working folder:
//!
//! - `download`: the release's file, while it comes;
//! - `new/`: what it unpacks to;
//! - `old/`: a second copy of each file about to be replaced, from which the
//!   helper runs. (A Mac app is exchanged with `new/` whole, in one step of
//!   the disk: the old one is then in `new/`, and `old/` is not used.)
//! - `aside/`: on Windows, libraries another program had open;
//! - `journal.json`: the phase under way. Removed first when all is done:
//!   a working folder without one holds nothing that matters.
//!
//! The program itself is replaced last, by a rename that leaves the old file
//! or the new one at every instant: whenever the power goes, a Massif that
//! starts is where the user's shortcut points, and it goes on from the
//! journal.

use crate::archive::{self, Placed};
use crate::disk;
use crate::install::{Install, Kind};
use crate::{Cannot, Fail, locks, plug};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// The argument that has a program say its version and end: `Massif 1.6.1`.
/// Every release must answer it, or the ones before it will not take it.
pub const VERSION_FLAG: &str = "--version";
/// The argument that makes a program the helper: the working folder follows,
/// then the folder of the locks and log, then `open` or `quiet`, then the
/// map to open, if any.
pub const FINISH_FLAG: &str = "--finish-update";

/// The starts of a new version that may end before it is known to work,
/// when nobody watches them.
const STARTS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// All is in `new/`, checked: to be put in place when Massif quits.
    Ready,
    /// Files are being put in place.
    Placing,
    /// In place, and not known to start yet.
    Trial,
    /// The old ones are being put back.
    PuttingBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Item {
    #[serde(flatten)]
    new: Placed,
    /// Whether a file of this name was there before, and is in `old/`.
    replaces: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub phase: Phase,
    kind: Kind,
    root: PathBuf,
    program: String,
    pub from: String,
    pub to: String,
    /// Starts of the new version so far, or of recoveries that did not end.
    starts: u32,
    items: Vec<Item>,
}

/// An update that did not work out, kept for the next start to tell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub version: String,
    pub why: String,
    /// Whether the user was told.
    #[serde(default)]
    pub told: bool,
}

impl Failure {
    fn path(state: &Path) -> PathBuf {
        state.join("update-failed.json")
    }

    pub fn read(state: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(Self::path(state)).ok()?).ok()
    }

    pub fn write(&self, state: &Path) {
        let _ = fs::create_dir_all(state);
        let _ = disk::write(&Self::path(state), &serde_json::to_vec_pretty(self).unwrap_or_default());
    }

    pub fn forget(state: &Path) {
        let _ = fs::remove_file(Self::path(state));
    }
}

/// A line in `update.log`, beside `startup.log`.
pub fn note(state: &Path, what: &str) {
    let path = state.join("update.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 200_000) {
        let _ = fs::remove_file(&path);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = fs::create_dir_all(state).and_then(|_| File::options().append(true).create(true).open(path)) {
        let _ = writeln!(f, "{now} [{}] {what}", std::process::id());
    }
}

impl Journal {
    fn path(work: &Path) -> PathBuf {
        work.join("journal.json")
    }

    pub fn read(work: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(Self::path(work)).ok()?).ok()
    }

    fn write(&self, work: &Path) -> Result<(), Fail> {
        plug::step("the journal written");
        let path = Self::path(work);
        disk::write(&path, &serde_json::to_vec_pretty(self).expect("a journal is plain")).map_err(|e| Fail::at(&path, &e))
    }

    fn turn(&mut self, phase: Phase, work: &Path) -> Result<(), Fail> {
        self.phase = phase;
        self.starts = 0;
        self.write(work)
    }

    /// The program at the place of the one running.
    fn program_in(&self, root: &Path) -> PathBuf {
        root.join(&self.program)
    }

    /// Whether the file or link at `path` is `new`.
    fn is(new: &Placed, path: &Path) -> bool {
        match &new.link {
            Some(target) => fs::read_link(path).is_ok_and(|t| t == Path::new(target)),
            None => !path.is_symlink() && File::open(path).and_then(|mut f| disk::sha256(&mut f)).is_ok_and(|h| h == new.sha256),
        }
    }

    /// Whether the new version's files are all in `root`.
    fn all_in(&self, root: &Path) -> bool {
        self.items.iter().all(|i| Self::is(&i.new, &root.join(&i.new.path)))
    }

    /// A program of the old version, to run as the helper.
    fn old_program(&self, work: &Path) -> PathBuf {
        if self.kind == Kind::MacApp {
            let item = self.items.iter().find(|i| i.new.path == self.program);
            let there = self.program_in(&self.root);
            // Exchanged already: the old app is in the working folder.
            if item.is_some_and(|i| Self::is(&i.new, &there)) { self.program_in(&work.join("new")) } else { there }
        } else {
            self.program_in(&work.join("old"))
        }
    }
}

/// Remove the working folder, its journal first. What another program still
/// has open (on Windows) stays for the next start to remove.
fn clear(work: &Path) {
    let _ = fs::remove_file(Journal::path(work));
    plug::step("the working folder removed");
    if fs::remove_dir_all(work).is_err()
        && let Ok(entries) = fs::read_dir(work)
    {
        for entry in entries.flatten() {
            let _ = fs::remove_dir_all(entry.path()).or_else(|_| fs::remove_file(entry.path()));
        }
        // On Windows a folder stops at the first file it cannot remove.
        if let Ok(entries) = fs::read_dir(work.join("old")) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Let go of an update made ready, or of what one left.
pub fn discard(install: &Install) {
    if install.work.is_dir() {
        clear(&install.work);
    }
}

/// An empty working folder, and where the download goes in it.
pub fn begin(install: &Install) -> Result<PathBuf, Fail> {
    discard(install);
    let work = &install.work;
    fs::create_dir_all(work).map_err(|e| Fail::at(work, &e))?;
    for part in ["new", "old"] {
        if work.join(part).exists() {
            return Err(Fail::Disk(format!("{} is still in use", work.join(part).display())));
        }
    }
    Ok(work.join("download"))
}

/// Make the update ready from its file, whose digest was checked: unpacked,
/// tried, and what it replaces copied. The program in place is not touched.
pub fn stage(install: &Install, download: &Path, from: &str, to: &str, stop: &AtomicBool) -> Result<(), Fail> {
    let work = &install.work;
    let new = work.join("new");
    let result = (|| {
        let placed = if install.kind == Kind::AppImage {
            fs::create_dir(&new).map_err(|e| Fail::at(&new, &e))?;
            let path = new.join(&install.program);
            let disk = |e: std::io::Error| Fail::at(&path, &e);
            fs::rename(download, &path).map_err(disk)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(disk)?;
            }
            let sha256 = File::open(&path).and_then(|mut f| disk::sha256(&mut f)).map_err(disk)?;
            disk::sync_dir(&new);
            vec![Placed { path: install.program.clone(), sha256, link: None }]
        } else {
            let placed = archive::unpack(download, &new, stop)?;
            let _ = fs::remove_file(download);
            placed
        };
        if !placed.iter().any(|p| p.path == install.program && p.link.is_none()) {
            return Err(Fail::BadArchive(format!("no {} in it", install.program)));
        }
        if install.kind == Kind::MacApp {
            signature(&new)?;
        }
        plug::step("the new program tried");
        try_program(&new.join(&install.program), to)?;
        let mut items: Vec<Item> = placed.into_iter().map(|new| Item { new, replaces: false }).collect();
        if install.kind != Kind::MacApp {
            let old = work.join("old");
            for item in &mut items {
                let there = install.root.join(&item.new.path);
                let copy = old.join(&item.new.path);
                let disk = |e: std::io::Error| Fail::at(&copy, &e);
                plug::step("an old file copied");
                fs::create_dir_all(copy.parent().unwrap_or(&old)).map_err(disk)?;
                if let Ok(target) = fs::read_link(&there) {
                    archive::link(&target.to_string_lossy(), &copy).map_err(disk)?;
                    item.replaces = true;
                } else if there.is_dir() {
                    return Err(Fail::Disk(format!("{} is a folder", there.display())));
                } else if there.exists() {
                    disk::second_copy(&there, &copy).map_err(disk)?;
                    item.replaces = true;
                }
                disk::sync_dir(copy.parent().unwrap_or(&old));
            }
            if !items.iter().any(|i| i.new.path == install.program && i.replaces) {
                return Err(Fail::Disk(format!("{} is not there any more", install.root.join(&install.program).display())));
            }
        }
        // The program last: until then, the one that starts is the old one.
        items.sort_by_key(|i| i.new.path == install.program);
        disk::sync_dir(work);
        let journal = Journal { phase: Phase::Ready, kind: install.kind, root: install.root.clone(), program: install.program.clone(), from: from.into(), to: to.into(), starts: 0, items };
        journal.write(work)
    })();
    if result.is_err() {
        clear(work);
    }
    result
}

/// Whether macOS will run the app in `bundle`: Apple silicon runs nothing
/// whose signature, ad hoc as it is, does not match its files.
fn signature(bundle: &Path) -> Result<(), Fail> {
    let said = Command::new("/usr/bin/codesign").args(["--verify", "--strict", "--deep"]).arg(bundle).stdin(Stdio::null()).output();
    match said {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(Fail::DoesNotRun(format!("its signature is not valid: {}", String::from_utf8_lossy(&out.stderr).trim()))),
        // Without the tool, running it says as much.
        Err(_) => Ok(()),
    }
}

/// Run the new program once, for it to say its version.
fn try_program(program: &Path, version: &str) -> Result<(), Fail> {
    let not = |why: String| Fail::DoesNotRun(why);
    let mut command = Command::new(program);
    command.arg(VERSION_FLAG).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    plain_environment(&mut command);
    // Written a moment ago: a program another thread starts just now can
    // hold it open for an instant ("text file busy").
    let mut child = (0..50)
        .find_map(|_| match command.spawn() {
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(26) => {
                std::thread::sleep(Duration::from_millis(20));
                None
            }
            done => Some(done),
        })
        .unwrap_or_else(|| command.spawn())
        .map_err(|e| not(e.to_string()))?;
    let mut out = child.stdout.take().expect("piped");
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut std::io::Read::take(&mut out, 1000), &mut text);
        text
    });
    // An antivirus reads a new program whole before it lets it run.
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > Duration::from_secs(90) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(not("it did not answer".into()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(not(e.to_string())),
        }
    };
    let said = said.join().unwrap_or_default();
    if !status.success() {
        return Err(not(format!("it ended with {status}")));
    }
    if said.trim() != format!("Massif {version}") {
        return Err(not(format!("it says it is {:?}, not Massif {version}", said.trim())));
    }
    Ok(())
}

/// What an AppImage's runtime and Massif's own choice of a graphics API
/// leave in the environment is not for the program started next.
fn plain_environment(command: &mut Command) {
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "WGPU_BACKEND"] {
        command.env_remove(name);
    }
}

/// Start the helper, which waits for this Massif, and any other, to quit;
/// then puts the update in place, and opens it if `open`, with `map`.
pub fn finish_after_quit(install: &Install, state: &Path, open: bool, map: Option<&Path>) -> Result<(), Fail> {
    let journal = Journal::read(&install.work).ok_or_else(|| Fail::Disk("nothing is ready".into()))?;
    help(&journal, &install.work, state, open, map)
}

fn help(journal: &Journal, work: &Path, state: &Path, open: bool, map: Option<&Path>) -> Result<(), Fail> {
    let program = journal.old_program(work);
    let mut command = Command::new(&program);
    command.arg(FINISH_FLAG).arg(work).arg(state).arg(if open { "open" } else { "quiet" }).args(map);
    // Not in the folders it moves.
    command.current_dir(state).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    plain_environment(&mut command);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    note(state, &format!("{} to {}: the helper starts from {}", journal.from, journal.to, program.display()));
    command.spawn().map(drop).map_err(|e| Fail::at(&program, &e))
}

/// The helper: called by the program for [`FINISH_FLAG`], with what follows
/// it.
pub fn finish(args: &[std::ffi::OsString]) {
    let [work, state, open, rest @ ..] = args else { return };
    let (work, state, open, map) = (Path::new(work), Path::new(state), open == "open", rest.first().map(PathBuf::from));
    let Some(mut journal) = Journal::read(work) else {
        note(state, "no journal: nothing to do");
        return;
    };
    let Some(alone) = locks::alone(state, Duration::from_secs(60)) else {
        // Another Massif is open: it is put in place when the last one quits.
        note(state, "another Massif is open: not put in place yet");
        if open {
            let _ = launch(&journal, map.as_deref());
        }
        return;
    };
    // As it is now that nobody else writes it.
    if let Some(now) = Journal::read(work) {
        journal = now;
    }
    let mut done = go_on(&mut journal, work, state);
    drop(alone);
    if !open {
        return;
    }
    if done {
        note(state, &format!("opening {}", journal.to));
        done = match launch(&journal, map.as_deref()) {
            Ok(child) => watch(child, work, state),
            Err(e) => {
                note(state, &format!("not opened: {e}"));
                false
            }
        };
        if done {
            return;
        }
        // It did not start: back to the one before.
        let Some(_alone) = locks::alone(state, Duration::from_secs(20)) else { return };
        let why = "it closed before its window opened";
        if journal.turn(Phase::PuttingBack, work).is_err() {
            return;
        }
        put_back(&journal, work, state, why);
    }
    note(state, &format!("opening {}", journal.from));
    if let Err(e) = launch(&journal, map.as_deref()) {
        note(state, &format!("not opened: {e}"));
    }
}

/// Go on from the journal's phase, no Massif running: `true` once the new
/// version is in place, `false` if the old one is.
fn go_on(journal: &mut Journal, work: &Path, state: &Path) -> bool {
    let new = work.join("new");
    match journal.phase {
        Phase::Trial => return true,
        Phase::PuttingBack => {
            put_back(journal, work, state, "it did not start");
            return false;
        }
        Phase::Ready => {
            // As it was when it was tried.
            if !journal.all_in(&new) {
                note(state, "what was ready is damaged: dropped");
                clear(work);
                return false;
            }
            if let Err(e) = journal.turn(Phase::Placing, work) {
                note(state, &format!("not put in place: {e}"));
                return false;
            }
        }
        Phase::Placing => note(state, "going on with an update that was cut short"),
    }
    match place(journal, work) {
        Ok(()) => {
            register(&journal.root, journal.kind);
            note(state, &format!("{} is in place", journal.to));
            journal.turn(Phase::Trial, work).is_ok()
        }
        Err(e) => {
            note(state, &format!("{} could not be put in place: {e}", journal.to));
            if journal.turn(Phase::PuttingBack, work).is_ok() {
                put_back(journal, work, state, &e.to_string());
            }
            false
        }
    }
}

/// Put the new files in place. Each is in `new/` or at its place already:
/// done again after a cut, it ends the same.
fn place(journal: &Journal, work: &Path) -> Result<(), Fail> {
    let new = work.join("new");
    if journal.kind == Kind::MacApp {
        if !journal.all_in(&journal.root) {
            plug::step("the apps exchanged");
            exchange(&new, &journal.root).map_err(|e| Fail::at(&journal.root, &e))?;
            sync_around(&journal.root, work);
        }
        return Ok(());
    }
    for (k, item) in journal.items.iter().enumerate() {
        let (from, to) = (new.join(&item.new.path), journal.root.join(&item.new.path));
        if !from.exists() && !from.is_symlink() {
            if Journal::is(&item.new, &to) {
                continue;
            }
            return Err(Fail::Disk(format!("{} is not there any more", from.display())));
        }
        put(&from, &to, work, &format!("new{k}"), item.new.path == journal.program)?;
    }
    if journal.all_in(&journal.root) { Ok(()) } else { Err(Fail::Disk("the new files are not as they were unpacked".into())) }
}

/// Rename `from` to `to`. A library or a second program that something else
/// runs or reads (on Windows: Explorer the thumbnails, an assistant
/// massif-cli) is moved out of the way first; `main`, the program, never is.
fn put(from: &Path, to: &Path, work: &Path, aside: &str, main: bool) -> Result<(), Fail> {
    plug::step("a file put in place");
    let folder = to.parent().unwrap_or(to);
    let disk = |e: std::io::Error| Fail::at(to, &e);
    fs::create_dir_all(folder).map_err(disk)?;
    if let Err(e) = disk::replace(from, to, Duration::from_secs(if main { 15 } else { 1 })) {
        if main || !to.exists() || cfg!(not(windows)) {
            return Err(disk(e));
        }
        let out = work.join("aside");
        fs::create_dir_all(&out).map_err(disk)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        fs::rename(to, out.join(format!("{aside}-{now}"))).map_err(disk)?;
        disk::replace(from, to, Duration::from_secs(3)).map_err(disk)?;
    }
    disk::sync_dir(folder);
    Ok(())
}

/// Put the old version back, whatever part of the new one is in place, and
/// keep why for the next start to tell.
fn put_back(journal: &Journal, work: &Path, state: &Path, why: &str) {
    let result = (|| -> Result<(), Fail> {
        if journal.kind == Kind::MacApp {
            if journal.all_in(&journal.root) {
                plug::step("the apps exchanged back");
                exchange(&work.join("new"), &journal.root).map_err(|e| Fail::at(&journal.root, &e))?;
                sync_around(&journal.root, work);
            }
            return Ok(());
        }
        for (k, item) in journal.items.iter().enumerate() {
            let (kept, to) = (work.join("old").join(&item.new.path), journal.root.join(&item.new.path));
            if !item.replaces {
                // Not there before: removed, if it is the one put there.
                if Journal::is(&item.new, &to) {
                    plug::step("a new file removed");
                    let _ = fs::remove_file(&to);
                }
                continue;
            }
            // Never replaced, as one another program holds: nothing to do.
            if disk::same(&kept, &to) {
                continue;
            }
            // From a copy of the copy: the first stays until all is done.
            let again = work.join("again");
            let _ = fs::remove_file(&again);
            let disk = |e: std::io::Error| Fail::at(&kept, &e);
            match fs::read_link(&kept) {
                Ok(target) => archive::link(&target.to_string_lossy(), &again).map_err(disk)?,
                Err(_) => disk::second_copy(&kept, &again).map_err(disk)?,
            }
            put(&again, &to, work, &format!("old{k}"), item.new.path == journal.program)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            register(&journal.root, journal.kind);
            note(state, &format!("{} was put back: {why}", journal.from));
            Failure { version: journal.to.clone(), why: why.into(), told: false }.write(state);
            clear(work);
        }
        // The journal stays: the next start tries again.
        Err(e) => note(state, &format!("{} could not be put back: {e}", journal.from)),
    }
}

fn sync_around(root: &Path, work: &Path) {
    disk::sync_dir(work);
    if let Some(folder) = root.parent() {
        disk::sync_dir(folder);
    }
}

/// Exchange two folders of a disk in one step: APFS does.
fn exchange(a: &Path, b: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(std::io::Error::other);
        let (a, b) = (c(a)?, c(b)?);
        // SAFETY: two paths that outlive the call, each ended by a NUL.
        if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (a, b);
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Whether the app at `root` can be exchanged with one in `work`, which is
/// there.
pub(crate) fn can_exchange(root: &Path, work: &Path) -> Result<(), Cannot> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(root.as_os_str().as_bytes()).map_err(|_| Cannot::ReadOnly)?;
        // SAFETY: a path that outlives the call, ended by a NUL.
        if unsafe { libc::access(c.as_ptr(), libc::W_OK) } != 0 {
            return Err(Cannot::ReadOnly);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = root;
    let pair = [work.join(format!("a{}", std::process::id())), work.join(format!("b{}", std::process::id()))];
    let made = pair.iter().all(|p| fs::create_dir(p).is_ok());
    let works = made && exchange(&pair[0], &pair[1]).is_ok();
    for p in &pair {
        let _ = fs::remove_dir(p);
    }
    if works { Ok(()) } else { Err(Cannot::Disk) }
}

/// Tell macOS that the app at `root` is another: its file types and its
/// Quick Look extension are read again. (On Windows Massif registers its own
/// each time it starts.)
fn register(root: &Path, kind: Kind) {
    if kind == Kind::MacApp && cfg!(target_os = "macos") {
        let _ = Command::new("/usr/bin/touch").arg(root).status();
        let tool = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
        let _ = Command::new(tool).arg("-f").arg(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

/// The home folder of the user's account, whatever the environment says.
#[cfg(unix)]
fn own_home() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    // SAFETY: read at once, in a helper that has one thread.
    unsafe {
        let user = libc::getpwuid(libc::getuid());
        (!user.is_null() && !(*user).pw_dir.is_null()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(std::ffi::CStr::from_ptr((*user).pw_dir).to_bytes())))
    }
}

#[cfg(not(unix))]
fn own_home() -> Option<PathBuf> {
    None
}

/// Open the Massif in place.
fn launch(journal: &Journal, map: Option<&Path>) -> std::io::Result<Child> {
    let mut command = if journal.kind == Kind::MacApp && cfg!(target_os = "macos") {
        // As the Dock would. It ends with the app.
        let mut open = Command::new("/usr/bin/open");
        open.args(["-n", "-W"]);
        // An app is opened with the session's surroundings, not these: a
        // Massif run with a home folder of its own goes on with that one.
        if let Some(home) = std::env::var_os("HOME").filter(|h| Some(Path::new(h)) != own_home().as_deref()) {
            let mut said = std::ffi::OsString::from("HOME=");
            said.push(home);
            open.arg("--env").arg(said);
        }
        open.arg(&journal.root);
        if map.is_some() {
            open.arg("--args");
        }
        open
    } else {
        Command::new(journal.program_in(&journal.root))
    };
    command.args(map).current_dir(&journal.root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    plain_environment(&mut command);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

/// Whether the new version starts: it says so by [`works`], which removes
/// the journal. `false` once it has ended without a word, and no other took
/// its place (Massif may start itself again with another graphics API).
fn watch(mut child: Child, work: &Path, state: &Path) -> bool {
    let started = Instant::now();
    let mut gone: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        if Journal::read(work).is_none() {
            note(state, "the new version works");
            return true;
        }
        let runs = matches!(child.try_wait(), Ok(None)) || !locks::none_runs(state);
        if runs {
            gone = None;
        } else if gone.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(4) {
            note(state, "the new version closed before it was known to work");
            return false;
        }
        if started.elapsed() > Duration::from_secs(180) {
            // There, but slow: left to itself. Its next starts are counted.
            note(state, "the new version is slow to start: not watched any more");
            return true;
        }
    }
}

/// What a start finds of an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtStart {
    /// Nothing: Massif starts as ever.
    Nothing,
    /// This version is waiting to be put in place.
    Ready(String),
    /// This is the first start of a version just put in place, from this
    /// one: [`works`] is to be called once it does.
    New { from: String },
    /// The helper goes on with an update that was cut short, and opens
    /// Massif: this process is to end at once.
    Leave,
}

/// Look at what an update left, as Massif starts: `running` is its version.
/// To be called once this Massif holds [`locks::Running`], for which it waited
/// if the helper was at work.
pub fn at_start(install: &Install, state: &Path, running: &str, map: Option<&Path>) -> AtStart {
    let work = &install.work;
    if install.kind == Kind::Deb || !work.is_dir() {
        return AtStart::Nothing;
    }
    let Some(mut journal) = Journal::read(work) else {
        // Left by one stopped while it came, unless it comes still.
        if locks::fetching(state).is_some() {
            clear(work);
        }
        return AtStart::Nothing;
    };
    if journal.root != install.root || journal.program != install.program {
        // The folder was moved or renamed since.
        clear(work);
        return AtStart::Nothing;
    }
    match journal.phase {
        Phase::Ready if journal.from == running => AtStart::Ready(journal.to),
        // Another version was put here by hand.
        Phase::Ready => {
            clear(work);
            AtStart::Nothing
        }
        Phase::Trial if journal.to != running => {
            // This is the old program, read before the new one took its
            // place: the new one is opened. Else another was put here by hand.
            let program = journal.items.iter().find(|i| i.new.path == journal.program);
            if program.is_some_and(|i| Journal::is(&i.new, &journal.program_in(&journal.root))) && help(&journal, work, state, true, map).is_ok() {
                return AtStart::Leave;
            }
            clear(work);
            AtStart::Nothing
        }
        Phase::Trial => {
            journal.starts += 1;
            if journal.starts > STARTS {
                note(state, &format!("{} did not get to work in {STARTS} starts", journal.to));
                if journal.turn(Phase::PuttingBack, work).is_ok() && help(&journal, work, state, true, map).is_ok() {
                    return AtStart::Leave;
                }
                return AtStart::Nothing;
            }
            let _ = journal.write(work);
            AtStart::New { from: journal.from }
        }
        Phase::Placing | Phase::PuttingBack => {
            journal.starts += 1;
            // Tried again a few times; then Massif opens as it is.
            if journal.starts <= 3 && journal.write(work).is_ok() && help(&journal, work, state, true, map).is_ok() {
                return AtStart::Leave;
            }
            note(state, "an update cut short could not be ended: opening as it is");
            AtStart::Nothing
        }
    }
}

/// This Massif, new here, works: the old one is let go of. What Windows
/// still holds is tried again for `patience`, then left to the next start.
pub fn works(install: &Install, patience: Duration) {
    let started = Instant::now();
    loop {
        clear(&install.work);
        if !install.work.is_dir() || started.elapsed() >= patience {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
