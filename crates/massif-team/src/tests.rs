//! Several Massifs in one process, over the loopback: no window, no network.

#[path = "../../massif-core/tests/live_harness/mod.rs"]
mod live_harness;

use crate::secure::{self, kind};
use crate::*;
use live_harness::{differ, small_map, step, Draw, Person as Copy, KINDS};
use massif_core::live::{Session, MOST_BYTES};
use massif_core::world::World;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const TIME: Duration = Duration::from_millis(50);

fn wake() -> Wake {
    Arc::new(|| {})
}

fn host(map: &mut World) -> (Host, Session) {
    (Host::on(HERE, 0, "Ana", wake()).unwrap(), Session::host(map).unwrap())
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < end, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// `invite`'s guest, once in, with its map.
fn come(h: &mut Host, s: &mut Session, map: &mut World, invite: Invite, name: &str) -> (Guest, Session, World) {
    let mut g = Guest::join(invite, name, wake());
    until("the map comes", || {
        h.turn(map, s, true, TIME);
        assert!(!matches!(g.stage(), Stage::Ended(_)), "{:?}", g.stage());
        g.stage() == Stage::Ready
    });
    let (session, world) = g.take().unwrap();
    (g, session, world)
}

#[test]
fn a_link_goes_through_its_text() {
    let keys = secure::Keys::new().unwrap();
    for (address, port) in [("192.168.1.20", 47150), ("my-pc.example", 1024), ("fe80::1", 65535)] {
        for role in [Role::Editor, Role::Viewer] {
            let i = Invite { address: address.into(), port, role, host: keys.public, secret: keys.viewer };
            let link = i.link();
            assert_eq!(Invite::parse(&format!("  <{link}> ")).as_ref(), Some(&i), "{link}");
            assert!(!format!("{i:?}").contains(&link[link.len() - 20..]), "a log would hold the secret");
            for n in 0..link.len() {
                assert!(Invite::parse(&link[..n]).is_none(), "cut at {n}");
            }
        }
    }
    for bad in ["", "massif://join/", "massif://join/a/b", "http://join/1.2.3.4/x", "massif://join/a b:1/AAAA", "massif://jöin/é"] {
        assert!(Invite::parse(bad).is_none(), "{bad}");
    }
    let i = Invite { address: "10.0.0.2".into(), port: 5, role: Role::Editor, host: [1; 32], secret: [2; 32] };
    assert_eq!(i.at("example.org:99").unwrap().place(), "example.org:99");
    assert!(i.at("a b").is_none() && i.at("host:0").is_none() && i.at("host:70000").is_none());
}

/// Three on one map, doing everything at once, over real connections.
#[test]
fn three_work_on_one_map() {
    let mut map = small_map();
    let (mut h, s) = host(&mut map);
    let mut people = vec![Copy::new(s, map)];
    let mut guests = Vec::new();
    for name in ["Bo", "Bo"] {
        let invite = h.invite(Role::Editor, "127.0.0.1");
        let p = &mut people[0];
        let (g, s, w) = come(&mut h, &mut p.session, &mut p.world, invite, name);
        guests.push(g);
        people.push(Copy::new(s, w));
    }
    let mut d = Draw(5);
    let turn = |h: &mut Host, guests: &mut [Guest], people: &mut [Copy]| {
        for (i, p) in people.iter_mut().enumerate() {
            match i {
                0 => drop(h.turn(&mut p.world, &mut p.session, true, TIME)),
                i => drop(guests[i - 1].turn(&mut p.world, &mut p.session, true, TIME)),
            }
        }
    };
    for n in 0..400 {
        let i = d.below(3);
        if n % 11 == 5 {
            let p = &mut people[i];
            let out = if n % 2 == 0 { p.session.undo(&mut p.world) } else { p.session.redo(&mut p.world) };
            let mut t = Turn::default();
            match i {
                0 => h.own(&mut p.world, &mut p.session, out, &mut t),
                i => guests[i - 1].own(out, &mut t),
            }
        } else {
            let kind = d.below(KINDS);
            step(&mut people[i], &mut d, kind, n);
        }
        if d.below(3) == 0 {
            turn(&mut h, &mut guests, &mut people);
        }
    }
    let mut calm = 0;
    until("all is read", || {
        turn(&mut h, &mut guests, &mut people);
        let same = people.iter().all(|p| !p.session.waits()) && people[1..].iter().all(|p| differ(&people[0].world, &p.world).is_none());
        calm = if same { calm + 1 } else { 0 };
        calm > 20
    });
    let names: Vec<String> = guests[0].people().iter().map(|p| p.name.clone()).collect();
    assert_eq!(names, ["Ana", "Bo", "Bo 2"]);
    // Pointers are told.
    guests[1].point(Some(Pointer { dim: DimensionKind::Overworld, x: 12.0, z: -5.0 }));
    until("a pointer is seen", || {
        turn(&mut h, &mut guests, &mut people);
        guests[0].people().iter().any(|p| p.name == "Bo 2" && p.at.is_some_and(|a| a.x == 12.0))
    });
    // One leaves, then the host ends it.
    drop(guests.pop());
    people.pop();
    let mut news = Vec::new();
    until("they have left", || {
        let p = &mut people[0];
        news.extend(h.turn(&mut p.world, &mut p.session, false, TIME).news);
        !news.is_empty()
    });
    assert_eq!(news, [News::Left { name: "Bo 2".into(), why: Why::Lost }]);
    drop(h);
    until("the end is told", || guests[0].stage() == Stage::Ended(Why::Ended));
}

fn ends(invite: Invite, h: &mut Host, s: &mut Session, map: &mut World) -> Why {
    let g = Guest::join(invite, "Eve", wake());
    let mut why = None;
    until("it ends", || {
        h.turn(map, s, false, TIME);
        if let Stage::Ended(w) = g.stage() {
            why = Some(w);
        }
        why.is_some()
    });
    why.unwrap()
}

#[test]
fn only_a_link_that_holds_opens() {
    let mut map = small_map();
    let (mut h, mut s) = host(&mut map);
    let good = h.invite(Role::Editor, "127.0.0.1");
    let mut other = good.clone();
    other.secret[7] ^= 1;
    assert_eq!(ends(other, &mut h, &mut s, &mut map), Why::OldLink);
    // A viewer's secret does not make an editor.
    let climb = Invite { role: Role::Editor, ..h.invite(Role::Viewer, "127.0.0.1") };
    assert_eq!(ends(climb, &mut h, &mut s, &mut map), Why::OldLink);
    // Another computer that answers in the host's place, without its key.
    let mut false_host = small_map();
    let (h2, _s2) = host(&mut false_host);
    h2.shared_keys(|k| k.editor = good.secret);
    let lured = Invite { port: h2.port(), ..good.clone() };
    assert_eq!(ends(lured, &mut h, &mut s, &mut map), Why::OldLink);
    let (g, ..) = come(&mut h, &mut s, &mut map, good.clone(), "Bo");
    // New links: the old one opens nothing, who is in stays.
    h.renew_links();
    assert_eq!(ends(good, &mut h, &mut s, &mut map), Why::OldLink);
    assert_eq!(g.stage(), Stage::In);
    // Removed: told so, and the link they may have learnt opens nothing.
    let now = h.invite(Role::Viewer, "127.0.0.1");
    h.remove(1);
    until("told", || g.stage() == Stage::Ended(Why::Removed));
    assert_eq!(ends(now, &mut h, &mut s, &mut map), Why::OldLink);
    // Nobody there, and something else there.
    let port = h.port();
    drop(h);
    let nobody = Guest::join(Invite { address: "127.0.0.1".into(), port, role: Role::Viewer, host: [1; 32], secret: [1; 32] }, "x", wake());
    until("no answer", || matches!(nobody.stage(), Stage::Ended(Why::NoAnswer(_) | Why::NotMassif)));
}

/// A viewer whose Massif was changed to send all the same: the host does not
/// take it, nor what is damaged, and lets such a one go.
#[test]
fn a_viewer_writes_nothing_and_damage_is_not_taken() {
    let mut map = small_map();
    let (mut h, mut s) = host(&mut map);
    let before = map.clone();
    // A good change, made by an editor's copy.
    let (g, gs, gw) = { let i = h.invite(Role::Editor, "127.0.0.1"); come(&mut h, &mut s, &mut map, i, "Bo") };
    let mut bo = Copy::new(gs, gw);
    step(&mut bo, &mut Draw(1), 0, 0);
    let sent = bo.session.collect(&mut bo.world).send;
    assert!(!sent.is_empty());
    let mut forge = |role: Role, bytes: Vec<u8>, n: u64, h: &mut Host, s: &mut Session| {
        let stream = TcpStream::connect((HERE, h.port())).unwrap();
        let mut pair = secure::join(stream, &h.invite(role, "127.0.0.1")).unwrap();
        pair.to.send(kind::NAME, &[b"Eve\n\x1b"]).unwrap();
        let budget = crate::queue::Budget::new(1 << 30);
        for k in 0..n {
            pair.to.send(kind::CHANGE, &[&k.to_le_bytes(), &bytes]).unwrap();
        }
        let mut heard = Vec::new();
        let from = std::thread::spawn(move || {
            let mut kinds = Vec::new();
            while let Ok(said) = pair.from.next(|_| Some(MOST_BYTES), &budget) {
                kinds.push((said.kind, if said.kind == kind::BYE { said.bytes } else { Vec::new() }));
                if kinds.iter().filter(|k| k.0 == kind::REFUSED).count() as u64 == n && (n < 3 || said.kind == kind::BYE) {
                    break;
                }
            }
            kinds
        });
        until("the host has read it", || {
            h.turn(&mut map, s, false, TIME);
            from.is_finished()
        });
        heard.extend(from.join().unwrap());
        heard
    };
    let heard = forge(Role::Viewer, sent[0].bytes.to_vec(), 2, &mut h, &mut s);
    assert_eq!(heard.iter().filter(|k| k.0 == kind::REFUSED).count(), 2);
    assert!(heard.iter().all(|k| k.0 != kind::YOURS));
    let heard = forge(Role::Editor, b"nothing that reads".to_vec(), 3, &mut h, &mut s);
    assert_eq!(heard.last().map(|k| (k.0, &k.1[..])), Some((kind::BYE, &br#""damaged""#[..])));
    assert!(differ(&before, &map).is_none());
    assert!(h.people().iter().all(|p| !p.name.contains('\n')));
    drop(g);
}

/// What passes between two is not to be read nor changed on the way.
#[test]
fn what_is_changed_on_the_way_is_found() {
    let mut map = small_map();
    map.meta.name = "The hidden valley".into();
    let (mut h, mut s) = host(&mut map);
    let relay = TcpListener::bind((HERE, 0)).unwrap();
    let (port, to) = (relay.local_addr().unwrap().port(), h.port());
    // Passes everything on, but turns one bit of what the host sends.
    let seen = std::thread::spawn(move || {
        let (mut a, _) = relay.accept().unwrap();
        let mut b = TcpStream::connect((HERE, to)).unwrap();
        let (mut a2, mut b2) = (a.try_clone().unwrap(), b.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut a2, &mut b2));
        let (mut seen, mut buf) = (Vec::new(), [0; 1000]);
        while let Ok(n) = b.read(&mut buf) {
            if n == 0 {
                break;
            }
            if seen.len() < 2000 && seen.len() + n >= 2000 {
                buf[2000 - seen.len() - 1] ^= 4;
            }
            seen.extend_from_slice(&buf[..n]);
            if a.write_all(&buf[..n]).is_err() {
                break;
            }
        }
        seen
    });
    let invite = Invite { port, ..h.invite(Role::Editor, "127.0.0.1") };
    assert_eq!(ends(invite, &mut h, &mut s, &mut map), Why::Damaged);
    drop(h);
    let seen = seen.join().unwrap();
    assert!(seen.len() >= 2000 && !seen.windows(6).any(|w| w == b"hidden" || w == b"blocks"));
}

/// Those who say nothing, or anything: few at a time, not for long, and the
/// host goes on.
#[test]
fn strangers_take_little() {
    let mut map = small_map();
    let (mut h, mut s) = host(&mut map);
    let dial = || TcpStream::connect((HERE, h.port())).unwrap();
    let silent: Vec<TcpStream> = (0..40).map(|_| dial()).collect();
    std::thread::sleep(Duration::from_millis(500));
    // All but three of one address are cut at once.
    let open = |s: &TcpStream| {
        s.set_nonblocking(true).unwrap();
        matches!((&*s).read(&mut [0; 1]), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock)
    };
    assert_eq!(silent.iter().filter(|s| open(s)).count(), 3);
    until("the others too, in time", || !silent.iter().any(open));
    for junk in [&b"GET / HTTP/1.1\r\n\r\n                        "[..], &[0xff; 4000], b"MSFTEAM\0\xff\xff\0", b"MSFTEAM\0\x01\0\x07aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"] {
        let mut s = dial();
        s.write_all(junk).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut back = Vec::new();
        let _ = s.read_to_end(&mut back);
        assert!(back.len() < 64, "a stranger is told little: {}", back.len());
        std::thread::sleep(Duration::from_millis(60));
    }
    // One with a link who says a message of 4 GB comes, or one of no kind.
    for (kind, len) in [(kind::CHANGE, u32::MAX), (kind::NAME, 1 << 20), (99, 4)] {
        let mut pair = secure::join(TcpStream::connect((HERE, h.port())).unwrap(), &h.invite(Role::Editor, "127.0.0.1")).unwrap();
        pair.to.send(kind::NAME, &[b"Eve"]).unwrap();
        pair.to.claim(kind, len).unwrap();
        let from = std::thread::spawn(move || while pair.from.next(|_| Some(MOST_BYTES), &crate::queue::Budget::new(1 << 30)).is_ok() {});
        until("they are let go", || {
            h.turn(&mut map, &mut s, false, TIME);
            from.is_finished() && h.people().len() == 1
        });
    }
    let (g, ..) = { let i = h.invite(Role::Viewer, "127.0.0.1"); come(&mut h, &mut s, &mut map, i, "Bo") };
    assert_eq!(g.stage(), Stage::In);
}

/// As many as there may be, and one more.
#[test]
fn the_map_is_full_at_some_point() {
    let mut map = small_map();
    let (mut h, mut s) = host(&mut map);
    let mut all = Vec::new();
    for k in 0..MOST_GUESTS {
        let invite = h.invite(Role::Viewer, "127.0.0.1");
        all.push(come(&mut h, &mut s, &mut map, invite, &format!("P{k}")).0);
    }
    let invite = h.invite(Role::Viewer, "127.0.0.1");
    assert_eq!(ends(invite.clone(), &mut h, &mut s, &mut map), Why::Full);
    drop(all.pop());
    until("one has left", || {
        h.turn(&mut map, &mut s, false, TIME);
        h.people().len() == MOST_GUESTS
    });
    std::thread::sleep(Duration::from_millis(500));
    drop(come(&mut h, &mut s, &mut map, invite, "Late"));
}
