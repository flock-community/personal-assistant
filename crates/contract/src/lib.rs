//! Types generated from `contract/session.ws` by Wirespec's Rust emitter: `make generate-rust`, never by hand. Next to
//! them, [`Wire`]: the serialization per content type, which the backend and the terminal client hand the generated
//! endpoints.

#[rustfmt::skip]
#[allow(clippy::all, non_snake_case)]
mod generated;
mod serialization;

pub use generated::*;
pub use serialization::Wire;
