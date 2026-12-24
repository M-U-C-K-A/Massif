//! Several people on one map, each in their own Massif, after Archietect's
//! work in Prometheus-Laboratories/Matlas.
//!
//! One of them, the [`Host`], opens a port of their computer and gives the
//! others an invitation, a link; each [`Guest`] connects to the host, takes
//! the map whole, then every change goes through the host, which gives them
//! an order (see [`massif_core::live`]). There is no server in between.
//!
//! What is behind the port is open to whoever reaches it, so:
//!
//! * the link holds the host's public key and a secret. Nothing but a few
//!   dozen bytes is read from someone who has not proved they hold it, and
//!   everything after goes through the Noise protocol, encrypted and
//!   authenticated both ways ([`secure`]);
//! * those who prove nothing are few at a time, and have a few seconds;
//! * every message has its most bytes, every queue its own, and the memory
//!   all incoming messages take together is bounded ([`queue`]);
//! * what a change holds is checked by [`massif_core::live`], and a viewer's
//!   is refused by the host, whatever their Massif lets them do.
//!
//! Nothing here opens a window or asks anything: that is the app's.

mod guest;
mod host;
mod link;
mod queue;
mod secure;
#[cfg(test)]
mod tests;

pub use guest::{Guest, Stage};
pub use host::Host;
pub use link::Invite;

use massif_core::live::{Dropped, Moved, Outcome, Spot};
use massif_core::world::DimensionKind;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

/// The port a map is shared on, unless another is chosen.
pub const PORT: u16 = 47150;

/// The version of what two Massifs say to each other, apart from Massif's
/// own: raised when a message changes, or what a change to a map means.
pub const PROTOCOL: u16 = 1;

/// The most people on a map besides its host.
pub const MOST_GUESTS: usize = 16;

/// Called from other threads when there is something new to read.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// What someone who is not the host may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Editor,
    Viewer,
}

/// Where someone's pointer is on the map.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    pub dim: DimensionKind,
    pub x: f64,
    pub z: f64,
}

impl Pointer {
    fn sound(self) -> Option<Pointer> {
        (self.x.abs() < 3.1e7 && self.z.abs() < 3.1e7).then_some(self)
    }
}

/// Someone on the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Person {
    /// 0 is the host.
    pub id: u32,
    pub name: String,
    /// `None`: the host.
    pub role: Option<Role>,
    pub at: Option<Pointer>,
}

/// Why a connection was not made, or ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Nobody answers there; what the system says of it.
    NoAnswer(String),
    /// Something answers that is not a Massif sharing a map.
    NotMassif,
    /// The other Massif says it another way: one of them is older.
    OtherVersion,
    /// The host has made new links since, or the link is of another map.
    OldLink,
    /// As many people as can be are there.
    Full,
    /// The host stopped sharing.
    Ended,
    /// The host removed one.
    Removed,
    /// The connection was cut, or nothing came for long.
    Lost,
    /// Too much waited to be sent: the connection is too slow.
    TooSlow,
    /// The other said what cannot be.
    Damaged,
}

/// Something to tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    Joined { name: String, role: Role },
    Left { name: String, why: Why },
    /// One's own role was changed by the host.
    NowA(Role),
}

/// What a look at the others brought.
#[derive(Debug, Default)]
pub struct Turn {
    /// Where the user's map was changed.
    pub spots: HashSet<Spot>,
    pub moved: Vec<Moved>,
    /// Changes of one's own that could not be kept.
    pub notes: Vec<Dropped>,
    pub news: Vec<News>,
}

impl Turn {
    fn add(&mut self, out: Outcome) {
        self.spots.extend(out.spots);
        self.moved.extend(out.moved);
        self.notes.extend(out.notes);
    }
}

/// A name as it may be shown: one line, not long, without what turns the
/// direction of the text around it.
pub fn clean_name(name: &str) -> String {
    let kept: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')).take(32).collect();
    let kept = kept.trim();
    if kept.is_empty() { "?".into() } else { kept.into() }
}
