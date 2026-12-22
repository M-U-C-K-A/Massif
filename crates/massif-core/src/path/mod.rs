//! Paths drawn by hand: a few points become a way of blocks laid into the
//! land in one of the [`style`]s, climbing by slabs and stairs, bridged over
//! water, with what stands beside it.
//!
//! The course ([`course`]) is graded into the land as a road is
//! ([`crate::road`]), then laid ([`lay`]) as a structure of the map: its
//! blocks are drawn, exported, undone and removed as any other's.

pub mod course;
pub mod lay;
pub mod style;

pub use course::{CurveKind, PathPoint};
pub use lay::{PathPlan, PathReport, PathSpec, build_path, plan_path};
pub use style::{Style, style, styles};
