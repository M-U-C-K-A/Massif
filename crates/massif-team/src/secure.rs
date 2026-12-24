//! The connection: a handshake of the Noise protocol, then messages of a
//! kind, encrypted.
//!
//! `NKpsk0`: the guest knows the host's public key (N**K**) and both the
//! link's secret (**psk0**), from the invitation. The secret goes into the
//! first message: a guest without it, or a host without the key, cannot make
//! one the other reads. No key or secret is ever sent or compared; what a
//! wrong one makes fails the cipher's own check. Each connection makes keys
//! of its own, so that a link found later opens nothing said before.
//!
//! What goes in clear is what tells one Massif from another ([`Hello`]): the
//! protocol's number and which link it is, both bound into the handshake.

use crate::queue::{Budget, Share};
use crate::{Invite, Role, Why, PROTOCOL};
use snow::{Builder, HandshakeState, StatelessTransportState};
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PATTERN: &str = "Noise_NKpsk0_25519_ChaChaPoly_BLAKE2s";
const MAGIC: &[u8; 8] = b"MSFTEAM\0";
/// The bytes of each of the handshake's messages: a key and a tag.
const SHAKE: usize = 48;
/// The most bytes of an encrypted piece, and its tag's.
const PIECE: usize = 65535;
const TAG: usize = 16;

/// How long the handshake may take in all.
pub const SHAKE_TIME: Duration = Duration::from_secs(6);
/// Nothing for as long: the connection is lost ([`PING`] says one is there).
pub const SILENCE: Duration = Duration::from_secs(20);
pub const PING_EVERY: Duration = Duration::from_secs(5);

/// The kinds of messages. The number says which way it goes: under 16, from
/// the guest.
pub mod kind {
    pub const PING: u8 = 255;
    /// Who one is: a name.
    pub const NAME: u8 = 1;
    /// A change: its number, then itself.
    pub const CHANGE: u8 = 2;
    pub const POINTER: u8 = 3;
    pub const WELCOME: u8 = 16;
    pub const PART: u8 = 17;
    pub const WHOLE: u8 = 18;
    /// A change in the host's order: its author, then itself.
    pub const ORDERED: u8 = 19;
    /// The guest's own change took its place in the order, or did not.
    pub const YOURS: u8 = 20;
    pub const REFUSED: u8 = 21;
    pub const PEOPLE: u8 = 22;
    pub const ROLE: u8 = 23;
    /// The end, and why.
    pub const BYE: u8 = 24;
}

/// The host's own key and the secrets of its links.
#[derive(Clone)]
pub struct Keys {
    pub private: Vec<u8>,
    pub public: [u8; 32],
    pub editor: [u8; 32],
    pub viewer: [u8; 32],
}

pub fn secret() -> [u8; 32] {
    let mut s = [0; 32];
    getrandom::fill(&mut s).expect("the system's random numbers");
    s
}

impl Keys {
    pub fn new() -> Option<Keys> {
        let pair = Builder::new(PATTERN.parse().ok()?).generate_keypair().ok()?;
        Some(Keys { public: pair.public.as_slice().try_into().ok()?, private: pair.private, editor: secret(), viewer: secret() })
    }
}

fn prologue(role: Role) -> Vec<u8> {
    let mut p = MAGIC.to_vec();
    p.extend_from_slice(&PROTOCOL.to_le_bytes());
    p.push(role as u8);
    p
}

/// The time left until `end`, for the next read.
fn within(s: &TcpStream, end: Instant) -> std::io::Result<()> {
    let left = end.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(std::io::ErrorKind::TimedOut.into());
    }
    s.set_read_timeout(Some(left))?;
    s.set_write_timeout(Some(left))
}

/// `buf` read whole before `end`, however few bytes come at a time.
fn read_by(s: &mut TcpStream, buf: &mut [u8], end: Instant) -> std::io::Result<()> {
    let mut at = 0;
    while at < buf.len() {
        within(s, end)?;
        match s.read(&mut buf[at..]) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => at += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Both ways of a connection made.
pub struct Pair {
    pub to: Sender,
    pub from: Receiver,
}

fn pair(stream: TcpStream, noise: HandshakeState) -> Result<Pair, Why> {
    let noise = Arc::new(noise.into_stateless_transport_mode().map_err(|_| Why::Damaged)?);
    let ready = || -> std::io::Result<(TcpStream, TcpStream)> {
        stream.set_read_timeout(Some(SILENCE))?;
        stream.set_write_timeout(Some(SILENCE))?;
        stream.set_nodelay(true)?;
        Ok((stream.try_clone()?, stream))
    };
    let (a, b) = ready().map_err(|_| Why::Lost)?;
    Ok(Pair { to: Sender { stream: BufWriter::with_capacity(1 << 17, a), noise: noise.clone(), nonce: 0, plain: Vec::new(), cipher: vec![0; PIECE] }, from: Receiver { stream: BufReader::with_capacity(1 << 17, b), noise, nonce: 0, plain: vec![0; PIECE], at: 0, len: 0, cipher: vec![0; PIECE] } })
}

/// The guest's side.
pub fn join(mut stream: TcpStream, invite: &Invite) -> Result<Pair, Why> {
    let end = Instant::now() + SHAKE_TIME;
    let hello = prologue(invite.role);
    let build = || Builder::new(PATTERN.parse()?).prologue(&hello)?.remote_public_key(&invite.host)?.psk(0, &invite.secret)?.build_initiator();
    let mut noise = build().map_err(|_| Why::OldLink)?;
    let mut out = [0; SHAKE];
    noise.write_message(&[], &mut out).map_err(|_| Why::OldLink)?;
    within(&stream, end).and_then(|_| stream.write_all(&[&hello[..], &out].concat())).map_err(|_| Why::NotMassif)?;
    let mut head = [0; 11];
    read_by(&mut stream, &mut head, end).map_err(|_| Why::NotMassif)?;
    if &head[..8] != MAGIC {
        return Err(Why::NotMassif);
    }
    match head[10] {
        _ if head[8..10] != PROTOCOL.to_le_bytes() => return Err(Why::OtherVersion),
        0 => {}
        2 => return Err(Why::Full),
        _ => return Err(Why::OldLink),
    }
    let mut back = [0; SHAKE];
    read_by(&mut stream, &mut back, end).map_err(|_| Why::Lost)?;
    // Only the holder of the host's key makes one that reads.
    noise.read_message(&back, &mut []).map_err(|_| Why::OldLink)?;
    pair(stream, noise)
}

/// The host's side: which link the guest holds, and the connection. (That
/// the guest is there now, and does not repeat what another once said, is
/// known once a first message of theirs reads.)
pub fn admit(mut stream: TcpStream, keys: &Keys, full: bool) -> Option<(Role, Pair)> {
    let end = Instant::now() + SHAKE_TIME;
    let mut head = [0; 11];
    read_by(&mut stream, &mut head, end).ok()?;
    if &head[..8] != MAGIC {
        return None;
    }
    let say = |status: u8, with: &[u8]| -> Option<()> {
        within(&stream, end).ok()?;
        (&stream).write_all(&[&MAGIC[..], &PROTOCOL.to_le_bytes(), &[status], with].concat()).ok()
    };
    if head[8..10] != PROTOCOL.to_le_bytes() {
        say(1, &[]);
        return None;
    }
    let (role, secret) = match head[10] {
        0 => (Role::Editor, &keys.editor),
        1 => (Role::Viewer, &keys.viewer),
        _ => return None,
    };
    let mut first = [0; SHAKE];
    read_by(&mut stream.try_clone().ok()?, &mut first, end).ok()?;
    let mut noise = Builder::new(PATTERN.parse().ok()?).prologue(&head).ok()?.local_private_key(&keys.private).ok()?.psk(0, secret).ok()?.build_responder().ok()?;
    if noise.read_message(&first, &mut []).is_err() {
        say(3, &[]);
        return None;
    }
    if full {
        say(2, &[]);
        return None;
    }
    let mut back = [0; SHAKE];
    noise.write_message(&[], &mut back).ok()?;
    say(0, &back)?;
    Some((role, pair(stream, noise).ok()?))
}

pub struct Sender {
    stream: BufWriter<TcpStream>,
    noise: Arc<StatelessTransportState>,
    nonce: u64,
    plain: Vec<u8>,
    cipher: Vec<u8>,
}

impl Sender {
    /// A message whole: its kind, its length, then `parts` one after the
    /// other.
    pub fn send(&mut self, kind: u8, parts: &[&[u8]]) -> std::io::Result<()> {
        let len: usize = parts.iter().map(|p| p.len()).sum();
        self.plain.push(kind);
        self.plain.extend_from_slice(&(len as u32).to_le_bytes());
        for mut p in parts.iter().copied() {
            while !p.is_empty() {
                let (now, later) = p.split_at(p.len().min(PIECE - TAG - self.plain.len()));
                self.plain.extend_from_slice(now);
                p = later;
                if self.plain.len() == PIECE - TAG {
                    self.piece()?;
                }
            }
        }
        if !self.plain.is_empty() {
            self.piece()?;
        }
        self.stream.flush()
    }

    /// The head of a message of `len` bytes that never come.
    #[cfg(test)]
    pub fn claim(&mut self, kind: u8, len: u32) -> std::io::Result<()> {
        self.plain.push(kind);
        self.plain.extend_from_slice(&len.to_le_bytes());
        self.piece()?;
        self.stream.flush()
    }

    fn piece(&mut self) -> std::io::Result<()> {
        let n = self.noise.write_message(self.nonce, &self.plain, &mut self.cipher).map_err(std::io::Error::other)?;
        self.nonce += 1;
        self.plain.clear();
        self.stream.write_all(&(n as u16).to_le_bytes())?;
        self.stream.write_all(&self.cipher[..n])
    }

    pub fn shut(&self) {
        let _ = self.stream.get_ref().shutdown(Shutdown::Both);
    }
}

pub struct Receiver {
    stream: BufReader<TcpStream>,
    noise: Arc<StatelessTransportState>,
    nonce: u64,
    plain: Vec<u8>,
    at: usize,
    len: usize,
    cipher: Vec<u8>,
}

/// A message, and the memory counted for it.
#[derive(Debug)]
pub struct Said {
    pub kind: u8,
    pub bytes: Vec<u8>,
    /// Given back once the message is read and dropped.
    _share: Option<Share>,
}

impl Receiver {
    /// For another thread to end the connection with.
    pub fn stream(&self) -> std::io::Result<TcpStream> {
        self.stream.get_ref().try_clone()
    }

    fn fill(&mut self) -> Result<(), Why> {
        let mut len = [0; 2];
        self.stream.read_exact(&mut len).map_err(|_| Why::Lost)?;
        let n = u16::from_le_bytes(len) as usize;
        self.stream.read_exact(&mut self.cipher[..n]).map_err(|_| Why::Lost)?;
        self.len = self.noise.read_message(self.nonce, &self.cipher[..n], &mut self.plain).map_err(|_| Why::Damaged)?;
        self.nonce += 1;
        self.at = 0;
        if self.len == 0 { Err(Why::Damaged) } else { Ok(()) }
    }

    /// The next message, pings passed over. `most`: the most bytes a kind of
    /// message may have; `None`, there is none such. Its memory is counted in
    /// `budget` before it is read, and grows as it comes.
    pub fn next(&mut self, most: impl Fn(u8) -> Option<usize>, budget: &Arc<Budget>) -> Result<Said, Why> {
        loop {
            if self.at == self.len {
                self.fill()?;
            }
            // A message begins a piece: its head is in it whole.
            let head = self.plain.get(self.at..self.len).and_then(|p| p.first_chunk::<5>()).ok_or(Why::Damaged)?;
            let (kind, len) = (head[0], u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize);
            self.at += 5;
            if kind == kind::PING && len == 0 {
                continue;
            }
            if most(kind).is_none_or(|m| len > m) {
                return Err(Why::Damaged);
            }
            let share = if len > 4096 { Some(budget.take(len, Duration::from_secs(300)).ok_or(Why::TooSlow)?) } else { None };
            let mut bytes = Vec::with_capacity(len.min(PIECE));
            while bytes.len() < len {
                if self.at == self.len {
                    self.fill()?;
                }
                let n = (len - bytes.len()).min(self.len - self.at);
                bytes.extend_from_slice(&self.plain[self.at..self.at + n]);
                self.at += n;
            }
            if self.at != self.len {
                return Err(Why::Damaged);
            }
            return Ok(Said { kind, bytes, _share: share });
        }
    }
}
