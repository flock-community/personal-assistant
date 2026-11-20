//! The application core: inbound ports (the use cases the adapters drive), outbound ports (what the core needs from
//! storage, the model and the reply stream) and the services that implement the use cases over those ports.

pub mod feature;
pub mod harness;
pub mod port;
pub mod service;
pub mod settings;
pub mod transcription;

#[cfg(any(test, feature = "testing"))]
pub mod testing;
