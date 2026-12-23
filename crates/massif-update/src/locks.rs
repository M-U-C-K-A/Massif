//! Which Massif is running, and which is fetching an update: locks the
//! system lets go of by itself when their process ends, however it ends.

use std::fs::File;
use std::path::Path;
use std::time::{Duration, Instant};

const RUNNING: &str = "running.lock";
const FETCHING: &str = "update.lock";

fn open(state: &Path, name: &str) -> Option<File> {
    let _ = std::fs::create_dir_all(state);
    File::options().read(true).write(true).create(true).truncate(false).open(state.join(name)).ok()
}

/// Held by each Massif for as long as it runs, together with the others.
#[derive(Debug)]
pub struct Running(File);

impl Running {
    /// `None` on a disk without locks.
    pub fn hold(state: &Path) -> Option<Self> {
        let file = open(state, RUNNING)?;
        file.lock_shared().ok()?;
        Some(Self(file))
    }

    /// Whether another Massif runs beside this one.
    pub fn others(&self) -> bool {
        let _ = self.0.unlock();
        let alone = self.0.try_lock().is_ok();
        let _ = self.0.unlock();
        let _ = self.0.lock_shared();
        !alone
    }
}

/// Whether no Massif runs now.
pub fn none_runs(state: &Path) -> bool {
    open(state, RUNNING).is_none_or(|f| f.try_lock().is_ok())
}

/// Wait until no Massif runs, `patience` at most, and keep any from starting
/// (its own hold waits) for as long as the answer is kept.
pub fn alone(state: &Path, patience: Duration) -> Option<File> {
    let file = open(state, RUNNING)?;
    let started = Instant::now();
    loop {
        if file.try_lock().is_ok() {
            return Some(file);
        }
        if started.elapsed() > patience {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Held by the one Massif that fetches an update or clears one away.
pub fn fetching(state: &Path) -> Option<File> {
    let file = open(state, FETCHING)?;
    file.try_lock().ok()?;
    Some(file)
}
