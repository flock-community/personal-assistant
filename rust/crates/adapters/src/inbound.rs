//! Inbound adapters: the JSON API of `session.ws` and the reply stream, served by topcoat.

pub mod http;
pub mod stream;

use std::sync::Arc;

use pa_application::port::inbound::Sessions;

pub use stream::ReplyStreamHub;

/// What the inbound adapters read from the router's app context.
pub struct Inbound {
    pub sessions: Arc<dyn Sessions>,
    pub streams: Arc<ReplyStreamHub>,
}
