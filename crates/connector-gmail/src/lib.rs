//! The Gmail Connector (ADR 0022): an MCP server over stdio that the backend starts. Its nine tools are an allow-list
//! in code; it reaches only Gmail's REST API and Google's OAuth token endpoint, or, with an app password, Gmail's IMAP
//! server (ADR 0089). Started for another mail account, it reaches only the IMAP server of that account.

pub mod config;
pub mod consent;
pub mod gmail;
pub mod http;
pub mod imap;
pub mod imap_account;
mod imap_connection;
pub mod imap_plain;
mod imap_query;
pub mod message_text;
mod raw_message;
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
    /// The answer did not come in time.
    TimedOut,
    Unusable,
    /// Google does not take the refresh token or the app password: the user must connect again (ADR 0088).
    SignInRefused,
    /// The server does not say that it takes a password, so none was sent.
    PasswordNotTaken,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::InvalidArguments(message) => f.write_str(message),
            Failure::Gmail(status) => write!(f, "Gmail answered HTTP {status}"),
            Failure::Unreachable | Failure::TimedOut => {
                f.write_str("could not reach Gmail or the token endpoint")
            }
            Failure::Unusable => {
                f.write_str("Gmail or the token endpoint sent something this connector could not use")
            }
            Failure::SignInRefused => f.write_str("Google refused the sign-in"),
            Failure::PasswordNotTaken => f.write_str("the mail server does not take a password"),
        }
    }
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/support/imap.rs"]
mod fake_imap;

pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::InvalidArguments(message.into())
}
