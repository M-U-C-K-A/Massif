//! Paths drawn by hand: a few points become a way of blocks laid into the
//! land in one of the [`style`]s, climbing by slabs and stairs, bridged over
//! water, with what stands beside it.
//!
//! The course ([`course`]) is graded into the land as a road is
//! ([`crate::road`]), then laid ([`lay`]) as a structure of the map: its
//! blocks are drawn, exported, undone and removed as any other's.

pub mod bridge;
pub mod course;
pub mod cross;
pub mod lay;
pub mod object;
pub mod plan;
pub mod style;
#[cfg(test)]
mod object_tests;

pub use bridge::{BridgeKind, Span};
pub use course::{CurveKind, PathPoint};
pub use cross::Centre;
pub use lay::{PathPlan, PathReport, PathSpec, build_path, plan_path};
pub use object::Laid;
pub use plan::{Crossing, Height, How, Kept, Works};
pub use style::{Style, style, styles};
