use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::address::{sender_address, verified_sender};
use pa_domain::model::{ClientGroupRef, Message, MessageId, Session, SessionId, UserMessage};
use pa_domain::model::{FactId, linked_relations};
use pa_domain::notebook::{
    INDEX, LOG, NotebookPage, PageEdit, PageKind, empty_log, index_file, is_owned, link, log_entry,
    page_body, page_file, page_prompt, plan_pages, reading_page,
};
use pa_domain::recall::fuse;
use tokio::sync::Mutex;

use super::{Ports, ReplyService, gmail_connected, kind};
use crate::port::inbound::{
    MailMessage, MailSender, Notebook, NotebookReading, RelatedPage, RelatedPages, RelatedReason,
};
use crate::port::outbound::{NotebookFolder, PendingEdit, StoreError, WrittenPage, in_transaction};
use crate::settings::LiveSettings;

/// The most pages a mail lists (ADR 0072).
const RELATED_PAGES: usize = 5;
/// How much of a mail's body joins its subject in the search for related pages.
const BODY_START: usize = 500;

const OFF: &str = "# Notebook\n\nThe Notebook is off. Set `notebook.path` to a folder, such as an Obsidian vault, and the assistant keeps it there.\n";
const EMPTY: &str =
    "# Notebook\n\nNo pages yet. Ask the assistant to remember something about a person or place.\n";

/// The Notebook (ADR 0025): pages the model writes from their Page sources, kept in the folder. An update reads the
/// user's Page edits back as Messages, writes again each page whose sources changed, deletes each page with no
/// sources left, rewrites the index and appends to the log. Without a folder the Notebook is off.
pub struct NotebookService {
    inner: Arc<Inner>,
}

struct Inner {
    ports: Ports,
    replies: Arc<ReplyService>,
    settings: LiveSettings,
    // Updates run one at a time, so an update that read the Facts earlier never writes over a newer one.
    writer: Mutex<()>,
}

impl NotebookService {
    pub fn new(ports: Ports, replies: Arc<ReplyService>, settings: LiveSettings) -> Self {
        Self { inner: Arc::new(Inner { ports, replies, settings, writer: Mutex::new(()) }) }
    }

    /// Erase Everything (ADR 0041): runs `erase` while no update runs, then deletes every file the assistant owns in
    /// the Notebook folder, the index and the log included, and returns what `erase` returned. A file the user took
    /// over by removing its owned-by line, and every other file of the folder, stays. A file that cannot be deleted
    /// does not stop the others; the call then fails after trying them all. The files are found by their owned-by
    /// line, not by the erased rows, so running it again deletes what was left.
    pub async fn erase_all_pages<T>(
        &self,
        erase: impl FnOnce() -> Result<T, StoreError>,
    ) -> Result<(T, usize), StoreError> {
        let _writing = self.inner.writer.lock().await;
        let erased = erase()?;
        let mut files = 0;
        let mut left = 0;
        if let Some(folder) = &self.inner.ports.notebook {
            for path in folder.owned()? {
                match folder.delete(&path) {
                    Ok(()) => files += 1,
                    Err(_) => left += 1,
                }
            }
        }
        if left > 0 {
            // A count only: the path names a page, which is Personal Data.
            tracing::warn!(left, "erase everything left Notebook files it could not delete");
            return Err(StoreError(format!("{left} Notebook files could not be deleted")));
        }
        Ok((erased, files))
    }

    /// Queues an update and returns at once.
    pub fn update_in_background(&self) {
        let inner = self.inner.clone();
        tokio::spawn(async move { inner.update().await });
    }
}

#[async_trait]
impl Notebook for NotebookService {
    async fn read(&self) -> Result<NotebookReading, StoreError> {
        let intro = |markdown: &str| Ok(NotebookReading { markdown: markdown.into(), pages: vec![] });
        if self.inner.ports.notebook.is_none() {
            return intro(OFF);
        }
        let pages = self.inner.ports.pages.all()?;
        if pages.is_empty() {
            return intro(EMPTY);
        }
        let mail = gmail_connected(&self.inner.ports);
        Ok(NotebookReading {
            markdown: "# Notebook\n".into(),
            pages: pages
                .iter()
                .map(|page| reading_page(&page.path, &page.title, &page.content, mail))
                .collect(),
        })
    }

    /// Returns when the Notebook is written, so a Fact erased before the call is on no page.
    async fn update(&self) {
        self.inner.update().await;
    }

    async fn related(&self, mail: &MailMessage) -> Result<RelatedPages, StoreError> {
        let ports = &self.inner.ports;
        let address = verified_sender(&mail.from, &mail.authentication_results);
        let holder = match &address {
            Some(address) => ports.relations.addresses()?.into_iter().find(|(held, _)| held == address),
            None => None,
        };
        let relation = match &holder {
            Some((_, id)) => ports.relations.find(*id)?,
            None => None,
        };
        let unconfirmed = address.is_none() && sender_address(&mail.from).is_some();
        let sender = MailSender { address, relation, unconfirmed };
        if ports.notebook.is_none() {
            return Ok(RelatedPages { pages: Vec::new(), sender });
        }
        let written = ports.pages.all()?;
        let mut pages: Vec<RelatedPage> = Vec::new();
        // By path: a Thread and a Relation may share a title.
        let mut listed: Vec<&str> = Vec::new();
        if let Some(relation) = &sender.relation {
            let group = linked_relations(&[relation.id], &ports.facts.find_current_links()?);
            let about: Vec<FactId> = ports.facts.find_by_relations(&group)?.iter().map(|f| f.id).collect();
            if let Some(page) = written
                .iter()
                .find(|p| p.path.starts_with("Relations/") && p.sources.iter().any(|id| about.contains(id)))
            {
                listed.push(&page.path);
                pages.push(RelatedPage {
                    title: page.title.clone(),
                    kind: PageKind::Relation,
                    reason: RelatedReason::Sender,
                });
            }
        }
        let body: String = mail.body.chars().take(BODY_START).collect();
        for fact in self.inner.topic_facts(&format!("{}\n{body}", mail.subject)).await? {
            if pages.len() == RELATED_PAGES {
                break;
            }
            let Some(page) =
                written.iter().find(|p| p.path.starts_with("Threads/") && p.sources.contains(&fact))
            else {
                continue;
            };
            if !listed.contains(&page.path.as_str()) {
                listed.push(&page.path);
                pages.push(RelatedPage {
                    title: page.title.clone(),
                    kind: PageKind::Thread,
                    reason: RelatedReason::Topic,
                });
            }
        }
        // Counts only: the mail and the page titles are Personal Data.
        tracing::debug!(
            pages = pages.len(),
            sender = sender.relation.is_some(),
            "found the pages related to a mail"
        );
        Ok(RelatedPages { pages, sender })
    }
}

impl Inner {
    /// The current Facts that match the text, by keyword and by vector merged by rank (ADR 0017), best first. Without
    /// the embedding model, by keyword alone. The text is not logged.
    async fn topic_facts(&self, text: &str) -> Result<Vec<FactId>, StoreError> {
        let recall = self.settings.get().recall;
        let facts = &self.ports.facts;
        let mut rankings = vec![facts.search_by_keyword(text, recall.limit, recall.min_score)?];
        if !text.trim().is_empty() {
            match self.ports.model.embed_query(text).await {
                Ok(embedding) => {
                    rankings.push(facts.search_by_embedding(&embedding, recall.limit, recall.max_distance)?)
                }
                Err(e) => tracing::warn!(
                    error = kind(&e),
                    "embedding a mail failed; its related pages are found by keyword only"
                ),
            }
        }
        let ranked: Vec<Vec<FactId>> = rankings.iter().map(|r| r.iter().map(|f| f.id).collect()).collect();
        Ok(fuse(&ranked, recall.limit))
    }

    async fn update(&self) {
        let _writing = self.writer.lock().await;
        let started = Instant::now();
        let result = match &self.ports.notebook {
            // A page kept before the Notebook was turned off can still hold an erased Fact.
            None => self.forget_released(),
            Some(folder) => match Update::new(self, folder.as_ref()) {
                Some(update) => update.run().await,
                None => Ok(()),
            },
        };
        if let Err(e) = result {
            // Only the kind: a path or message can name a Thread, and logs hold no Personal Data.
            tracing::warn!(took_ms = started.elapsed().as_millis() as u64, error = %e, "Notebook update failed; it runs again at the next change");
        }
    }

    fn forget_released(&self) -> Result<(), StoreError> {
        for page in self.ports.pages.all()?.into_iter().filter(|p| p.from_sources_only) {
            self.ports.pages.delete(&page.path)?;
        }
        Ok(())
    }
}

struct Update<'a> {
    inner: &'a Inner,
    folder: &'a dyn NotebookFolder,
    now: DateTime<Utc>,
    entries: Vec<String>,
    written: BTreeMap<String, WrittenPage>,
    missing: HashSet<String>,
    counts: HashMap<&'static str, usize>,
}

impl<'a> Update<'a> {
    fn new(inner: &'a Inner, folder: &'a dyn NotebookFolder) -> Option<Self> {
        let written = match inner.ports.pages.all() {
            Ok(pages) => pages.into_iter().map(|p| (p.path.clone(), p)).collect(),
            Err(e) => {
                tracing::warn!(error = %e, "Notebook update failed to read its pages");
                return None;
            }
        };
        Some(Self {
            inner,
            folder,
            now: inner.ports.clock.now(),
            entries: Vec::new(),
            written,
            missing: HashSet::new(),
            counts: HashMap::new(),
        })
    }

    fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    async fn run(mut self) -> Result<(), StoreError> {
        let ports = &self.inner.ports;
        self.read_edits_back()?;
        let sessions = ports.sessions.all()?;
        let ids: Vec<MessageId> = sessions.iter().flat_map(|s| s.messages.iter().map(Message::id)).collect();
        let threads = ports.threads.all()?.into_iter().map(|t| (t.id, t)).collect();
        let planned = plan_pages(&ports.facts.find_by_messages(&ids)?, &threads, &ports.relations.all()?);
        for page in &planned {
            self.write(page, &planned).await?;
        }
        let planned_paths: HashSet<&str> = planned.iter().map(|p| p.path.as_str()).collect();
        let gone: Vec<WrittenPage> =
            self.written.values().filter(|p| !planned_paths.contains(p.path.as_str())).cloned().collect();
        for page in gone {
            self.remove(&page)?;
        }
        for path in self.folder.owned()? {
            if !self.written.contains_key(&path) && path != INDEX && path != LOG {
                self.folder.delete(&path)?;
            }
        }
        let shown: Vec<NotebookPage> =
            planned.into_iter().filter(|p| self.written.contains_key(&p.path)).collect();
        let index = self.folder.read(INDEX)?;
        self.folder.write(INDEX, &index_file(&shown), index.as_deref())?;
        self.append_to_log()?;
        tracing::debug!(pages = self.written.len(), counts = ?self.counts, "notebook updated");
        Ok(())
    }

    /// A changed page is a Page edit: it goes to a Session as a Message, and the page waits for its Extraction.
    fn read_edits_back(&mut self) -> Result<(), StoreError> {
        let pages: Vec<WrittenPage> = self.written.values().cloned().collect();
        for page in pages {
            match self.folder.read(&page.path)? {
                None => {
                    self.missing.insert(page.path.clone());
                    self.save(WrittenPage { source_hash: None, ..page })?;
                }
                Some(on_disk) if on_disk == page.content => {}
                Some(on_disk) if !is_owned(&on_disk) => {
                    self.inner.ports.pages.delete(&page.path)?;
                    self.written.remove(&page.path);
                    self.entries.push(format!(
                        "left {} to you: it no longer carries the owned-by line",
                        link(&page.path, &page.title)
                    ));
                }
                Some(on_disk) => {
                    let edit = PageEdit::between(&page.content, &on_disk);
                    let pending = if edit.is_empty() {
                        page.pending_edit.clone()
                    } else {
                        Some(self.read_back(&page.title, &edit)?)
                    };
                    if !edit.is_empty() {
                        self.entries
                            .push(format!("read your edit of {} back", link(&page.path, &page.title)));
                        self.count("read");
                    }
                    self.save(WrittenPage { content: on_disk, pending_edit: pending, ..page })?;
                }
            }
        }
        Ok(())
    }

    fn read_back(&self, title: &str, edit: &PageEdit) -> Result<PendingEdit, StoreError> {
        let sessions = &self.inner.ports.sessions;
        let session_id = self.edit_session()?;
        let message = UserMessage::new(MessageId::mint(), self.now, edit.message(title));
        sessions.append(&session_id, &[Message::User(message.clone())])?;
        let message_id = message.id;
        self.inner.replies.reply_to(&session_id, vec![message]);
        Ok(PendingEdit { session_id, message_id })
    }

    /// One Session a day takes the Page edits, so the user sees them and the replies to them in one place.
    fn edit_session(&self) -> Result<SessionId, StoreError> {
        let sessions = &self.inner.ports.sessions;
        let day = self.now.format("%Y-%m-%d");
        let reference = ClientGroupRef(format!("notebook-edits-{day}"));
        let id = sessions.open(&Session::new(SessionId::mint(), self.now, Some(reference)))?;
        if !sessions.find(&id)?.is_some_and(|s| s.is_closed()) {
            return Ok(id);
        }
        let reference = ClientGroupRef(format!("notebook-edits-{day}-{}", self.now.timestamp_millis()));
        sessions.open(&Session::new(SessionId::mint(), self.now, Some(reference)))
    }

    async fn write(&mut self, page: &NotebookPage, planned: &[NotebookPage]) -> Result<(), StoreError> {
        let hash = page.source_hash();
        let last = self.written.get(&page.path).cloned();
        if let Some(last) = &last {
            if !last.from_sources_only
                && let Some(edit) = &last.pending_edit
                && !self.settled(edit)?
            {
                self.count("held");
                return Ok(());
            }
            if last.source_hash.as_deref() == Some(hash.as_str()) {
                if last.pending_edit.is_some() {
                    self.save(WrittenPage { pending_edit: None, ..last.clone() })?;
                }
                return Ok(());
            }
        } else if self.folder.read(&page.path)?.is_some_and(|on_disk| !is_owned(&on_disk)) {
            self.count("foreign");
            return Ok(());
        }
        let current = last.as_ref().filter(|l| !l.from_sources_only).map(|l| page_body(&l.content));
        let body =
            match self.inner.ports.model.write_page(&page_prompt(page, planned, current.as_deref())).await {
                Ok(body) => body,
                Err(e) => {
                    tracing::warn!(error = %e, "Notebook page failed; it is written at the next update");
                    self.count("failed");
                    if let Some(last) = last.filter(|l| l.from_sources_only) {
                        self.remove(&last)?;
                    }
                    return Ok(());
                }
            };
        let content = page_file(page, &body, self.now);
        // The store is held from the check to the save, so an Erase or a Correct lands before or after both.
        let inner = self.inner;
        in_transaction(inner.ports.transactions.as_ref(), || {
            if !self.current(page, last.as_ref())? {
                self.count("stale");
                return Ok(());
            }
            self.put(page, last, content, hash)
        })
    }

    /// An Erase or a Correct that lands while the model writes a page releases it or changes a source. That version
    /// is dropped and the page stays due, so the update that follows writes it from the sources as they are now.
    fn current(&self, page: &NotebookPage, last: Option<&WrittenPage>) -> Result<bool, StoreError> {
        let ports = &self.inner.ports;
        if ports.pages.all()?.iter().find(|p| p.path == page.path) != last {
            return Ok(false);
        }
        for source in &page.sources {
            match ports.facts.find_by_id(source.id)? {
                Some(fact) if fact.statement == source.statement && fact.valid_to == source.valid_to => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    fn put(
        &mut self,
        page: &NotebookPage,
        last: Option<WrittenPage>,
        content: String,
        hash: String,
    ) -> Result<(), StoreError> {
        let expected = match &last {
            Some(last) if !self.missing.contains(&page.path) => Some(last.content.as_str()),
            _ => None,
        };
        if !self.folder.write(&page.path, &content, expected)? {
            let Some(last) = last.filter(|l| l.from_sources_only) else { return Ok(()) };
            // The user changed the page while it was written; Erase and Correct still win, after the edit is read
            // back.
            match self.folder.read(&page.path)?.filter(|on_disk| is_owned(on_disk)) {
                Some(on_disk) => {
                    let edit = PageEdit::between(&last.content, &on_disk);
                    if !edit.is_empty() {
                        self.read_back(&page.title, &edit)?;
                    }
                    self.folder.write(&page.path, &content, Some(&on_disk))?;
                }
                None => return self.remove(&last),
            }
        }
        self.save(WrittenPage {
            path: page.path.clone(),
            title: page.title.clone(),
            content,
            source_hash: Some(hash),
            sources: page.sources.iter().map(|f| f.id).collect(),
            from_sources_only: false,
            pending_edit: None,
        })?;
        self.count("written");
        self.entries.push(format!("wrote {}", page.link()));
        Ok(())
    }

    fn remove(&mut self, page: &WrittenPage) -> Result<(), StoreError> {
        if !page.from_sources_only
            && let Some(edit) = &page.pending_edit
            && !self.settled(edit)?
        {
            return Ok(());
        }
        self.folder.delete(&page.path)?;
        self.inner.ports.pages.delete(&page.path)?;
        self.written.remove(&page.path);
        self.count("deleted");
        self.entries.push(format!("removed {}", page.title));
        Ok(())
    }

    fn save(&mut self, page: WrittenPage) -> Result<(), StoreError> {
        self.inner.ports.pages.save(&page)?;
        self.written.insert(page.path.clone(), page);
        Ok(())
    }

    fn append_to_log(&self) -> Result<(), StoreError> {
        if self.entries.is_empty() {
            return Ok(());
        }
        let existing = self.folder.read(LOG)?;
        let base = existing.clone().filter(|e| is_owned(e)).unwrap_or_else(empty_log);
        let entries: String = self.entries.iter().map(|e| log_entry(self.now, e)).collect();
        self.folder.write(
            LOG,
            &format!("{}\n{entries}", base.trim_end_matches('\n')),
            existing.as_deref(),
        )?;
        Ok(())
    }

    /// The Extraction of the Message a Page edit was read back as has run, or never will.
    fn settled(&self, edit: &PendingEdit) -> Result<bool, StoreError> {
        let sessions = &self.inner.ports.sessions;
        let Some(session) = sessions.find(&edit.session_id)? else { return Ok(true) };
        if !session.messages.iter().any(|m| m.id() == edit.message_id) {
            return Ok(true);
        }
        let Some(reply) = session.messages.iter().find_map(|m| match m {
            Message::Assistant(reply) if reply.answers.contains(&edit.message_id) => Some(reply.id),
            _ => None,
        }) else {
            return Ok(false);
        };
        Ok(!sessions.pending_extractions()?.iter().any(|p| p.reply_id == reply))
    }
}
