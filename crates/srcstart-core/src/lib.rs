//! Shared configuration and execution primitives for SrcStart.
pub mod manifest;
pub mod paths;
pub mod port;

pub use manifest::{AppManifest, Stack};
pub use paths::Paths;
