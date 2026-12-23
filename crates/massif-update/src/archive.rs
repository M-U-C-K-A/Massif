//! A release's archive unpacked: the zip of macOS and Windows, the .tar.gz
//! of Linux. The archive is listed and judged whole before a byte of it is
//! written: one folder at its top, plain paths inside it, links that stay in
//! it, and nothing else.

use crate::disk::{self, Hash};
use crate::{Fail, plug};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// A file or link put on the disk, relative to the folder unpacked in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub path: String,
    /// The SHA-256 of a file; empty for a link.
    pub sha256: String,
    /// Where a link points, as written in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

const MAX_ENTRIES: usize = 5_000;
/// The most an archive may unpack to: a release makes 260 MB.
const MAX_BYTES: u64 = 2 << 30;

#[derive(Debug, Clone, PartialEq)]
enum What {
    Folder,
    File { size: u64, program: bool },
    Link(String),
}

#[derive(Debug, Clone)]
struct Item {
    path: String,
    what: What,
    zip: Option<InZip>,
}

#[derive(Debug, Clone, Copy)]
struct InZip {
    header: u64,
    packed: u64,
    deflated: bool,
    crc: u32,
}

fn bad(what: impl Into<String>) -> Fail {
    Fail::BadArchive(what.into())
}

/// The parts of a path of the archive, if it is a plain relative one on
/// every system.
fn parts(path: &str) -> Result<Vec<&str>, Fail> {
    let path = path.strip_suffix('/').unwrap_or(path);
    let parts: Vec<&str> = path.split('/').collect();
    for part in &parts {
        let device = part.split('.').next().unwrap_or_default().to_ascii_uppercase();
        let device = ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) || (device.len() == 4 && (device.starts_with("COM") || device.starts_with("LPT")));
        if part.is_empty() || *part == "." || *part == ".." || device || part.ends_with(['.', ' ']) || part.len() > 200 || part.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c)) {
            return Err(bad(format!("the path {path:?}")));
        }
    }
    Ok(parts)
}

/// Judge what the archive holds, and take the folder at its top off every
/// path.
fn judge(items: Vec<Item>) -> Result<Vec<Item>, Fail> {
    if items.is_empty() || items.len() > MAX_ENTRIES {
        return Err(bad(format!("{} entries", items.len())));
    }
    let mut top: Option<String> = None;
    let mut out: BTreeMap<String, Item> = BTreeMap::new();
    let mut total = 0u64;
    for item in items {
        let parts = parts(&item.path)?;
        if *top.get_or_insert_with(|| parts[0].to_owned()) != parts[0] {
            return Err(bad("more than one folder at its top"));
        }
        if let What::File { size, .. } = item.what {
            total = total.saturating_add(size);
        }
        if total > MAX_BYTES {
            return Err(bad("too large once unpacked"));
        }
        let path = parts[1..].join("/");
        if path.is_empty() {
            if item.what != What::Folder {
                return Err(bad("a file at its top"));
            }
            continue;
        }
        // Two names for a file on a disk that takes A for a.
        if out.insert(path.to_lowercase(), Item { path: path.clone(), ..item }).is_some() {
            return Err(bad(format!("{path} twice")));
        }
    }
    let items: Vec<Item> = out.into_values().collect();
    let there: HashSet<String> = items.iter().flat_map(|i| i.path.match_indices('/').map(|(at, _)| i.path[..at].to_owned()).chain([i.path.clone()]).collect::<Vec<_>>()).collect();
    let not_folders: HashSet<String> = items.iter().filter(|i| i.what != What::Folder).map(|i| i.path.to_lowercase()).collect();
    for item in &items {
        // Nothing is written through a link, or in a file.
        let lower = item.path.to_lowercase();
        if lower.match_indices('/').any(|(at, _)| not_folders.contains(&lower[..at])) {
            return Err(bad(format!("{} inside something that is not a folder", item.path)));
        }
        if let What::Link(target) = &item.what {
            if cfg!(windows) {
                return Err(bad(format!("a link, {}", item.path)));
            }
            let mut at: Vec<&str> = item.path.split('/').collect();
            at.pop();
            for part in target.split('/') {
                match part {
                    ".." if at.pop().is_some() => {}
                    ".." | "" => return Err(bad(format!("{} points out of it", item.path))),
                    "." => {}
                    part => at.push(part),
                }
            }
            if !there.contains(&at.join("/")) {
                return Err(bad(format!("{} points to nothing in it", item.path)));
            }
        }
    }
    Ok(items)
}

/// What macOS's tools add for the attributes of a file (`._name`, or a
/// folder `__MACOSX`), and take back in when they unpack: written as files,
/// they would break the app's signature.
fn aside(path: &str) -> bool {
    path.split('/').any(|p| p.starts_with("._") || p == "__MACOSX")
}

/// Unpack `archive` in the folder `to`, which is not there. Every file is on
/// the disk for good once this returns.
pub fn unpack(archive: &Path, to: &Path, stop: &AtomicBool) -> Result<Vec<Placed>, Fail> {
    let read = |e: io::Error| Fail::at(archive, &e);
    let mut file = File::open(archive).map_err(read)?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic).map_err(|_| bad("empty"))?;
    let zip = match magic {
        [b'P', b'K'] => true,
        [0x1f, 0x8b] => false,
        _ => return Err(bad("neither a zip nor a .tar.gz")),
    };
    // Judged whole first.
    let mut items = if zip { list_zip(&mut file)? } else { walk_tar(archive, &mut |_, _| Ok(()))? };
    items.retain(|i| !aside(&i.path));
    let items = judge(items)?;
    std::fs::create_dir(to).map_err(|e| Fail::at(to, &e))?;
    let mut folders: Vec<&str> = items.iter().filter(|i| i.what == What::Folder).map(|i| i.path.as_str()).collect();
    folders.extend(items.iter().filter_map(|i| i.path.rsplit_once('/').map(|p| p.0)));
    folders.sort_unstable();
    folders.dedup();
    for folder in &folders {
        let path = to.join(folder);
        std::fs::create_dir_all(&path).map_err(|e| Fail::at(&path, &e))?;
    }
    let mut placed = Vec::new();
    if zip {
        for item in &items {
            let (What::File { size, program }, Some(at)) = (&item.what, item.zip) else { continue };
            let mut header = [0u8; 30];
            file.seek(SeekFrom::Start(at.header)).and_then(|_| file.read_exact(&mut header)).map_err(|_| bad(format!("{}: no header", item.path)))?;
            if header[..4] != *b"PK\x03\x04" {
                return Err(bad(format!("{}: no header", item.path)));
            }
            let skip = u16_at(&header, 26) as i64 + u16_at(&header, 28) as i64;
            file.seek(SeekFrom::Current(skip)).map_err(read)?;
            let body = BufReader::new((&file).take(at.packed));
            let mut body: Box<dyn Read> = if at.deflated { Box::new(flate2::bufread::DeflateDecoder::new(body)) } else { Box::new(body) };
            placed.push(put(to, &item.path, *size, *program, Some(at.crc), &mut *body, stop)?);
        }
    } else {
        let wanted: BTreeMap<&str, &Item> = items.iter().map(|i| (i.path.as_str(), i)).collect();
        walk_tar(archive, &mut |item, body| {
            let path = item.path.split_once('/').map(|p| p.1.trim_end_matches('/')).unwrap_or_default();
            if let (What::File { size, program }, true) = (&item.what, wanted.contains_key(path)) {
                placed.push(put(to, path, *size, *program, None, body, stop)?);
            }
            Ok(())
        })?;
    }
    // Links last: nothing is written after them.
    for item in &items {
        if let What::Link(target) = &item.what {
            let path = to.join(&item.path);
            link(target, &path).map_err(|e| Fail::at(&path, &e))?;
            placed.push(Placed { path: item.path.clone(), sha256: String::new(), link: Some(target.clone()) });
        }
    }
    for folder in &folders {
        disk::sync_dir(&to.join(folder));
    }
    disk::sync_dir(to);
    if placed.len() != items.iter().filter(|i| i.what != What::Folder).count() {
        return Err(bad("not the same read twice"));
    }
    Ok(placed)
}

/// Make a link to `target` at `path`.
pub fn link(target: &str, path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, path);
    #[cfg(not(unix))]
    {
        let _ = (target, path);
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Write one file: the size said, no more and no less.
fn put(to: &Path, name: &str, size: u64, program: bool, crc: Option<u32>, body: &mut dyn Read, stop: &AtomicBool) -> Result<Placed, Fail> {
    plug::step("a file unpacked");
    let path = to.join(name);
    let disk = |e: io::Error| Fail::at(&path, &e);
    let mut file = File::options().write(true).create_new(true).open(&path).map_err(disk)?;
    let (mut hash, mut sum, mut left) = (Hash::default(), flate2::Crc::new(), size);
    let mut buffer = vec![0u8; 256 << 10];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Stopped);
        }
        let n = body.read(&mut buffer).map_err(|e| bad(format!("{name}: {e}")))?;
        if n == 0 {
            break;
        }
        left = left.checked_sub(n as u64).ok_or_else(|| bad(format!("{name} is longer than it says")))?;
        file.write_all(&buffer[..n]).map_err(disk)?;
        hash.add(&buffer[..n]);
        sum.update(&buffer[..n]);
    }
    if left > 0 || crc.is_some_and(|c| c != sum.sum()) {
        return Err(bad(format!("{name} is damaged")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(if program { 0o755 } else { 0o644 })).map_err(disk)?;
    }
    #[cfg(not(unix))]
    let _ = program;
    file.sync_all().map_err(disk)?;
    Ok(Placed { path: name.to_owned(), sha256: hash.hex(), link: None })
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// What a zip's directory lists.
fn list_zip(file: &mut File) -> Result<Vec<Item>, Fail> {
    let cut = |_| bad("a zip cut short");
    let length = file.seek(SeekFrom::End(0)).map_err(cut)?;
    let tail = length.min(66_000);
    let mut end = vec![0u8; tail as usize];
    file.seek(SeekFrom::Start(length - tail)).and_then(|_| file.read_exact(&mut end)).map_err(cut)?;
    let at = (0..end.len().saturating_sub(21)).rev().find(|&at| end[at..at + 4] == *b"PK\x05\x06").ok_or_else(|| bad("a zip cut short"))?;
    let end = &end[at..];
    let (count, size, start) = (u16_at(end, 10) as usize, u32_at(end, 12) as u64, u32_at(end, 16) as u64);
    if start + size > length || size > 16 << 20 {
        return Err(bad("a zip whose directory is out of it"));
    }
    let mut directory = vec![0u8; size as usize];
    file.seek(SeekFrom::Start(start)).and_then(|_| file.read_exact(&mut directory)).map_err(cut)?;
    let mut items = Vec::new();
    let mut at = 0;
    for _ in 0..count {
        let entry = directory.get(at..at + 46).filter(|e| e[..4] == *b"PK\x01\x02").ok_or_else(|| bad("a zip's directory cut short"))?;
        let (name, extra, comment) = (u16_at(entry, 28) as usize, u16_at(entry, 30) as usize, u16_at(entry, 32) as usize);
        let path = directory.get(at + 46..at + 46 + name).and_then(|n| std::str::from_utf8(n).ok()).ok_or_else(|| bad("a name that does not read"))?.to_owned();
        // Some of Windows's tools write their own separators.
        let path = if matches!(entry[5], 0 | 10) { path.replace('\\', "/") } else { path };
        let (flags, method, crc, packed, size, header) = (u16_at(entry, 8), u16_at(entry, 10), u32_at(entry, 16), u32_at(entry, 20), u32_at(entry, 24), u32_at(entry, 42));
        if flags & 1 != 0 || !matches!(method, 0 | 8) || packed == u32::MAX || size == u32::MAX || header == u32::MAX {
            return Err(bad(format!("{path}: written in a way Massif's are not")));
        }
        // Unix's mode, where the archive was made on it (3), macOS's too (19).
        let mode = if matches!(entry[5], 3 | 19) { u32_at(entry, 38) >> 16 } else { 0 };
        let zip = InZip { header: header as u64, packed: packed as u64, deflated: method == 8, crc };
        let what = match mode & 0o170000 {
            _ if path.ends_with('/') => What::Folder,
            0 | 0o100000 => What::File { size: size as u64, program: mode & 0o111 != 0 },
            0o120000 if size < 4096 => {
                let mut local = [0u8; 30];
                file.seek(SeekFrom::Start(zip.header)).and_then(|_| file.read_exact(&mut local)).map_err(cut)?;
                file.seek(SeekFrom::Current(u16_at(&local, 26) as i64 + u16_at(&local, 28) as i64)).map_err(cut)?;
                let body = BufReader::new((&*file).take(zip.packed));
                let mut target = String::new();
                if zip.deflated { flate2::bufread::DeflateDecoder::new(body).take(4096).read_to_string(&mut target) } else { body.take(4096).read_to_string(&mut target) }.map_err(|_| bad(format!("{path}: a link that does not read")))?;
                What::Link(target)
            }
            _ => return Err(bad(format!("{path}: neither a file, a folder nor a link"))),
        };
        items.push(Item { path, what, zip: Some(zip) });
        at += 46 + name + extra + comment;
    }
    Ok(items)
}

/// Go through a .tar.gz, `each` given every entry and a file's bytes, and to
/// the end of it, where gzip's own sum is checked.
fn walk_tar(archive: &Path, each: &mut dyn FnMut(&Item, &mut dyn Read) -> Result<(), Fail>) -> Result<Vec<Item>, Fail> {
    let file = File::open(archive).map_err(|e| Fail::at(archive, &e))?;
    let mut tar = flate2::bufread::GzDecoder::new(BufReader::with_capacity(256 << 10, file));
    let cut = |e: io::Error| bad(format!("a .tar.gz cut short: {e}"));
    let mut items: Vec<Item> = Vec::new();
    let (mut long, mut long_link): (Option<String>, Option<String>) = (None, None);
    let text = |b: &[u8]| std::str::from_utf8(b.split(|c| *c == 0).next().unwrap_or_default()).map(str::to_owned).map_err(|_| bad("a name that does not read"));
    loop {
        let mut head = [0u8; 512];
        tar.read_exact(&mut head).map_err(cut)?;
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let octal = |b: &[u8]| u64::from_str_radix(std::str::from_utf8(b).unwrap_or("x").trim_matches([' ', '\0']), 8).map_err(|_| bad("a number that does not read"));
        let sum: u64 = head.iter().enumerate().map(|(k, b)| if (148..156).contains(&k) { 32 } else { *b as u64 }).sum();
        if octal(&head[148..156])? != sum || head[257..262] != *b"ustar" {
            return Err(bad("a header that does not read"));
        }
        let size = octal(&head[124..136])?;
        let padding = size.next_multiple_of(512) - size;
        let mut path = text(&head[..100])?;
        if head[262] == 0 && head[345] != 0 {
            path = format!("{}/{path}", text(&head[345..500])?);
        }
        if matches!(head[156], b'L' | b'K' | b'x' | b'g') && size < 1 << 16 {
            let mut said = vec![0u8; (size + padding) as usize];
            tar.read_exact(&mut said).map_err(cut)?;
            match head[156] {
                // GNU's way to a name longer than 100 bytes, and a link's.
                b'L' => long = Some(text(&said)?),
                b'K' => long_link = Some(text(&said)?),
                // POSIX's: lines of a length, a key and its value.
                b'x' => {
                    let mut rest = &said[..size as usize];
                    while let Some(space) = rest.iter().position(|b| *b == b' ') {
                        let length = std::str::from_utf8(&rest[..space]).ok().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > space + 1 && *n <= rest.len()).ok_or_else(|| bad("a header that does not read"))?;
                        let line = std::str::from_utf8(&rest[space + 1..length]).map_err(|_| bad("a name that does not read"))?.trim_end_matches('\n');
                        match line.split_once('=') {
                            Some(("path", v)) => long = Some(v.to_owned()),
                            Some(("linkpath", v)) => long_link = Some(v.to_owned()),
                            Some(("size", _)) => return Err(bad("a size out of its header")),
                            _ => {}
                        }
                        rest = &rest[length..];
                    }
                }
                _ => {}
            }
            continue;
        }
        let path = long.take().unwrap_or(path);
        let link = long_link.take();
        let what = match head[156] {
            b'0' | 0 => What::File { size, program: octal(&head[100..108])? & 0o111 != 0 },
            b'5' if size == 0 => What::Folder,
            b'2' if size == 0 => What::Link(link.map_or_else(|| text(&head[157..257]), Ok)?),
            _ => return Err(bad(format!("{path}: neither a file, a folder nor a link"))),
        };
        let item = Item { path, what, zip: None };
        if size > MAX_BYTES || items.len() >= MAX_ENTRIES {
            return Err(bad("too large once unpacked"));
        }
        let mut body = (&mut tar).take(size);
        each(&item, &mut body)?;
        let left = body.limit() + padding;
        let skipped = io::copy(&mut (&mut tar).take(left), &mut io::sink()).map_err(cut)?;
        if skipped != left {
            return Err(bad("a .tar.gz cut short"));
        }
        items.push(item);
    }
    io::copy(&mut tar.take(1 << 20), &mut io::sink()).map_err(cut)?;
    Ok(items)
}

/// Archives made by hand, for the tests here and those of the whole.
#[doc(hidden)]
pub mod make {
    use std::io::Write;

    /// A path, its bytes (a link's target) and its Unix mode, type included.
    pub type Entry<'a> = (&'a str, &'a [u8], u32);

    pub fn zip(entries: &[Entry]) -> Vec<u8> {
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (path, data, mode) in entries {
            let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            deflate.write_all(data).unwrap();
            let body = deflate.finish().unwrap();
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let header = out.len() as u32;
            let mut common = Vec::new();
            for n in [20u16, 0, 8, 0, 33] {
                common.extend(n.to_le_bytes());
            }
            for n in [crc.sum(), body.len() as u32, data.len() as u32] {
                common.extend(n.to_le_bytes());
            }
            common.extend((path.len() as u16).to_le_bytes());
            common.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&common);
            out.extend(path.as_bytes());
            out.extend(body);
            directory.extend(b"PK\x01\x02\x14\x03");
            directory.extend(&common);
            directory.extend([0; 6]);
            directory.extend((mode << 16).to_le_bytes());
            directory.extend(header.to_le_bytes());
            directory.extend(path.as_bytes());
        }
        let start = out.len() as u32;
        out.extend(&directory);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((directory.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    pub fn tar_gz(entries: &[Entry]) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        for (path, data, mode) in entries {
            let mut head = [0u8; 512];
            let mut set = |at: usize, b: &[u8]| head[at..at + b.len()].copy_from_slice(b);
            set(0, path.as_bytes());
            set(100, format!("{:07o}", mode & 0o777).as_bytes());
            let link = mode & 0o170000 == 0o120000;
            set(124, format!("{:011o}", if link { 0 } else { data.len() }).as_bytes());
            set(148, b"        ");
            let kind = match mode & 0o170000 {
                0o040000 => b"5",
                0o120000 => b"2",
                // A hard link, which Massif's archives never have.
                0o010000 => b"1",
                0o020000 => b"x",
                _ => b"0",
            };
            set(156, kind);
            if link {
                set(157, data);
            }
            set(257, b"ustar  \0");
            let sum: u32 = head.iter().map(|b| *b as u32).sum();
            head[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            gz.write_all(&head).unwrap();
            if !link {
                gz.write_all(data).unwrap();
                gz.write_all(&vec![0; data.len().next_multiple_of(512) - data.len()]).unwrap();
            }
        }
        gz.write_all(&[0; 1024]).unwrap();
        gz.finish().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::make::{Entry, tar_gz, zip};
    use super::*;
    use std::path::PathBuf;

    const FILE: u32 = 0o100644;
    const PROGRAM: u32 = 0o100755;
    const FOLDER: u32 = 0o040755;
    const LINK: u32 = 0o120777;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("massif-archive-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn try_both(name: &str, entries: &[Entry]) -> [Result<Vec<Placed>, Fail>; 2] {
        let d = dir(name);
        let result = [("zip", zip(entries)), ("tar", tar_gz(entries))].map(|(kind, bytes)| {
            let archive = d.join(kind);
            std::fs::write(&archive, bytes).unwrap();
            let to = d.join(format!("{kind}-out"));
            let result = unpack(&archive, &to, &AtomicBool::new(false));
            assert!(result.is_ok() || !to.exists() || std::fs::read_dir(&to).unwrap().count() == 0, "{name}: judged before a file is written");
            result
        });
        // Nothing beside the two archives and their folders.
        let names: HashSet<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| ["zip", "tar", "zip-out", "tar-out"].contains(&n.as_str())), "{name}: {names:?}");
        result
    }

    #[test]
    fn a_release_unpacks_with_its_programs_and_links() {
        let big: Vec<u8> = (0..700_001u32).map(|n| (n.wrapping_mul(n) >> 5) as u8).collect();
        let mut entries: Vec<Entry> = vec![("massif-9.0.0/", b"", FOLDER), ("massif-9.0.0/massif", &big, PROGRAM), ("massif-9.0.0/lib/", b"", FOLDER), ("massif-9.0.0/lib/liba.so.2", b"library", FILE)];
        if cfg!(unix) {
            entries.push(("massif-9.0.0/lib/liba.so", b"liba.so.2", LINK));
        }
        for placed in try_both("good", &entries) {
            let placed = placed.unwrap();
            assert_eq!(placed.len(), if cfg!(unix) { 3 } else { 2 });
            assert_eq!(placed.iter().find(|p| p.path == "massif").unwrap().sha256, disk::sha256(&mut &big[..]).unwrap());
        }
        let d = dir("good-again");
        std::fs::write(d.join("a"), tar_gz(&entries)).unwrap();
        unpack(&d.join("a"), &d.join("out"), &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(d.join("out/massif")).unwrap(), big);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(d.join("out/massif")).unwrap().permissions().mode() & 0o777, 0o755);
            assert_eq!(std::fs::read(d.join("out/lib/liba.so")).unwrap(), b"library");
        }
        // Stopped, it says so.
        assert_eq!(unpack(&d.join("a"), &d.join("stopped"), &AtomicBool::new(true)), Err(Fail::Stopped));
    }

    #[test]
    fn a_hostile_archive_writes_nothing() {
        let cases: [(&str, &[Entry]); 16] = [
            ("up", &[("m/a", b"", FILE), ("m/../../evil", b"x", FILE)]),
            ("absolute", &[("/etc/evil", b"x", FILE)]),
            ("drive", &[("m/C:evil", b"x", FILE)]),
            ("backslash", &[("m/..\\evil", b"x", FILE)]),
            ("two-tops", &[("m/a", b"", FILE), ("n/a", b"", FILE)]),
            ("file-at-top", &[("evil", b"x", FILE)]),
            ("dot", &[("m/./a", b"x", FILE)]),
            ("twice", &[("m/a", b"x", FILE), ("m/a", b"y", FILE)]),
            ("twice-by-case", &[("m/massif", b"x", FILE), ("m/MASSIF", b"y", FILE)]),
            ("link-out", &[("m/a", b"../../../etc", LINK)]),
            ("link-absolute", &[("m/a", b"/etc/passwd", LINK)]),
            ("link-to-nothing", &[("m/a", b"b", LINK)]),
            ("through-a-link", &[("m/d/", b"", FOLDER), ("m/a", b"d", LINK), ("m/a/evil", b"x", FILE)]),
            ("device", &[("m/NUL.txt", b"x", FILE)]),
            ("fifo", &[("m/a", b"", 0o010644)]),
            ("empty", &[]),
        ];
        for (name, entries) in cases {
            for result in try_both(name, entries) {
                assert!(matches!(result, Err(Fail::BadArchive(_))), "{name}: {result:?}");
            }
        }
    }

    /// Every way to cut an archive or change it is refused, or gives the
    /// same files: never a panic, never others.
    #[test]
    fn a_damaged_archive_never_passes_for_another() {
        let d = dir("damaged");
        let entries: [Entry; 3] = [("m/", b"", FOLDER), ("m/massif", b"the program, long enough to be deflated: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", PROGRAM), ("m/README.md", b"read me", FILE)];
        for (kind, good) in [("zip", zip(&entries)), ("tar", tar_gz(&entries))] {
            let archive = d.join(kind);
            let mut k = 0;
            let mut check = |bytes: &[u8], what: &str| {
                k += 1;
                std::fs::write(&archive, bytes).unwrap();
                let to = d.join(format!("{kind}{k}"));
                if let Ok(placed) = unpack(&archive, &to, &AtomicBool::new(false)) {
                    for p in placed {
                        let read = std::fs::read(to.join(&p.path)).unwrap();
                        assert!(entries.iter().any(|e| e.1 == read), "{kind}, {what}: {} holds something else", p.path);
                    }
                }
                let _ = std::fs::remove_dir_all(&to);
            };
            for cut in 0..good.len() {
                check(&good[..cut], &format!("cut at {cut}"));
            }
            for at in 0..good.len() {
                let mut bytes = good.clone();
                bytes[at] ^= 0x41;
                check(&bytes, &format!("byte {at} changed"));
            }
        }
    }

    /// What another machine's tools may write one day, which the versions out
    /// must read: macOS's files of attributes, Windows's separators, names in
    /// POSIX's headers.
    #[test]
    fn the_ways_of_other_tools() {
        let dir = std::env::temp_dir().join(format!("massif-ways-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = 0o100644;
        let names = |bytes: Vec<u8>, to: &str| {
            std::fs::write(dir.join("a"), bytes).unwrap();
            let mut n: Vec<_> = unpack(&dir.join("a"), &dir.join(to), &AtomicBool::new(false)).unwrap().into_iter().map(|p| p.path).collect();
            n.sort();
            n
        };
        assert_eq!(names(make::zip(&[("__MACOSX/._M.app", b"x", file), ("M.app/._Contents", b"x", file), ("M.app/Contents/a", b"a", file), ("M.app/Contents/._a", b"x", file)]), "mac"), ["Contents/a"]);
        assert!(!dir.join("mac/._Contents").exists());
        let mut windows = make::zip(&[("Massif\\lib\\a.dll", b"a", file)]);
        let at = windows.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        windows[at + 5] = 0;
        assert_eq!(names(windows, "windows"), ["lib/a.dll"]);
        let long = format!("massif-1/{}/b", "d".repeat(120));
        let line = |k: &str, v: &str| {
            let n = k.len() + v.len() + 3;
            let n = n + (n + (n + 2).to_string().len()).to_string().len();
            format!("{n} {k}={v}\n")
        };
        let pax = line("path", &long);
        assert_eq!(names(make::tar_gz(&[("x", pax.as_bytes(), 0o020000), ("massif-1/cut", b"b", file)]), "pax"), [long.split_once('/').unwrap().1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The archives of a real release, when `MASSIF_RELEASES` names the
    /// folder they are in.
    #[test]
    fn a_real_release_unpacks() {
        let Some(from) = std::env::var_os("MASSIF_RELEASES").map(PathBuf::from) else { return };
        let mut read = 0;
        for entry in std::fs::read_dir(&from).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("Massif-") || !(name.ends_with(".zip") || name.ends_with(".tar.gz")) || (cfg!(windows) && name.contains("linux")) {
                continue;
            }
            let d = dir("real");
            let started = std::time::Instant::now();
            let placed = unpack(&entry.path(), &d.join("out"), &AtomicBool::new(false)).unwrap_or_else(|e| panic!("{name}: {e}"));
            println!("{name}: {} files in {:?}", placed.len(), started.elapsed());
            let program = if name.contains("macos") { "Contents/MacOS/massif" } else if name.contains("windows") { "Massif.exe" } else { "massif" };
            assert!(placed.iter().any(|p| p.path == program), "{name}: no {program}");
            std::fs::remove_dir_all(&d).unwrap();
            read += 1;
        }
        assert!(read > 0, "no release in {}", from.display());
    }
}
