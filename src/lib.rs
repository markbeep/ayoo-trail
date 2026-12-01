//! trail_calc: trail-running loop generation for Switzerland.
//!
//! Modules: `graph` (the `graph.bin` format), `geodesy`, `snap` (edge
//! snapping), `cost` (profile and scoring), `route` (forward A* and route
//! assembly), `generate` (loops), `import` (offline OSM importer) and `server` (the web shell).

pub mod assemble;
pub mod cellfile;
pub mod cells;
pub mod cost;
pub mod crs;
pub mod generate;
pub mod geodesy;
pub mod graph;
pub mod heat;
pub mod import;
pub mod og;
mod region;
pub mod route;
pub mod server;
pub mod shard;
pub mod share;
pub mod snap;
pub mod transit;
pub mod view;
pub mod webcams;
