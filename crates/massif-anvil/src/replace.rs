//! Putting an export in the place of the world a folder holds, so that the
//! world there is never lost.
//!
//! The new world is written whole in a folder of its own inside the old one
//! ([`FOLDER`], on the same disk), and only then are its files moved into
//! place, by renames: whatever stops the export before (Cancel, a full disk,
//! an extension's error), the old world was not touched; if a file cannot be
//! replaced (another program holds it), those already moved go back. The disk
//! needs room for both worlds until then.

use massif_core::atomic;
use std::io;
use std::path::{Path, PathBuf};

/// The folder, inside the world being replaced.
const FOLDER: &str = ".massif-export";

/// Why the new world did not take the old one's place, and whether the old
/// one is whole.
#[derive(Debug)]
pub struct Failed {
    pub error: io::Error,
    pub kept: bool,
}

/// A world being written beside the one it replaces. Dropped before
/// [`Replacement::finish`], it takes with it all that was written.
pub struct Replacement {
    world: PathBuf,
    folder: PathBuf,
    /// Files of the old world are in `folder` and could not go back: it stays.
    keep: bool,
}

impl Replacement {
    /// Ready to write the new world of the folder `world`. What an export
    /// stopped by a crash left is cleared, the files it had moved put back.
    pub fn new(world: &Path) -> io::Result<Self> {
        let mut r = Replacement { world: world.to_owned(), folder: world.join(FOLDER), keep: true };
        put_back(&r.old(), world)?;
        remove(&r.folder)?;
        std::fs::create_dir_all(r.new_world())?;
        r.keep = false;
        Ok(r)
    }

    /// Where the new world is written, as a world's folder.
    pub fn new_world(&self) -> PathBuf {
        self.folder.join("new")
    }

    /// Where the old world's files wait while the new ones take their place.
    fn old(&self) -> PathBuf {
        self.folder.join("old")
    }

    /// The new world's files in place of the old one's, `level.dat` last,
    /// and the old region files among `folders` (relative to the world) gone,
    /// whether or not the new world has one for them. The old world's other
    /// files stay.
    pub fn finish(mut self, folders: &[PathBuf]) -> Result<(), Failed> {
        let kept = |error| Failed { error, kept: true };
        let new = self.new_world();
        let mut files = files_of(&new).map_err(kept)?;
        files.sort();
        files.sort_by_key(|f| f == Path::new("level.dat"));
        let mut leaving = Vec::new();
        for folder in folders {
            leaving.extend(region_files(&self.world.join(folder)).map_err(kept)?.into_iter().map(|name| folder.join(name)));
        }
        leaving.extend(files.iter().cloned());
        let mut placed = Vec::new();
        let swapped = (|| {
            for file in &leaving {
                // Not there: new, or a region file moved already.
                if self.world.join(file).symlink_metadata().is_ok() {
                    rename(&self.world.join(file), &self.old().join(file))?;
                }
            }
            for file in &files {
                rename(&new.join(file), &self.world.join(file))?;
                placed.push(file);
            }
            // From here on a crash leaves the new world in place.
            if self.old().exists() { std::fs::rename(self.old(), self.folder.join("replaced")) } else { Ok(()) }
        })();
        if let Err(error) = swapped {
            // A "._" file is gone with the one it goes with.
            let cleared = placed.iter().try_for_each(|f| match std::fs::remove_file(self.world.join(f)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            });
            let back = cleared.and_then(|()| put_back(&self.old(), &self.world));
            self.keep = back.is_err();
            return Err(Failed { error, kept: back.is_ok() });
        }
        Ok(())
    }
}

impl Drop for Replacement {
    fn drop(&mut self) {
        if !self.keep
            && let Err(e) = remove(&self.folder)
        {
            log::warn!("{} could not be removed: {e}", self.folder.display());
        }
    }
}

/// The files under `old` back where they were in `world`.
fn put_back(old: &Path, world: &Path) -> io::Result<()> {
    for file in files_of(old)? {
        rename(&old.join(&file), &world.join(&file))?;
    }
    Ok(())
}

fn remove(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `from` moved to `to`, whose folder is made if need be; copied when a
/// folder of the world is a link to another disk.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match atomic::replace(from, to) {
        // A "._" file goes with the one whose attributes it holds, on a
        // drive formatted for Windows.
        Err(e) if e.kind() == io::ErrorKind::NotFound && from.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"._")) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            atomic::write_with(to, false, |out| io::copy(&mut std::fs::File::open(from)?, out))?;
            std::fs::remove_file(from)
        }
        other => other,
    }
}

/// Every file under `folder`, relative to it; none when it is not there.
fn files_of(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(at) = stack.pop() {
        let read = match std::fs::read_dir(folder.join(&at)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            read => read?,
        };
        for entry in read {
            let entry = entry?;
            let path = at.join(entry.file_name());
            if entry.file_type()?.is_dir() { stack.push(path) } else { files.push(path) }
        }
    }
    Ok(files)
}

/// The names of the region files (`.mca`) of `folder`.
fn region_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let read = match std::fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        read => read?,
    };
    let mut names = Vec::new();
    for entry in read {
        let name = PathBuf::from(entry?.file_name());
        if name.extension().is_some_and(|e| e == "mca") {
            names.push(name);
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Every file of `dir` and what it holds, but for the "._" files macOS
    /// adds on a drive formatted for Windows.
    fn all(dir: &Path) -> Vec<(PathBuf, String)> {
        let own = |f: &PathBuf| !f.file_name().unwrap().to_string_lossy().starts_with("._");
        let mut files: Vec<_> = files_of(dir).unwrap().into_iter().filter(own).map(|f| (f.clone(), std::fs::read_to_string(dir.join(f)).unwrap())).collect();
        files.sort();
        files
    }

    fn old_world(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("massif-replace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in [("region/r.0.0.mca", "old 0"), ("region/r.9.9.mca", "old 9"), ("region/notes.txt", "kept"), ("level.dat", "old level"), ("playerdata/me.dat", "me")] {
            write(dir.join(file), text);
        }
        dir
    }

    #[test]
    fn a_new_world_takes_the_place_of_the_old() {
        let dir = old_world("whole");
        let r = Replacement::new(&dir).unwrap();
        write(r.new_world().join("region/r.0.0.mca"), "new 0");
        write(r.new_world().join("level.dat"), "new level");
        r.finish(&["region".into(), "entities".into()]).unwrap();
        let of = |f: &str, t: &str| (PathBuf::from(f), t.to_owned());
        assert_eq!(all(&dir), [of("level.dat", "new level"), of("playerdata/me.dat", "me"), of("region/notes.txt", "kept"), of("region/r.0.0.mca", "new 0")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that cannot take its place (its folder is a file in the old
    /// world): all that was moved goes back, and nothing is left behind.
    #[test]
    fn a_file_that_cannot_be_replaced_brings_the_old_world_back() {
        let dir = old_world("back");
        write(dir.join("zdata"), "a file");
        let before = all(&dir);
        let r = Replacement::new(&dir).unwrap();
        write(r.new_world().join("region/r.0.0.mca"), "new 0");
        write(r.new_world().join("region/r.1.0.mca"), "new 1");
        write(r.new_world().join("zdata/file"), "x");
        let failed = r.finish(&["region".into()]).unwrap_err();
        assert!(failed.kept, "{failed:?}");
        assert_eq!(all(&dir), before);
        assert!(!dir.join(FOLDER).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What a crash as the files were being moved left is put back.
    #[test]
    fn a_crash_midway_is_mended() {
        let dir = old_world("crash");
        let before = all(&dir);
        write(dir.join(FOLDER).join("new/region/r.1.0.mca"), "new 1");
        std::fs::create_dir_all(dir.join(FOLDER).join("old/region")).unwrap();
        std::fs::rename(dir.join("region/r.0.0.mca"), dir.join(FOLDER).join("old/region/r.0.0.mca")).unwrap();
        drop(Replacement::new(&dir).unwrap());
        assert_eq!(all(&dir), before);
        assert!(!dir.join(FOLDER).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
