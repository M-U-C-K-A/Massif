//! Files written, replaced and hashed so that a crash leaves the old one or
//! the new one.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn is_full(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
        || e.raw_os_error().is_some_and(|n| if cfg!(windows) { n == 112 || n == 39 } else { n == libc_enospc() })
}

fn libc_enospc() -> i32 {
    28
}

/// Whether another program has the file open (Windows' sharing and lock
/// violations, and the access denied of a program running).
fn held(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// Rename `from` over `to`, which is the old file or the new one at every
/// instant; tried again for `patience` while another program holds it.
pub fn replace(from: &Path, to: &Path, patience: Duration) -> io::Result<()> {
    let started = std::time::Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(e) if held(&e) && started.elapsed() < patience => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
}

/// Whether two files hold the same bytes.
pub fn same(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::symlink_metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len());
    let hash = |p: &Path| File::open(p).and_then(|mut f| sha256(&mut f)).ok();
    size(a).is_some() && size(a) == size(b) && hash(a).is_some_and(|h| Some(h) == hash(b))
}

/// Make the names in `dir` last through a power cut (Windows writes them
/// through by itself).
pub fn sync_dir(dir: &Path) {
    if cfg!(unix)
        && let Ok(d) = File::open(dir)
    {
        let _ = d.sync_all();
    }
}

/// Write `bytes` at `path`, whole or not at all.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    replace(&tmp, path, Duration::from_secs(3))?;
    if let Some(dir) = path.parent() {
        sync_dir(dir);
    }
    Ok(())
}

/// The SHA-256 of all `from` gives, in lower-case hexadecimal.
pub fn sha256(from: &mut dyn Read) -> io::Result<String> {
    let mut hash = Hash::default();
    let mut buffer = vec![0u8; 256 << 10];
    loop {
        match from.read(&mut buffer)? {
            0 => return Ok(hash.hex()),
            n => hash.add(&buffer[..n]),
        }
    }
}

pub struct Hash(ring::digest::Context);

impl Default for Hash {
    fn default() -> Self {
        Self(ring::digest::Context::new(&ring::digest::SHA256))
    }
}

impl Hash {
    pub fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn hex(self) -> String {
        self.0.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// A second copy of `from` at `to`, which is not there: on Unix the same
/// file under two names when the disk can, no room taken. On Windows always
/// a file of its own: the helper runs from it while the first is replaced.
pub fn second_copy(from: &Path, to: &Path) -> io::Result<()> {
    if cfg!(unix) && fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    File::options().write(true).open(to).and_then(|f| f.sync_all()).or_else(|e| if e.kind() == io::ErrorKind::PermissionDenied { Ok(()) } else { Err(e) })
}
