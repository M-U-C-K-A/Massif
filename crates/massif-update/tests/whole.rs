//! Whole updates, with real processes: a stand-in for Massif, installed as
//! Massif is on the system the tests run on, replaced by its next version;
//! then the same with the plug pulled before each step.

use massif_update::archive::make;
use massif_update::swap::{self, FINISH_FLAG, Failure, Journal, Phase};
use massif_update::{Fail, Install, Kind};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const STAND_IN: &str = env!("CARGO_BIN_EXE_massif-update-stand-in");
const OLD: &str = "1.6.0";
const NEW: &str = "1.6.1";

/// An app installed in a folder of its own, beside the user's things.
struct Place {
    dir: PathBuf,
    root: PathBuf,
    state: PathBuf,
}

/// The files of a version, as the release has them on this system.
fn release(version: &str, manner: &str) -> Vec<(String, Vec<u8>, u32)> {
    // Beside the tests where they run on another machine than the one they
    // were built on (tools/tests.py).
    let beside = std::env::current_exe().unwrap().with_file_name(Path::new(STAND_IN).file_name().unwrap());
    let program = std::fs::read(if beside.is_file() { &beside } else { Path::new(STAND_IN) }).unwrap();
    let about = format!("{version} {manner}").into_bytes();
    let (file, exe) = (0o100644, 0o100755);
    let own = |list: Vec<(&str, Vec<u8>, u32)>| list.into_iter().map(|(p, b, m)| (p.to_owned(), b, m)).collect::<Vec<_>>();
    if cfg!(target_os = "macos") {
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>io.github.m-u-c-k-a.massif-stand-in</string><key>CFBundleExecutable</key><string>massif</string><key>CFBundlePackageType</key><string>APPL</string><key>LSUIElement</key><true/><key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"#
        );
        // Signed as finish-app.sh does, then read back.
        let dir = temp(&format!("sign-{version}-{manner}"));
        let app = dir.join("Massif.app");
        let files = own(vec![("Contents/MacOS/massif", program, exe), ("Contents/Info.plist", plist.into_bytes(), file), ("Contents/Resources/stand-in.txt", about, file), ("Contents/Resources/README.md", format!("read me, {version}").into_bytes(), file)]);
        write_all(&app, &files);
        assert!(Command::new("codesign").args(["--force", "--sign", "-"]).arg(&app).output().unwrap().status.success());
        let mut out: Vec<_> = files.into_iter().map(|(p, _, m)| (std::fs::read(app.join(&p)).unwrap(), p, m)).map(|(b, p, m)| (p, b, m)).collect();
        let seal = "Contents/_CodeSignature/CodeResources";
        out.push((seal.into(), std::fs::read(app.join(seal)).unwrap(), file));
        std::fs::remove_dir_all(dir).unwrap();
        out
    } else if cfg!(windows) {
        own(vec![("Massif.exe", program.clone(), exe), ("massif-cli.exe", format!("cli {version}").into_bytes(), exe), ("MassifThumbnails.dll", format!("thumbnails {version}").into_bytes(), file), ("dxcompiler.dll", format!("shaders {version}").into_bytes(), file), ("README.md", format!("read me, {version}").into_bytes(), file), ("stand-in.txt", about, file)])
    } else {
        let mut files = own(vec![
            ("massif", program, exe),
            ("massif-cli", format!("cli {version}").into_bytes(), exe),
            ("massif.desktop", b"[Desktop Entry]".to_vec(), file),
            ("README.md", format!("read me, {version}").into_bytes(), file),
            ("stand-in.txt", about, file),
            ("lib/liba.so.2", format!("library {version}").into_bytes(), file),
            ("lib/liba.so", b"liba.so.2".to_vec(), 0o120777),
        ]);
        if version == NEW {
            files.push(("lib/libnew.so".into(), b"a library the old one had not".to_vec(), file));
        }
        files
    }
}

fn write_all(root: &Path, files: &[(String, Vec<u8>, u32)]) {
    for (path, bytes, mode) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if mode & 0o170000 == 0o120000 {
                std::os::unix::fs::symlink(std::str::from_utf8(bytes).unwrap(), path).unwrap();
                continue;
            }
            std::fs::write(&path, bytes).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode & 0o777)).unwrap();
        }
        #[cfg(not(unix))]
        {
            let _ = mode;
            std::fs::write(&path, bytes).unwrap();
        }
    }
}

fn temp(name: &str) -> PathBuf {
    // Two tests may make the same release at once.
    static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("massif-whole-{name}-{}-{}", std::process::id(), MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().map(|d| if cfg!(windows) { dir.clone() } else { d }).unwrap()
}

fn archive(version: &str, manner: &str) -> Vec<u8> {
    let top = if cfg!(target_os = "macos") { "Massif.app".to_owned() } else if cfg!(windows) { "Massif".to_owned() } else { format!("massif-{version}") };
    let files: Vec<(String, Vec<u8>, u32)> = release(version, manner).into_iter().map(|(p, b, m)| (format!("{top}/{p}"), b, m)).collect();
    let entries: Vec<make::Entry> = files.iter().map(|(p, b, m)| (p.as_str(), b.as_slice(), *m)).collect();
    if cfg!(any(target_os = "macos", windows)) { make::zip(&entries) } else { make::tar_gz(&entries) }
}

fn good_archive() -> &'static [u8] {
    static MADE: OnceLock<Vec<u8>> = OnceLock::new();
    MADE.get_or_init(|| archive(NEW, "fine"))
}

impl Place {
    fn new(name: &str) -> Self {
        static FILES: OnceLock<Vec<(String, Vec<u8>, u32)>> = OnceLock::new();
        let dir = temp(name);
        let root = dir.join(if cfg!(target_os = "macos") { "Massif.app" } else { "massif 1.6.0 é" });
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        write_all(&root, FILES.get_or_init(|| release(OLD, "fine")));
        std::fs::write(dir.join("state.txt"), state.to_str().unwrap()).unwrap();
        let place = Self { dir, root, state };
        std::fs::write(place.map(), b"the user's own map").unwrap();
        place
    }

    /// A map the user keeps in the program's folder (beside a Mac app).
    fn map(&self) -> PathBuf {
        if cfg!(target_os = "macos") { self.dir.join("My map.massif") } else { self.root.join("My map.massif") }
    }

    fn program(&self) -> PathBuf {
        self.root.join(if cfg!(target_os = "macos") { "Contents/MacOS/massif" } else if cfg!(windows) { "Massif.exe" } else { "massif" })
    }

    fn install(&self) -> Install {
        Install::locate(&self.program(), None).unwrap()
    }

    fn stage(&self, archive: &[u8]) -> Result<(), Fail> {
        let install = self.install();
        let download = swap::begin(&install)?;
        std::fs::write(&download, archive).unwrap();
        swap::stage(&install, &download, OLD, NEW, &Default::default())
    }

    fn run(&self, environment: &[(&str, &str)]) -> ExitStatus {
        Command::new(self.program()).env("STATE", &self.state).envs(environment.iter().copied()).status().unwrap()
    }

    fn starts(&self) -> Vec<String> {
        std::fs::read_to_string(self.state.join("starts.txt")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.state.join("update.log")).unwrap_or_default()
    }

    fn until(&self, what: &str, done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(60), "{what}: still not\n{}\n{:?}", self.log(), self.starts());
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// The version in place, all of its files checked against the release's.
    fn version(&self) -> String {
        let text = |p: &str| std::fs::read_to_string(self.root.join(p)).unwrap_or_default();
        let about = text(if cfg!(target_os = "macos") { "Contents/Resources/stand-in.txt" } else { "stand-in.txt" });
        let (version, manner) = about.split_once(' ').unwrap_or_else(|| panic!("no version\n{}", self.log()));
        let readme = text(if cfg!(target_os = "macos") { "Contents/Resources/README.md" } else { "README.md" });
        assert_eq!(readme, format!("read me, {version}"), "files of two versions\n{}", self.log());
        for (path, bytes, mode) in if manner == "fine" { release(version, manner) } else { Vec::new() } {
            let there = self.root.join(&path);
            if mode & 0o170000 == 0o120000 {
                assert_eq!(std::fs::read_link(&there).unwrap().to_str().unwrap().as_bytes(), bytes, "{path}");
            } else if !path.ends_with("CodeResources") && !(cfg!(target_os = "macos") && path.ends_with("massif")) {
                assert!(std::fs::read(&there).unwrap() == bytes, "{path} is not {version}'s\n{}", self.log());
            }
        }
        if cfg!(target_os = "macos") {
            assert!(Command::new("codesign").args(["--verify", "--strict", "--deep"]).arg(&self.root).status().unwrap().success(), "the signature");
        }
        assert_eq!(std::fs::read(self.map()).unwrap(), b"the user's own map");
        if !cfg!(target_os = "macos") {
            assert_eq!(self.root.join("lib/libnew.so").exists(), cfg!(target_os = "linux") && version == NEW);
        }
        version.to_owned()
    }

    /// Nothing left but the app, the user's map and the state.
    fn clean(&self) {
        self.until("the working folder goes", || {
            // Windows lets go of a program a moment after it ended.
            if !self.install().work.exists() {
                return true;
            }
            Journal::read(&self.install().work).is_none() && {
                let _ = self.run(&[]);
                !self.install().work.exists()
            }
        });
        let left: Vec<_> = std::fs::read_dir(&self.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| !["state", "state.txt", "Massif.app", "massif 1.6.0 é", "My map.massif"].contains(&n.as_str())).collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

#[test]
fn restarted_to_update() {
    let p = Place::new("restart");
    p.stage(good_archive()).unwrap();
    assert_eq!(p.version(), OLD, "nothing is touched before Massif quits");
    assert_eq!(Journal::read(&p.install().work).unwrap().phase, Phase::Ready);
    // It is a while quitting: the helper waits for it.
    assert!(p.run(&[("QUIT", "open"), ("STAY", "1")]).success());
    p.until("the new one starts", || p.starts().len() >= 2);
    let starts = p.starts();
    assert_eq!(starts[0], format!("{OLD} Ready({NEW:?}) "));
    assert_eq!(starts[1], format!("{NEW} New {{ from: {OLD:?} }} /maps/My map.massif"), "with its map");
    p.until("the helper is done", || p.log().contains("the new version works"));
    assert_eq!(p.version(), NEW);
    p.clean();
    assert_eq!(Failure::read(&p.state), None);
}

#[test]
fn put_in_place_at_the_next_quit_and_not_opened() {
    let p = Place::new("quit");
    p.stage(good_archive()).unwrap();
    assert!(p.run(&[("QUIT", "quiet")]).success());
    p.until("it is in place", || p.log().contains("is in place") && Journal::read(&p.install().work).is_some_and(|j| j.phase == Phase::Trial));
    assert_eq!(p.version(), NEW);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(p.starts().len(), 1, "not opened by itself");
    assert!(p.install().work.exists(), "the old one is kept until the new one starts");
    assert!(p.run(&[]).success());
    assert_eq!(p.starts()[1], format!("{NEW} New {{ from: {OLD:?} }} "));
    p.clean();
    assert!(p.run(&[]).success());
    assert_eq!(p.starts().last().unwrap(), &format!("{NEW} Nothing "));
}

#[test]
fn a_version_that_does_not_start_is_put_back() {
    let p = Place::new("crash");
    p.stage(&archive(NEW, "crash")).unwrap();
    assert!(p.run(&[("QUIT", "open")]).success());
    p.until("the old one is back", || p.starts().len() >= 2);
    assert_eq!(p.starts()[1], format!("{OLD} Nothing /maps/My map.massif"), "{}", p.log());
    assert_eq!(p.version(), OLD);
    assert_eq!(Failure::read(&p.state).map(|f| (f.version, f.told)), Some((NEW.to_owned(), false)));
    p.clean();
}

/// Put in place at a quit, and opened by the user later: nobody watches.
#[test]
fn a_version_that_never_starts_is_put_back_at_the_third_try() {
    let p = Place::new("crash-alone");
    p.stage(&archive(NEW, "crash")).unwrap();
    assert!(p.run(&[("QUIT", "quiet")]).success());
    p.until("it is in place", || Journal::read(&p.install().work).is_some_and(|j| j.phase == Phase::Trial));
    assert_eq!(p.run(&[]).code(), Some(3));
    assert_eq!(p.run(&[]).code(), Some(3));
    assert_eq!(p.run(&[]).code(), Some(0), "it leaves its place to the helper");
    p.until("the old one is back", || p.starts().len() >= 2);
    assert_eq!(p.version(), OLD);
    assert!(Failure::read(&p.state).is_some());
    p.clean();
}

#[test]
fn a_program_that_is_not_what_it_should_be_is_not_put_in_place() {
    let p = Place::new("refused");
    for (what, bytes, expected) in [
        ("does not say its version", archive(NEW, "mute"), "DoesNotRun"),
        ("is another version", archive("1.5.9", "fine"), "DoesNotRun"),
        ("is cut short", good_archive()[..good_archive().len() / 2].to_vec(), "BadArchive"),
        ("holds something else", make::zip(&[("Massif/a.txt", b"x", 0o100644)]), "BadArchive"),
    ] {
        let fail = p.stage(&bytes).unwrap_err();
        assert!(format!("{fail:?}").starts_with(expected), "{what}: {fail:?}");
        assert!(!p.install().work.exists(), "{what}: something was left");
        assert_eq!(p.version(), OLD);
    }
    #[cfg(target_os = "macos")]
    {
        // A file changed after it was signed.
        let mut files = release(NEW, "fine");
        files.iter_mut().find(|f| f.0.ends_with("README.md")).unwrap().1 = b"changed".to_vec();
        let named: Vec<_> = files.into_iter().map(|(p, b, m)| (format!("Massif.app/{p}"), b, m)).collect();
        let entries: Vec<make::Entry> = named.iter().map(|(p, b, m)| (p.as_str(), b.as_slice(), *m)).collect();
        assert!(matches!(p.stage(&make::zip(&entries)), Err(Fail::DoesNotRun(why)) if why.contains("signature")));
    }
}

#[test]
fn what_was_ready_and_is_damaged_is_dropped() {
    let p = Place::new("damaged");
    p.stage(good_archive()).unwrap();
    let work = p.install().work;
    let readme = if cfg!(target_os = "macos") { "new/Contents/Resources/README.md" } else { "new/README.md" };
    std::fs::write(work.join(readme), b"").unwrap();
    assert!(p.run(&[("QUIT", "open")]).success());
    p.until("the old one opens again", || p.starts().len() >= 2);
    assert_eq!(p.version(), OLD);
    p.clean();
}

#[test]
fn another_massif_open_puts_it_off() {
    let p = Place::new("two");
    p.stage(good_archive()).unwrap();
    let other = massif_update::locks::Running::hold(&p.state).unwrap();
    assert!(!other.others());
    assert!(p.run(&[("QUIT", "quiet")]).success());
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(p.version(), OLD, "not under the feet of the other");
    drop(other);
    p.until("it is in place", || Journal::read(&p.install().work).is_some_and(|j| j.phase == Phase::Trial));
    assert_eq!(p.version(), NEW);
}

/// The plug pulled before each step of making it ready: nothing was
/// touched, and the next start clears what was left.
#[test]
fn the_plug_pulled_while_it_is_made_ready() {
    let p = Place::new("plug-stage");
    let file = p.dir.join("state").join("archive");
    std::fs::write(&file, good_archive()).unwrap();
    for n in 1.. {
        let status = Command::new(p.program()).arg("--stage").arg(&file).arg(NEW).env("STATE", &p.state).env("PULL_THE_PLUG", n.to_string()).status().unwrap();
        assert_eq!(p.version(), OLD, "step {n}");
        if status.success() {
            assert!(n > 5, "{n} steps only");
            println!("{} steps", n - 1);
            break;
        }
        assert_eq!(status.code(), Some(99), "step {n}");
        assert!(p.run(&[]).success());
        assert!(!p.install().work.exists(), "step {n}: something was left");
    }
    assert_eq!(Journal::read(&p.install().work).unwrap().phase, Phase::Ready);
}

/// The plug pulled before each step of putting it in place, or of putting
/// the old one back: a Massif that starts is there at once, whichever; and
/// once it was started, its files are all of one version.
#[test]
fn the_plug_pulled_while_it_is_put_in_place() {
    for (manner, last) in [("fine", NEW), ("crash", OLD)] {
        let archive = if manner == "fine" { good_archive().to_vec() } else { archive(NEW, "crash") };
        let mut seen = std::collections::BTreeSet::new();
        for n in 1.. {
            let p = Place::new(&format!("plug-{manner}-{n}"));
            p.stage(&archive).unwrap();
            let work = p.install().work;
            let helper = if cfg!(target_os = "macos") { p.program() } else { work.join("old").join(p.program().file_name().unwrap()) };
            if manner == "crash" {
                // In place, and to be put back.
                assert!(Command::new(&helper).args([FINISH_FLAG.as_ref(), work.as_os_str(), p.state.as_os_str(), "quiet".as_ref()]).status().unwrap().success());
                let journal = std::fs::read_to_string(work.join("journal.json")).unwrap();
                std::fs::write(work.join("journal.json"), journal.replace("\"Trial\"", "\"PuttingBack\"")).unwrap();
            }
            let helper = if cfg!(target_os = "macos") && manner == "crash" { work.join("new/Contents/MacOS/massif") } else { helper };
            let status = Command::new(helper).args([FINISH_FLAG.as_ref(), work.as_os_str(), p.state.as_os_str(), "quiet".as_ref()]).env("PULL_THE_PLUG", n.to_string()).status().unwrap();
            // The program is there, whole, and runs.
            let said = Command::new(p.program()).arg("--version").output().unwrap_or_else(|e| panic!("{manner}, step {n}: no program: {e}"));
            assert!([OLD, NEW].iter().any(|v| String::from_utf8_lossy(&said.stdout).trim() == format!("Massif {v}")), "{manner}, step {n}");
            if status.success() {
                assert_eq!(p.version(), last);
                // A Mac's app is exchanged in one step.
                assert!(n > if cfg!(target_os = "macos") { 2 } else { 3 }, "{n} steps only");
                println!("{manner}: {} steps", n - 1);
                break;
            }
            assert_eq!(status.code(), Some(99), "{manner}, step {n}");
            // The user opens Massif again, and again if need be.
            for _ in 0..4 {
                let _ = p.run(&[]);
                p.until("nothing goes on", || massif_update::locks::alone(&p.state, Duration::ZERO).is_some());
                std::thread::sleep(Duration::from_millis(400));
                if !p.starts().is_empty() {
                    break;
                }
            }
            p.until("one starts", || !p.starts().is_empty());
            let version = p.version();
            assert!(p.starts().last().unwrap().starts_with(&version), "{manner}, step {n}: {:?}, {version} in place", p.starts());
            if manner == "crash" {
                assert_eq!(version, OLD, "step {n}");
            }
            seen.insert(version);
        }
        println!("{manner}: ended with {seen:?}");
    }
}

/// The system's file for an AppImage or a package is not this test's: their
/// names are checked in `install`, their replacement by tools/update_check.py.
#[test]
fn the_kind_is_this_system_s() {
    let p = Place::new("kind");
    let kind = p.install().kind;
    assert_eq!(kind, if cfg!(target_os = "macos") { Kind::MacApp } else if cfg!(windows) { Kind::WindowsFolder } else { Kind::LinuxFolder });
    assert_eq!(p.install().writable(), Ok(()));
    assert!(!p.install().work.exists(), "nothing left by asking");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = if cfg!(target_os = "macos") { &p.dir } else { &p.root };
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let read_only = p.install().writable();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root writes anywhere.
        if std::fs::metadata("/proc/self").map_or(true, |m| std::os::unix::fs::MetadataExt::uid(&m) != 0) {
            assert_eq!(read_only, Err(massif_update::Cannot::ReadOnly));
        }
    }
}

/// Libraries of Massif's that other programs hold while it is replaced:
/// loaded, as Explorer does the thumbnails', they are moved out of the way;
/// opened so that nobody may even rename them, the old version stays whole.
#[cfg(windows)]
#[test]
fn libraries_held_open() {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }
    // Any real library will do for the old version's.
    let real = std::fs::read(Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32\\version.dll")).unwrap();
    let held = ["MassifThumbnails.dll", "dxcompiler.dll"];
    for manner in ["fine", "crash"] {
        let p = Place::new(&format!("loaded-{manner}"));
        let mut modules = Vec::new();
        for name in held {
            let file = p.root.join(name);
            std::fs::write(&file, &real).unwrap();
            let wide: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: a system library's copy, its name ended by a zero.
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            assert!(!module.is_null(), "{}", std::io::Error::last_os_error());
            assert!(std::fs::write(&file, b"no").is_err(), "it is held");
            modules.push(module);
        }
        p.stage(&archive(NEW, manner)).unwrap();
        assert!(p.run(&[("QUIT", "open")]).success());
        p.until("the next one starts", || p.starts().len() >= 2);
        if manner == "fine" {
            p.until("the helper is done", || p.log().contains("the new version works"));
            assert_eq!(p.version(), NEW);
        } else {
            p.until("the old one is back", || p.log().contains("was put back"));
            assert!(held.iter().all(|n| std::fs::read(p.root.join(n)).unwrap() == real), "{}", p.log());
        }
        for module in modules {
            // SAFETY: loaded above, and used by nothing.
            unsafe { FreeLibrary(module) };
        }
        p.clean();
    }
    let p = Place::new("locked");
    p.stage(good_archive()).unwrap();
    // Read by a program that lets others read, and no more.
    let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(p.root.join("dxcompiler.dll")).unwrap();
    assert!(p.run(&[("QUIT", "open")]).success());
    p.until("the old one is open", || p.starts().len() >= 2);
    assert!(p.log().contains("was put back"), "{}", p.log());
    drop(lock);
    assert_eq!(p.version(), OLD, "whole, not files of two versions");
    p.clean();
}
