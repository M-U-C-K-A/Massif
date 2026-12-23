//! What the program running is, and whether it can be replaced.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The kinds of build a release publishes (.github/workflows/release.yml).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// `Massif.app`, whichever of the .dmg and the .zip it came in.
    MacApp,
    /// The folder of the Windows zip.
    WindowsFolder,
    /// The folder of the Linux .tar.gz.
    LinuxFolder,
    AppImage,
    /// Installed in /opt by the system's package manager, which alone may
    /// replace it: the new package is fetched and handed to it.
    Deb,
}

impl Kind {
    /// The names the release's file may have for `version` (`1.6.0`,
    /// `1.6.0-beta.1`), the first the one release.yml writes.
    pub fn files(self, version: &str) -> Vec<String> {
        match self {
            Kind::MacApp => vec![format!("Massif-{version}-macos.zip")],
            Kind::WindowsFolder => vec![format!("Massif-{version}-windows-x86_64.zip")],
            Kind::LinuxFolder => vec![format!("Massif-{version}-linux-x86_64.tar.gz")],
            Kind::AppImage => vec![format!("Massif-{version}-x86_64.AppImage")],
            Kind::Deb => {
                let name = format!("massif_{}_amd64.deb", version.replacen('-', "~", 1));
                // GitHub writes a dot for the `~` of a file's name.
                let on_github = name.replace('~', ".");
                if on_github == name { vec![name] } else { vec![name, on_github] }
            }
        }
    }

    /// The program within what is replaced, as the archive names it.
    pub fn program(self) -> &'static str {
        match self {
            Kind::MacApp => "Contents/MacOS/massif",
            Kind::WindowsFolder => "Massif.exe",
            Kind::LinuxFolder | Kind::AppImage | Kind::Deb => "massif",
        }
    }
}

/// Why this Massif cannot replace itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cannot {
    /// Not a build of a release: made from the source.
    Development,
    /// Massif Preview.
    Preview,
    /// A package manager's (Flatpak, Snap, Homebrew…), which updates it.
    Packaged,
    /// macOS runs it from a hidden copy, until it is moved to a folder.
    Translocated,
    /// Its folder cannot be written: a disk image, a folder of the
    /// administrator's.
    ReadOnly,
    /// The program is not in the folder it came in.
    Alone,
    /// The disk cannot exchange two apps in one step (not APFS).
    Disk,
}

/// The program running, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub kind: Kind,
    /// What is replaced: the app, the folder whose files are, or the folder
    /// the AppImage is in.
    pub root: PathBuf,
    /// The program, relative to `root`.
    pub program: String,
    /// The update's own folder, on the same disk. Not made yet.
    pub work: PathBuf,
}

impl Install {
    /// From the path of the program running and what the AppImage runtime
    /// says is its file (`$APPIMAGE`). Reads nothing of the disk but the
    /// neighbours that tell a folder of Massif's from any other.
    pub fn locate(exe: &Path, appimage: Option<&Path>) -> Result<Self, Cannot> {
        let text = exe.to_string_lossy();
        if text.contains("/AppTranslocation/") {
            return Err(Cannot::Translocated);
        }
        let packaged = ["/Cellar/", "/Caskroom/", "/nix/store/", "/snap/", "/flatpak/"];
        if packaged.iter().any(|p| text.contains(p)) {
            return Err(Cannot::Packaged);
        }
        if let Some(file) = appimage
            && cfg!(target_os = "linux")
        {
            let (Some(root), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else { return Err(Cannot::Alone) };
            return Ok(Self { kind: Kind::AppImage, root: root.to_owned(), program: name.to_owned(), work: root.join(format!(".{name}.update")) });
        }
        let folder = exe.parent().ok_or(Cannot::Alone)?;
        if cfg!(target_os = "macos") {
            // Massif.app/Contents/MacOS/massif
            let root = folder.parent().and_then(Path::parent).filter(|r| r.extension().is_some_and(|e| e == "app") && r.join(Kind::MacApp.program()) == exe).ok_or(Cannot::Alone)?;
            let name = root.file_stem().unwrap_or_default().to_string_lossy();
            return Ok(Self { kind: Kind::MacApp, root: root.to_owned(), program: Kind::MacApp.program().into(), work: root.with_file_name(format!(".{name}-update")) });
        }
        if cfg!(target_os = "linux") && folder == Path::new("/opt/massif") && Path::new("/var/lib/dpkg/info/massif.list").exists() {
            return Ok(Self { kind: Kind::Deb, root: folder.to_owned(), program: Kind::Deb.program().into(), work: PathBuf::new() });
        }
        let (kind, beside): (Kind, &[&str]) = if cfg!(windows) { (Kind::WindowsFolder, &["massif-cli.exe", "README.md"]) } else { (Kind::LinuxFolder, &["massif-cli", "massif.desktop", "README.md"]) };
        let program = exe.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Moved out of its folder, into one with other things: the new
        // version's files would land among them.
        let own = if cfg!(windows) { program.eq_ignore_ascii_case(kind.program()) } else { program == kind.program() };
        if !own || !beside.iter().all(|f| folder.join(f).is_file()) {
            return Err(Cannot::Alone);
        }
        Ok(Self { kind, root: folder.to_owned(), program: kind.program().into(), work: folder.join(".massif-update") })
    }

    /// The program running, if it can be replaced where it is.
    pub fn find() -> Result<Self, Cannot> {
        if std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some_and(|s| !s.is_empty()) {
            return Err(Cannot::Packaged);
        }
        let install = Self::here()?;
        if install.kind != Kind::Deb {
            install.writable()?;
        }
        Ok(install)
    }

    /// The program running, whether it can be replaced or not.
    pub fn here() -> Result<Self, Cannot> {
        let exe = std::env::current_exe().map_err(|_| Cannot::Alone)?;
        // Through a link to it; as it is on Windows, where the full form
        // (\\?\C:\…) is not one every program takes.
        let exe = if cfg!(windows) { exe } else { exe.canonicalize().unwrap_or(exe) };
        // An AppImage's program runs from where the file is mounted: the
        // variable alone could come from another AppImage that opened this.
        let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file() && std::env::var_os("APPDIR").is_some_and(|d| Path::new(&d).canonicalize().is_ok_and(|d| exe.starts_with(d))));
        Self::locate(&exe, appimage.as_deref())
    }

    /// Whether the working folder can be made beside the program, and the
    /// program's own files replaced.
    pub fn writable(&self) -> Result<(), Cannot> {
        let there = self.work.is_dir();
        let made = std::fs::create_dir_all(&self.work).is_ok();
        let probe = self.work.join(format!("probe-{}", std::process::id()));
        let result = if !made || std::fs::write(&probe, b"massif").is_err() {
            Err(Cannot::ReadOnly)
        } else if self.kind == Kind::MacApp {
            crate::swap::can_exchange(&self.root, &self.work)
        } else {
            Ok(())
        };
        let _ = std::fs::remove_file(&probe);
        if !there {
            let _ = std::fs::remove_dir(&self.work);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKFLOW: &str = include_str!("../../../.github/workflows/release.yml");

    /// The names release.yml writes in out/, for `version`.
    fn published(version: &str) -> Vec<String> {
        let deb = version.replacen('-', "~", 1);
        let mut names = Vec::new();
        for line in WORKFLOW.lines().filter(|l| !l.trim_start().starts_with('#')) {
            for word in line.split(['"', ' ', '\'', '(', ')']) {
                let word = word.replace("$env:VERSION", version).replace("${VERSION}", version).replace("${debversion}", &deb);
                let name = word.rsplit('/').next().unwrap_or_default();
                if [".zip", ".tar.gz", ".AppImage", ".deb", ".dmg"].iter().any(|e| name.ends_with(e)) && name.contains(version.split('-').next().unwrap()) && !names.iter().any(|n| n == name) {
                    names.push(name.to_owned());
                }
            }
        }
        names
    }

    /// The updater asks for the names release.yml publishes: this fails when
    /// either changes alone.
    #[test]
    fn the_names_are_release_yml_s() {
        for version in ["1.6.0", "1.6.1", "1.7.0-beta.2"] {
            let published = published(version);
            assert_eq!(published.len(), 7, "{published:?}: a file was added to or taken from release.yml");
            for kind in [Kind::MacApp, Kind::WindowsFolder, Kind::LinuxFolder, Kind::AppImage, Kind::Deb] {
                let files = kind.files(version);
                assert!(published.contains(&files[0]), "{kind:?}: {files:?} is not in {published:?}");
            }
        }
        assert_eq!(Kind::Deb.files("1.6.0-beta.1"), ["massif_1.6.0~beta.1_amd64.deb", "massif_1.6.0.beta.1_amd64.deb"]);
    }

    /// The files of the real v1.5.2, as GitHub lists them.
    #[test]
    fn the_names_are_those_of_a_real_release() {
        let real = ["Massif-1.5.2-linux-x86_64.tar.gz", "Massif-1.5.2-macos.dmg", "Massif-1.5.2-macos.zip", "Massif-1.5.2-windows-x86_64.zip", "massif-cli-1.5.2-macos.zip"];
        for kind in [Kind::MacApp, Kind::WindowsFolder, Kind::LinuxFolder] {
            assert!(real.contains(&kind.files("1.5.2")[0].as_str()), "{kind:?}");
        }
    }

    /// release.yml puts the program, and what tells its folder, where the
    /// updater looks for them, and says that it is a release.
    #[test]
    fn the_folders_are_release_yml_s() {
        for part in [
            "dist/Massif/Massif.exe",
            "dist/Massif/massif-cli.exe",
            "dist/Massif/README.md",
            "app=dist/Massif.app",
            "$app/Contents/MacOS/massif",
            "cp target/release/massif target/release/massif-cli README.md \"$dir/\"",
            "$dir/massif.desktop",
            "\"$root/opt/massif\"",
            "MASSIF_RELEASE=1",
        ] {
            assert!(WORKFLOW.contains(part), "release.yml has no {part}");
        }
        assert!(!WORKFLOW.contains("MASSIF_UPDATE_TEST"), "a release that asks another server than GitHub");
    }

    #[test]
    fn a_program_out_of_its_folder_is_left_alone() {
        assert_eq!(Install::locate(Path::new("/private/var/folders/x/T/AppTranslocation/1/d/Massif.app/Contents/MacOS/massif"), None), Err(Cannot::Translocated));
        assert_eq!(Install::locate(Path::new("/opt/homebrew/Caskroom/massif/1.6.0/Massif.app/Contents/MacOS/massif"), None), Err(Cannot::Packaged));
        let dir = std::env::temp_dir().join(format!("massif-alone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("massif"), b"").unwrap();
        std::fs::write(dir.join("Massif.exe"), b"").unwrap();
        let exe = dir.join(if cfg!(windows) { "Massif.exe" } else { "massif" });
        assert_eq!(Install::locate(&exe, None), Err(Cannot::Alone), "the program alone in a folder of other things");
        if !cfg!(target_os = "macos") {
            for f in ["massif-cli", "massif-cli.exe", "massif.desktop", "README.md"] {
                std::fs::write(dir.join(f), b"").unwrap();
            }
            assert_eq!(Install::locate(&exe, None).unwrap().root, dir);
        }
        if cfg!(target_os = "linux") {
            let image = Install::locate(&exe, Some(Path::new("/home/a/Massif-1.6.0-x86_64.AppImage"))).unwrap();
            assert_eq!((image.kind, image.program.as_str(), image.work.as_path()), (Kind::AppImage, "Massif-1.6.0-x86_64.AppImage", Path::new("/home/a/.Massif-1.6.0-x86_64.AppImage.update")));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
