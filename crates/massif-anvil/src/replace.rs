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

/// The file, in that folder, that says the new world is in place: the old
/// one's files still there are not to be put back. A file made, not a folder
/// renamed: Windows refuses to rename a folder while any program (an
/// antivirus, the game, a backup) has a file of it open.
const DONE: &str = "done";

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
        if !r.folder.join(DONE).exists() {
            put_back(&r.old(), world)?;
        }
        r.clear()?;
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

    /// The folder gone, [`DONE`] after what it speaks of: stopped midway, the
    /// next export does not put back what is left of the old world.
    fn clear(&self) -> io::Result<()> {
        atomic::remove_dir_all(&self.old())?;
        atomic::remove_dir_all(&self.folder)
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
            std::fs::write(self.folder.join(DONE), b"")
        })();
        if let Err(error) = swapped {
            // A "._" file is gone with the one it goes with. One that cannot
            // go does not keep the others from coming back.
            let cleared = all_of(placed.iter().map(|f| atomic::remove_file(&self.world.join(f))));
            let back = put_back(&self.old(), &self.world).and(cleared);
            self.keep = back.is_err();
            return Err(Failed { error, kept: back.is_ok() });
        }
        Ok(())
    }
}

impl Drop for Replacement {
    fn drop(&mut self) {
        if !self.keep
            && let Err(e) = self.clear()
        {
            log::warn!("{} could not be removed: {e}", self.folder.display());
        }
    }
}

/// The files under `old` back where they were in `world`: all that can be,
/// and the first error.
fn put_back(old: &Path, world: &Path) -> io::Result<()> {
    all_of(files_of(old)?.iter().map(|file| rename(&old.join(file), &world.join(file))))
}

/// Every one of `results` made, and the first error among them.
fn all_of(results: impl Iterator<Item = io::Result<()>>) -> io::Result<()> {
    let mut first = Ok(());
    for one in results {
        first = first.and(one);
    }
    first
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
            atomic::remove_file(from)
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

    /// A crash once the new world was in place, or a folder that could not be
    /// removed then: the old files left in it do not come back over the new.
    #[test]
    fn what_is_left_of_a_replaced_world_stays_gone() {
        let dir = old_world("left");
        let before = all(&dir);
        write(dir.join(FOLDER).join("old/region/r.0.0.mca"), "older");
        write(dir.join(FOLDER).join("old/level.dat"), "older level");
        write(dir.join(FOLDER).join(DONE), "");
        drop(Replacement::new(&dir).unwrap());
        assert_eq!(all(&dir), before);
        assert!(!dir.join(FOLDER).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Read-only files of the old world are replaced as the others, and gone.
    #[test]
    fn read_only_files_are_replaced() {
        let dir = old_world("readonly");
        for f in ["region/r.0.0.mca", "region/r.9.9.mca", "level.dat"] {
            let mut p = std::fs::metadata(dir.join(f)).unwrap().permissions();
            p.set_readonly(true);
            std::fs::set_permissions(dir.join(f), p).unwrap();
        }
        let r = Replacement::new(&dir).unwrap();
        write(r.new_world().join("region/r.0.0.mca"), "new 0");
        write(r.new_world().join("level.dat"), "new level");
        r.finish(&["region".into()]).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("region/r.0.0.mca")).unwrap(), "new 0");
        assert_eq!(std::fs::read_to_string(dir.join("level.dat")).unwrap(), "new level");
        assert!(!dir.join("region/r.9.9.mca").exists());
        assert!(!dir.join(FOLDER).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Files of the old world open in a program that shares them (the game,
    /// Explorer, most antivirus) from before the export to after it: the new
    /// world takes their place all the same, a long path with spaces and
    /// accents or not.
    #[test]
    fn a_world_open_in_another_program_is_replaced() {
        let long = "Une très longue île, l'été.".repeat(4) + "_";
        for name in ["shared".to_owned(), format!("shared {long}/{long}/{long}")] {
            let dir = old_world("open").join(name);
            for (file, text) in [("region/r.0.0.mca", "old 0"), ("region/r.9.9.mca", "old 9"), ("level.dat", "old level")] {
                write(dir.join(file), text);
            }
            let open: Vec<_> = ["region/r.0.0.mca", "region/r.9.9.mca", "level.dat"].iter().map(|f| std::fs::File::open(dir.join(f)).unwrap()).collect();
            let r = Replacement::new(&dir).unwrap();
            write(r.new_world().join("region/r.0.0.mca"), "new 0");
            write(r.new_world().join("level.dat"), "new level");
            r.finish(&["region".into()]).unwrap();
            assert_eq!(std::fs::read_to_string(dir.join("region/r.0.0.mca")).unwrap(), "new 0");
            assert_eq!(std::fs::read_to_string(dir.join("level.dat")).unwrap(), "new level");
            drop(open);
            assert!(!dir.join("region/r.9.9.mca").exists());
        }
        let _ = atomic::remove_dir_all(&std::env::temp_dir().join(format!("massif-replace-open-{}", std::process::id())));
    }

    /// A file held by a program that shares it with no one: waited for when it
    /// is for a moment; for good, the old world comes back whole.
    #[cfg(windows)]
    #[test]
    fn a_file_held_is_waited_for_or_the_old_world_kept() {
        use std::os::windows::fs::OpenOptionsExt;
        let hold = |path: &Path| std::fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap();
        let dir = old_world("held");
        let before = all(&dir);
        let new = |dir: &Path| {
            let r = Replacement::new(dir).unwrap();
            write(r.new_world().join("region/r.0.0.mca"), "new 0");
            write(r.new_world().join("level.dat"), "new level");
            r
        };
        let held = hold(&dir.join("level.dat"));
        let failed = new(&dir).finish(&["region".into()]).unwrap_err();
        assert!(failed.kept, "{failed:?}");
        assert_eq!(all(&dir), before);
        assert!(!dir.join(FOLDER).exists());
        let r = new(&dir);
        let letting_go = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            drop(held);
        });
        r.finish(&["region".into()]).unwrap();
        letting_go.join().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("level.dat")).unwrap(), "new level");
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
