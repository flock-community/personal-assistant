//! Types generated from `contract/session.ws` by Wirespec's Rust emitter: `make generate-rust`, never by hand. The
//! shared types they refer to come from the `wirespec-serde` crate. Next to them, [`Wire`]: the one serialization both
//! the backend and the terminal client hand the generated endpoints.

#[rustfmt::skip]
#[allow(warnings, clippy::all)]
mod generated {
    pub mod channel;
    pub mod client;
    pub mod endpoint;
    pub mod generator;
    pub mod model;
    pub use wirespec_serde::wirespec;
}
mod serialization;

pub use generated::*;
pub use serialization::{JSON, Wire};
