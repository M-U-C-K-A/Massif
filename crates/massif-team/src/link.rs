//! The invitation: `massif://join/<address>:<port>/<key>`.

use crate::{Role, PORT};

/// What lets someone join: where the host is, the key that proves it is
/// them, and the secret that proves one was invited.
#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub address: String,
    pub port: u16,
    pub role: Role,
    pub(crate) host: [u8; 32],
    pub(crate) secret: [u8; 32],
}

/// Its key and its secret are not for a log.
impl std::fmt::Debug for Invite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Invite({}:{}, {:?})", self.address, self.port, self.role)
    }
}

const START: &str = "massif://join/";
const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn to_text(bytes: &[u8]) -> String {
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (k, &b)| n | (b as u32) << (16 - 8 * k));
        (0..=c.len()).for_each(|k| out.push(DIGITS[(n >> (18 - 6 * k) & 63) as usize] as char));
    }
    out
}

fn from_text(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for c in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (k, d) in c.iter().enumerate() {
            n |= (DIGITS.iter().position(|a| a == d)? as u32) << (18 - 6 * k);
        }
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

/// An address and its port, as typed: `192.168.1.20`, `name.example:4000`,
/// `[fe80::1]:4000`.
pub(crate) fn place(text: &str) -> Option<(String, u16)> {
    let text = text.trim();
    let (host, port) = match text.strip_prefix('[') {
        Some(rest) => {
            let (host, rest) = rest.split_once(']')?;
            (host, rest.strip_prefix(':'))
        }
        None if text.matches(':').count() > 1 => (text, None),
        None => text.split_once(':').map_or((text, None), |(h, p)| (h, Some(p))),
    };
    let sound = !host.is_empty() && host.len() <= 253 && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_:%".contains(c));
    let port = port.map_or(Some(PORT), |p| p.parse().ok().filter(|&p| p > 0))?;
    sound.then(|| (host.into(), port))
}

impl Invite {
    /// Read a link. `None`: it is none, or not whole.
    pub fn parse(text: &str) -> Option<Invite> {
        let text = text.trim().trim_matches(['<', '>', '"', '`']);
        if text.len() > 512 || !text.is_ascii() || !text.get(..START.len())?.eq_ignore_ascii_case(START) {
            return None;
        }
        let (at, key) = text[START.len()..].split_once('/')?;
        let (address, port) = place(at)?;
        let raw = from_text(key.trim_end_matches('/'))?;
        let (&role, keys) = raw.split_first()?;
        let role = match role {
            0 => Role::Editor,
            1 => Role::Viewer,
            _ => return None,
        };
        let (host, secret) = keys.split_first_chunk::<32>()?;
        Some(Invite { address, port, role, host: *host, secret: secret.try_into().ok()? })
    }

    /// The link, to give to someone.
    pub fn link(&self) -> String {
        let mut raw = vec![self.role as u8];
        raw.extend_from_slice(&self.host);
        raw.extend_from_slice(&self.secret);
        format!("{START}{}/{}", self.place(), to_text(&raw))
    }

    /// Where the host is, to show.
    pub fn place(&self) -> String {
        if self.address.contains(':') { format!("[{}]:{}", self.address, self.port) } else { format!("{}:{}", self.address, self.port) }
    }

    /// The same, at another address: `None` if it reads as none.
    pub fn at(&self, place: &str) -> Option<Invite> {
        let (address, port) = self::place(place)?;
        Some(Invite { address, port, ..self.clone() })
    }
}
