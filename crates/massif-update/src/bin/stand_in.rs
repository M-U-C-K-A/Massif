//! A stand-in for Massif in tests/whole.rs: it starts, updates itself and
//! ends as Massif does, without a window. A file beside it says which
//! version it is, `stand-in.txt` (in Contents/Resources on macOS): the
//! version, then how it behaves.
//!
//! - `fine`: it starts and works;
//! - `mute`: it does not say its version;
//! - `crash`: it says its version, and ends as soon as it starts.

use massif_update::swap::{self, AtStart, FINISH_FLAG, VERSION_FLAG};
use massif_update::{Install, locks, plug};
use std::path::PathBuf;

fn main() {
    let exe = std::env::current_exe().unwrap();
    let folder = exe.parent().unwrap();
    let about = [folder.join("stand-in.txt"), folder.join("../Resources/stand-in.txt")].iter().find_map(|p| std::fs::read_to_string(p).ok()).expect("stand-in.txt");
    let (version, manner) = about.trim().split_once(' ').unwrap();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(n) = std::env::var("PULL_THE_PLUG").ok().and_then(|n| n.parse().ok()) {
        plug::pull_at(n);
    }
    if args.first().is_some_and(|a| a == VERSION_FLAG) {
        if manner != "mute" {
            println!("Massif {version}");
        }
        return;
    }
    if args.first().is_some_and(|a| a == FINISH_FLAG) {
        return swap::finish(&args[1..]);
    }
    let install = Install::here().unwrap();
    // macOS gives an app no variable of the terminal's: the folder is told
    // beside the app.
    let state = std::env::var_os("STATE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::fs::read_to_string(install.root.with_file_name("state.txt")).unwrap()));
    let map = args.first().map(PathBuf::from);
    if args.first().is_some_and(|a| a == "--stage") {
        let download = swap::begin(&install).unwrap();
        std::fs::copy(&args[1], &download).unwrap();
        swap::stage(&install, &download, version, args[2].to_str().unwrap(), &Default::default()).unwrap();
        return;
    }
    let _running = locks::Running::hold(&state);
    if manner == "crash" {
        // As one whose own code runs, up to the graphics card's.
        if swap::at_start(&install, &state, version, map.as_deref()) == AtStart::Leave {
            return;
        }
        std::process::exit(3);
    }
    let found = swap::at_start(&install, &state, version, map.as_deref());
    if found == AtStart::Leave {
        return;
    }
    let line = format!("{version} {found:?} {}\n", map.map(|m| m.display().to_string()).unwrap_or_default());
    use std::io::Write;
    std::fs::File::options().append(true).create(true).open(state.join("starts.txt")).unwrap().write_all(line.as_bytes()).unwrap();
    if let AtStart::New { .. } = found {
        swap::works(&install, std::time::Duration::from_secs(10));
    }
    if let Some(how) = std::env::var_os("QUIT") {
        // SAFETY: no other thread runs. The next one only starts.
        unsafe { std::env::remove_var("QUIT") };
        if std::env::var_os("STAY").is_some() {
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        swap::finish_after_quit(&install, &state, how == "open", Some(std::path::Path::new("/maps/My map.massif"))).unwrap();
    }
}
