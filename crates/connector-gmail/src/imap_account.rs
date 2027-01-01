//! A Gmail mailbox next to the one of the Feature Gmail, as a mail account the user added (ADR 0101). It is
//! [`ImapMailbox`] with ids that start with the name of the account. It offers no labels, no sender check and no
//! unsubscribe link, as every mail account that is added.

use crate::config::MailAccountConfig;
use crate::gmail::{InboxChange, MessageDetail, SearchPage, SpamChange};
use crate::imap::{ImapMailbox, is_message_id};
use crate::imap_plain::{NOT_FOUND, NOT_OF_THIS_ACCOUNT};
use crate::server::Mailbox;
use crate::{Failure, invalid};

pub struct GmailAccount {
    account: String,
    gmail: ImapMailbox,
}

impl GmailAccount {
    pub fn new(config: MailAccountConfig) -> Self {
        Self { account: config.account, gmail: ImapMailbox::new(config.imap) }
    }

    fn id(&self, gmail_id: &str) -> String {
        format!("{}_{gmail_id}", self.account)
    }

    fn gmail_id<'a>(&self, id: &'a str) -> Result<&'a str, Failure> {
        id.strip_prefix(&self.account)
            .and_then(|rest| rest.strip_prefix('_'))
            .filter(|rest| is_message_id(rest))
            .ok_or_else(|| invalid(NOT_OF_THIS_ACCOUNT))
    }
}

/// Gmail's 404 is given before any change.
fn found<T>(answer: Result<T, Failure>) -> Result<T, Failure> {
    answer.map_err(|failure| if failure == Failure::Gmail(404) { invalid(NOT_FOUND) } else { failure })
}

impl Mailbox for GmailAccount {
    async fn search_page(
        &self,
        query: &str,
        max_results: u32,
        page_token: Option<&str>,
    ) -> Result<SearchPage, Failure> {
        let mut page = self.gmail.search_page(query, max_results, page_token).await?;
        for mail in &mut page.messages {
            mail.id = self.id(&mail.id);
            mail.thread_id = self.id(&mail.thread_id);
        }
        Ok(page)
    }

    async fn get(&self, id: &str) -> Result<MessageDetail, Failure> {
        let mail = found(self.gmail.get(self.gmail_id(id)?).await)?;
        Ok(MessageDetail {
            id: id.into(),
            thread_id: self.id(&mail.thread_id),
            authentication_results: Vec::new(),
            unsubscribe_link: None,
            ..mail
        })
    }

    async fn archive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        let change = found(self.gmail.archive(self.gmail_id(message_id)?).await)?;
        Ok(InboxChange { id: message_id.into(), ..change })
    }

    async fn unarchive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        let change = found(self.gmail.unarchive(self.gmail_id(message_id)?).await)?;
        Ok(InboxChange { id: message_id.into(), ..change })
    }

    async fn report_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        let change = found(self.gmail.report_spam(self.gmail_id(message_id)?).await)?;
        Ok(SpamChange { id: message_id.into(), ..change })
    }

    async fn unreport_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        let change = found(self.gmail.unreport_spam(self.gmail_id(message_id)?).await)?;
        Ok(SpamChange { id: message_id.into(), ..change })
    }
}
