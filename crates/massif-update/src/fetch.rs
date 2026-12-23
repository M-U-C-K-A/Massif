//! A file of a release brought from GitHub, and nothing but it.

use crate::disk::Hash;
use crate::{Fail, Kind, plug};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// A file of a release, as GitHub's API describes it. Its address is not
/// read: it is made from the release's name and the file's.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(default)]
    pub size: u64,
    /// `sha256:` and its hexadecimal digits.
    #[serde(default)]
    pub digest: Option<String>,
}

impl Asset {
    /// The digits of its SHA-256.
    pub fn sha256(&self) -> Option<String> {
        let hex = self.digest.as_deref()?.strip_prefix("sha256:")?.to_ascii_lowercase();
        (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
    }
}

/// The file of `assets` for a build of `kind`: one with a digest, or none.
pub fn asset_for(assets: &[Asset], kind: Kind, version: &str) -> Option<Asset> {
    kind.files(version).iter().find_map(|name| assets.iter().find(|a| a.name == *name)).filter(|a| a.size > 0 && a.size <= MAX && a.sha256().is_some()).cloned()
}

/// No release of Massif is near this.
const MAX: u64 = 1 << 30;

/// Where releases come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The start of a file's address, up to the release's tag.
    files: String,
    /// The address of the latest release's description.
    pub latest: String,
    loopback: Option<u16>,
    /// Another host the files may be on.
    host: Option<String>,
}

impl Source {
    pub fn github(repository: &str) -> Self {
        Self { files: format!("https://github.com/{repository}/releases/download"), latest: format!("https://api.github.com/repos/{repository}/releases/latest"), loopback: None, host: None }
    }

    /// Files kept at another https address, which Massif's own site gives.
    pub fn elsewhere(files: &str) -> Option<Self> {
        let files = files.trim_end_matches('/');
        let host = files.strip_prefix("https://")?.split('/').next()?;
        let plain = host.contains('.') && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        plain.then(|| Self { files: files.into(), latest: String::new(), loopback: None, host: Some(host.to_ascii_lowercase()) })
    }

    /// A server of the tests, on this computer.
    pub fn loopback(port: u16) -> Self {
        Self { files: format!("http://127.0.0.1:{port}/files"), latest: format!("http://127.0.0.1:{port}/latest"), loopback: Some(port), host: None }
    }

    /// Whether `url` may be asked: over HTTPS, GitHub and where it keeps its
    /// files; or the tests' server, and it alone.
    fn allows(&self, url: &str) -> bool {
        if let Some(port) = self.loopback {
            return url.starts_with(&format!("http://127.0.0.1:{port}/"));
        }
        let Some(rest) = url.strip_prefix("https://") else { return false };
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        self.host.as_deref() == Some(host) || host == "github.com" || host == "api.github.com" || (host.ends_with(".githubusercontent.com") && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
    }

    fn agent(&self, agent: &str) -> ureq::Agent {
        ureq::Agent::config_builder()
            .https_only(self.loopback.is_none())
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            // A connection gone quiet, not a slow one.
            .timeout_per_read(Some(Duration::from_secs(30)))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(agent)
            .build()
            .into()
    }

    /// `url` from byte `from`, its redirections followed among the places
    /// allowed.
    fn open(&self, agent: &ureq::Agent, url: &str, from: u64) -> Result<ureq::http::Response<ureq::Body>, Fail> {
        let mut url = url.to_owned();
        for _ in 0..5 {
            if !self.allows(&url) {
                return Err(Fail::NotTheFile("GitHub sent to an address that is not its own".into()));
            }
            let mut ask = agent.get(&url).header("Accept", "application/octet-stream");
            if from > 0 {
                ask = ask.header("Range", format!("bytes={from}-"));
            }
            let answer = ask.call().map_err(|e| Fail::Offline(e.to_string()))?;
            match answer.status().as_u16() {
                301 | 302 | 303 | 307 | 308 => url = answer.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default().to_owned(),
                200 | 206 => return Ok(answer),
                status => return Err(Fail::Refused(status)),
            }
        }
        Err(Fail::NotTheFile("too many redirections".into()))
    }
}

/// How many times a connection that breaks is taken up again where it was.
const TRIES: u32 = 5;

/// Bring `asset` of the release `tag` to `to`, telling `progress` the bytes
/// come so far. What is at `to` afterwards is the file GitHub describes, or
/// nothing.
pub fn download(source: &Source, tag: &str, asset: &Asset, to: &Path, user_agent: &str, progress: &dyn Fn(u64), stop: &AtomicBool) -> Result<(), Fail> {
    let result = bring(source, tag, asset, to, user_agent, progress, stop);
    if result.is_err() {
        let _ = std::fs::remove_file(to);
    }
    result
}

fn bring(source: &Source, tag: &str, asset: &Asset, to: &Path, user_agent: &str, progress: &dyn Fn(u64), stop: &AtomicBool) -> Result<(), Fail> {
    let plain = |s: &str| !s.is_empty() && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+~".contains(&b));
    let sha256 = asset.sha256().filter(|_| asset.size <= MAX).ok_or(Fail::NoFile)?;
    if !plain(tag) || !plain(&asset.name) {
        return Err(Fail::NoFile);
    }
    let url = format!("{}/{tag}/{}", source.files, asset.name);
    let agent = source.agent(user_agent);
    let disk = |e: std::io::Error| Fail::at(to, &e);
    let mut file = File::create(to).map_err(disk)?;
    let (mut hash, mut have) = (Hash::default(), 0u64);
    let mut buffer = vec![0u8; 128 << 10];
    let mut tries = 0;
    while have < asset.size {
        plug::step("a part of the download");
        let broken = match source.open(&agent, &url, have) {
            Ok(answer) => {
                let resumed = answer.status().as_u16() == 206;
                if have > 0 && !resumed {
                    // From the start again: a server that does not resume.
                    file = File::create(to).map_err(disk)?;
                    (hash, have) = (Hash::default(), 0);
                }
                let mut body = answer.into_body().into_reader();
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return Err(Fail::Stopped);
                    }
                    match body.read(&mut buffer) {
                        Ok(0) => break Fail::Offline(format!("the connection closed after {have} bytes of {}", asset.size)),
                        Ok(n) => {
                            if have + n as u64 > asset.size {
                                return Err(Fail::NotTheFile(format!("longer than the {} bytes GitHub gives", asset.size)));
                            }
                            file.write_all(&buffer[..n]).map_err(disk)?;
                            hash.add(&buffer[..n]);
                            have += n as u64;
                            tries = 0;
                            progress(have);
                            if have == asset.size {
                                break Fail::Stopped;
                            }
                        }
                        Err(e) => break Fail::Offline(e.to_string()),
                    }
                }
            }
            // A refusal is not asked again; a connection is.
            Err(e @ Fail::Offline(_)) => e,
            Err(e) => return Err(e),
        };
        if have < asset.size {
            tries += 1;
            if tries >= TRIES {
                return Err(broken);
            }
            for _ in 0..tries * 5 {
                if stop.load(Ordering::Relaxed) {
                    return Err(Fail::Stopped);
                }
                std::thread::sleep(Duration::from_millis(if source.loopback.is_some() { 2 } else { 200 }));
            }
        }
    }
    file.sync_all().map_err(disk)?;
    let got = hash.hex();
    if got != sha256 {
        return Err(Fail::NotTheFile(format!("its SHA-256 is {got}, not {sha256}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU32;

    /// A server that answers each request with what `answer` writes: the
    /// request's path, its first byte asked, and how many came before.
    fn serve(answer: impl Fn(&str, u64, u32) -> Vec<u8> + Send + 'static) -> (Source, Arc<AtomicU32>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(AtomicU32::new(0));
        let asked = count.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_owned();
                let mut from = 0;
                for line in lines.by_ref().take_while(|l| !l.is_empty()) {
                    if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        from = range.trim_end_matches('-').parse().unwrap();
                    }
                }
                let k = asked.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(&answer(&path, from, k));
            }
        });
        (Source::loopback(port), count)
    }

    fn ok(status: &str, length: usize, body: &[u8]) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n").into_bytes();
        out.extend_from_slice(body);
        out
    }

    fn asset(bytes: &[u8]) -> Asset {
        Asset { name: "Massif-9.0.0-macos.zip".into(), size: bytes.len() as u64, digest: Some(format!("sha256:{}", crate::disk::sha256(&mut &bytes[..]).unwrap())) }
    }

    fn to(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("massif-fetch-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("download")
    }

    fn body() -> Vec<u8> {
        (0..400_000u32).flat_map(|n| (n.wrapping_mul(2_654_435_761) >> 7).to_le_bytes()).collect()
    }

    fn get(source: &Source, asset: &Asset, to: &Path) -> Result<(), Fail> {
        download(source, "v9.0.0", asset, to, "test", &|_| (), &AtomicBool::new(false))
    }

    #[test]
    fn a_file_comes_whole_through_a_redirection() {
        let (source, _) = serve(|path, _, _| match path {
            "/files/v9.0.0/Massif-9.0.0-macos.zip" => {
                format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{}/store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", PORT.load(Ordering::SeqCst)).into_bytes()
            }
            "/store" => ok("200 OK", body().len(), &body()),
            _ => ok("404 Not Found", 0, b""),
        });
        static PORT: AtomicU32 = AtomicU32::new(0);
        PORT.store(source.loopback.unwrap() as u32, Ordering::SeqCst);
        let to = to("whole");
        get(&source, &asset(&body()), &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), body());
    }

    #[test]
    fn a_connection_that_breaks_is_taken_up_where_it_was() {
        let (source, asked) = serve(|_, from, k| {
            let body = body();
            let rest = &body[from as usize..];
            let part = if k < 3 { &rest[..rest.len() / 2] } else { rest };
            ok(if from > 0 { "206 Partial Content" } else { "200 OK" }, rest.len(), part)
        });
        let to = to("broken");
        get(&source, &asset(&body()), &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), body());
        assert_eq!(asked.load(Ordering::SeqCst), 4);
    }

    /// Whatever comes that is not the file GitHub describes, nothing is kept.
    #[test]
    fn anything_else_leaves_nothing() {
        let to = to("wrong");
        let good = asset(&body());
        type Answer = fn(&str, u64, u32) -> Vec<u8>;
        type Expected = fn(&Fail) -> bool;
        let cases: [(&str, Answer, Expected); 7] = [
            ("cut short, always at the same place", |_, from, _| if from == 0 { ok("200 OK", body().len(), &body()[..1000]) } else { ok("206 Partial Content", body().len() - 1000, b"") }, |f| matches!(f, Fail::Offline(_))),
            ("another file of its size", |_, _, _| ok("200 OK", body().len(), &vec![7; body().len()]), |f| matches!(f, Fail::NotTheFile(_))),
            (
                "one byte changed",
                |_, _, _| {
                    let mut b = body();
                    b[777_777] ^= 1;
                    ok("200 OK", b.len(), &b)
                },
                |f| matches!(f, Fail::NotTheFile(_)),
            ),
            (
                "longer",
                |_, _, _| {
                    let mut b = body();
                    b.push(0);
                    ok("200 OK", b.len(), &b)
                },
                |f| matches!(f, Fail::NotTheFile(_)),
            ),
            ("not there", |_, _, _| ok("404 Not Found", 0, b""), |f| *f == Fail::Refused(404)),
            ("sent elsewhere", |_, _, _| b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(), |f| matches!(f, Fail::NotTheFile(_))),
            ("round in circles", |path, _, _| format!("HTTP/1.1 302 Found\r\nLocation: {path}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes(), |f| matches!(f, Fail::NotTheFile(_))),
        ];
        for (what, answer, expected) in cases {
            let (source, _) = serve(answer);
            let fail = get(&source, &good, &to).unwrap_err();
            assert!(expected(&fail), "{what}: {fail:?}");
            assert!(!to.exists(), "{what}: something was kept");
        }
        // No digest from GitHub: not even asked.
        let (source, asked) = serve(|_, _, _| ok("200 OK", body().len(), &body()));
        for bad in [None, Some("sha256:12".to_owned()), Some("md5:0123456789abcdef0123456789abcdef".to_owned())] {
            assert_eq!(get(&source, &Asset { digest: bad, ..good.clone() }, &to), Err(Fail::NoFile));
        }
        assert_eq!(download(&source, "../../x", &good, &to, "test", &|_| (), &AtomicBool::new(false)), Err(Fail::NoFile));
        assert_eq!(asked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn stopped_it_leaves_nothing() {
        let (source, _) = serve(|_, _, _| ok("200 OK", body().len(), &body()));
        let to = to("stopped");
        let stop = AtomicBool::new(false);
        let halfway = |n: u64| if n > 500_000 { stop.store(true, Ordering::Relaxed) };
        assert_eq!(download(&source, "v9.0.0", &asset(&body()), &to, "test", &halfway, &stop), Err(Fail::Stopped));
        assert!(!to.exists());
    }

    #[test]
    fn only_github_over_https_is_asked() {
        let other = Source::elsewhere("https://example.org/massif/").unwrap();
        assert!(other.allows("https://example.org/massif/v1.7.0/x.zip") && other.allows("https://github.com/x") && !other.allows("http://example.org/x") && !other.allows("https://example.org.evil.com/x"));
        assert!(["http://example.org", "https://user@example.org/x", "https://localhost/x", "https://example.org:8/x", "file:///x"].iter().all(|u| Source::elsewhere(u).is_none()));
        let source = Source::github("M-U-C-K-A/Massif");
        for good in ["https://github.com/a", "https://objects.githubusercontent.com/x?y", "https://release-assets.githubusercontent.com/x"] {
            assert!(source.allows(good), "{good}");
        }
        for bad in ["http://github.com/a", "https://github.com.evil.org/a", "https://evilgithubusercontent.com/", "https://a@evil.org/.githubusercontent.com", "https://evil.org#.githubusercontent.com", "https://x:1.githubusercontent.com/", "https://evil.org\\.githubusercontent.com/", "file:///etc/passwd", ""] {
            assert!(!source.allows(bad), "{bad}");
        }
    }

    #[test]
    fn a_file_is_found_with_its_digest_or_not_at_all() {
        let good = asset(b"x");
        let list = [Asset { name: "massif-cli-9.0.0-macos.zip".into(), ..good.clone() }, good.clone()];
        assert_eq!(asset_for(&list, Kind::MacApp, "9.0.0"), Some(good.clone()));
        assert_eq!(asset_for(&list, Kind::MacApp, "9.0.1"), None);
        assert_eq!(asset_for(&list, Kind::AppImage, "9.0.0"), None);
        assert_eq!(asset_for(&[Asset { digest: None, ..good.clone() }], Kind::MacApp, "9.0.0"), None);
        assert_eq!(asset_for(&[Asset { size: 0, ..good }], Kind::MacApp, "9.0.0"), None);
    }
}
