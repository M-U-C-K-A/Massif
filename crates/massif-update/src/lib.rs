//! Massif replaced by its next release, from inside Massif.
//!
//! 1. [`Install::find`] says what the program running is (a Mac app, a
//!    folder, an AppImage, a Debian package) and whether it can be replaced.
//! 2. [`fetch::download`] brings the release's file for it, from this
//!    repository's releases alone, over HTTPS, its size and SHA-256 checked
//!    against what GitHub's API gives.
//! 3. [`swap::stage`] unpacks it in a folder of its own beside the program,
//!    on the same disk, runs the new program once to have its version, and
//!    keeps a copy of what it will replace.
//! 4. Once Massif has quit, the *old* program, run as a helper
//!    ([`swap::finish`]), puts the new one in place by renames, each of which
//!    leaves the old file or the new one and never none; opens it if it was
//!    asked to; and puts the old one back if it does not start.
//!
//! A journal, written before each phase, says what was under way: after a
//! crash or a power cut, the next start ([`swap::at_start`]) goes on from
//! it. Nothing here asks for the administrator, and nothing outside the
//! program's own files is written, but for the working folder, removed.
//!
//! The crate stands alone (none of Massif's others) so that its tests, which
//! run whole updates with real processes, build in seconds on each system.

pub mod archive;
pub mod disk;
pub mod fetch;
pub mod install;
pub mod locks;
pub mod swap;

pub use fetch::{Asset, Source};
pub use install::{Cannot, Install, Kind};

use std::fmt;

/// Why an update stopped. The program in place is as it was, whichever it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// The user stopped it.
    Stopped,
    /// GitHub could not be reached, or stopped answering.
    Offline(String),
    /// GitHub answered with this status.
    Refused(u16),
    /// The release has no file for this kind of build, or no digest for it.
    NoFile,
    /// What came is not what GitHub says the file is.
    NotTheFile(String),
    /// The archive is not one of Massif's: a path out of its folder, say.
    BadArchive(String),
    /// The new program does not run on this computer.
    DoesNotRun(String),
    DiskFull,
    /// A file could not be read or written.
    Disk(String),
    /// Another Massif is fetching an update.
    Busy,
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fail::Stopped => write!(f, "stopped"),
            Fail::Offline(e) => write!(f, "GitHub could not be reached: {e}"),
            Fail::Refused(status) => write!(f, "GitHub answered with status {status}"),
            Fail::NoFile => write!(f, "the release has no file for this build, or no digest for it"),
            Fail::NotTheFile(e) => write!(f, "not the file GitHub describes: {e}"),
            Fail::BadArchive(e) => write!(f, "not an archive of Massif: {e}"),
            Fail::DoesNotRun(e) => write!(f, "the new program does not run: {e}"),
            Fail::DiskFull => write!(f, "the disk is full"),
            Fail::Disk(e) => write!(f, "{e}"),
            Fail::Busy => write!(f, "another Massif is fetching an update"),
        }
    }
}

impl std::error::Error for Fail {}

impl Fail {
    /// An error on the file or folder at `path`.
    pub fn at(path: &std::path::Path, e: &std::io::Error) -> Self {
        if disk::is_full(e) { Fail::DiskFull } else { Fail::Disk(format!("{}: {e}", path.display())) }
    }
}

/// Where a test pulls the plug: the process ends at once, nothing flushed or
/// closed, at the `n`th step the update goes through.
pub mod plug {
    use std::sync::atomic::{AtomicI64, Ordering};
    static LEFT: AtomicI64 = AtomicI64::new(i64::MAX);

    /// End the process at the `n`th step from now (the first is 1).
    #[doc(hidden)]
    pub fn pull_at(n: i64) {
        LEFT.store(n, Ordering::SeqCst);
    }

    /// A step of an update is about to be taken.
    pub(crate) fn step(what: &str) {
        if LEFT.load(Ordering::Relaxed) != i64::MAX && LEFT.fetch_sub(1, Ordering::SeqCst) == 1 {
            eprintln!("the plug is pulled before: {what}");
            std::process::exit(99);
        }
    }
}
