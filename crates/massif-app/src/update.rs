//! New versions: once a day at most, off the main thread, Massif asks
//! GitHub which release of Massif is the latest, and says so when it is
//! newer than the one running. It sends nothing about the user (the request
//! carries Massif's version as its user agent, and no more), and stays
//! silent when offline or refused. What is done of it then is the user's:
//! see `update_install`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The repository the releases are published from.
pub const REPOSITORY: &str = "M-U-C-K-A/Massif";
/// GitHub's answer for the latest release (neither a draft nor a
/// pre-release).
const LATEST: &str = "https://api.github.com/repos/M-U-C-K-A/Massif/releases/latest";
/// Its answer for the last ones, betas among them: what a beta asks, whose
/// next version may be another beta, which is never the latest release.
const LAST: &str = "https://api.github.com/repos/M-U-C-K-A/Massif/releases?per_page=10";
/// Asked when GitHub's API gives no answer Massif understands, or a release
/// without a file for it: nothing is there while all is well. A file put
/// there (`website/`, published as Massif's site) is the way to the versions
/// out if GitHub's answers, the names of the files or their place change:
/// written as GitHub's answer, and `files`, if they are elsewhere.
pub const ELSEWHERE: &str = "https://m-u-c-k-a.github.io/Massif/update.json";
/// How long an answer is kept before GitHub is asked again.
pub const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The version running: Cargo.toml's, or the tag's a release was built from
/// (`1.0.0-beta.1`), as `build.rs` gives it.
pub const RUNNING: &str = env!("MASSIF_VERSION");

/// A version, `1.2.3`, a `v` before it allowed, and after it a pre-release
/// (`-beta.2`) and build data (`+abc`, not compared). The order is
/// semver's: a pre-release comes before its release, and pre-releases of
/// the same numbers by their dot-separated parts, numbers numerically and
/// before words (`beta.2` < `beta.10` < `rc.1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub numbers: [u64; 3],
    /// The parts of the pre-release, empty for a release.
    pre: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        self.numbers.cmp(&other.numbers).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => self.pre.cmp(&other.pre),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let text = text.split('+').next().unwrap_or(text);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut numbers = [0u64; 3];
        let mut parts = core.split('.');
        for (k, n) in numbers.iter_mut().enumerate() {
            match parts.next() {
                Some(p) => *n = p.parse().ok()?,
                // "1.2" is 1.2.0; "1" alone is not a version.
                None if k == 2 => {}
                None => return None,
            }
        }
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|p| match p.parse() {
                    Ok(n) => Some(Part::Number(n)),
                    Err(_) if !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => Some(Part::Word(p.to_ascii_lowercase())),
                    Err(_) => None,
                })
                .collect::<Option<_>>()?,
        };
        Some(Self { numbers, pre })
    }

    /// Whether it is a pre-release (a beta).
    pub fn is_pre_release(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.numbers;
        write!(f, "{a}.{b}.{c}")?;
        for (k, p) in self.pre.iter().enumerate() {
            f.write_str(if k == 0 { "-" } else { "." })?;
            match p {
                Part::Number(n) => write!(f, "{n}")?,
                Part::Word(w) => f.write_str(w)?,
            }
        }
        Ok(())
    }
}

/// A release, as GitHub describes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    /// Its notes, in Markdown.
    #[serde(default)]
    pub body: Option<String>,
    /// Its page on GitHub.
    pub html_url: String,
    /// A beta, which GitHub's latest release never is.
    #[serde(default)]
    pub prerelease: bool,
    /// Its files.
    #[serde(default)]
    pub assets: Vec<massif_update::Asset>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draft: bool,
    /// Where its files are, when not on GitHub's releases: an https address,
    /// which the tag and the file's name follow. Said by [`ELSEWHERE`] alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<String>,
}

impl Release {
    pub fn version(&self) -> Option<Version> {
        Version::parse(&self.tag_name)
    }

    /// Whether it is newer than `running`, and one to offer it: a beta is
    /// offered only to a beta (GitHub's latest release is never one, but an
    /// answer is not trusted that far).
    pub fn is_newer_than(&self, running: &str) -> bool {
        match (self.version(), Version::parse(running)) {
            (Some(new), Some(old)) => new > old && (old.is_pre_release() || !(new.is_pre_release() || self.prerelease)),
            _ => false,
        }
    }

    /// The page to open: GitHub's page of this release, and nothing else
    /// whatever the answer said.
    pub fn page(&self) -> String {
        let prefix = format!("https://github.com/{REPOSITORY}/releases/");
        if self.html_url.starts_with(&prefix) || (self.files.is_some() && self.html_url.starts_with("https://")) { self.html_url.clone() } else { format!("{prefix}latest") }
    }

    /// What is new since `running`: the notes' sections `## New in X.Y.Z`
    /// of the versions after it, newest first as the notes have them; the
    /// whole notes when they are not in sections.
    pub fn notes_since(&self, running: &str) -> String {
        let body = self.body.as_deref().unwrap_or("").replace("\r\n", "\n");
        let old = Version::parse(running);
        let mut out = String::new();
        let (mut sections, mut keep) = (false, false);
        for line in body.lines() {
            if let Some(title) = line.strip_prefix("## ") {
                sections = true;
                let version = title.split_whitespace().find_map(Version::parse);
                keep = match (version, &old) {
                    (Some(v), Some(old)) => v > *old,
                    _ => false,
                };
            }
            if keep {
                out.push_str(line);
                out.push('\n');
            }
        }
        if sections && !out.trim().is_empty() { out } else { body }
    }
}

/// The last answer, kept in `update.json` next to `startup.log`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cache {
    /// When GitHub was last asked and answered, in seconds since 1970.
    pub checked: u64,
    pub release: Release,
    /// The version of Massif that asked: another asks for itself.
    #[serde(default)]
    pub by: String,
}

pub fn default_cache() -> Option<PathBuf> {
    crate::startup::log_dir().map(|d| d.join("update.json"))
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Cache {
    pub fn read(path: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn write(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if let Ok(bytes) = serde_json::to_vec_pretty(self)
            && std::fs::write(&tmp, bytes).is_ok()
        {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    /// Whether it is recent enough at `now` not to ask again (a clock set
    /// back makes it old).
    pub fn fresh(&self, now: u64) -> bool {
        self.by == RUNNING && now >= self.checked && now - self.checked < EVERY.as_secs()
    }
}

/// How long [`fetch_github`] waits before failing, in the tests: a network
/// that does not answer.
#[cfg(test)]
pub static TEST_BLOCKED_NETWORK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How GitHub is reached: the URL asked, the body answered, or why not.
pub type Fetch = fn(&str) -> Result<String, String>;

/// Ask GitHub, over HTTPS, with Massif's version as the user agent and
/// nothing else about who asks.
pub fn fetch_github(url: &str) -> Result<String, String> {
    // A network that does not answer, for the tests (see `startup_tests`).
    #[cfg(test)]
    {
        let ms = TEST_BLOCKED_NETWORK.load(std::sync::atomic::Ordering::SeqCst);
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(ms));
            return Err("the network did not answer (a test)".to_owned());
        }
    }
    // A build of the tests of whole updates asks a server on this computer.
    let test = crate::update_install::test_port().map(|port| {
        let (last, elsewhere) = (format!("http://127.0.0.1:{port}/last"), format!("http://127.0.0.1:{port}/elsewhere"));
        if url == LAST { last } else if url == ELSEWHERE { elsewhere } else { massif_update::Source::loopback(port).latest }
    });
    let url = test.as_deref().unwrap_or(url);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent(format!("Massif/{RUNNING}"))
        .build()
        .into();
    let mut answer = agent.get(url).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    answer.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// GitHub answers one release, or a list of them.
#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    One(Box<Release>),
    Many(Vec<Release>),
}

/// The release `url` has for `running`: the newest of those it may be
/// offered, else the newest it knows of.
fn ask(fetch: Fetch, url: &str, running: &str) -> Option<Release> {
    let body = fetch(url).inspect_err(|e| log::info!("no answer about new versions: {e}")).ok()?;
    let releases = match serde_json::from_str(&body) {
        Ok(Answer::One(r)) => vec![*r],
        Ok(Answer::Many(r)) => r,
        Err(e) => {
            log::info!("an answer about new versions not understood: {e}");
            return None;
        }
    };
    let releases = releases.into_iter().filter(|r| !r.draft && (url == ELSEWHERE || r.files.is_none()));
    releases.filter_map(|r| Some((r.is_newer_than(running), r.version()?, r))).max_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1))).map(|r| r.2)
}

/// Ask for the latest release, and keep the answer in `cache`. `None`
/// when offline, refused, or the answer is not one.
pub fn check(fetch: Fetch, cache: &Path, now: u64) -> Option<Release> {
    let beta = Version::parse(RUNNING).is_some_and(|v| v.is_pre_release());
    let release = ask(fetch, if beta { LAST } else { LATEST }, RUNNING).or_else(|| ask(fetch, ELSEWHERE, RUNNING))?;
    Cache { checked: now, release: release.clone(), by: RUNNING.into() }.write(cache);
    Some(release)
}

/// What [`ELSEWHERE`] has that is newer, when GitHub's release has no file
/// for this build.
pub fn elsewhere(fetch: Fetch) -> Option<Release> {
    ask(fetch, ELSEWHERE, RUNNING).filter(|r| r.is_newer_than(RUNNING))
}

/// The latest release known, and the check under way.
#[derive(Default)]
pub struct Updates {
    /// The latest release, as last heard (from the cache or GitHub).
    pub latest: Option<Release>,
    pending: Option<Receiver<Option<Release>>>,
    /// Whether a check was started (or the cache answered) in this run.
    started: bool,
    /// The user asked (Massif ▸ Check for Updates…): the answer is told
    /// even with the daily check off.
    pub asked: bool,
    /// What puts it in Massif's place.
    pub installer: crate::update_install::Installer,
}

impl Updates {
    /// Read the cache; if it is older than a day, ask GitHub again on a
    /// thread of its own, and wake the window when it answers. What the
    /// cache held stands meanwhile, and if no answer comes.
    pub fn start(&mut self, ctx: &egui::Context, cache: PathBuf, fetch: Fetch) {
        if self.started {
            return;
        }
        self.started = true;
        let now = now_secs();
        let cached = Cache::read(&cache);
        let fresh = cached.as_ref().is_some_and(|c| c.fresh(now));
        self.latest = cached.map(|c| c.release);
        if fresh {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("massif new versions".into()).spawn(move || {
            let _ = tx.send(check(fetch, &cache, now));
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.pending = Some(rx);
        }
    }

    /// Ask GitHub now, on a thread of its own, whatever the cache holds
    /// (unless an answer is awaited already).
    pub fn ask_now(&mut self, ctx: &egui::Context, cache: PathBuf, fetch: Fetch) {
        self.asked = true;
        if self.pending.is_some() {
            return;
        }
        self.started = true;
        if self.latest.is_none() {
            self.latest = Cache::read(&cache).map(|c| c.release);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let now = now_secs();
        let spawned = std::thread::Builder::new().name("massif new versions".into()).spawn(move || {
            let _ = tx.send(check(fetch, &cache, now));
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.pending = Some(rx);
        }
    }

    /// Take the answer, once it came.
    pub fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(answer) => {
                if answer.is_some() {
                    self.latest = answer;
                }
                self.pending = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.pending = None,
        }
    }

    /// The release to tell of: newer than `running`, and not the one
    /// skipped.
    pub fn offer(&self, running: &str, skipped: Option<&str>) -> Option<&Release> {
        self.latest.as_ref().filter(|r| r.is_newer_than(running) && skipped.is_none_or(|s| Version::parse(s) != r.version()))
    }

    /// Whether the answer is still awaited.
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    #[cfg(test)]
    pub fn known(release: Release) -> Self {
        Self { latest: Some(release), started: true, ..Self::default() }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A release as GitHub answers it, cut down.
    pub const FIXTURE: &str = r#"{
        "url": "https://api.github.com/repos/M-U-C-K-A/Massif/releases/1",
        "html_url": "https://github.com/M-U-C-K-A/Massif/releases/tag/v9.1.0",
        "tag_name": "v9.1.0",
        "name": "Massif 9.1.0",
        "draft": false,
        "prerelease": false,
        "body": "Massif is a map editor for Minecraft Java worlds.\r\n\r\n## New in 9.1.0\r\n\r\n**Rivers that find their way.** Rivers now run downhill on their own, around hills, into lakes and out to the sea.\r\n\r\n**Faster export.** A map of 2,116 tiles is written in **two** seconds.\r\n\r\n## New in 9.0.0\r\n\r\n**Caves under the map.** The `Caves` layer digs tunnels and caverns.\r\n\r\n## New in 0.5.2\r\n\r\n**Old news.** Already known.\r\n",
        "assets": []
    }"#;

    pub fn fixture() -> Release {
        serde_json::from_str(FIXTURE).unwrap()
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("massif-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn versions_compare() {
        let v = |s| Version::parse(s).unwrap_or_else(|| panic!("{s}"));
        assert_eq!(v("v0.6.0").numbers, [0, 6, 0]);
        assert_eq!(v("0.6").numbers, [0, 6, 0]);
        assert!(v("v0.10.0") > v("0.9.9"), "numbers, not text");
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.6.1") > v("0.6.0"));
        assert!(v("0.6.0") > v("0.6.0-beta.2"), "a pre-release comes before its release");
        assert!(v("0.6.0-beta") > v("0.5.9"));
        assert_eq!(v("V0.6.0"), v("0.6.0"));
        assert_eq!(v("0.6.0+build"), v("0.6.0"));
        for bad in ["", "v", "1", "a.b.c", "1.2.3.4", "1..2", "latest"] {
            assert!(Version::parse(bad).is_none(), "{bad:?}");
        }
        let r = fixture();
        assert!(r.is_newer_than("0.6.0") && r.is_newer_than("9.0.9"));
        assert!(!r.is_newer_than("9.1.0") && !r.is_newer_than("10.0.0"), "the same or older is not news");
        assert!(!r.is_newer_than("not a version"));
    }

    #[test]
    fn a_build_as_new_as_the_release_is_told_of_nothing() {
        let release = |tag: &str| Release { tag_name: tag.to_owned(), ..fixture() };
        // A build of main named after the next version, or the release
        // itself: nothing is out for it.
        for running in ["1.2.0", "1.1.1", "1.2.0-beta.1", "1.1.2"] {
            assert!(!release("v1.1.1").is_newer_than(running), "{running}");
        }
        assert!(release("v1.1.1").is_newer_than("1.1.0"));
        assert!(release("v1.1.1").is_newer_than("1.1.1-beta.3"), "a beta tester is told of the release");
    }

    #[test]
    fn betas_come_in_semver_order() {
        let v = |s| Version::parse(s).unwrap_or_else(|| panic!("{s}"));
        assert!(v("1.0.0-beta.1") < v("1.0.0-beta.2") && v("1.0.0-beta.2") < v("1.0.0"));
        assert!(v("0.6.0") < v("1.0.0-beta.1"));
        assert!(v("1.0.0-beta.2") < v("1.0.0-beta.10"), "numbers, not text");
        assert!(v("1.0.0-alpha") < v("1.0.0-alpha.1") && v("1.0.0-alpha.1") < v("1.0.0-beta") && v("1.0.0-beta.11") < v("1.0.0-rc.1"));
        assert_eq!(v("v1.0.0-beta.1+abc"), v("1.0.0-beta.1"));
        assert_eq!(v("v1.0.0-beta.1").to_string(), "1.0.0-beta.1");
        assert_eq!(v("1.0.0").to_string(), "1.0.0");
        assert!(v("1.0.0-beta.1").is_pre_release() && !v("1.0.0").is_pre_release());
        for bad in ["1.0.0-", "1.0.0-beta..1", "1.0.0-be ta"] {
            assert!(Version::parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn betas_are_offered_to_betas_only() {
        let release = |tag: &str, prerelease| Release { tag_name: tag.into(), html_url: format!("https://github.com/{REPOSITORY}/releases/tag/{tag}"), prerelease, ..fixture() };
        // A beta tester is told of the release once it is out.
        assert!(release("v1.0.0", false).is_newer_than("1.0.0-beta.1"));
        assert!(Updates::known(release("v1.0.0", false)).offer("1.0.0-beta.2", None).is_some());
        // ...and of a later beta, should one be the answer.
        assert!(release("v1.0.0-beta.2", true).is_newer_than("1.0.0-beta.1"));
        assert!(!release("v1.0.0-beta.1", true).is_newer_than("1.0.0-beta.2"));
        // While the beta is out, the latest release is the last stable one:
        // nothing to tell its testers.
        assert!(!release("v0.6.0", false).is_newer_than("1.0.0-beta.1"));
        // A stable user is never pushed to a beta, whichever way it is marked.
        assert!(!release("v1.0.0-beta.1", true).is_newer_than("0.6.0"));
        assert!(!release("v1.0.0-beta.1", false).is_newer_than("0.6.0"));
        assert!(!release("v1.0.0", true).is_newer_than("0.6.0"));
        assert!(Updates::known(release("v1.0.0-beta.1", true)).offer("0.6.0", None).is_none());
        assert!(release("v1.0.0", false).is_newer_than("0.6.0"));
        // A cache written before the field was there reads as a release.
        let old: Release = serde_json::from_str(r#"{"tag_name": "v0.6.0", "html_url": "https://github.com/M-U-C-K-A/Massif/releases/tag/v0.6.0"}"#).unwrap();
        assert!(!old.prerelease);
        // The beta's notes: the release's sections after it.
        assert!(fixture().notes_since("9.1.0-beta.1").starts_with("## New in 9.1.0"));
    }

    /// From one version to the next, whatever is published around them: what
    /// a build asks, and what it is offered. 1.6.0 is on people's computers
    /// for good: this may gain cases, not lose any.
    #[test]
    fn each_version_finds_its_next() {
        let one = |tag: &str| {
            let pre = tag.contains('-');
            format!(r#"{{"tag_name": "v{tag}", "html_url": "https://github.com/M-U-C-K-A/Massif/releases/tag/v{tag}", "prerelease": {pre}, "draft": false}}"#)
        };
        fn answer(body: Option<String>, url: &str) -> Result<String, String> {
            body.ok_or_else(|| url.to_owned())
        }
        thread_local!(static SAID: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
        let fetch: Fetch = |url| answer(SAID.with(|s| s.borrow().clone()), url);
        let offered = |running: &str, url: &str, tags: &[&str]| {
            let list = tags.iter().map(|t| one(t)).collect::<Vec<_>>().join(",");
            SAID.with(|s| *s.borrow_mut() = Some(if url == LATEST { list } else { format!("[{list}]") }));
            ask(fetch, url, running).filter(|r| r.is_newer_than(running)).map(|r| r.tag_name)
        };
        let some = |tag: &str| Some(tag.to_owned());
        assert_eq!(offered("1.6.0-beta.1", LAST, &["1.6.0-beta.2", "1.6.0-beta.1", "1.5.2"]), some("v1.6.0-beta.2"));
        assert_eq!(offered("1.6.0-beta.2", LAST, &["1.6.0-beta.2", "1.6.0-beta.1", "1.5.2"]), None);
        assert_eq!(offered("1.6.0-beta.2", LAST, &["1.6.0", "1.6.0-beta.2", "1.6.0-beta.1", "1.5.2"]), some("v1.6.0"));
        assert_eq!(offered("1.6.0-beta.9", LAST, &["1.6.0-beta.10", "1.5.3", "1.6.0-beta.9"]), some("v1.6.0-beta.10"));
        assert_eq!(offered("1.6.0", LATEST, &["1.6.1"]), some("v1.6.1"));
        assert_eq!(offered("1.6.1", LATEST, &["1.7.0"]), some("v1.7.0"));
        assert_eq!(offered("1.7.0", LATEST, &["1.10.0"]), some("v1.10.0"));
        assert_eq!(offered("1.9.12", LATEST, &["2.0.0"]), some("v2.0.0"));
        assert_eq!(offered("1.6.0", LATEST, &["1.6.0"]), None);
        // A stable one, asked anything, is never given a beta.
        assert_eq!(offered("1.6.0", ELSEWHERE, &["1.7.0-beta.1", "1.6.0"]), None);
        assert_eq!(offered("1.6.0", ELSEWHERE, &["1.7.0-beta.1", "1.6.1", "1.6.0"]), some("v1.6.1"));
        // One not finished, or that does not read, hides no other.
        let odd = one("1.8.0").replace(r#""draft": false"#, r#""draft": true"#);
        SAID.with(|s| *s.borrow_mut() = Some(format!("[{odd},{},{}]", one("nightly"), one("1.6.0"))));
        assert_eq!(ask(fetch, LAST, "1.6.0-beta.2").map(|r| r.tag_name), some("v1.6.0"));
    }

    /// GitHub gone, or its answers changed: what Massif's own site has.
    #[test]
    fn the_other_address_is_asked_when_github_has_nothing() {
        let d = dir("elsewhere");
        let cache = d.join("update.json");
        let there: Fetch = |url| if url == ELSEWHERE { Ok(FIXTURE.replace("\"assets\": []", "\"assets\": [], \"files\": \"https://example.org/massif\"").replace("https://github.com/M-U-C-K-A/Massif/releases/tag/", "https://example.org/")) } else { Err("http status: 410".into()) };
        let r = check(there, &cache, 5).expect("the other's");
        assert_eq!((r.tag_name.as_str(), r.files.as_deref(), r.page().as_str()), ("v9.1.0", Some("https://example.org/massif"), "https://example.org/v9.1.0"));
        // GitHub's own answer sends nowhere else.
        let github: Fetch = |url| if url == ELSEWHERE { Err(String::new()) } else { Ok(FIXTURE.replace("\"assets\": []", "\"assets\": [], \"files\": \"https://example.org/massif\"")) };
        assert_eq!(check(github, &cache, 5), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_running_version_is_cargos_or_the_tags() {
        let running = Version::parse(RUNNING).expect(RUNNING);
        assert_eq!(running.numbers, Version::parse(env!("CARGO_PKG_VERSION")).unwrap().numbers);
        assert_eq!(running.to_string(), RUNNING);
    }

    #[test]
    fn notes_keep_what_is_new() {
        let r = fixture();
        let since = r.notes_since("0.6.0");
        assert!(since.starts_with("## New in 9.1.0") && since.contains("## New in 9.0.0"), "{since}");
        assert!(!since.contains("Old news") && !since.contains("map editor for"), "{since}");
        assert!(!since.contains('\r'));
        let since = r.notes_since("9.0.0");
        assert!(since.contains("Rivers") && !since.contains("Caves"), "{since}");
        // Notes not in sections are shown whole.
        let plain = Release { body: Some("Fixes a crash.".into()), ..r.clone() };
        assert_eq!(plain.notes_since("0.6.0"), "Fixes a crash.");
        assert_eq!(Release { body: None, ..r.clone() }.notes_since("0.6.0"), "");
        // Only GitHub's page of the release opens.
        assert_eq!(r.page(), "https://github.com/M-U-C-K-A/Massif/releases/tag/v9.1.0");
        let odd = Release { html_url: "https://example.com/x".into(), ..r };
        assert_eq!(odd.page(), "https://github.com/M-U-C-K-A/Massif/releases/latest");
    }

    #[test]
    fn the_answer_is_cached_a_day() {
        let d = dir("cache");
        let cache = d.join("update.json");
        let now = 1_800_000_000;
        let got = check(|url| if url == LATEST { Ok(FIXTURE.to_owned()) } else { Err(url.to_owned()) }, &cache, now);
        assert_eq!(got, Some(fixture()));
        let kept = Cache::read(&cache).expect("kept");
        assert_eq!(kept, Cache { checked: now, release: fixture(), by: RUNNING.into() });
        assert!(kept.fresh(now) && kept.fresh(now + EVERY.as_secs() - 1));
        assert!(!kept.fresh(now + EVERY.as_secs()), "asked again after a day");
        assert!(!kept.fresh(now - 10), "a clock set back asks again");
        assert!(!Cache { by: "1.5.2".into(), ..kept.clone() }.fresh(now), "another version's answer is not this one's");
        // A fresh cache answers alone: GitHub is not asked.
        let ctx = egui::Context::default();
        let mut u = Updates::default();
        let mut cache_now = kept.clone();
        cache_now.checked = now_secs();
        cache_now.write(&cache);
        u.start(&ctx, cache.clone(), |_| panic!("GitHub asked though the cache is fresh"));
        assert!(!u.waiting());
        assert_eq!(u.offer("0.6.0", None), Some(&fixture()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silent_when_offline_or_refused() {
        let d = dir("offline");
        let cache = d.join("update.json");
        for fetch in [
            (|_: &str| Err("dns error: failed to lookup address".to_owned())) as Fetch,
            |_| Err("http status: 403".to_owned()),
            |_| Ok("<html>rate limited</html>".to_owned()),
            |_| Ok(r#"{"message": "Not Found"}"#.to_owned()),
        ] {
            assert_eq!(check(fetch, &cache, 1), None);
            assert!(!cache.exists(), "nothing kept from no answer");
            let ctx = egui::Context::default();
            let mut u = Updates::default();
            u.start(&ctx, cache.clone(), fetch);
            for _ in 0..500 {
                u.poll();
                if !u.waiting() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(!u.waiting() && u.latest.is_none() && u.offer("0.6.0", None).is_none());
        }
        // Offline with an old answer kept: the old answer stands.
        Cache { checked: 1, release: fixture(), by: RUNNING.into() }.write(&cache);
        let ctx = egui::Context::default();
        let mut u = Updates::default();
        u.start(&ctx, cache.clone(), |_| Err("offline".to_owned()));
        while u.waiting() {
            u.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(u.offer("0.6.0", None).map(|r| r.tag_name.as_str()), Some("v9.1.0"));
        assert_eq!(Cache::read(&cache).unwrap().checked, 1, "kept as it was");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// GitHub itself, over the network: `cargo test -p massif-app live_github -- --ignored`.
    #[test]
    #[ignore]
    fn live_github() {
        let d = dir("live");
        let r = check(fetch_github, &d.join("update.json"), now_secs()).expect("GitHub answers");
        println!("latest: {} {}", r.tag_name, r.page());
        assert!(r.version().is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_skipped_version_is_not_offered() {
        let u = Updates::known(fixture());
        assert!(u.offer("0.6.0", None).is_some());
        assert!(u.offer("0.6.0", Some("9.1.0")).is_none());
        assert!(u.offer("0.6.0", Some("v9.1.0")).is_none());
        assert!(u.offer("0.6.0", Some("9.0.0")).is_some(), "a newer one than the one skipped is offered");
        assert!(u.offer("9.1.0", None).is_none());
    }
}
