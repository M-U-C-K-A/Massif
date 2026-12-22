//! The Terrain side's node panel of 1.2 (the Terrain Generator): a graph of `massif_terrain`
//! nodes edited on a canvas (typed, colour-coded sockets, frames, reroutes,
//! a minimap, search to add), its nodes' settings drawn from the registry,
//! one Map Output with an input for everything the map takes, and previews
//! lit as a renderer lights them (node thumbnails and a 2D/3D viewer).

#![allow(dead_code)]

#[macro_use]
pub mod text;
pub mod apply;
pub mod areas;
pub mod canvas;
pub mod edit;
pub mod eval;
pub mod library;
pub mod panel;
pub mod arrange;
pub mod place;
pub mod region;
pub mod props;
pub mod script;
pub mod sculpt;
pub mod shape;
pub mod shade;
pub mod sockets;
pub mod viewer;
pub mod viewer_prefs;

pub use panel::TerrainPanel;

#[cfg(test)]
mod map_node_live_tests;
#[cfg(test)]
mod map_node_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod passage_tests;
#[cfg(test)]
mod steepness_tests;
