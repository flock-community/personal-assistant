//! Types generated from `contract/session.ws` by Wirespec's Rust emitter, in `build.rs`. The shared types they refer to
//! come from the `wirespec-serde` crate. Next to them, [`Wire`]: the one serialization both the backend and the terminal
//! client hand the generated endpoints.

#[allow(warnings, clippy::all)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/generated/mod.rs"));
}
mod serialization;

pub use generated::*;
pub use serialization::{JSON, Wire};

/// Where `build.rs` writes the generated code, for the tests that read it as text.
pub const GENERATED: &str = concat!(env!("OUT_DIR"), "/generated");
