//! What a save asks of the disk a file is on, besides reading and writing.

use std::fs::File;
use std::path::Path;

/// Whether the file at `path` (there or not yet) is on a disk that stays in
/// the machine, as far as the system knows: not on a stick, a card or a disk
/// on USB, nor on another machine. In doubt, no.
pub(super) fn stays(path: &Path) -> bool {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    built_in(folder).unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn built_in(folder: &Path) -> Option<bool> {
    use std::os::unix::fs::MetadataExt;
    /// A disk, or a part of one, by its folder in /sys: with the disks it is
    /// made of (an encrypted one, a volume over several).
    fn disk(at: &Path, depth: usize) -> Option<bool> {
        let at = at.canonicalize().ok()?;
        let name = at.to_str()?;
        if depth > 4 || name.contains("/usb") || name.contains("/mmc") {
            return Some(false);
        }
        let removable = |d: &Path| std::fs::read_to_string(d.join("removable")).ok().map(|s| s.trim() != "0");
        if removable(&at).or_else(|| removable(at.parent()?))? {
            return Some(false);
        }
        let under = std::fs::read_dir(at.join("slaves")).into_iter().flatten().flatten();
        Some(under.map(|d| disk(&d.path(), depth + 1)).all(|d| d == Some(true)))
    }
    let dev = std::fs::metadata(folder).ok()?.dev();
    disk(Path::new(&format!("/sys/dev/block/{}:{}", libc::major(dev), libc::minor(dev))), 0)
}

#[cfg(windows)]
fn built_in(folder: &Path) -> Option<bool> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BusType1394, BusTypeMmc, BusTypeSd, BusTypeUnknown, BusTypeUsb, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY};
    const DRIVE_FIXED: u32 = 3;
    let folder: Vec<u16> = folder.canonicalize().ok()?.as_os_str().encode_wide().chain([0]).collect();
    let (mut root, mut volume) = (vec![0u16; folder.len() + 2], [0u16; 64]);
    // SAFETY: strings ended by a zero, and room for the answers, of the
    // lengths given.
    let known = unsafe {
        GetVolumePathNameW(folder.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0
            && GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED
            && GetVolumeNameForVolumeMountPointW(root.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) != 0
    };
    if !known {
        return Some(false);
    }
    // Without its last "\", the volume itself. A disk on USB says it is
    // fixed: how it is plugged in tells.
    let len = volume.iter().position(|&c| c == 0)?.checked_sub(1)?;
    let device = std::fs::OpenOptions::new().access_mode(0).share_mode(0x7).open(std::ffi::OsString::from_wide(&volume[..len])).ok()?;
    let query = STORAGE_PROPERTY_QUERY::default();
    let mut said = STORAGE_DEVICE_DESCRIPTOR::default();
    let mut n = 0u32;
    // SAFETY: the question and the room for the answer, of the sizes given,
    // outlive the call.
    let ok = unsafe {
        DeviceIoControl(
            device.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of_val(&query) as u32,
            (&raw mut said).cast(),
            size_of_val(&said) as u32,
            &mut n,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (n as usize) < std::mem::offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType) + 4 {
        return None;
    }
    Some(!said.RemovableMedia && ![BusTypeUnknown, BusTypeUsb, BusType1394, BusTypeSd, BusTypeMmc].contains(&said.BusType))
}

/// Elsewhere (macOS), a disk that does not clone files is one plugged in.
#[cfg(not(any(target_os = "linux", windows)))]
fn built_in(_: &Path) -> Option<bool> {
    None
}

/// Whether `file`, open, is still the one at `path`: another program may
/// have put its own there, or taken it away.
pub(super) fn still_at(file: &File, path: &Path) -> bool {
    File::open(path).ok().and_then(|there| Some(identity(file)? == identity(&there)?)).unwrap_or(false)
}

#[cfg(unix)]
fn identity(file: &File) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    file.metadata().ok().map(|m| (m.dev(), m.ino()))
}

#[cfg(windows)]
fn identity(file: &File) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: an open file, and room for the answer.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (ok != 0).then_some((info.dwVolumeSerialNumber as u64, ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64))
}

/// Take off `path` the lock a clone has from its file (Finder's Get Info,
/// Locked): it could be neither completed nor removed.
#[cfg(target_os = "macos")]
pub(super) fn unlock(path: &Path) -> std::io::Result<()> {
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::ffi::OsStrExt;
    let (flags, locks) = (std::fs::symlink_metadata(path)?.st_flags(), libc::UF_IMMUTABLE | libc::UF_APPEND);
    if flags & locks != 0 {
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: a C string that outlives the call.
        if unsafe { libc::chflags(path.as_ptr(), flags & !locks) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}
