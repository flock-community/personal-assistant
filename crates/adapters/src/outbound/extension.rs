//! Extensions: what joins a Connector to the assistant for one kind of data (ADR 0044). Todoist is built in. Its
//! client reaches only the origin the user configured (ADR 0031).

mod todoist;
mod vikunja;

pub use todoist::TodoistExtension;
pub use vikunja::VikunjaExtension;
