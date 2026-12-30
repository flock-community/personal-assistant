//! Connector adapters (ADR 0022): each Connector is a program the backend starts and speaks MCP to over its stdin
//! and stdout. Nothing here opens a network connection; the Connector process does, to its own service only.

mod gmail;
mod gmail_sign_in;
mod mail_accounts;
mod mail_imap;
mod process;
mod web_search;

pub use gmail::GmailConnector;
pub(crate) use gmail::tools as gmail_tools;
pub use gmail_sign_in::{GmailCredentials, GmailSignIn};
pub use mail_accounts::MailAccounts;
pub use mail_imap::{ImapMailConnector, MAIL_ACCOUNTS, MailAccountEntry, mail_accounts, save_mail_accounts};
pub use process::ConnectorProcess;
pub use web_search::WebSearchConnector;
