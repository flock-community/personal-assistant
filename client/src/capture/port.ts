/**
 * The seam between the capture buffer and whatever carries a batch to the
 * backend. The buffer knows this interface and nothing about HTTP; the
 * adapter over the generated Wirespec types satisfies it.
 *
 * Foundation. The buffer's behaviour outlives the client (ADR-0009).
 */

export type MessageId = string;
export type SessionId = string;
export type ClientGroupRef = string;

/** A Mode's id (ADR 0043): a built-in code such as "PLAN", or the id the client minted for a Mode the user added. */
export type Mode = string;

/** What a built-in Mode comes with, so the settings can reset it. */
export interface BuiltInMode {
  name: string;
  symbol: string;
  description: string;
  command: string;
  prompt: string;
}

/** One Mode as the user set it up (ADR 0043). */
export interface ModeInfo {
  id: Mode;
  name: string;
  /** Replaces the prompt symbol in the composer. */
  symbol: string;
  /** What the assistant does in it, for the menu. */
  description: string;
  /** The slash command that switches to it, without the slash. */
  command: string;
  /** The Stance the System Framing holds while a Session is in it. */
  prompt: string;
  /** Out of the menu, kept because Messages name it. */
  retired: boolean;
  /** Absent for a Mode the user added. */
  builtIn?: BuiltInMode;
}

/** Every Mode in menu order, and the Modes a new Session and a Voice note start in. */
export interface ModeCatalog {
  modes: ModeInfo[];
  sessionDefault: Mode;
  voiceNoteDefault: Mode;
  /** The most characters a prompt may have now: fewer than 2000 when the System Framing's cap leaves less room. */
  promptLimit?: number;
}

/** What the assistant does with an Attachment (ADR 0059). */
export type AttachmentKind = "IMAGE" | "VIDEO" | "DOCUMENT" | "FILE";

/** A file the backend stored. `mediaType` and `kind` are what it recognised from the bytes. */
export interface AttachmentInfo {
  attachmentId: string;
  name: string;
  mediaType: string;
  size: number;
  kind: AttachmentKind;
  /** A blob: URL of the bytes on this device, while the file is not stored yet. */
  localUrl?: string;
}

/** A file the user attached, with its bytes, until the Message it goes with is acknowledged. */
export interface PendingAttachment {
  attachmentId: string;
  name: string;
  /** The type the browser declared; the backend decides from the bytes. */
  mediaType: string;
  size: number;
  blob: Blob;
}

/** Where the client reads an Attachment's bytes. */
export function attachmentUrl(attachmentId: string): string {
  return `/attachments/${encodeURIComponent(attachmentId)}`;
}

/** An utterance the backend has not yet acknowledged. */
export interface Capture {
  messageId: MessageId;
  /** When the user produced it on the device, not when it was sent. */
  authoredAt: string;
  text: string;
  /** The Mode the user sent this utterance in; absent means the default for a new Session (ADR 0042). */
  mode?: Mode;
  /**
   * A capture buffered before Modes existed (ADR 0042) carries this instead of mode. Read only, when the drain sends
   * it: true is Braindump.
   */
  braindump?: boolean;
  sessionId?: SessionId;
  clientGroupRef?: ClientGroupRef;
  /** The files sent with it (ADR 0059), uploaded before the Message. */
  attachments?: PendingAttachment[];
}

export interface Batch {
  sessionId?: SessionId;
  clientGroupRef?: ClientGroupRef;
  messages: { messageId: MessageId; authoredAt: string; text: string; mode?: Mode; attachments?: PendingAttachment[] }[];
}

export interface Receipt {
  sessionId: SessionId;
  accepted: MessageId[];
}

export interface Message {
  messageId: MessageId;
  authoredAt: string;
  text: string;
  role: "user" | "assistant";
  /** On a user message: the Mode it was sent in. */
  mode?: Mode;
  /** On a user message: the files sent with it. */
  attachments?: AttachmentInfo[];
  /** On a user message: the user stopped the reply to it (PER-192). It stays unanswered. */
  interrupted?: boolean;
  /** Present on an assistant message: the user messages it answers. */
  answers?: MessageId[];
  /** Present on an assistant message: the earlier Facts the reply was given. */
  recalled?: RecalledFact[];
  /** Present on an assistant message: the Tasks and mails its calls touched or listed (ADR 0071). */
  links?: Link[];
}

/** A Task or a mail to open from a reply. `title` is the Task's title or the mail's subject at the time of the reply. */
export interface Link {
  kind: "TASK" | "MAIL";
  id: string;
  title: string;
}

export interface RecalledFact {
  /** When the Fact became true. */
  validFrom: string;
  statement: string;
}

export interface SessionView {
  sessionId: SessionId;
  openedAt: string;
  closedAt?: string;
  /** The Thread the backend assigned, once it has read a message. */
  thread?: string;
  /** The name the first Extraction gave the Session. */
  title?: string;
  messages: Message[];
  /**
   * Set for a Session opened with Discuss in chat (ADR 0058): the mail hangs on its opening Message. `mailId` is
   * absent once the mail was removed from the Session.
   */
  mail?: { mailId?: string };
}

/** A Session as the Sessions panel lists it. */
export interface SessionSummary {
  sessionId: SessionId;
  openedAt: string;
  closedAt?: string;
  title?: string;
  thread?: string;
  lastActivityAt: string;
}

/** One page of the Audit Export. Other pages link to it as `[[title]]`. */
export interface AuditPage {
  path: string;
  title: string;
  markdown: string;
}

/** The chat models the model server serves, and the one the assistant uses now (ADR 0024). */
export interface ModelList {
  /** Absent while the model server serves none. */
  current?: string;
  available: string[];
}

/** A chat model of the catalog (ADR 0092). `size` is for the user, such as "16.9 GB". */
export interface DownloadableModel {
  name: string;
  size: string;
  /** Why it is in the catalog, and the machine it runs well on. */
  note: string;
  fits: string;
  /** PARTIAL: the next download goes on from what is there. UNMANAGED: put there by hand or by an unfinished make. */
  onDisk: "ABSENT" | "PARTIAL" | "UNMANAGED" | "READY";
}

export interface DownloadableModels {
  models: DownloadableModel[];
  /** The one that runs, or the last one when it stopped with a problem. `totalBytes` is 0 until the size is known. */
  download?: { model: string; doneBytes: number; totalBytes: number; problem?: string };
  /** The login at Hugging Face. WAITING: the user opens `url` and enters `code` there. */
  login: { state: "LOGGED_OUT" | "WAITING" | "LOGGED_IN"; url?: string; code?: string; problem?: string };
}

/** The meters of one reply (docs/spec/streaming.md). */
export interface ReplyStats {
  /** The model input: the backend's estimate until the model reports its own count at "done". */
  promptTokens: number;
  completionTokens: number;
  /** The context window Context Assembly fills. */
  window: number;
  /** Counted from the first token: a cold model loading does not count against the speed. */
  tokensPerSecond: number;
}

/**
 * One event of a reply the model is writing. "snapshot": the reply so far, on (re)connecting mid-reply. "delta": the
 * next piece, to append. "done": the stored reply, whole. "failed": the reply failed and what streamed of it is void.
 */
export interface ReplyUpdate {
  kind: "snapshot" | "delta" | "done" | "failed" | "approval_needed";
  /** The user messages the reply answers. */
  answers: MessageId[];
  text: string;
  stats: ReplyStats;
  /** Present on "approval_needed": the request to show in full. */
  approval?: ApprovalRequest;
  /** Present on "failed": why, as the backend told it (ADR 0052). */
  failure?: FailureReason;
  /** Present on "failed" for "OUT_OF_MEMORY": what did not fit. */
  shortfall?: MemoryShortfall;
}

/**
 * Why a reply failed, as the backend says it (ADR 0052). Unlike Unreachable, the backend was there and said why:
 * "OUT_OF_MEMORY" is the model server having no memory to load the model. "CANCELLED" is the user stopping it.
 * "OTHER" tells nothing more.
 */
export type FailureReason = "OUT_OF_MEMORY" | "CANCELLED" | "OTHER";

/** A model the model server could not load. Sizes in GB, absent when the server did not say. */
export interface MemoryShortfall {
  model: string;
  modelGb?: number;
  ceilingGb?: number;
  /** The other served models known to fit under the ceiling. */
  fits: string[];
  /** The other served models whose size the backend does not know. */
  sizeUnknown: string[];
  at: string;
}

/** Whether the model server has memory for the model, and how much background work waits for it. */
export interface ModelHealth {
  /** Set while the last model call was refused for memory and none succeeded since. */
  shortfall?: MemoryShortfall;
  /** Extractions and Thread summaries still to do. */
  waiting: number;
}

export type ApprovalId = string;
export type ApprovalChoice = "ONCE" | "SESSION" | "ALWAYS" | "DENY";

/** What the user is asked to approve (ADR 0020). `arguments` is the exact JSON the Connector would receive. */
export interface ApprovalRequest {
  approvalId: ApprovalId;
  /** The approvalId of the first request of its group: the task writes of one turn, shown as one card (ADR 0070). */
  group: ApprovalId;
  sessionId: SessionId;
  connector: string;
  tool: string;
  kind: "LOOKUP" | "OUTWARD_ACT";
  arguments: string;
  /** What the call changes, computed by the backend for display only, such as a Vault note's lines before (-) and after (+) (ADR 0064). */
  diff?: string | null;
  /** Always includes "DENY". */
  offered: ApprovalChoice[];
  requestedAt: string;
}

/** The recorded answer. `choice` is absent when a new Message from the user withdrew the request. */
export interface ApprovalDecision {
  approvalId: ApprovalId;
  status: "PENDING" | "ALLOWED" | "DENIED" | "WITHDRAWN";
  choice?: ApprovalChoice;
  reason?: string;
}

/** `alreadyRecorded`: another answer (this device's or another's) came first, and `decision` is that one. */
export interface AnswerResult {
  decision: ApprovalDecision;
  alreadyRecorded: boolean;
}

/** An "always" Approval: keyed by Connector, tool and origin, not by arguments. One given to a button in the Mail tab never covers a call the model makes, and the other way round (ADR 0066). */
export interface StandingApproval {
  standingId: ApprovalId;
  connector: string;
  tool: string;
  origin: "MODEL" | "BUTTON";
  grantedAt: string;
}

/** One thing that left the machine: the exact arguments sent, and the Approval it went out under. A Sync's send belongs to no Session and no reply. */
export interface Disclosure {
  disclosureId: string;
  sessionId?: SessionId;
  replyId?: MessageId;
  connector: string;
  tool: string;
  arguments: string;
  /** Where a Vault act put a note: the written note, or its path in `.trash/` (ADR 0064). */
  destination?: string | null;
  approvalId: ApprovalId;
  choice: ApprovalChoice;
  disclosedAt: string;
}

/** What Erase Everything destroyed (ADR 0041), counted. */
export interface ErasedEverything {
  sessions: number;
  messages: number;
  facts: number;
  relations: number;
  disclosures: number;
  notebookFiles: number;
  /** The notes the assistant wrote in the Vault that were erased; 0 unless asked. */
  vaultNotes: number;
  /** The notes it wrote there that stayed, because they were changed since or could not be removed. */
  vaultNotesKept: number;
}

/** A Fact as the erase confirmation shows it (ADR 0013). `validTo` is set on a superseded Fact, still held. */
export interface ErasableFact {
  factId: string;
  statement: string;
  provenance: "ASSERTED" | "INFERRED" | "CONFIRMED";
  validFrom: string;
  validTo?: string;
}

/** A current link Fact as seen from one Relation: the user said this name and `name` are one person (ADR 0032). */
export interface RelationLink {
  factId: string;
  statement: string;
  relationId: string;
  name: string;
}

/**
 * A person in the user's life (ADR 0033). `facts` counts the Facts about them that are not links. `addresses` are the
 * mail addresses the user gave them (ADR 0072); `mailQuery` is the search for their mail, absent without a mail account
 * or without an address.
 */
export interface RelationSummary {
  relationId: string;
  name: string;
  facts: number;
  links: RelationLink[];
  addresses: string[];
  mailQuery?: string;
}

export type NotebookPageKind = "about" | "thread" | "lexicon" | "relation";

/** One page of the Notebook view (ADR 0072). `mailQuery` is the mail search for a Thread page, absent without a mail account. */
export interface NotebookPage {
  title: string;
  /** A Thread and a Relation can share a title. */
  kind: NotebookPageKind;
  markdown: string;
  mailQuery?: string;
}

/** The Notebook view: `markdown` heads it, or says why it has no pages. */
export interface NotebookReading {
  markdown: string;
  pages: NotebookPage[];
}

/** A Notebook page a mail is about (ADR 0072): the page of its sender, or a Thread page about its topic. */
export interface RelatedPage {
  title: string;
  kind: NotebookPageKind;
  reason: "SENDER" | "TOPIC";
}

/** The pages of an open mail, and its sender: the address and the person who holds it, when one does. */
export interface RelatedPages {
  pages: RelatedPage[];
  /** `unconfirmed`: the From header has an address, but Gmail's DMARC check did not pass, so no person is matched. */
  sender: { address?: string; relationId?: string; name?: string; unconfirmed: boolean };
}

/** A Project: a body of work the user ranks among the others. */
export interface Project {
  projectId: string;
  title: string;
  description: string;
  /** An archived Project and its Tasks are kept but hidden and unchangeable until it is brought back. */
  archived: boolean;
  /** The Connector this Project is the local copy of, such as the id of a task Extension; absent (or null on the wire) for none. */
  linked?: string | null;
}

/** A Task, in at most one Project, ranked among every Task. */
export interface Task {
  taskId: string;
  /** Absent (or null on the wire) when the Task is in no Project. */
  projectId?: string | null;
  title: string;
  description: string;
  /** A done Task keeps its place in the global rank. */
  done: boolean;
  /** The day it is due as YYYY-MM-DD, no time; absent (or null on the wire) for none. */
  due?: string | null;
  /** The Connector this Linked Task comes from; absent (or null on the wire) for a Task that stays on this machine. */
  linked?: string | null;
  /** The user completed, reopened or edited it here and the Sync has not sent that to the Connector yet; for a Task that is
   * not linked, its create waits: it has no counterpart yet. */
  pending?: boolean;
  /** The user deleted it here and the Connector has not answered: true only in the answer to the delete. */
  deleting?: boolean;
  /** What a Sync tells about a delete the user made, until dismissed: it was not carried out, or the Connector's copy had
   * changed. The item is here again. */
  notice?: "delete-failed" | "changed-at-connector" | null;
  /** The Connector's rule as text, for a Linked Task that repeats. */
  repeats?: string | null;
  /** The user's values a Sync replaced with the Connector's because both sides changed the field, until dismissed. */
  replaced?: ReplacedFields | null;
}

/** The fields a Sync replaced; a field that was not replaced is absent (or null on the wire). `due` is the empty string
 * for a due day the user had cleared. */
export interface ReplacedFields {
  title?: string | null;
  description?: string | null;
  due?: string | null;
}

/** One piece of a Task: the fields of a Task but no Project and no place in the global rank. Ordered among the Subtasks
 * of its Task. */
/** The values an edit form was opened with. */
export interface TaskBase {
  title: string;
  description: string;
  due?: string;
}

export interface Subtask {
  subtaskId: string;
  taskId: string;
  title: string;
  description: string;
  done: boolean;
  /** The day it is due as YYYY-MM-DD, no time; absent (or null on the wire) for none. */
  due?: string | null;
  linked?: string | null;
  /** As for a Task: the change waits to be sent. */
  pending?: boolean;
  deleting?: boolean;
  notice?: "delete-failed" | "changed-at-connector" | null;
  repeats?: string | null;
  replaced?: ReplacedFields | null;
  /** The ids of the Subtasks that are deleted with it: those below it at the Connector. */
  below?: string[];
}

/** One Event of a Calendar (ADR 0023, ADR 0077). `start` and `end` carry the offset of the configured place; `end`
 * is exclusive. `writable` is false in a read-only Calendar, and for an Event with attendees in a Linked Calendar. */
export interface CalendarEvent {
  id: string;
  calendarId: string;
  title: string;
  start: string;
  end: string;
  allDay: boolean;
  location?: string;
  notes?: string;
  writable: boolean;
  /** Read only: shown, never written. */
  attendees?: string[];
}

/** A Calendar (ADR 0077). `extension` names the Extension of a Linked Calendar; absent for a Local Calendar. `colour`
 * is #rrggbb. `assistantReads`: the model and a Round read it. */
export interface CalendarInfo {
  id: string;
  name: string;
  colour?: string;
  assistantReads: boolean;
  extension?: string;
  writable: boolean;
}

/** A new Local Calendar, or a change to one. A Linked Calendar takes only `colour` and `assistantReads`. */
export interface CalendarDraft {
  name: string;
  colour?: string;
  assistantReads?: boolean;
}

/** An Event to create or the new values of one. `start` and `end` are wall times in the place's zone:
 * YYYY-MM-DDTHH:MM, or YYYY-MM-DD for an all-day Event; `end` is exclusive. */
export interface EventDraft {
  calendarId: string;
  title: string;
  start: string;
  end: string;
  allDay: boolean;
  location?: string;
  notes?: string;
}

/** A calendar of the ICS Extension. Its secret address never comes back. */
export interface IcsCalendar {
  id: string;
  name: string;
}

/** The coming events, soonest first. */
export interface CalendarListing {
  events: CalendarEvent[];
}

/**
 * A mail account the Mail tab can show: Gmail, or one at another mail server. `id` is what a list and a mail name it by.
 * `labels`, `archive` and `spam` say what it can do besides listing and reading.
 */
export interface MailAccount {
  id: string;
  /** "Gmail", or the short name the user gave the account. */
  name: string;
  address?: string;
  labels: boolean;
  archive: boolean;
  spam: boolean;
}

/** A Gmail label (ADR 0034); `kind` is "system" or "user". */
export interface MailLabel {
  id: string;
  name: string;
  kind: string;
}

/** One hit of a mail search. `date` is the Date header as Gmail returned it. */
export interface MailSummary {
  id: string;
  from: string;
  subject: string;
  date: string;
  snippet: string;
}

/** `configured` is false when Gmail is asked for and its Connector is off; the lists are then empty. */
export interface MailListing {
  configured: boolean;
  messages: MailSummary[];
  /** Asks for the page after this one; absent on the last. */
  next?: string;
  /** The search has more than the 200 most recent mails, which are all the tab reads. */
  capped: boolean;
}

export interface MailLabelListing {
  configured: boolean;
  labels: MailLabel[];
}

export interface MailMessage {
  id: string;
  /** The id of the mail account the mail is in. */
  account: string;
  from: string;
  to: string;
  subject: string;
  date: string;
  body: string;
  /** The Connector cut the body. */
  truncated: boolean;
  /** The mail has the INBOX label: Archive applies (ADR 0066). */
  inInbox: boolean;
  /** Out of the inbox and in none of Trash, Spam and Drafts: Move to inbox applies to it only. */
  archived: boolean;
  /** The mail has the SPAM label: Not spam applies (ADR 0078). */
  inSpam: boolean;
}

/**
 * An act proposed for a mail, as a hint. A proposal never changes Gmail. The model proposes one of the first four; a Mail
 * Inbox Run adds WAITING_FOR when the user wrote the last message of the thread (ADR 0076). `title` and `due` (a day,
 * YYYY-MM-DD) are those of the Task of a TASK or WAITING_FOR proposal. An INFORM proposal of a Mail Inbox Run carries
 * the Vault note (`note`, relative to the Vault) and the `text` to add to it, from the stored summary (ADR 0081).
 */
export interface MailProposal {
  act: "ARCHIVE" | "REPLY" | "TASK" | "KEEP" | "WAITING_FOR" | "UNSUBSCRIBE" | "INFORM";
  reason: string;
  title?: string;
  due?: string;
  /** The https link of UNSUBSCRIBE, from the mail's own header. The client opens it; the assistant never requests it (ADR 0082). */
  link?: string;
  /** The reply a Mail Inbox Run wrote, for REPLY only (ADR 0083). */
  draft?: string;
  note?: string;
  text?: string;
}

/**
 * The answer to a button act on a mail (ADR 0066). APPROVAL_NEEDED shows the exact request and the choices the backend
 * offers; `alwaysWithheld` says why ALWAYS is missing: the check flagged the mail, or it was not checked, or the act
 * (Report spam, Not spam) never offers it (ADR 0078).
 */
export interface MailActOutcome {
  status: "DONE" | "APPROVAL_NEEDED" | "DENIED" | "STAYS";
  connector: string;
  tool: string;
  arguments: string;
  offered: ApprovalChoice[];
  alwaysWithheld?: "FLAGGED" | "UNCHECKED" | "NEVER";
}

/**
 * One mail of a Mail Inbox Run Report (ADR 0074). `found` is false when Gmail did not return the mail: `from` and
 * `subject` are then empty. PROPOSED has `proposals`: WAITING_FOR, TASK, ARCHIVE, or KEEP when nothing else fits; spam
 * or phishing has ARCHIVE with an empty reason. `applied` lists the Tasks Apply made and Undo all has not removed.
 * INSTRUCTING: the mail tried to instruct the assistant, so it has no proposal. NO_VERDICT: the
 * check failed, so it has none; `failure` says why when it is stored.
 * NO_PROPOSAL: the check is clean and the Proposal could not be made.
 */
export interface MailRunRow {
  mailId: string;
  runId: number;
  from: string;
  subject: string;
  date: string;
  found: boolean;
  state: "PROPOSED" | "INSTRUCTING" | "NO_VERDICT" | "NO_PROPOSAL";
  proposals: MailProposal[];
  applied: MailProposal["act"][];
  /** The check flagged the mail as spam or phishing: the row offers Archive only. */
  spam: boolean;
  failure?: "MAILBOX" | "MODEL" | "NO_ROOM";
  closed?: "ARCHIVED" | "KEPT" | "SKIPPED" | "APPLIED" | "SPAM" | "GONE";
  /** The note Inform added its text to, while Inform is applied (ADR 0081). */
  informNote?: string;
}

/** The Task of a Proposal the user ticked, with the title and due day after any change (ADR 0076). */
export interface MailRunTask {
  /** REPLY asks for the draft the run wrote (ADR 0083); its title and due day are not read. */
  act: "TASK" | "WAITING_FOR" | "REPLY";
  title: string;
  due?: string;
}

/**
 * The report of the latest Mail Inbox Run, with the open rows of earlier runs, oldest first. `endedAt` and `outcome` are
 * absent while the run goes and for a run the backend lost; `summary` is absent when the run stopped before it.
 * `olderNotRead`: the inbox holds more mails than the 200 the tab reads. `open` counts the rows not yet closed.
 */
export interface MailRunReport {
  id: number;
  startedAt: string;
  endedAt?: string;
  outcome?: "DONE" | "STOPPED" | "REFUSED" | "MAILBOX_ERROR" | "FAILED";
  summary?: string;
  olderNotRead: boolean;
  open: number;
  /** A run goes; read the report again until this is false. The first run has id 0 until it took a mail. */
  running: boolean;
  rows: MailRunRow[];
}

/**
 * What the local model found about a mail (ADR 0038). The flags and the reason are hints about text an attacker may
 * write: false and false is never shown as safe. `auth` is the sender check; `authDomain` the domain DMARC checked.
 */
export interface MailVerdict {
  spamOrPhishing: boolean;
  assistantInstructions: boolean;
  auth: "pass" | "fail" | "missing";
  authDomain?: string;
  reason: string;
}

/** The user's saved draft reply, deleted after `keptUntil`. */
export interface MailDraft {
  body: string;
  keptUntil: string;
}

/**
 * The last failure of a summary or a verdict that is not stored. `tries` counts model and no-room failures; after 3
 * the assistant no longer tries the mail on its own. A mailbox failure is not counted.
 */
export interface AssistFailure {
  cause: "MAILBOX" | "MODEL" | "NO_ROOM";
  tries: number;
  failedAt: string;
}

/** What is stored for a mail; each part is absent when there is none. */
export interface MailAssist {
  summary?: string;
  verdict?: MailVerdict;
  draft?: MailDraft;
  proposal?: MailProposal;
  summaryFailure?: AssistFailure;
  verdictFailure?: AssistFailure;
}

/** A Harness Setting's value, by its key in config.toml such as "context.recall.max_distance" (ADR 0036). */
export type HarnessValue = boolean | number | string;
export type HarnessValues = Record<string, HarnessValue>;

/** A secret the backend holds. Only whether it is set ever reaches the client, never a value or any part of one. */
export interface SecretStatus {
  name: string;
  /** Where the backend reads it from, such as the environment variable's name. */
  source: string;
  set: boolean;
}

/** The settings page (ADR 0036): what the user saved over the configuration, and what the client may not change. */
export interface HarnessView {
  settings: HarnessValues;
  defaults: HarnessValues;
  /** The keys whose saved value differs from the default. */
  overridden: string[];
  /** The keys that apply at the next start of the backend; the others apply from the next reply. */
  atRestart: string[];
  /** The keys of atRestart whose saved value is not what runs now. */
  restartPending: string[];
  fixed: { key: string; value?: string }[];
  secrets: SecretStatus[];
  /** Why a running Connector's service does not answer now, one sentence each. */
  unreachable: string[];
}

/**
 * The user's Vault (ADR 0037): their own folder of notes. `path` is absent while the Vault is off. `source` says where
 * the choice comes from: SAVED in the client, CONFIGURATION from config.toml or PA_VAULT_PATH, NONE when neither names
 * one. `available` is true when the folder exists now.
 */
export interface VaultView {
  path?: string;
  writableFolder: string;
  source: "SAVED" | "CONFIGURATION" | "NONE";
  available: boolean;
}

/** A Whisper model the laptop can install (ADR 0068). `bytes`: its size on disk. */
export interface SpeechModel {
  name: string;
  label: string;
  bytes: number;
  note: string;
  installed: boolean;
}

/** What the install is doing: installing whisper-server, downloading a model, or where the last one stopped. */
export type SpeechInstall =
  | { state: "idle" }
  | { state: "program" }
  | { state: "model"; model: string; doneBytes: number; totalBytes: number }
  | { state: "failed"; problem: string };

/**
 * Whether the laptop is running the Whisper server: not configured, stopped, loading or running (the backend started
 * it with `serverModel`), or elsewhere (another program runs it, such as `make whisper`, and the backend never stops it).
 */
export type SpeechServer = "unconfigured" | "stopped" | "loading" | "running" | "elsewhere";

/**
 * The Transcription of voice notes on the laptop (ADR 0068). `enabled`, `model` and `idleMinutes` are Harness Settings.
 * `program` is the path of the whisper-server found; `installer` says how the install gets it, such as Homebrew.
 */
export interface TranscriptionView {
  enabled: boolean;
  model: string;
  idleMinutes: number;
  program?: string;
  installer?: string;
  models: SpeechModel[];
  server: SpeechServer;
  serverModel?: string;
  install: SpeechInstall;
}

/** A project at the Connector. `chosen`: the Sync keeps its tasks as Linked Tasks. */
export interface SyncProject {
  projectId: string;
  name: string;
  chosen: boolean;
}

/**
 * A task Extension and its Sync (ADR 0047). `id` is what a `linked` holds and what the calls name; `name` is what the user
 * reads. `tokenSet`: a token is stored for the Extension (ADR 0051); its value never reaches the client. False: connect is
 * refused. `connected`: the user confirmed what the Extension reads and changes. `keepAll`: every project is kept.
 * `problem`: why the last Sync read nothing, one sentence. `deletesWaiting`: Tasks that the next Sync deletes.
 */
export interface SyncView {
  id: string;
  name: string;
  /** The items belong to a team: a delete here is not carried out at the Connector. */
  shared?: boolean;
  tokenSet: boolean;
  /** The token needs an account beside it, which the user enters on the Features page. */
  needsAccount?: boolean;
  connected: boolean;
  /** The user's answer covers what the dialog says now. False for an answer to an earlier text: nothing is sent until they confirm again. */
  changesApproved: boolean;
  syncedAt?: string;
  problem?: string;
  deletesWaiting: number;
  intervalMinutes: number;
  keepAll: boolean;
  /** The kept project ids when `keepAll` is false, also ones the Connector's list no longer holds. */
  keptIds: string[];
  /** A Sync is requested or under way. */
  running: boolean;
  projects: SyncProject[];
}

/**
 * What the user saves: `keepAll` keeps every project and ignores `projectIds`; neither keeps none. `unkept` answers
 * what happens to the Tasks of a kept project that is dropped: "keep" leaves them as Tasks that are not linked,
 * "remove" deletes them with the local Project. Rejected with "choice-needed" when it is missing and needed.
 */
export interface SyncSettings {
  keepAll: boolean;
  projectIds: string[];
  intervalMinutes: number;
  unkept?: "keep" | "remove";
}

export interface RoundSummary {
  outcome: "BRIEFED" | "NOTHING" | "UNCHANGED" | "YIELDED" | "EXPIRED" | "FAILED";
  endedAt: string;
  notes: number;
  tasks: number;
  events: number;
  mails: number;
}

/**
 * The newest Latest developments a Round wrote (ADR 0040): a short brief the assistant reads next to today's focus.
 * `current` is false once it is from an earlier day or a day old; a turn then leaves it out.
 */
export interface RoundBrief {
  writtenAt: string;
  text: string;
  fromMail: boolean;
  current: boolean;
}

/** Where Rounds stand: `nextDueAt` is absent while they are off. */
export interface RoundStatus {
  enabled: boolean;
  last?: RoundSummary;
  nextDueAt?: string;
  quiet: boolean;
  brief?: RoundBrief;
}

export type DelegationState = "DRAFT" | "WAITING" | "WORKING" | "FINISHED" | "FAILED" | "STOPPED" | "INTERRUPTED";

/**
 * Work for an external agent (ADR 0103). `agent` and `folder` are absent while a draft has none, `branch` when the agent
 * changed nothing. `result` is its answer, or why it failed: text written by someone else.
 */
export interface Delegation {
  id: string;
  sessionId?: SessionId;
  source?: string;
  agent?: string;
  folder?: string;
  brief: string;
  state: DelegationState;
  branch?: string;
  changes?: string;
  result?: string;
  createdAt: string;
  startedAt?: string;
  endedAt?: string;
}

/** What an agent said, or a tool it used. `text` is plain text written by someone else. */
export interface DelegationStep {
  at: string;
  kind: "SAID" | "DID";
  text: string;
}

/** `resume` opens the agent's own session in a terminal; absent while it works and when it took no step. */
export interface DelegationProgress {
  steps: DelegationStep[];
  resume?: string;
}

/** The agents installed here, the folders the user listed for them, and the work, newest first. */
export interface Delegations {
  enabled: boolean;
  agents: { id: string; name: string }[];
  folders: string[];
  delegations: Delegation[];
}

/** Where a decision comes from. `target` is the id of the Task or mail, the path of the note, or an address in the client. */
export interface MatterSource {
  kind: "TASK" | "NOTE" | "EVENT" | "MAIL" | "SOURCE";
  label: string;
  target?: string | null;
}

/** `act` is what the backend does when the user picks it; `days` belongs to POSTPONE_TASK. */
export interface MatterOption {
  label: string;
  consequence: string;
  act: "NONE" | "CREATE_TASK" | "COMPLETE_TASK" | "POSTPONE_TASK" | "WRITE_MESSAGE" | "PLAN_EVENT";
  days: number;
}

/** Something that is stuck on a decision of the user (ADR 0102). The client calls it a decision. */
export interface Matter {
  id: string;
  title: string;
  context: string;
  sources: MatterSource[];
  /** Who has to act, when it is not the user. */
  waitingFor?: string | null;
  options: MatterOption[];
  /** The position of an option. */
  recommended?: number | null;
  reason: string;
  /** YYYY-MM-DD. */
  due?: string | null;
  state: "OPEN" | "ANSWERED" | "DISMISSED" | "SETTLED";
  openedAt: string;
  closedAt?: string | null;
  answerOption?: number | null;
  answerText?: string | null;
  /** The message the answer kept. */
  answerMessage?: string | null;
  /** What came of it, in the backend's words. */
  outcome?: string | null;
}

export interface MatterSweep {
  at: string;
  /** raised, nothing, unchanged, full, yielded, expired, failed or unusable. */
  outcome: string;
  read: number;
  raised: number;
}

/** The open ones first, the most pressing first, then the closed ones, the last closed first. */
export interface MatterList {
  on: boolean;
  matters: Matter[];
  last?: MatterSweep | null;
}

/** Days with the end exclusive, or wall times, as in `EventDraft`. */
export interface MatterEvent {
  start: string;
  end: string;
  allDay: boolean;
}

/** An option or a text at least. `option` is a position in the options; `message` and `event` are for an option that keeps
 * a message or plans an event. */
export interface MatterAnswer {
  option?: number;
  text?: string;
  message?: string;
  event?: MatterEvent;
}

export type MatterSweepResult = { ran: true; sweep: MatterSweep } | { ran: false; skipped: string };

/** Where the Features page lists a Feature (ADR 0069). */
export type FeatureGroup = "CONNECTORS" | "VOICE" | "LOCAL";

/** Install, then Set up, then the switch: how far the user got with a Feature. */
export type FeatureStage = "NOT_INSTALLED" | "INSTALLING" | "NOT_SET_UP" | "READY";

export type FeatureFieldKind =
  | "SWITCH"
  | "NUMBER"
  | "CHOICE"
  | "MULTI"
  | "TEXT"
  | "LONG_TEXT"
  | "PATH"
  | "SECRET"
  | "PASSWORD"
  | "FIXED"
  | "PROSE"
  | "LINK";

export interface FeatureFieldOption {
  value: string;
  label: string;
  meta?: string;
  note?: string;
}

/** One setting of a Feature. A secret's value never comes back: only whether one is set, and from where. */
export interface FeatureField {
  key: string;
  label: string;
  kind: FeatureFieldKind;
  value?: string;
  values: string[];
  options: FeatureFieldOption[];
  min?: number;
  max?: number;
  unit?: string;
  secretSource?: "STORED" | "ENVIRONMENT";
  note?: string;
  /** Why it cannot be changed now. */
  locked?: string;
  /** The heading of the part of the settings it is in, saved on its own. */
  section?: string;
  /** Shown only while the field under key, in the same section, holds one of values. */
  shownWhen?: { key: string; values: string[] };
}

export interface FeatureAction {
  id: string;
  argument?: string;
  label: string;
  note?: string;
  place: "SETTINGS" | "REMOVE";
  /** The next step the Feature needs: also offered in its header. */
  primary: boolean;
  enabled: boolean;
  /** Asked before the action runs. */
  confirm?: string;
  section?: string;
}

/** A Feature as the Features page shows it (ADR 0069). */
export interface FeatureView {
  id: string;
  name: string;
  summary: string;
  group: FeatureGroup;
  /** Markdown. */
  overview: string;
  icon?: string;
  screenshots: { name: string; caption: string }[];
  surfaces: string[];
  requires: string[];
  /** The names of the Features it requires that are off: while any is, it does nothing. */
  waitingFor: string[];
  reach: { kind: string; text: string }[];
  /** Something it does leaves the Custody Boundary: switching it on asks the user to confirm its reach. */
  crosses: boolean;
  appliesAtRestart: boolean;
  stage: FeatureStage;
  on: boolean;
  confirmed: boolean;
  waitsForRestart: boolean;
  /** Its state changes on its own: read it again soon. */
  busy: boolean;
  status?: string;
  statusAt?: string;
  problem?: string;
  fields: FeatureField[];
  actions: FeatureAction[];
}

/** One value to save: `value` for every kind but MULTI, `values` for MULTI. */
export interface FeatureFieldInput {
  key: string;
  value?: string;
  values?: string[];
}

/** What the user must decide before a save goes on; the answer is saved again as the value under `key`. */
export interface FeatureQuestion {
  key: string;
  text: string;
  options: FeatureFieldOption[];
}

/** Where the client reads a Feature's icon or a screenshot. */
export function featureMediaUrl(id: string, name: string): string {
  return `/features/${encodeURIComponent(id)}/media/${encodeURIComponent(name)}`;
}

/** What came of "Run now": the Round, or why none ran (turn, memory, no-source, running). */
export type RoundRunResult = { ran: true; round: RoundSummary } | { ran: false; skipped: string };

/**
 * Thrown when the backend could not be reached. The client knows the request
 * failed, never why: a sleeping laptop, Tailscale down and airplane mode are
 * indistinguishable from here, and the surface must not claim otherwise.
 */
export class Unreachable extends Error {}

/**
 * The backend itself answered a request with a 500 and a body: it is there, but failed. Still Unreachable for every
 * caller that does not tell the two apart; a proxy that cannot reach the backend answers 500 with no body, or 502.
 */
export class ServerFailed extends Unreachable {}

/**
 * The backend answered, but rejected the request (400/404 with a Problem
 * body). Distinct from Unreachable: the backend was there and had something
 * to say.
 */
export class BackendRejected extends Error {
  constructor(
    readonly code: string,
    description?: string,
  ) {
    super(description ?? code);
  }
}

/** A save of a Feature's settings needs the user's answer first (ADR 0069). Nothing was saved. */
export class FeatureQuestionAsked extends BackendRejected {
  constructor(readonly question: FeatureQuestion) {
    super("question", question.text);
  }
}

export interface Transport {
  postMessages(batch: Batch): Promise<Receipt>;
  /**
   * Uploads a file before the Message that names it (ADR 0059). Sending it again is harmless. Rejects with
   * BackendRejected "attachment-too-large" or "unsupported-media-type".
   */
  uploadAttachment(attachment: PendingAttachment): Promise<AttachmentInfo>;
  /** The user opens a Session (ADR 0011). An Onboarding Session starts with the assistant's opening Message. */
  openSession(onboarding: boolean): Promise<SessionView>;
  /** Every Session the user said something in, open and closed, newest first. */
  listSessions(): Promise<SessionSummary[]>;
  getSession(id: SessionId): Promise<SessionView>;
  closeSession(id: SessionId): Promise<SessionView>;
  /** The Notebook: the pages the model wrote. */
  getNotebook(): Promise<NotebookReading>;
  /** Every page of the Audit Export. The first is the index. */
  getAudit(): Promise<[AuditPage, ...AuditPage[]]>;
  /** Requests waiting for an answer, oldest first, in every Session. */
  listPendingApprovals(): Promise<ApprovalRequest[]>;
  answerApproval(id: ApprovalId, choice: ApprovalChoice, reason?: string): Promise<AnswerResult>;
  listStandingApprovals(): Promise<StandingApproval[]>;
  revokeStandingApproval(id: ApprovalId): Promise<void>;
  /** Every Disclosure, newest first. */
  listDisclosures(): Promise<Disclosure[]>;
  /** The user erases a Disclosure. The Connector still holds what it received. */
  eraseDisclosure(id: string): Promise<void>;
  /** The find step of Erase (ADR 0013): the Facts that match the user's words. It erases nothing. */
  findFacts(request: string): Promise<ErasableFact[]>;
  /** Erases the Facts the user confirmed. Resolves to the ids that named a Fact, each destroyed. */
  eraseFacts(factIds: string[]): Promise<string[]>;
  /**
   * Erase Everything (ADR 0041): every Session, Fact, Relation, Disclosure, Notebook page, Task and stored mail result
   * goes; the Connectors and settings stay. `confirmation` is what the user typed; anything but ERASE rejects with not-confirmed, erasing nothing.
   * With `vaultNotes`, also the notes the assistant wrote in the Vault whose text is still what it wrote.
   */
  eraseEverything(confirmation: string, vaultNotes?: boolean): Promise<ErasedEverything>;
  listRelations(): Promise<RelationSummary[]>;
  /** What erasing the Relation destroys: the Facts about it and the links that name it. It erases nothing. */
  relationFacts(relationId: string): Promise<ErasableFact[]>;
  /**
   * Erases the Relation and exactly the Facts the confirmation listed. Rejects with relation-changed, erasing nothing,
   * when the Relation holds a Fact outside them.
   */
  eraseRelation(relationId: string, factIds: string[]): Promise<string[]>;
  /** Rewrites a misheard name in place; the Facts stay. Rejects with name-taken for the name of another Relation. */
  renameRelation(relationId: string, name: string): Promise<void>;
  /** Gives the person a mail address (ADR 0072). Rejects with invalid-address, or address-taken naming the holder. */
  addRelationAddress(relationId: string, address: string): Promise<RelationSummary>;
  removeRelationAddress(relationId: string, address: string): Promise<RelationSummary>;
  /** Every Project, first priority first. */
  listProjects(): Promise<Project[]>;
  /** Rejects with invalid-fields for a blank title. */
  createProject(title: string, description: string): Promise<Project>;
  /** Rewrites the title and description. Rejects with invalid-fields for a blank title. */
  editProject(projectId: string, title: string, description: string): Promise<Project>;
  /** Archives the Project, or brings it back for false. Resolves to the Project. */
  archiveProject(projectId: string, archived: boolean): Promise<Project>;
  /** Deletes the Project; its Tasks stay, in no Project, keeping their place in the global rank. */
  deleteProject(projectId: string): Promise<void>;
  /** Moves the Project to `position`, 0 first. Resolves to every Project in the new order. */
  moveProject(projectId: string, position: number): Promise<Project[]>;
  /** Every Task of every Project in the one global rank, first priority first. */
  listTasks(): Promise<Task[]>;
  /** The Tasks of the archived Projects, in the global rank; none of them is in `listTasks`. */
  listArchivedTasks(): Promise<Task[]>;
  /** A new Task, last in the global rank, in the Project or in none. Rejects with invalid-fields for a blank title. */
  createTask(projectId: string | undefined, title: string, description: string, due?: string): Promise<Task>;
  /** Moves the Task to `position` in the global rank. Resolves to every Task in the new order. */
  moveTask(taskId: string, position: number): Promise<Task[]>;
  /** Puts the Task in the Project, or in none, keeping its place in the global rank. Resolves to the Task. */
  assignTask(taskId: string, projectId: string | undefined): Promise<Task>;
  /** Replaces the title, description and due day: `due` undefined clears it. Rejects with invalid-fields for a blank
   * title. `base`: the values the edit form was opened with; a field sent unchanged from it keeps the value stored now. */
  editTask(taskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Task>;
  deleteTask(taskId: string): Promise<void>;
  /** Marks the Task done or not done, keeping its place in the global rank. Resolves to the Task. */
  setTaskDone(taskId: string, done: boolean): Promise<Task>;
  /** Every Subtask of every Task, grouped by Task in the order of the Task's Subtasks. */
  listSubtasks(): Promise<Subtask[]>;
  /** A new Subtask, last among the Subtasks of the Task. Rejects with invalid-fields for a blank title. */
  createSubtask(taskId: string, title: string, description: string, due?: string): Promise<Subtask>;
  /** As `editTask`. */
  editSubtask(subtaskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Subtask>;
  /** Clears the mark that a Sync replaced a change here with the Connector's value. Resolves to the Task or Subtask. */
  dismissReplacedTask(taskId: string): Promise<Task>;
  dismissReplacedSubtask(subtaskId: string): Promise<Subtask>;
  setSubtaskDone(subtaskId: string, done: boolean): Promise<Subtask>;
  /** Moves the Subtask to `position` among the Subtasks of its Task. Resolves to those Subtasks in the new order. */
  moveSubtask(subtaskId: string, position: number): Promise<Subtask[]>;
  deleteSubtask(subtaskId: string): Promise<void>;
  /** The assistant's name (ADR 0055). */
  getAssistantName(): Promise<string>;
  /** Resolves to the name as stored; rejects with invalid-fields for a blank, over-long or multi-line name. */
  renameAssistant(name: string): Promise<string>;
  /** The Modes (ADR 0043). */
  getModes(): Promise<ModeCatalog>;
  /** Saves every Mode at once, or none. Rejects with BackendRejected "invalid-fields", whose message names the field,
   * such as "modes[2].command". */
  saveModes(catalog: ModeCatalog): Promise<ModeCatalog>;
  listModels(): Promise<ModelList>;
  /** Replies use the model from the next one on, until the backend restarts (ADR 0024). */
  switchModel(name: string): Promise<ModelList>;
  listDownloadableModels(): Promise<DownloadableModels>;
  /** Rejects with BackendRejected "download-running" or "model-on-disk". */
  downloadModel(name: string): Promise<DownloadableModels>;
  /** Resolves once the login waits for the user, or says why it cannot. */
  startHubLogin(): Promise<DownloadableModels>;
  getModelHealth(): Promise<ModelHealth>;
  /**
   * Asks for a failed reply again (ADR 0052). Resolves to the Messages it answers; rejects with BackendRejected
   * "nothing-to-retry" when none is left to answer.
   */
  retryReply(sessionId: SessionId, answers: MessageId[]): Promise<MessageId[]>;
  /** Stops the reply being written in the Session, and the batches queued behind it. Nothing running is fine. */
  cancelReply(sessionId: SessionId): Promise<void>;
  /** The coming days, or the days `from` up to, not including, `to` (YYYY-MM-DD in the place's zone). */
  getCalendar(from?: string, to?: string): Promise<CalendarListing>;
  /** The Calendars: the Local ones first, then each Extension's (ADR 0077). */
  listCalendars(): Promise<CalendarInfo[]>;
  /** A new Local Calendar. Rejects with "invalid-fields". */
  createCalendar(draft: CalendarDraft): Promise<CalendarInfo>;
  /** Rejects with "invalid-fields", or "linked-calendar" for a new name of a Linked Calendar. */
  editCalendar(id: string, draft: CalendarDraft): Promise<CalendarInfo>;
  /** Deletes a Local Calendar with its Events. Rejects with "linked-calendar" or "last-calendar". */
  deleteCalendar(id: string): Promise<void>;
  /** Rejects with "invalid-fields" or "read-only-calendar"; the same for editEvent and deleteEvent. */
  createEvent(draft: EventDraft): Promise<CalendarEvent>;
  /** Changes the Event, and moves it to another writable Calendar when `calendarId` differs. */
  editEvent(id: string, draft: EventDraft): Promise<CalendarEvent>;
  deleteEvent(id: string): Promise<void>;
  listIcsCalendars(): Promise<IcsCalendar[]>;
  /** Rejects with "invalid-fields" for a blank name or an address that is not https. */
  addIcsCalendar(name: string, address: string): Promise<IcsCalendar>;
  removeIcsCalendar(id: string): Promise<void>;
  /** The mail accounts, Gmail first. */
  listMailAccounts(): Promise<MailAccount[]>;
  /**
   * The Mail tab (ADR 0034): the user's mailbox, read for the user. Empty `query` lists the inbox. No `account` reads
   * Gmail. Rejects with "mail-search-refused" when the account does not take the search, and with "mail-sign-in-refused"
   * when its server no longer takes the password; both messages are for the user.
   */
  listMail(query: string, after?: string, account?: string): Promise<MailListing>;
  /** The mails with a saved draft, newest draft first, each with the draft as its snippet (ADR 0038). */
  listMailDrafts(after?: string): Promise<MailListing>;
  listMailLabels(): Promise<MailLabelListing>;
  /** Resolves to undefined for a mail that is not there. */
  getMail(id: string): Promise<MailMessage | undefined>;
  /** The Notebook pages the mail is about, at most five (ADR 0072). No chat-model call; nothing is stored. */
  relatedPages(id: string): Promise<RelatedPages>;
  /** The stored summary, verdict and draft (ADR 0038). No model call. */
  getMailAssist(id: string): Promise<MailAssist>;
  /**
   * The stored summary, or one the model writes now. Rejects with BackendRejected "model-unavailable",
   * "mail-unavailable" or "mail-too-long"; the same for checkMail and reviseMailDraft.
   */
  summarizeMail(id: string): Promise<string>;
  checkMail(id: string): Promise<MailVerdict>;
  /** A reply the model writes now: a new one, or `current` rewritten as `instruction` asks. Nothing is stored. */
  reviseMailDraft(id: string, current?: string, instruction?: string): Promise<string>;
  /** Saves the draft over the stored one. Rejects with BackendRejected "drafts-full" when the drafts are at their cap. */
  saveMailDraft(id: string, body: string): Promise<MailDraft>;
  deleteMailDraft(id: string): Promise<void>;
  /** A new Session with the mail, and the saved draft, attached to its opening Message (ADR 0058). */
  discussMail(id: string): Promise<SessionView>;
  /** The stored proposal, or one the model makes now outside any Session. Rejects as summarizeMail does. */
  proposeMailAct(id: string): Promise<MailProposal>;
  /**
   * Removes or adds the INBOX label, a button act (ADR 0066). Without `choice` the backend says DONE under an always
   * the user gave this button, or what it offers. Rejects with BackendRejected "approval-choice-not-offered",
   * "mail-unavailable" (nothing was sent), "mail-act-refused" (sent and refused; nothing was changed) or
   * "mail-act-failed" (the change may have been made).
   */
  archiveMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome>;
  unarchiveMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome>;
  /**
   * Moves the mail to Spam, or a mail in Spam back to the inbox, a button act that offers ONCE and DENY only (ADR 0078).
   * Rejects as archiveMail does.
   */
  reportSpamMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome>;
  unreportSpamMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome>;
  /**
   * Starts a Mail Inbox Run in the background and resolves to the report as it is, with `running` set (ADR 0074);
   * read it with getMailRun until `running` is false. Rejects with BackendRejected
   * "mail-run-running", "mail-run-off", "mail-run-turn", "mail-run-memory" (nothing started), "mail-unavailable", or
   * "mail-run-not-found" when no run left a report.
   */
  runMailInbox(): Promise<MailRunReport>;
  /** The report of the latest run; undefined before the first. */
  getMailRun(): Promise<MailRunReport | undefined>;
  /** Marks the row of the mail as kept or skipped, sends nothing to Gmail, and resolves to the report. */
  closeMailRunRow(id: string, closed: "KEPT" | "SKIPPED"): Promise<MailRunReport>;
  /**
   * Makes a local Task for each of `tasks` (no Approval; Archive is sent apart, with its own) and resolves to the report.
   * Rejects with BackendRejected "invalid-fields" (nothing was made), "mail-run-not-found", "mail-run-apply-refused" or
   * "mail-run-apply-failed".
   */
  applyMailRunRow(id: string, tasks: MailRunTask[]): Promise<MailRunReport>;
  /** Removes the Tasks Apply made for the mail and resolves to the report. Rejects with "mail-run-undo-failed", "mail-run-undo-archived" when a Task is in an archived Project, or "mail-run-undo-linked" when a Task is also at a Connector and was left. */
  undoMailRunRow(id: string): Promise<MailRunReport>;
  /**
   * Adds `text` to the Vault note `note`, or makes the note (ADR 0081): a button act of the Vault, asked Once. Like
   * archiveMail, the first call has no `choice` and resolves to APPROVAL_NEEDED with the exact request. Rejects with
   * BackendRejected "invalid-fields", "mail-run-not-found", "mail-inform-refused" (the row, the mail or the note does not
   * allow it), "mail-unavailable" (no Vault), "approval-choice-not-offered", "mail-act-refused" (the Vault refused: the
   * note changed since it was read) or "mail-act-failed".
   */
  informMailRunRow(id: string, note: string, text: string, choice?: ApprovalChoice): Promise<MailActOutcome>;
  /** Takes the text Inform wrote out of the note again, under its own Approval. Rejects as informMailRunRow does. */
  undoInformMailRunRow(id: string, choice?: ApprovalChoice): Promise<MailActOutcome>;
  /** Removes the attached mail from the Session; replies that quoted it stay. */
  removeSessionMail(id: SessionId): Promise<SessionView>;
  getHarness(): Promise<HarnessView>;
  /** All or none. Rejects with BackendRejected "invalid-setting", whose message starts with the key and ": ". */
  saveHarness(values: HarnessValues): Promise<HarnessView>;
  /** Removes every saved value: the configuration applies again. */
  resetHarness(): Promise<HarnessView>;
  getVault(): Promise<VaultView>;
  /**
   * Saves the Vault over the configured one; a blank path turns it off. Rejects with BackendRejected
   * "vault-not-a-folder" or "vault-writable-folder".
   */
  chooseVault(path: string, writableFolder?: string): Promise<VaultView>;
  /** Forgets the Vault chosen in the client: the configured one applies again. */
  forgetVault(): Promise<VaultView>;
  getTranscription(): Promise<TranscriptionView>;
  /**
   * The words spoken in `wav`, recorded in a conversation, for the composer (ADR 0061). Nothing is stored. Rejects with
   * BackendRejected "transcription-off", "transcription-unavailable" or "transcription-unreadable".
   */
  transcribe(wav: Blob): Promise<string>;
  /** Starts the install of whisper-server and the chosen model. Rejects with "install-running" or "transcription-unconfigured". */
  installTranscription(): Promise<TranscriptionView>;
  /** Deletes a downloaded model. Rejects with "unknown-model". */
  removeSpeechModel(name: string): Promise<TranscriptionView>;
  /** Every task Extension the backend has, also one with no token. */
  listSyncs(): Promise<SyncView[]>;
  /** The user's answer to what the Extension reads and changes. Requests a Sync. Rejects with "no-token". */
  connectSync(extension: string): Promise<SyncView>;
  /** Removes that answer. No Sync runs after it. */
  disconnectSync(extension: string): Promise<SyncView>;
  /** Saves the settings and requests a Sync. Rejects with "invalid-fields" or "not-connected". */
  saveSync(extension: string, settings: SyncSettings): Promise<SyncView>;
  runSync(extension: string): Promise<SyncView>;
  /** Stores the token for the Extension, in place of one stored before. Rejects with "invalid-fields" for a blank one, "connected" while connected. */
  setSyncToken(extension: string, token: string): Promise<SyncView>;
  /** Removes the Extension's token. Rejects with "connected" while connected. */
  removeSyncToken(extension: string): Promise<SyncView>;
  /** The work handed to external agents (ADR 0103). */
  listDelegations(): Promise<Delegations>;
  /** The steps so far, oldest first. Rejects with BackendRejected "delegation-not-found". */
  getDelegationProgress(id: string): Promise<DelegationProgress>;
  /** Stores a draft; nothing is sent. Rejects with BackendRejected "invalid-brief" or "delegations-off". */
  draftDelegation(brief: string): Promise<Delegation>;
  /**
   * The user's Approval of this draft with exactly this agent, folder and brief. Rejects with BackendRejected
   * "invalid-brief", "unknown-agent", "unknown-folder", "delegation-not-found", "delegations-off" or "delegation-started".
   */
  startDelegation(id: string, work: { agent: string; folder: string; brief: string }): Promise<Delegation>;
  stopDelegation(id: string): Promise<Delegation>;
  /** Its git branch stays. Rejects with BackendRejected "delegation-active" while it is under way. */
  deleteDelegation(id: string): Promise<void>;
  /** Where Rounds stand, with the newest Latest developments (ADR 0040). */
  getRounds(): Promise<RoundStatus>;
  /** Runs a Round now, also while Rounds are off. It gives way to a turn. */
  runRound(): Promise<RoundRunResult>;
  /** The decisions the chief of staff keeps (ADR 0102). */
  listMatters(): Promise<MatterList>;
  /** Rejects with "matter-closed", or "matter-refused", whose message says why; the decision then stays open. */
  answerMatter(id: string, answer: MatterAnswer): Promise<Matter>;
  /** The message the model writes for an option, for the user to change. Stores nothing. Rejects as `answerMatter` does. */
  writeMatterMessage(id: string, option: number, text?: string): Promise<string>;
  /** It needs no decision. */
  dismissMatter(id: string): Promise<Matter>;
  /** Puts a dismissed one back. */
  reopenMatter(id: string): Promise<Matter>;
  /** Looks for decisions now. It gives way to a turn. */
  sweepMatters(): Promise<MatterSweepResult>;
  /** Every Feature of the build (ADR 0069). */
  listFeatures(): Promise<FeatureView[]>;
  /**
   * Switches a Feature on or off. Rejects with "not-ready", "requires", "confirm-needed" (it crosses the Custody
   * Boundary and `confirmed` is false), or a code of the Feature's own.
   */
  switchFeature(id: string, on: boolean, confirmed: boolean): Promise<FeatureView>;
  /** All or none. Rejects with "invalid-fields", whose message starts with the key, or FeatureQuestionAsked. */
  saveFeatureSettings(id: string, values: FeatureFieldInput[]): Promise<FeatureView>;
  /** Stores a secret of the Feature. It is never sent back. */
  setFeatureSecret(id: string, key: string, value: string): Promise<FeatureView>;
  removeFeatureSecret(id: string, key: string): Promise<FeatureView>;
  runFeatureAction(id: string, action: string, argument?: string): Promise<FeatureView>;
}
