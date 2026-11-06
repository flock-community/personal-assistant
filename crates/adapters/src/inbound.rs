//! Inbound adapters: the JSON API of `session.ws` and the reply stream, served by topcoat.

pub mod http;
pub mod origin;
pub mod stream;

use std::sync::Arc;

use pa_application::port::inbound::{Approvals, CalendarEvents, Models, Notebook, Sessions};

pub use stream::ReplyStreamHub;

/// What the inbound adapters read from the router's app context.
pub struct Inbound {
    pub sessions: Arc<dyn Sessions>,
    pub approvals: Arc<dyn Approvals>,
    pub models: Arc<dyn Models>,
    pub notebook: Arc<dyn Notebook>,
    pub calendar: Arc<dyn CalendarEvents>,
    pub streams: Arc<ReplyStreamHub>,
}

impl Inbound {
    /// The inbound ports of the wired services.
    pub fn over(services: &pa_application::service::Services, streams: Arc<ReplyStreamHub>) -> Self {
        Self {
            sessions: services.sessions.clone(),
            approvals: services.approvals.clone(),
            models: services.models.clone(),
            notebook: services.notebook.clone(),
            calendar: services.calendar.clone(),
            streams,
        }
    }
}
