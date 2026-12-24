//! The host: the port, those who come in, and the order of the changes.

use crate::queue::{Budget, Queue, Waited};
use crate::secure::{self, kind, Keys, Pair, Said, PING_EVERY};
use crate::{clean_name, Invite, News, Person, Pointer, Role, Turn, Wake, Why, MOST_GUESTS};
use massif_core::live::{Outcome, Parts, Refused, Session, MOST_BYTES};
use massif_core::world::World;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The most connections that have proved nothing yet, and of one address.
const MOST_SHAKES: usize = 8;
const MOST_SHAKES_OF_ONE: usize = 3;
/// The most bytes of changes that wait to be sent to someone: past it, their
/// connection is too slow for the map.
const MOST_WAITING: usize = 256 << 20;
/// The bytes all messages coming in may take together.
const INCOMING: usize = 256 << 20;
/// The messages of one guest that wait to be read: past it, no more is read
/// from them for now.
const MOST_UNREAD: usize = 256;
/// So many messages that cannot be, and their guest is let go.
const MOST_WRONG: u32 = 3;

/// Something to send to a guest.
enum Out {
    Map(Vec<u8>, Parts),
    Ordered(u32, Arc<[u8]>),
    Yours(u64),
    Refused(u64),
    People(Arc<[u8]>),
    Role(Role),
    Bye(Why),
}

/// Something a guest's threads tell the host.
enum In {
    Change(Said),
    At(Option<Pointer>),
    Gone(Why),
}

/// A connection let in by its link, not yet given the map.
struct Knock {
    name: String,
    role: Role,
    out: Arc<Queue<Out>>,
    inbox: Arc<Queue<In>>,
    stream: TcpStream,
}

struct Member {
    id: u32,
    name: String,
    role: Role,
    at: Option<Pointer>,
    out: Arc<Queue<Out>>,
    inbox: Arc<Queue<In>>,
    stream: TcpStream,
    wrong: u32,
}

/// What the threads share.
struct Shared {
    keys: Mutex<Keys>,
    stop: AtomicBool,
    /// Those in, and those on their way in.
    people: AtomicUsize,
    shakes: Mutex<HashMap<IpAddr, usize>>,
    knocks: Queue<Knock>,
    budget: Arc<Budget>,
    wake: Wake,
}

/// The map shared from this computer. Dropped, everyone is told it ended.
pub struct Host {
    shared: Arc<Shared>,
    port: u16,
    name: String,
    at: Option<Pointer>,
    members: Vec<Member>,
    next: u32,
    said: Option<(Instant, Vec<Person>)>,
}

impl Host {
    /// Share on `port` (0: any that is free) as `name`. `wake` is called when
    /// someone sent something.
    pub fn start(port: u16, name: &str, wake: Wake) -> std::io::Result<Host> {
        Host::on(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port, name, wake)
    }

    pub(crate) fn on(address: IpAddr, port: u16, name: &str, wake: Wake) -> std::io::Result<Host> {
        let listener = TcpListener::bind((address, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let keys = Keys::new().ok_or_else(|| std::io::Error::other("no key could be made"))?;
        let shared = Arc::new(Shared { keys: Mutex::new(keys), stop: AtomicBool::new(false), people: AtomicUsize::new(0), shakes: Mutex::default(), knocks: Queue::default(), budget: Budget::new(INCOMING), wake });
        let s = shared.clone();
        std::thread::Builder::new().name("massif team door".into()).spawn(move || door(&listener, &s))?;
        Ok(Host { shared, port, name: clean_name(name), at: None, members: Vec::new(), next: 1, said: None })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// This computer's address on its own network, as far as it knows: what
    /// others on the same network reach it at. (Nothing is sent.)
    pub fn own_address() -> Option<String> {
        let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
    }

    fn keys(&self) -> std::sync::MutexGuard<'_, Keys> {
        self.shared.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(crate) fn shared_keys(&self, f: impl Fn(&mut Keys)) {
        f(&mut self.keys());
    }

    /// The invitation to join as `role`, this computer being reached at
    /// `address`.
    pub fn invite(&self, role: Role, address: &str) -> Invite {
        let k = self.keys();
        Invite { address: address.into(), port: self.port, role, host: k.public, secret: if role == Role::Editor { k.editor } else { k.viewer } }
    }

    /// Make new links: those given before open nothing more. Those who are
    /// in stay.
    pub fn renew_links(&mut self) {
        let mut k = self.keys();
        (k.editor, k.viewer) = (secure::secret(), secure::secret());
    }

    /// Everyone on the map, the host first.
    pub fn people(&self) -> Vec<Person> {
        let me = Person { id: 0, name: self.name.clone(), role: None, at: self.at };
        std::iter::once(me).chain(self.members.iter().map(|m| Person { id: m.id, name: m.name.clone(), role: Some(m.role), at: m.at })).collect()
    }

    /// Someone may change the map from now on, or no more. One who no longer
    /// may cannot come back with the link they had.
    pub fn set_role(&mut self, id: u32, role: Role) {
        let Some(m) = self.members.iter_mut().find(|m| m.id == id && m.role != role) else { return };
        m.role = role;
        m.out.push(Out::Role(role), 0, usize::MAX);
        if role == Role::Viewer {
            self.keys().editor = secure::secret();
        }
    }

    /// Someone is let out, and the links are made anew: theirs opens nothing
    /// more.
    pub fn remove(&mut self, id: u32) {
        if let Some(i) = self.members.iter().position(|m| m.id == id) {
            let m = self.members.remove(i);
            m.out.push(Out::Bye(Why::Removed), 0, usize::MAX);
            m.inbox.close();
            self.renew_links();
        }
    }

    /// Where the host's own pointer is.
    pub fn point(&mut self, at: Option<Pointer>) {
        self.at = at;
    }

    /// What the host's own user did, found by [`Session::collect`] or made by
    /// an undo: ordered at once, and told to all.
    pub fn own(&mut self, map: &mut World, session: &mut Session, out: Outcome, turn: &mut Turn) {
        let mut out = out;
        let send = std::mem::take(&mut out.send);
        turn.add(out);
        turn.add(session.order_own(map));
        for m in send {
            self.tell(0, &m.bytes, None);
        }
    }

    fn tell(&self, author: u32, bytes: &Arc<[u8]>, but: Option<u32>) {
        for m in self.members.iter().filter(|m| Some(m.id) != but) {
            if !m.out.push(Out::Ordered(author, bytes.clone()), bytes.len(), MOST_WAITING) && !m.out.is_closed() {
                // Seen as gone at the next look.
                m.inbox.push(In::Gone(Why::TooSlow), 0, usize::MAX);
            }
        }
    }

    /// Look at what the user did if they did something (`look`), then at what
    /// the others sent, for about `time` at most.
    pub fn turn(&mut self, map: &mut World, session: &mut Session, look: bool, time: Duration) -> Turn {
        let end = Instant::now() + time;
        let mut turn = Turn::default();
        if look || self.members.iter().any(|m| m.inbox.len() > 0) || self.shared.knocks.len() > 0 {
            let out = session.collect(map);
            self.own(map, session, out, &mut turn);
        }
        while let Some(k) = self.shared.knocks.pop() {
            self.let_in(k, session, &mut turn);
        }
        // One message of each in turn, so that no one keeps the others
        // waiting.
        let mut i = 0;
        let mut quiet = 0;
        while !self.members.is_empty() && quiet < self.members.len() && Instant::now() < end {
            i %= self.members.len();
            let next = self.members[i].inbox.pop();
            match next {
                None => quiet += 1,
                Some(said) => {
                    quiet = 0;
                    if self.hear(i, said, map, session, &mut turn) {
                        continue;
                    }
                }
            }
            i += 1;
        }
        if self.members.iter().any(|m| m.inbox.len() > 0) {
            (self.shared.wake)();
        }
        self.tell_people();
        turn
    }

    /// One message of member `i`. True: they are gone.
    fn hear(&mut self, i: usize, said: In, map: &mut World, session: &mut Session, turn: &mut Turn) -> bool {
        let (id, role) = (self.members[i].id, self.members[i].role);
        match said {
            In::At(at) => self.members[i].at = at,
            In::Gone(why) => {
                let m = self.members.remove(i);
                m.out.push(Out::Bye(why.clone()), 0, usize::MAX);
                if why == Why::TooSlow {
                    let _ = m.stream.shutdown(Shutdown::Both);
                }
                turn.news.push(News::Left { name: m.name, why });
                return true;
            }
            In::Change(said) => {
                let Some((seq, bytes)) = said.bytes.split_first_chunk::<8>() else { return false };
                let seq = u64::from_le_bytes(*seq);
                let answer = |out| self.members[i].out.push(out, 0, usize::MAX);
                if role == Role::Viewer {
                    answer(Out::Refused(seq));
                    return false;
                }
                match session.receive(map, id, bytes) {
                    Ok(mut out) => {
                        answer(Out::Yours(seq));
                        self.tell(id, &bytes.into(), Some(id));
                        let send = std::mem::take(&mut out.send);
                        self.own(map, session, Outcome { send, ..out }, turn);
                    }
                    Err(why) => {
                        answer(Out::Refused(seq));
                        let m = &mut self.members[i];
                        // What is only too large may be sent in good faith.
                        m.wrong += u32::from(why != Refused::TooMuch);
                        if m.wrong >= MOST_WRONG {
                            m.inbox.push(In::Gone(Why::Damaged), 0, usize::MAX);
                        }
                    }
                }
            }
        }
        false
    }

    fn let_in(&mut self, k: Knock, session: &Session, turn: &mut Turn) {
        let id = self.next;
        let viewer = k.role == Role::Viewer;
        let Some((welcome, parts)) = session.welcome(id, viewer).filter(|_| self.members.len() < MOST_GUESTS) else {
            k.out.push(Out::Bye(Why::Full), 0, usize::MAX);
            return;
        };
        self.next += 1;
        let taken = |n: &str| n == self.name || self.members.iter().any(|m| m.name == n);
        let name = std::iter::once(k.name.clone()).chain((2..).map(|n| format!("{} {n}", k.name))).find(|n| !taken(n)).unwrap_or_default();
        k.out.push(Out::Map(welcome, parts), 0, usize::MAX);
        turn.news.push(News::Joined { name: name.clone(), role: k.role });
        self.members.push(Member { id, name, role: k.role, at: None, out: k.out, inbox: k.inbox, stream: k.stream, wrong: 0 });
    }

    /// Who is there and where, to all, ten times a second at most.
    fn tell_people(&mut self) {
        let people = self.people();
        if self.members.is_empty() || self.said.as_ref().is_some_and(|(t, p)| t.elapsed() < Duration::from_millis(100) || *p == people) {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(&people) else { return };
        let bytes: Arc<[u8]> = bytes.into();
        for m in &self.members {
            m.out.renew(Out::People(bytes.clone()), |o| matches!(o, Out::People(_)));
        }
        self.said = Some((Instant::now(), people));
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        while let Some(k) = self.shared.knocks.pop() {
            k.out.push(Out::Bye(Why::Ended), 0, usize::MAX);
        }
        self.shared.knocks.close();
        for m in &self.members {
            m.out.push(Out::Bye(Why::Ended), 0, usize::MAX);
            m.inbox.close();
        }
    }
}

/// One of `count`, given back when dropped.
struct Counted(Arc<Shared>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.people.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Takes the connections that come, until the host is dropped.
fn door(listener: &TcpListener, shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::Relaxed) {
        let Ok((stream, from)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let ip = from.ip();
        let mut shakes = shared.shakes.lock().unwrap_or_else(PoisonError::into_inner);
        if shakes.values().sum::<usize>() >= MOST_SHAKES || shakes.get(&ip).is_some_and(|&n| n >= MOST_SHAKES_OF_ONE) {
            continue;
        }
        *shakes.entry(ip).or_default() += 1;
        drop(shakes);
        let s = shared.clone();
        let done = move |s: &Shared| {
            let mut shakes = s.shakes.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(n) = shakes.get_mut(&ip) {
                *n -= 1;
                if *n == 0 {
                    shakes.remove(&ip);
                }
            }
        };
        let made = std::thread::Builder::new().name("massif team guest".into()).spawn(move || {
            let come = shake(stream, &s);
            done(&s);
            if let Some((knock, pair, counted)) = come {
                serve(knock, pair, &s, counted);
            }
        });
        if made.is_err() {
            done(shared);
        }
    }
}

/// The handshake, and the guest's name.
fn shake(stream: TcpStream, s: &Arc<Shared>) -> Option<(Knock, Pair, Counted)> {
    stream.set_nonblocking(false).ok()?;
    let keys = s.keys.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let full = s.people.fetch_add(1, Ordering::Relaxed) >= MOST_GUESTS;
    let counted = Counted(s.clone());
    let (role, mut pair) = secure::admit(stream, &keys, full)?;
    let said = pair.from.next(|k| (k == kind::NAME).then_some(256), &s.budget).ok()?;
    let name = clean_name(&String::from_utf8_lossy(&said.bytes));
    let stream = pair.from.stream().ok()?;
    Some((Knock { name, role, out: Arc::default(), inbox: Arc::default(), stream }, pair, counted))
}

/// Read what a guest sends, another thread writing to them.
fn serve(knock: Knock, pair: Pair, s: &Arc<Shared>, _counted: Counted) {
    let (out, inbox) = (knock.out.clone(), knock.inbox.clone());
    let Pair { to, mut from } = pair;
    let queue = out.clone();
    let writer = std::thread::Builder::new().name("massif team to guest".into()).spawn(move || write(to, &queue));
    if writer.is_err() || !s.knocks.push(knock, 0, usize::MAX) {
        out.push(Out::Bye(Why::Ended), 0, usize::MAX);
        return;
    }
    (s.wake)();
    let most = |k| match k {
        kind::CHANGE => Some(MOST_BYTES + 8),
        kind::POINTER => Some(256),
        _ => None,
    };
    let why = loop {
        let said = match from.next(most, &s.budget) {
            Ok(said) => said,
            Err(why) => break why,
        };
        let item = match said.kind {
            kind::POINTER => In::At(serde_json::from_slice::<Option<Pointer>>(&said.bytes).ok().flatten().and_then(Pointer::sound)),
            _ => In::Change(said),
        };
        if matches!(item, In::At(_)) {
            inbox.renew(item, |i| matches!(i, In::At(_)));
        } else {
            // Read no faster than the app takes.
            while inbox.len() >= MOST_UNREAD && !s.stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(20));
            }
            if !inbox.push(item, 0, usize::MAX) {
                break Why::Ended;
            }
        }
        (s.wake)();
    };
    inbox.push(In::Gone(why), 0, usize::MAX);
    out.close();
    (s.wake)();
}

fn write(mut to: secure::Sender, queue: &Queue<Out>) {
    let mut go = || -> std::io::Result<()> {
        loop {
            match queue.wait(PING_EVERY) {
                Waited::Nothing => to.send(kind::PING, &[])?,
                Waited::Closed => return Ok(()),
                Waited::Item(Out::Map(welcome, parts)) => {
                    to.send(kind::WELCOME, &[&welcome])?;
                    // Made as they are sent: the map is not held twice.
                    for p in parts {
                        to.send(kind::PART, &[&p])?;
                    }
                    to.send(kind::WHOLE, &[])?;
                }
                Waited::Item(Out::Ordered(author, bytes)) => to.send(kind::ORDERED, &[&author.to_le_bytes(), &bytes])?,
                Waited::Item(Out::Yours(seq)) => to.send(kind::YOURS, &[&seq.to_le_bytes()])?,
                Waited::Item(Out::Refused(seq)) => to.send(kind::REFUSED, &[&seq.to_le_bytes()])?,
                Waited::Item(Out::People(bytes)) => to.send(kind::PEOPLE, &[&bytes])?,
                Waited::Item(Out::Role(role)) => to.send(kind::ROLE, &[&[role as u8]])?,
                Waited::Item(Out::Bye(why)) => {
                    to.send(kind::BYE, &[&serde_json::to_vec(&why).unwrap_or_default()])?;
                    // Time for it to be read before the connection is cut.
                    std::thread::sleep(Duration::from_millis(300));
                    return Ok(());
                }
            }
        }
    };
    let _ = go();
    queue.close();
    to.shut();
}
