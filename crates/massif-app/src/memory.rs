//! The memory Massif may take on this computer, as it is now.
//!
//! What a cache or a simulation may take was worked out from the memory the
//! computer has. On Linux nothing says no when the other programs hold most
//! of it: the kernel gives what is asked for, then ends the process. There,
//! and on Windows, what counts is what is free now, and in a container or
//! under a limit on the user's session (systemd's, a sandbox's) what the
//! control group leaves. A Mac compresses and swaps instead, and keeps the
//! rule of the memory it has.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What Massif may have in all: what it takes now and what is free, in
/// bytes. The same for five seconds, then kept while it changes by less than
/// a tenth, so that a choice made from it does not waver. `None` when the
/// system does not say, and on a Mac.
pub fn room() -> Option<u64> {
    static LAST: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, room)) = *last
        && at.elapsed() < Duration::from_secs(5)
    {
        return Some(room);
    }
    let now = available()? + crate::devtools::memory_in_use().unwrap_or(0);
    let room = last.map(|l| l.1).filter(|was| was.abs_diff(now) < was / 10).unwrap_or(now);
    *last = Some((Instant::now(), room));
    Some(room)
}

/// The memory free for Massif to take now, in bytes, without the system
/// swapping: what the system says, or what the control groups leave if less.
pub fn available() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let free = kilobytes(&std::fs::read_to_string("/proc/meminfo").ok()?, "MemAvailable:")?;
        let group = std::fs::read_to_string("/proc/self/cgroup").ok().and_then(|text| group_left(std::path::Path::new("/sys/fs/cgroup"), &text));
        Some(group.map_or(free, |g| g.min(free)))
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: the struct, its length set as the call asks.
        (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.ullAvailPhys)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        None
    }
}

/// The line `name` of a /proc file, given there in kilobytes, in bytes.
#[cfg(any(target_os = "linux", test))]
fn kilobytes(text: &str, name: &str) -> Option<u64> {
    text.lines().find_map(|l| l.strip_prefix(name))?.split_whitespace().next()?.parse::<u64>().ok().map(|kb| kb * 1024)
}

/// What the control groups of the process leave it, the least of them from
/// its own up to the root: their limit less what they hold, the files kept
/// in memory that nobody used lately counted as free. `None` with no limit.
/// `cgroup`: /proc/self/cgroup, version 2 (`0::/user.slice/…`).
#[cfg(any(target_os = "linux", test))]
fn group_left(root: &std::path::Path, cgroup: &str) -> Option<u64> {
    let own = cgroup.lines().find_map(|l| l.strip_prefix("0::"))?.trim_start_matches('/');
    let number = |file: std::path::PathBuf| std::fs::read_to_string(file).ok()?.trim().parse::<u64>().ok();
    root.join(own)
        .ancestors()
        .take_while(|d| d.starts_with(root))
        .filter_map(|dir| {
            // "max" (no limit) is no number.
            let limit = [number(dir.join("memory.max")), number(dir.join("memory.high"))].into_iter().flatten().min()?;
            let held = number(dir.join("memory.current")).unwrap_or(0);
            let files = std::fs::read_to_string(dir.join("memory.stat")).ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("inactive_file "))?.trim().parse::<u64>().ok()).unwrap_or(0);
            Some(limit.saturating_sub(held.saturating_sub(files)))
        })
        .min()
}

/// What the terrain engine's cache may hold at least, in bytes: a graph's
/// previews at every level.
pub const LEAST_CACHE: usize = 256 << 20;

/// The same while Apply runs: the windows of a simulation around the one
/// being made, without which each would be made again and again.
pub const LEAST_FOR_APPLY: usize = 1 << 30;

/// What the terrain engine's cache may hold while no Apply runs, of the
/// `had` it was made with: a quarter of `room` at most.
pub fn idle_cache(had: usize, room: Option<u64>) -> usize {
    room.map_or(had, |r| had.min((r as usize / 4).max(LEAST_CACHE)))
}

/// How short of memory the computer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Short {
    /// Under a tenth of what it has free, a gigabyte at most.
    Little,
    /// Under half of that: the system may soon end a program.
    Almost,
}

pub fn short_by(available: u64, ram: u64) -> Option<Short> {
    let little = (ram / 10).min(1 << 30);
    match available {
        a if a < little / 2 => Some(Short::Almost),
        a if a < little => Some(Short::Little),
        _ => None,
    }
}

/// Whether the computer was short of memory a second ago: a view out of
/// sight gives its memory back at once.
static SHORT: AtomicBool = AtomicBool::new(false);

pub fn set_short(short: bool) {
    SHORT.store(short, Ordering::Relaxed);
}

pub fn short() -> bool {
    SHORT.load(Ordering::Relaxed)
}

/// Something large was let go: what it held is given back to the system
/// within a few seconds (see [`give_back_if_asked`]).
static FREED: AtomicBool = AtomicBool::new(false);

pub fn freed() {
    FREED.store(true, Ordering::Relaxed);
}

/// Once a second: what was freed since [`freed`] was called goes back to the
/// system, once the graphics card's driver has let its part go too.
pub fn give_back_if_asked(ctx: &egui::Context) {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if ASKED.swap(false, Ordering::Relaxed) {
        give_back();
    }
    if FREED.swap(false, Ordering::Relaxed) {
        ASKED.store(true, Ordering::Relaxed);
        ctx.request_repaint_after(Duration::from_millis(1100));
    }
}

/// Gives the system back the memory freed, on a thread of its own: on Linux
/// the C library keeps what it was given back for itself, in up to eight
/// heaps a core, hundreds of megabytes after a large map or a dialog of
/// pictures.
pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // One at a time.
        static UNDER_WAY: AtomicBool = AtomicBool::new(false);
        if UNDER_WAY.swap(true, Ordering::AcqRel) {
            return;
        }
        let started = std::thread::Builder::new().name("memory".into()).spawn(|| {
            // SAFETY: takes no pointer; the C library locks its heaps itself.
            unsafe {
                libc::malloc_trim(0);
            }
            UNDER_WAY.store(false, Ordering::Release);
        });
        if started.is_err() {
            UNDER_WAY.store(false, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_group_s_limit_counts() {
        let root = std::env::temp_dir().join(format!("massif-cgroup-{}", std::process::id()));
        let own = root.join("user.slice/app.scope");
        std::fs::create_dir_all(&own).unwrap();
        let put = |dir: &std::path::Path, file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        put(&own, "memory.max", "max\n");
        put(&own, "memory.current", "1000\n");
        let of = || group_left(&root, "0::/user.slice/app.scope\n");
        assert_eq!(of(), None, "no limit");
        // The limit of the slice above it, some of what it holds being files.
        put(&root.join("user.slice"), "memory.max", "8000000\n");
        put(&root.join("user.slice"), "memory.current", "5000000\n");
        put(&root.join("user.slice"), "memory.stat", "anon 1\ninactive_file 1000000\n");
        assert_eq!(of(), Some(4_000_000));
        // Its own, less.
        put(&own, "memory.high", "3000\n");
        assert_eq!(of(), Some(2000));
        put(&own, "memory.current", "9000\n");
        assert_eq!(of(), Some(0), "past it already");
        assert_eq!(group_left(&root, "5:memory:/x\n"), None, "version 1");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn caches_follow_what_is_left() {
        const GB: u64 = 1 << 30;
        assert_eq!(idle_cache(2 << 30, None), 2 << 30);
        assert_eq!(idle_cache(2 << 30, Some(12 * GB)), 2 << 30);
        assert_eq!(idle_cache(2 << 30, Some(4 * GB)), 1 << 30);
        assert_eq!(idle_cache(2 << 30, Some(GB / 2)), LEAST_CACHE);
        assert_eq!([2 * GB, GB - 1, GB / 2 - 1].map(|a| short_by(a, 16 * GB)), [None, Some(Short::Little), Some(Short::Almost)]);
        assert_eq!([GB / 2, GB / 4].map(|a| short_by(a, 4 * GB)), [None, Some(Short::Little)]);
    }

    #[test]
    fn the_memory_free_is_read() {
        assert_eq!(kilobytes("MemTotal:  16 kB\nMemAvailable:    2048 kB\n", "MemAvailable:"), Some(2 << 20));
        if cfg!(any(target_os = "linux", windows)) {
            let free = available().expect("said");
            assert!(free > 0 && free <= crate::report::ram_bytes().unwrap(), "{free}");
            assert!(room().unwrap() >= crate::devtools::memory_in_use().unwrap() / 2);
        }
        give_back();
    }
}
