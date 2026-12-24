//! A guest: joins with an invitation, takes the map, then follows.

use crate::queue::{Budget, Queue, Waited};
use crate::secure::{self, kind, Pair, Said, PING_EVERY};
use crate::{clean_name, Invite, News, Person, Pointer, Role, Turn, Wake, Why};
use massif_core::live::{Joining, Outcome, Session, MOST_BYTES};
use massif_core::world::World;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const INCOMING: usize = 256 << 20;
/// The most bytes of one's own changes that wait to be sent.
const MOST_WAITING: usize = 512 << 20;
/// The most messages that wait to be read.
const MOST_UNREAD: usize = 4096;

/// How far the way in is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Connecting,
    /// Let in: the map comes, so many bytes yet.
    Receiving(u64),
    /// The map is there, to be taken ([`Guest::take`]).
    Ready,
    In,
    Ended(Why),
}

enum Out {
    Change(u64, Arc<[u8]>),
    At(Vec<u8>),
}

struct State {
    stage: Stage,
    ready: Option<Box<(Session, World)>>,
    /// To cut the connection with.
    stream: Option<TcpStream>,
    left: bool,
}

struct Shared {
    state: Mutex<State>,
    out: Queue<Out>,
    inbox: Queue<Said>,
    wake: Wake,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stage(&self, stage: Stage) {
        self.state().stage = stage;
        (self.wake)();
    }
}

/// The map of someone else, worked on from here. Dropped, one has left.
pub struct Guest {
    shared: Arc<Shared>,
    invite: Invite,
    role: Role,
    people: Vec<Person>,
    me: u32,
    told: Option<(Instant, Option<Pointer>)>,
}

impl Guest {
    /// Go to the host of `invite` as `name`, on a thread of its own: see
    /// [`Guest::stage`].
    pub fn join(invite: Invite, name: &str, wake: Wake) -> Guest {
        let shared = Arc::new(Shared { state: Mutex::new(State { stage: Stage::Connecting, ready: None, stream: None, left: false }), out: Queue::default(), inbox: Queue::default(), wake });
        let guest = Guest { shared: shared.clone(), role: invite.role, invite: invite.clone(), people: Vec::new(), me: 0, told: None };
        let name = clean_name(name);
        let made = std::thread::Builder::new().name("massif team".into()).spawn(move || {
            let why = follow(&shared, &invite, &name).unwrap_or_else(|why| why);
            shared.out.close();
            shared.inbox.close();
            let mut s = shared.state();
            if let Some(stream) = s.stream.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
            s.stage = Stage::Ended(why);
            drop(s);
            (shared.wake)();
        });
        if let Err(e) = made {
            guest.shared.stage(Stage::Ended(Why::NoAnswer(e.to_string())));
        }
        guest
    }

    pub fn invite(&self) -> &Invite {
        &self.invite
    }

    pub fn role(&self) -> Role {
        self.role
    }

    /// Everyone on the map, the host first.
    pub fn people(&self) -> &[Person] {
        &self.people
    }

    /// Which of them one is.
    pub fn me(&self) -> u32 {
        self.me
    }

    pub fn stage(&self) -> Stage {
        self.shared.state().stage.clone()
    }

    /// The map, once it is there: to be opened, and [`Guest::turn`] called
    /// with it from then on.
    pub fn take(&mut self) -> Option<(Session, World)> {
        let mut s = self.shared.state();
        let ready = s.ready.take()?;
        if s.stage == Stage::Ready {
            s.stage = Stage::In;
        }
        self.me = ready.0.author();
        Some(*ready)
    }

    /// Where one's own pointer is: told ten times a second at most.
    pub fn point(&mut self, at: Option<Pointer>) {
        if self.told.as_ref().is_some_and(|(t, was)| t.elapsed() < Duration::from_millis(100) || *was == at) {
            return;
        }
        self.told = Some((Instant::now(), at));
        if let Ok(bytes) = serde_json::to_vec(&at) {
            self.shared.out.renew(Out::At(bytes), |o| matches!(o, Out::At(_)));
        }
    }

    /// What the user did, found by [`Session::collect`] or made by an undo.
    pub fn own(&mut self, out: Outcome, turn: &mut Turn) {
        let mut out = out;
        for m in std::mem::take(&mut out.send) {
            let len = m.bytes.len();
            if !self.shared.out.push(Out::Change(m.seq, m.bytes), len, MOST_WAITING) {
                self.end(Why::TooSlow);
            }
        }
        turn.add(out);
    }

    /// The connection is ended from here, unless it was already.
    fn end(&self, why: Why) {
        let mut s = self.shared.state();
        if !matches!(s.stage, Stage::Ended(_)) {
            s.stage = Stage::Ended(why);
        }
        s.left = true;
        if let Some(stream) = s.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        drop(s);
        self.shared.out.close();
        self.shared.inbox.close();
    }

    /// Look at what the user did if they did something (`look`), then at what
    /// came, for about `time` at most.
    pub fn turn(&mut self, map: &mut World, session: &mut Session, look: bool, time: Duration) -> Turn {
        let end = Instant::now() + time;
        let mut turn = Turn::default();
        if look || self.shared.inbox.len() > 0 {
            let out = session.collect(map);
            self.own(out, &mut turn);
        }
        while let Some(said) = self.shared.inbox.pop() {
            if self.hear(said, map, session, &mut turn).is_none() {
                self.end(Why::Damaged);
                break;
            }
            if Instant::now() >= end {
                (self.shared.wake)();
                break;
            }
        }
        turn
    }

    /// One message of the host; `None`: it cannot be.
    fn hear(&mut self, said: Said, map: &mut World, session: &mut Session, turn: &mut Turn) -> Option<()> {
        let b = &said.bytes[..];
        let seq = || b.try_into().ok().map(u64::from_le_bytes);
        match said.kind {
            kind::ORDERED => {
                let (author, bytes) = b.split_first_chunk::<4>()?;
                let out = session.receive(map, u32::from_le_bytes(*author), bytes).ok()?;
                self.own(out, turn);
            }
            kind::YOURS => {
                let out = session.confirmed(map, seq()?).ok()?;
                self.own(out, turn);
            }
            kind::REFUSED => {
                let out = session.refused(map, seq()?);
                self.own(out, turn);
            }
            kind::PEOPLE => {
                let mut people: Vec<Person> = serde_json::from_slice(b).ok()?;
                people.truncate(crate::MOST_GUESTS + 1);
                people.iter_mut().for_each(|p| (p.name, p.at) = (clean_name(&p.name), p.at.and_then(Pointer::sound)));
                self.people = people;
            }
            kind::ROLE => {
                self.role = if b == [Role::Editor as u8] { Role::Editor } else { Role::Viewer };
                session.set_viewer(self.role == Role::Viewer);
                turn.news.push(News::NowA(self.role));
            }
            _ => return None,
        }
        Some(())
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        // What was done last still goes.
        let s = self.shared.clone();
        s.out.close();
        s.inbox.close();
        s.state().left = true;
        let _ = std::thread::Builder::new().name("massif team end".into()).spawn(move || {
            let end = Instant::now() + Duration::from_secs(3);
            while s.out.len() > 0 && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Some(stream) = s.state().stream.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
    }
}

fn connect(invite: &Invite) -> Result<TcpStream, Why> {
    let no = |e: std::io::Error| Why::NoAnswer(e.to_string());
    let all = (invite.address.as_str(), invite.port).to_socket_addrs().map_err(no)?;
    let mut last = Why::NoAnswer(String::new());
    for a in all.take(4) {
        match TcpStream::connect_timeout(&a, Duration::from_secs(8)) {
            Ok(s) => return Ok(s),
            Err(e) => last = no(e),
        }
    }
    Err(last)
}

/// The whole of a guest's connection; why it ended.
fn follow(s: &Arc<Shared>, invite: &Invite, name: &str) -> Result<Why, Why> {
    let stream = connect(invite)?;
    {
        let mut state = s.state();
        if state.left {
            return Ok(Why::Ended);
        }
        state.stream = stream.try_clone().ok();
    }
    let Pair { mut to, mut from } = secure::join(stream, invite)?;
    to.send(kind::NAME, &[name.as_bytes()]).map_err(|_| Why::Lost)?;
    s.stage(Stage::Receiving(0));
    let sh = s.clone();
    let writer = std::thread::Builder::new().name("massif team to host".into()).spawn(move || {
        let mut go = || -> std::io::Result<()> {
            loop {
                match sh.out.wait(PING_EVERY) {
                    Waited::Nothing => to.send(kind::PING, &[])?,
                    Waited::Closed => return Ok(()),
                    Waited::Item(Out::Change(seq, bytes)) => to.send(kind::CHANGE, &[&seq.to_le_bytes(), &bytes])?,
                    Waited::Item(Out::At(bytes)) => to.send(kind::POINTER, &[&bytes])?,
                }
            }
        };
        let _ = go();
        to.shut();
    });
    writer.map_err(|e| Why::NoAnswer(e.to_string()))?;
    let budget = Budget::new(INCOMING);
    let mut joining: Option<Joining> = None;
    let (mut whole, mut bytes) = (false, 0u64);
    loop {
        let most = |k| match k {
            kind::WELCOME if joining.is_none() && !whole => Some(MOST_BYTES * 2),
            kind::PART if joining.is_some() => Some(MOST_BYTES),
            kind::WHOLE if joining.is_some() => Some(0),
            kind::ORDERED if whole => Some(MOST_BYTES + 4),
            kind::YOURS | kind::REFUSED if whole => Some(8),
            kind::ROLE if whole => Some(1),
            kind::PEOPLE if whole => Some(1 << 16),
            kind::BYE => Some(4096),
            _ => None,
        };
        let said = from.next(most, &budget)?;
        match said.kind {
            kind::BYE => return Ok(serde_json::from_slice(&said.bytes).unwrap_or(Why::Ended)),
            kind::WELCOME => joining = Some(Joining::new(&said.bytes).map_err(|_| Why::Damaged)?),
            kind::PART => {
                joining.as_mut().ok_or(Why::Damaged)?.add(&said.bytes).map_err(|_| Why::Damaged)?;
                bytes += said.bytes.len() as u64;
                s.stage(Stage::Receiving(bytes));
            }
            kind::WHOLE => {
                let made = joining.take().ok_or(Why::Damaged)?.finish();
                let mut state = s.state();
                state.ready = Some(Box::new(made));
                state.stage = Stage::Ready;
                drop(state);
                whole = true;
                (s.wake)();
            }
            _ => {
                if said.kind == kind::PEOPLE {
                    s.inbox.renew(said, |i| i.kind == kind::PEOPLE);
                } else {
                    while s.inbox.len() >= MOST_UNREAD && !s.state().left {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    if !s.inbox.push(said, 0, usize::MAX) {
                        return Ok(Why::Ended);
                    }
                }
                (s.wake)();
            }
        }
    }
}
