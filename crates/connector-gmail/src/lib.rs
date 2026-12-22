//! The Gmail Connector (ADR 0022): an MCP server over stdio that the backend starts. Its seven tools are an allow-list
//! in code; it reaches only Gmail's REST API and Google's OAuth token endpoint.

pub mod config;
pub mod consent;
pub mod gmail;
pub mod http;
pub mod message_text;
pub mod server;
pub mod token;

use std::fmt;

/// Why a tool call failed. Its text is the only thing about a failure the client sees: our own fixed messages and
/// Gmail's status code. Anything else, such as a parse error that would quote the answer, becomes a fixed phrase.
/// The backend's Gmail adapter (`refused` in `crates/adapters/src/outbound/connector/gmail.rs`) matches on these texts.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    InvalidArguments(String),
    Gmail(u16),
    Unreachable,
    Unusable,
    /// Google no longer takes the refresh token: the user must connect again (ADR 0088).
    SignInRefused,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::InvalidArguments(message) => f.write_str(message),
            Failure::Gmail(status) => write!(f, "Gmail answered HTTP {status}"),
            Failure::Unreachable => f.write_str("could not reach Gmail or the token endpoint"),
            Failure::Unusable => {
                f.write_str("Gmail or the token endpoint sent something this connector could not use")
            }
            Failure::SignInRefused => f.write_str("Google refused the refresh token"),
        }
    }
}

pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::InvalidArguments(message.into())
}
