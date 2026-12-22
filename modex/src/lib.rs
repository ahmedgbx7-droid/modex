//! Modex additions on top of Codex: built-in Dibs device tools and native extensions.

pub mod device;
pub mod extensions;
mod tools;

pub use tools::BUILT_IN;
pub use tools::install;

/// Modex's own version; the Codex version it is built on stays in the crate version.
pub const MODEX_VERSION: &str = "0.1";
