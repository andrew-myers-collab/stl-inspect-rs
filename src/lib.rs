//! stl-inspect: read STL and OBJ meshes and check them for 3D print defects.
//!
//! The library holds all logic. `main.rs` only passes the command line to `cli::run`.

pub mod analyze;
pub mod cli;
pub mod geom;
pub mod mesh;
pub mod numfmt;
pub mod obj;
pub mod printability;
pub mod props;
pub mod quality;
pub mod report;
