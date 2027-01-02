/* Foundation: the session contract between client and backend (ADR 0009, ADR 0011).
   Transport: every route can answer 403 to a request from a page of another origin (TrustedOrigins). It belongs to the
   transport, so no endpoint declares it; a generated client keeps the body of a status its endpoint does not declare
   (Wirespec 0.24.3).
   RFC 3339 with offset. A UserMessage.authoredAt is capture time on the device (ADR 0011), not arrival time; the assistant writes against it. */
type Instant = String

type MessageId = String(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/g)
type SessionId = String
type ClientGroupRef = String

/* The role field discriminates the Message union. Each variant carries a singleton enum so the Rust untagged union and
   the TypeScript structural union both resolve the variant from the role value alone, with no dependency on field order
   or presence. Not the forbidden role-of-the-user field: this discriminates the message type, not the user's assertion. */
enum UserRole {
  USER
}

enum AssistantRole {
  ASSISTANT
}

type AttachmentId = String(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/g)

/* What the assistant does with an Attachment (ADR 0059). IMAGE and VIDEO reach the model when it takes them; the text
   of a DOCUMENT (PDF, Word, plain text, Markdown, code) reaches it between attachment markers; of a FILE the model reads
   only its name, type and size. */
enum AttachmentKind {
  IMAGE,
  VIDEO,
  DOCUMENT,
  FILE
}

/* A file the user sent with a Message (ADR 0059). The backend recognises the type from the bytes: mediaType and kind
   are what it stored, not what the client declared. The bytes are at GET /attachments/{attachmentId}. */
type Attachment {
  attachmentId: AttachmentId,
  name: String,
  mediaType: String,
  size: Integer,
  kind: AttachmentKind
}

/* messageId is minted by the client (the capture id of ADR 0010) and is the idempotency key; a repeated messageId is acknowledged again and stored once. mode: the id of the mode the user sent this message in (ADR 0042, ADR 0043): a built-in code such as PLAN, or the id of a mode the user added. Absent, or a mode the catalog does not know, means the default for a new session; never refused. The backend always returns it. interrupted: the user stopped the reply to this message with CancelReply before it was stored; the message stays unanswered and the model is told on the next turn. Only the backend sets it. */
type UserMessage {
  role: UserRole,
  messageId: MessageId,
  authoredAt: Instant,
  text: String,
  mode: String?,
  attachments: Attachment[]?,
  interrupted: Boolean?
}

/* An earlier Fact that was in the model input for a reply. validFrom is when the Fact became true. */
type RecalledFact {
  validFrom: Instant,
  statement: String
}

enum LinkKind {
  TASK,
  MAIL
}

/* A Task or a mail a call of the reply touched or listed (ADR 0071). id is the taskId or the mail's id. title is the Task's title or the mail's subject at the time of the reply; the Task or mail may be gone since. */
type Link {
  kind: LinkKind,
  id: String,
  title: String
}

/* One AssistantMessage per session per batch; answers lists the user messages it answers, in order. recalled lists the earlier Facts the reply was given, so the user can see what was used. links lists what the reply's calls touched or listed, each once, for the client to link under the reply. */
type AssistantMessage {
  role: AssistantRole,
  messageId: MessageId,
  authoredAt: Instant,
  text: String,
  answers: MessageId[],
  recalled: RecalledFact[],
  links: Link[]
}

/* No provenance, no facts, no inference on the wire: every stored utterance is asserted by definition (ADR 0011). The
   role field discriminates the union: AssistantRole accepts only "ASSISTANT" and UserRole only "USER", so the Rust
   untagged serde union and the TypeScript structural union both resolve the variant from the role value alone, with no
   dependency on field order or presence (wirespec#803 issue 1 addressed in the contract). */
type Message = AssistantMessage | UserMessage

/* An upload a UserMessageInput names, by its id. */
type AttachmentRef {
  attachmentId: AttachmentId
}

/* A UserMessage as SendMessages reads it: the role is USER and interrupted is the backend's, so the client sends
   neither, and an Attachment is named by its id. A client that sends the whole UserMessage is read the same. */
type UserMessageInput {
  messageId: MessageId,
  authoredAt: Instant,
  text: String,
  mode: String?,
  attachments: AttachmentRef[]?
}

/* At most one of sessionId / clientGroupRef. Neither: the server mints a new session for the batch. clientGroupRef: every batch with that ref, in any request, maps to one session, minted on first sight with openedAt preceding the earliest authoredAt (ADR 0011). sessionId: must exist, else 400. The server never assigns a batch to an existing session on its own. */
type SendMessages {
  sessionId: SessionId?,
  clientGroupRef: ClientGroupRef?,
  messages: UserMessageInput[]
}

type SendMessagesReceipt {
  sessionId: SessionId,
  accepted: MessageId[]
}

/* messages is ordered by authoredAt. thread is the name of the Thread the model assigned; absent until the first extraction. title is the name the first extraction gave the Session, never changed after. closedAt is set once the user closes the session (ADR 0011). */
type Session {
  sessionId: SessionId,
  openedAt: Instant,
  closedAt: Instant?,
  thread: String?,
  title: String?,
  messages: Message[],
  mail: SessionMail?
}

/* A Session the user opened from a mail with DiscussMail has mail (ADR 0058): the mail hangs on its opening Message, for the model to read. mailId is absent once the mail was removed from the Session, by the user or by the sweeper. */
type SessionMail {
  mailId: String?
}

/* A Session as the session list shows it: the fields of Session without its messages. lastActivityAt is when its newest Message was written; the client settles a Session that has been quiet for a day. */
type SessionSummary {
  sessionId: SessionId,
  openedAt: Instant,
  closedAt: Instant?,
  thread: String?,
  title: String?,
  lastActivityAt: Instant
}

enum NotebookPageKind {
  about,
  thread,
  lexicon,
  relation
}

/* One page of the Notebook view (ADR 0072). A Thread and a Relation can share a title, so kind tells them apart.
   markdown is the page the model wrote, links shown as page names, each heading one level down. mailQuery: on a Thread
   page while a mail account is connected, the search of its mail for the title; the client shows it as a link under the page heading. No text the model wrote opens an address of the client. */
type NotebookPage {
  title: String,
  kind: NotebookPageKind,
  markdown: String,
  mailQuery: String?
}

/* The Notebook for reading outside Obsidian (ADR 0025): markdown heads the view, or says why it has no pages; then
   the pages the model wrote, links shown as page names. */
type Notebook {
  markdown: String,
  pages: NotebookPage[]
}

/* One page of the Audit Export. title is the name other pages link to as [[title]] or [[title#heading]]. path places the page in an Obsidian vault. */
type AuditPage {
  path: String,
  title: String,
  markdown: String
}

/* Every page of the Audit Export, rendered from the store by templates on read. The first page is the index. */
type AuditExport {
  pages: AuditPage[]
}

/* Any endpoint that reads a JSON body answers 400 with code invalid-fields when the body is not the JSON it reads;
   description names the field, or says what is wrong with the JSON. A body over the size the backend takes is 413
   with code too-large. */
type Problem {
  code: String,
  description: String?
}

/* The ack is a durable-write acknowledgement (ADR 0010); it does not wait for the reply (ADR 0011). A closed session takes no new messages: 400 with code session-closed. A message names its uploads in attachments by attachmentId. 400 with code invalid-attachments: an upload is unknown, was sent with another message, or the message names more than attachments.maxPerMessage; nothing of the batch is stored. */
endpoint PostMessages POST SendMessages /messages -> {
  200 -> SendMessagesReceipt
  400 -> Problem
}

/* A file the user sends with a message, uploaded before the message (ADR 0059). The client mints the id; an upload
   sent again under the same id is stored once and answered with what was stored. Content-Type is the type the client
   declares (none is the empty type), Attachment-Name the file name, percent-encoded UTF-8. 400 invalid-fields: a bad id or an empty body.
   413 attachment-too-large: over attachments.maxFileMb, or attachments.maxVideoMb for a video. 415
   unsupported-media-type: declared an image or a video and the bytes are not one the assistant sends. An upload no
   message names is erased after 7 days. */
endpoint UploadAttachment PUT Bytes /attachments/{id: AttachmentId} # {`Attachment-Name`: String, `Content-Type`: String?} -> {
  200 -> Attachment
  400 -> Problem
  413 -> Problem
  415 -> Problem
}

/* The bytes of an Attachment. An image or a video comes inline with its type; any other file as a download of type
   application/octet-stream, so it never runs as a page of the client's origin. Range asks for one span, bytes=start-end,
   as WebKit does before it plays a video: 206 with that span, or 416 when the span is not in the file. Content-Type is
   the type of the bytes, Content-Disposition inline or attachment with the file name (RFC 6266, filename*), and
   Content-Range the span sent (bytes start-end/total) or, on a 416, the size of the file. */
endpoint GetAttachment GET /attachments/{id: AttachmentId} # {`Range`: String?} -> {
  200 -> Bytes # {`Content-Type`: String, `Content-Disposition`: String}
  206 -> Bytes # {`Content-Type`: String, `Content-Disposition`: String, `Content-Range`: String}
  404 -> Problem
  416 -> Unit # {`Content-Range`: String}
}

/* A voice note the Android app recorded (ADR 0056). sessionId is the Session minted for its transcript; absent when nothing was said in the audio, so nothing was stored. Either way the phone deletes the voice note. */
type VoiceNoteReceipt {
  messageId: MessageId,
  sessionId: SessionId?
}

/* The body is a WAV file: 16 kHz, mono, 16-bit PCM, at most 64 MiB. With Content-Type text/plain the body is instead the UTF-8 transcript the phone made itself (ADR 0057); the backend stores it without transcribing, and everything else below holds for it. The headers carry the capture id, which is the idempotency key (ADR 0010), and the capture time on the device (ADR 0011). The ack follows the transcription and the durable write of the transcript as a UserMessage with mode BRAINDUMP, so its session starts in BRAINDUMP; the backend does not store the audio. 422 voice-note-unreadable: the phone keeps the voice note for the user to decide on. 503 transcription-unavailable: the phone sends it again later. 503 transcription-off: transcription is switched off or not installed on the laptop (ADR 0068), and the description says which; the phone also sends it again later. */
endpoint PostVoiceNote POST Bytes /voice-notes # {`Voice-Note-Id`: MessageId, `Voice-Note-Authored-At`: Instant, `Content-Type`: String?} -> {
  200 -> VoiceNoteReceipt
  400 -> Problem
  413 -> Problem
  422 -> Problem
  503 -> Problem
}

/* The words spoken in speech the client recorded in a conversation (ADR 0061), for its composer. */
type Transcript {
  text: String
}

/* The body is a WAV file (Content-Type audio/wav): 16 kHz, mono, 16-bit PCM, at most 64 MiB. The backend transcribes
   it with Whisper on the laptop and stores neither the audio nor the text. 400 invalid-fields: an empty body. 422 transcription-unreadable.
   503 transcription-off (switched off or not installed; the description says which) or transcription-unavailable. */
endpoint PostTranscription POST Bytes /transcriptions # {`Content-Type`: String?} -> {
  200 -> Transcript
  400 -> Problem
  413 -> Problem
  422 -> Problem
  503 -> Problem
}

/* onboarding: the user asks for the Onboarding Session, which starts with the assistant's opening Message. The trigger is the user's action and nothing else (throwaway: a product with more than one user replaces it). */
type OpenSessionRequest {
  onboarding: Boolean
}

/* The user opens a Session (ADR 0011). A Session minted for a batch of captures never carries the opening Message. */
endpoint OpenSession POST OpenSessionRequest /sessions -> {
  200 -> Session
  400 -> Problem
}

/* Every Session with a Message from the user, open and closed, newest first. A Session the user has said nothing in is left out. */
endpoint ListSessions GET /sessions -> {
  200 -> SessionSummary[]
}

endpoint GetSession GET /sessions/{id: SessionId} -> {
  200 -> Session
  404 -> Problem
}

/* The user closes the session. The backend never closes one on its own (ADR 0011). Closing twice keeps the first closedAt. */
endpoint CloseSession POST /sessions/{id: SessionId}/close -> {
  200 -> Session
  404 -> Problem
}

/* Removes the mail from a Session opened with DiscussMail (ADR 0058): the model no longer reads it. Replies that quoted it stay. Removing twice is fine. 404 mail-not-found: no such Session, or it was not opened from a mail. */
endpoint RemoveSessionMail DELETE /sessions/{id: SessionId}/mail -> {
  200 -> Session
  404 -> Problem
}

/* answers: the user Messages a FAILED reply answered. */
type RetryRequest {
  answers: MessageId[]
}

/* The user asks for a failed reply again (ADR 0052). Only those of answers still unanswered and waiting on no
   Approval are answered; accepted lists them, and the reply streams over the ReplyStream. 400 with code
   session-closed. 409 with code nothing-to-retry: none of them is left to answer. */
endpoint RetryReply POST RetryRequest /sessions/{id: SessionId}/retry -> {
  200 -> SendMessagesReceipt
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* The user stops the reply being written in the Session: the model call ends, no reply is stored, the Messages it
   answered are marked interrupted, and the ReplyStream says FAILED with failure CANCELLED. A batch queued behind it
   is not answered either and is marked interrupted too. Nothing running is fine. */
endpoint CancelReply POST /sessions/{id: SessionId}/cancel -> {
  204 -> Unit
}

endpoint GetNotebook GET /notebook -> {
  200 -> Notebook
}

endpoint GetAudit GET /audit -> {
  200 -> AuditExport
}

/* The assistant's name (ADR 0055): the one the user gave, in the client or by asking in a Session, else the configured
   one. */
type AssistantName {
  name: String
}

endpoint GetAssistant GET /assistant -> {
  200 -> AssistantName
}

/* The System Framing and the next Onboarding opening use the name from the next turn on. Messages already written keep
   the old one. 400 with code invalid-fields: the name is blank, longer than 40 characters or spans lines. */
endpoint RenameAssistant PUT AssistantName /assistant/name -> {
  200 -> AssistantName
  400 -> Problem
}

/* What a built-in mode comes with, so the client can reset it. */
type BuiltInMode {
  name: String,
  symbol: String,
  description: String,
  command: String,
  prompt: String
}

/* One mode (ADR 0043). id: a built-in code such as PLAN, or lowercase letters, digits and dashes minted by the client
   for a mode the user added. command: the slash command without the slash. prompt: the Stance the System Framing holds
   while a session is in this mode. retired: out of the menu, kept because messages name it; a session in it continues
   in sessionDefault. builtIn: absent for a mode the user added. */
type ModeDefinition {
  id: String,
  name: String,
  symbol: String,
  description: String,
  command: String,
  prompt: String,
  retired: Boolean,
  builtIn: BuiltInMode?
}

/* Every mode in menu order, and the modes a new session and a voice note start in. promptLimit: the most characters
   (UTF-16 code units) a prompt may have now, up to 2000; fewer when the System Framing's cap leaves less room. */
type ModeCatalog {
  modes: ModeDefinition[],
  sessionDefault: String,
  voiceNoteDefault: String,
  promptLimit: Integer
}

endpoint GetModes GET /modes -> {
  200 -> ModeCatalog
}

/* One mode as SaveModes reads it: a ModeDefinition without builtIn, which is not read. An absent description reads as
   empty, an absent retired as false. */
type ModeInput {
  id: String,
  name: String,
  symbol: String,
  description: String?,
  command: String,
  prompt: String,
  retired: Boolean?
}

/* A ModeCatalog as SaveModes reads it. */
type ModeCatalogInput {
  modes: ModeInput[],
  sessionDefault: String,
  voiceNoteDefault: String
}

/* Saves every mode at once, or none. A mode is never dropped, only retired; every built-in stays. 400 with code
   invalid-fields: description names the field, such as modes[2].command; a prompt is refused when the System Framing
   would go over its cap. The stance applies from the next turn. */
endpoint SaveModes PUT ModeCatalogInput /modes -> {
  200 -> ModeCatalog
  400 -> Problem
}

/* The chat models the model server serves, and the one the assistant uses now (ADR 0024). current is absent while
   the model server serves none. The embedding model is never listed. */
type ModelList {
  current: String?,
  available: String[]
}

type ModelChoice {
  name: String
}

/* The model server had no memory to load model (ADR 0052). modelGb and ceilingGb are in GB, absent when the server
   did not say. fits: the other served models known to fit under the ceiling. sizeUnknown: the other served models
   whose size the backend does not know. A model known not to fit is in neither. at: when the server refused. */
type MemoryShortfall {
  model: String,
  modelGb: Number?,
  ceilingGb: Number?,
  fits: String[],
  sizeUnknown: String[],
  at: Instant
}

/* shortfall: set while the last model call was refused for memory and none succeeded since, nor was the model
   switched. waiting: the Extractions and Thread summaries still to do. That work runs again when a model call
   succeeds, when the user switches model, and every minute while the shortfall stands. */
type ModelHealth {
  shortfall: MemoryShortfall?,
  waiting: Integer
}

endpoint GetModelHealth GET /models/health -> {
  200 -> ModelHealth
}

/* 503 with code models-unavailable: the model server did not answer. */
endpoint ListModels GET /models -> {
  200 -> ModelList
  503 -> Problem
}

/* Replies, Extraction and Consolidation use the chosen model from the next call on, until the backend restarts
   (ADR 0024). 400 with code model-not-served: the model server serves no model by that name. 409 with code
   model-fixed: the model server serves only the model it started with. 503 with code models-unavailable. */
endpoint SwitchModel PUT ModelChoice /models/current -> {
  200 -> ModelList
  400 -> Problem
  409 -> Problem
  503 -> Problem
}

/* PARTIAL: a download stopped part way, and the next one goes on from there. UNMANAGED: its folder is there without the
   mark of a finished download, put there by hand or by make; StartModelDownload leaves it alone. */
enum ModelOnDisk {
  ABSENT,
  PARTIAL,
  UNMANAGED,
  READY
}

/* For the user: size, such as "16.9 GB"; note, why the model is in the catalog; fits, the machine it runs well on. */
type DownloadableModel {
  name: String,
  size: String,
  note: String,
  fits: String,
  onDisk: ModelOnDisk
}

/* totalBytes is 0 until the size of the files is known. problem is set when the download stopped, in words for the user. */
type ModelDownload {
  model: String,
  doneBytes: Integer,
  totalBytes: Integer,
  problem: String?
}

/* models: the catalog of the Makefile, the default first, empty when the backend was started without it. download: the one that runs, or
   the last one when it stopped; absent when none runs and the last one finished. */
type DownloadableModels {
  models: DownloadableModel[],
  download: ModelDownload?,
  login: HubLogin
}

enum HubLoginState {
  LOGGED_OUT,
  WAITING,
  LOGGED_IN
}

/* The user's login at Hugging Face, which makes the downloads faster. WAITING: the user opens url, an https address at
   Hugging Face, and enters code there. problem: why the last login did not work, in words for the user. */
type HubLogin {
  state: HubLoginState,
  url: String?,
  code: String?,
  problem: String?
}

endpoint ListDownloadableModels GET /models/downloads -> {
  200 -> DownloadableModels
}

/* Starts a login with the hf program of Hugging Face; the token stays where hf keeps it. Poll ListDownloadableModels while
   it is WAITING. A login that waits already is replaced. */
endpoint StartHubLogin POST /models/downloads/login -> {
  202 -> DownloadableModels
}

/* Downloads a model of the catalog from Hugging Face in the background (ADR 0092). Poll ListDownloadableModels for its
   progress. The model server serves it from its next start. 400 model-not-in-catalog. 409 download-running: one runs;
   409 model-on-disk. */
endpoint StartModelDownload POST ModelChoice /models/downloads -> {
  202 -> DownloadableModels
  400 -> Problem
  409 -> Problem
}

/* Harness Settings (ADR 0036): the values of config.toml the user may change in the client, nested and named as there
   in camelCase. Every field of a body is optional: a PUT sets the fields it carries over what is saved. */
type InferenceSettings {
  enableThinking: Boolean?
}

type PlaceSettings {
  location: String?,
  zone: String?
}

type OnboardingSettings {
  userMessages: Integer?,
  minutes: Integer?
}

type RecallTuning {
  limit: Integer?,
  minScore: Number?,
  maxDistance: Number?,
  windowTurns: Integer?,
  choose: Boolean?,
  candidates: Integer?
}

type ContextPartSwitches {
  backstory: Boolean?,
  recalled: Boolean?,
  sessionState: Boolean?,
  threadSummaries: Boolean?
}

type ContextSettings {
  window: Integer?,
  reply: Integer?,
  framing: Integer?,
  preferences: Integer?,
  backstory: Integer?,
  thread: Integer?,
  recalled: Integer?,
  sessionState: Integer?,
  minTurns: Integer?,
  dropBlock: Integer?,
  part5Floor: Integer?,
  chunk: Integer?,
  calendar: Integer?,
  vault: Integer?,
  connectorResult: Integer?,
  recall: RecallTuning?,
  parts: ContextPartSwitches?
}

/* enabled: the switch of the Calendar on the Features page (ADR 0069); off, nothing reads the calendar.
   createEvents, changeEvents and deleteEvents: what the assistant may do to the Events of the Local Calendars (ADR 0095). */
type CalendarSettings {
  enabled: Boolean?,
  days: Integer?,
  createEvents: Boolean?,
  changeEvents: Boolean?,
  deleteEvents: Boolean?
}

/* enabled: the switch of the Vault on the Features page (ADR 0069); off, no Vault is in use and the choice stays. */
type VaultSwitch {
  enabled: Boolean?
}

type MailAssistLimit {
  cap: Integer?,
  ttlDays: Integer?
}

/* enabled: the switch of Mail assist on the Features page (ADR 0069); off, nothing new is summarised, checked or
   drafted. summarizeOnOpen: the client asks for the summary and the verdict of a mail when the user opens it. The backend does
   not read it. */
type MailAssistSettings {
  enabled: Boolean?,
  summary: MailAssistLimit?,
  verdict: MailAssistLimit?,
  draft: MailAssistLimit?,
  wakeMinutes: Integer?,
  sweepEveryHours: Integer?,
  prefetch: Boolean?,
  prefetchEveryHours: Integer?,
  prefetchMaxMails: Integer?,
  summarizeOnOpen: Boolean?
}

/* enabled: the switch of the Mail Inbox Run on the Features page (ADR 0069, ADR 0074), off by default. maxMails: the most
   open mails its report holds; a run takes only as many as bring the report up to it. hours: the hours of the day, in
   place.zone, at which a run starts, as "8, 13": 1 to 24 different hours, 0 to 23. useNotes: the summary of a run reads
   the Notebook pages and Vault notes about its mails (ADR 0079), off by default. */
type MailInboxRunSettings {
  enabled: Boolean?,
  maxMails: Integer?,
  hours: String?,
  useNotes: Boolean?
}

/* mail is off by default: it sends a fixed inbox query to Gmail in the background. */
type RoundSources {
  vault: Boolean?,
  noteTasks: Boolean?,
  calendar: Boolean?,
  mail: Boolean?
}

/* Rounds (ADR 0040), off by default. enabled starts and stops every Scheduled Task (ADR 0080); developments is the
   switch of the built-in Latest developments alone, on by default. The quiet hours run from quietStart up to quietEnd,
   hours in place.zone. */
type RoundSettings {
  enabled: Boolean?,
  developments: Boolean?,
  intervalMinutes: Integer?,
  idleMinutes: Integer?,
  quietStart: Integer?,
  quietEnd: Integer?,
  lookbackHours: Integer?,
  maxRoundSeconds: Integer?,
  sources: RoundSources?
}

/* Attachments (ADR 0059). vision and video say whether the chat model takes images and videos; the model server does
   not tell. Sizes in MiB, at most 512. documentTokens: the most tokens of one document's text the model reads. */
type AttachmentSettings {
  vision: Boolean?,
  video: Boolean?,
  maxPerMessage: Integer?,
  maxFileMb: Integer?,
  maxVideoMb: Integer?,
  documentTokens: Integer?
}

/* Transcription on the laptop of voice notes and of the composer's microphone (ADR 0068, ADR 0061). model: a name of
   TranscriptionView.models. idleMinutes: the backend stops the Whisper server it started once it had nothing to
   transcribe for this long, so its memory is free. */
type TranscriptionSettings {
  enabled: Boolean?,
  model: String?,
  idleMinutes: Integer?
}

type ConnectorSwitch {
  enabled: Boolean?
}

type ConnectorSettings {
  gmail: ConnectorSwitch?,
  webSearch: ConnectorSwitch?
}

/* autoMode (ADR 0086): on, the model creates Projects and Tasks without an Approval, also in a turn that holds Connector
   content. Every other task write and every Outward Act still asks. */
type ApprovalSettings {
  autoMode: Boolean?
}

/* The chief of staff (ADR 0102), off by default. maxOpen: how many decisions it found are open at once. mail: it reads the
   newest inbox mails, with a fixed query. */
type ChiefOfStaffSettings {
  enabled: Boolean?,
  intervalMinutes: Integer?,
  maxOpen: Integer?,
  mail: Boolean?
}

type HarnessSettings {
  inference: InferenceSettings?,
  place: PlaceSettings?,
  onboarding: OnboardingSettings?,
  context: ContextSettings?,
  calendar: CalendarSettings?,
  vault: VaultSwitch?,
  mailAssist: MailAssistSettings?,
  mailInboxRun: MailInboxRunSettings?,
  rounds: RoundSettings?,
  attachments: AttachmentSettings?,
  transcription: TranscriptionSettings?,
  approvals: ApprovalSettings?,
  chiefOfStaff: ChiefOfStaffSettings?,
  connectors: ConnectorSettings?
}

/* A value of the configuration the client shows and cannot change, by its key in config.toml. */
type FixedSetting {
  key: String,
  value: String?
}

/* A secret the backend reads from the environment or the Keychain. set says only whether it is set: no value, and no
   part or length of one, is ever sent. source names where it comes from. */
type SecretStatus {
  name: String,
  source: String,
  set: Boolean
}

/* settings: what the user saved over defaults (config.toml and its PA_* overrides). overridden: the keys whose saved
   value differs from the default. atRestart: the keys that apply at the next start of the backend; every other key
   applies from the next reply. restartPending: the keys of atRestart whose saved value is not what runs now. Keys are
   as in config.toml, such as context.recall.max_distance. unreachable: why a running Connector's service does not
   answer now, one sentence each, such as SearXNG that is not running. */
type HarnessView {
  settings: HarnessSettings,
  defaults: HarnessSettings,
  overridden: String[],
  atRestart: String[],
  restartPending: String[],
  fixed: FixedSetting[],
  secrets: SecretStatus[],
  unreachable: String[]
}

endpoint GetHarness GET /harness -> {
  200 -> HarnessView
}

/* All or none. 400 with code invalid-setting: a value the backend refuses, and the description starts with its key in
   config.toml, then ": ". A value of the wrong JSON type is 400 with code invalid-fields and its path. A field the body
   names that HarnessSettings does not have is ignored. */
endpoint SaveHarness PUT HarnessSettings /harness -> {
  200 -> HarnessView
  400 -> Problem
}

/* Removes every saved value: the configuration applies again. */
endpoint ResetHarness DELETE /harness -> {
  200 -> HarnessView
}

/* A Whisper model the backend can install (ADR 0068). bytes: its size on disk. installed: on disk with that size. */
type SpeechModelView {
  name: String,
  label: String,
  bytes: Integer,
  note: String,
  installed: Boolean
}

enum SpeechInstallState {
  idle,
  program,
  model,
  failed
}

/* state: idle, program (installing whisper-server), model (downloading model: doneBytes of totalBytes) or failed
   (problem says where, for the user). */
type SpeechInstall {
  state: SpeechInstallState,
  model: String?,
  doneBytes: Integer?,
  totalBytes: Integer?,
  problem: String?
}

enum SpeechServerStatus {
  unconfigured,
  stopped,
  loading,
  running,
  elsewhere
}

/* enabled, model and idleMinutes are the Harness Settings of transcription; change them with PUT /harness.
   program: the path of the whisper-server found, absent when it is not installed. installer: how the install gets it
   here, such as Homebrew; absent when it cannot. server: unconfigured (transcription.base_url is empty), stopped,
   loading (the backend started it, serverModel is loading), running (the backend runs it with serverModel; it holds
   that model in memory) or elsewhere (another program runs one, such as make whisper; the backend never stops it). */
type TranscriptionView {
  enabled: Boolean,
  model: String,
  idleMinutes: Integer,
  program: String?,
  installer: String?,
  models: SpeechModelView[],
  server: SpeechServerStatus,
  serverModel: String?,
  install: SpeechInstall
}

endpoint GetTranscription GET /transcription -> {
  200 -> TranscriptionView
}

/* Starts the install in the background: whisper-server when it is not found, then the chosen model when it is not on
   disk, checked against its size and SHA-256. Poll GetTranscription for its progress. 409 install-running: one runs;
   409 transcription-unconfigured: transcription.base_url is empty or not on loopback. */
endpoint InstallTranscription POST /transcription/install -> {
  202 -> TranscriptionView
  409 -> Problem
}

/* Deletes a downloaded model, after it stops the server the backend runs with it. 404 unknown-model. */
endpoint RemoveSpeechModel DELETE /transcription/models/{name: String} -> {
  200 -> TranscriptionView
  404 -> Problem
}

/* One Event of a Calendar (ADR 0023, ADR 0077). start carries the offset of place.zone, so a client reads the date
   and time the event has there. An all-day event starts at midnight. end is exclusive and carries the same offset;
   it equals start for an event without length. calendarId names its Calendar. writable is false for an Event of a
   read-only Calendar, and for one with attendees in a Linked Calendar. attendees are read only. */
type CalendarEvent {
  id: String,
  calendarId: String,
  title: String,
  start: Instant,
  end: Instant,
  allDay: Boolean,
  location: String?,
  notes: String?,
  writable: Boolean,
  attendees: String[]?
}

/* The Events of every Calendar over the next calendar.days days, or over the days from up to, not including, to
   (YYYY-MM-DD in place.zone, at most 42 days apart), soonest first. configured is always true since ADR 0077: an installed pa-tui that is
   older than the backend still reads it. */
type Calendar {
  configured: Boolean,
  events: CalendarEvent[]
}

/* One Calendar (ADR 0077). extension is the id of the Extension that keeps a Linked Calendar, absent for a Local
   Calendar. colour is #rrggbb. assistantReads: whether the model and a Round read it. */
type CalendarInfo {
  id: String,
  name: String,
  colour: String?,
  assistantReads: Boolean,
  extension: String?,
  writable: Boolean
}

/* A new Local Calendar, or a change to one. For a Linked Calendar only colour and assistantReads change; its name
   comes from the Connector. */
type CalendarDraft {
  name: String,
  colour: String?,
  assistantReads: Boolean?
}

/* An Event to create or the new values of one. calendarId must name a writable Calendar. start and end are wall
   times in place.zone: YYYY-MM-DDTHH:MM, or YYYY-MM-DD for an all-day Event, end exclusive. */
type EventDraft {
  calendarId: String,
  title: String,
  start: String,
  end: String,
  allDay: Boolean,
  location: String?,
  notes: String?
}

/* One calendar of the ICS Extension: a name and its secret address, which no answer shows. */
type IcsCalendar {
  id: String,
  name: String
}

type IcsCalendarDraft {
  name: String,
  address: String
}

endpoint GetCalendar GET /calendar ?{from: String?, to: String?} -> {
  200 -> Calendar
  400 -> Problem
}

/* The Calendars: the Local ones first, then each Extension's, each by name. */
endpoint ListCalendars GET /calendars -> {
  200 -> CalendarInfo[]
}

/* A new Local Calendar. 400 with code invalid-fields: the name is blank or the colour is not #rrggbb. */
endpoint CreateCalendar POST CalendarDraft /calendars -> {
  200 -> CalendarInfo
  400 -> Problem
}

/* 409 with code linked-calendar: a new name for a Linked Calendar. */
endpoint EditCalendar PUT CalendarDraft /calendars/{id: String} -> {
  200 -> CalendarInfo
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Deletes a Local Calendar with its Events. 409 with code linked-calendar: a Linked Calendar is removed in its
   Extension's settings; 409 with code last-calendar: the last Local Calendar stays. */
endpoint DeleteCalendar DELETE /calendars/{id: String} -> {
  200 -> CalendarInfo
  404 -> Problem
  409 -> Problem
}

/* 400 with code invalid-fields: a blank title, a time that does not parse, or an end before the start. 409 with code
   read-only-calendar: the Calendar cannot be written. */
endpoint CreateEvent POST EventDraft /calendar/events -> {
  200 -> CalendarEvent
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Changes the Event, and moves it to another writable Calendar when calendarId differs. As CreateEvent. */
endpoint EditEvent PUT EventDraft /calendar/events/{id: String} -> {
  200 -> CalendarEvent
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* 409 with code read-only-calendar. */
endpoint DeleteEvent DELETE /calendar/events/{id: String} -> {
  200 -> CalendarEvent
  404 -> Problem
  409 -> Problem
}

/* The calendars of the ICS Extension (ADR 0077). Adding or removing one starts a Sync of the calendars. */
endpoint ListIcsCalendars GET /calendars/ics -> {
  200 -> IcsCalendar[]
}

/* 400 with code invalid-fields: a blank name, or an address that is not https. The description never names the
   address. */
endpoint AddIcsCalendar POST IcsCalendarDraft /calendars/ics -> {
  200 -> IcsCalendar
  400 -> Problem
}

/* Removes the calendar from the Extension; the next Sync removes its Linked Calendar and Events. */
endpoint RemoveIcsCalendar DELETE /calendars/ics/{id: String} -> {
  200 -> IcsCalendar
  404 -> Problem
}

/* A mail account the Mail tab can show: Gmail, or one at another IMAP server. id is the name of its Connector, and what
   the other mail endpoints take as account. name is "Gmail" or the short name the user gave the account. labels, archive
   and spam say what the account can do besides listing and reading. */
type MailAccount {
  id: String,
  name: String,
  address: String?,
  labels: Boolean,
  archive: Boolean,
  spam: Boolean
}

/* Gmail first. Empty without a mail account. */
endpoint ListMailAccounts GET /mail/accounts -> {
  200 -> MailAccount[]
}

/* The Mail tab (ADR 0034): the user's own Gmail, read through the Gmail Connector for the user. The model sees a mail only when the user asks for mail assist (ADR 0038) or attaches it to a Session with DiscussMail (ADR 0058). configured is false when the Connector is off; the lists are then empty. kind is system or user. */
type MailLabel {
  id: String,
  name: String,
  kind: String
}

type MailLabels {
  configured: Boolean,
  labels: MailLabel[]
}

/* date is the Date header as Gmail returned it. */
type MailSummary {
  id: String,
  from: String,
  subject: String,
  date: String,
  snippet: String
}

/* A page of 25. next asks for the page after it; absent on the last page. capped is true when the search has more than the 200 most recent mails, which the tab never reads. */
type MailList {
  configured: Boolean,
  messages: MailSummary[],
  next: String?,
  capped: Boolean
}

/* truncated is true when the Connector cut the body. inInbox is true when the mail has the INBOX label: Archive
   applies to it. archived is true when the mail is out of the inbox and in none of Trash, Spam and Drafts: Move
   to inbox applies to it only (ADR 0066). inSpam is true when the mail has the SPAM label: Not spam applies to it
   (ADR 0078). account is the id of the mail account the mail is in. In an account other than Gmail the flags say the
   folder of the mail: the inbox, the archive or Spam. A mail in another folder, such as Sent, has none of them. */
type MailMessage {
  id: String,
  account: String,
  from: String,
  to: String,
  subject: String,
  date: String,
  body: String,
  truncated: Boolean,
  inInbox: Boolean,
  archived: Boolean,
  inSpam: Boolean
}

endpoint ListMailLabels GET /mail/labels -> {
  200 -> MailLabels
  424 -> Problem
}

/* q is a Gmail search query, of which an account other than Gmail takes a part; absent lists the inbox. after is the next of the page before. account is the id of a mail
   account; absent reads Gmail. A failed read, or an account that is not there, answers 424; 424 mail-sign-in-refused,
   with a sentence for the user, when the server of the account refused its password. An account that does not take the
   search answers 400 mail-search-refused, with a sentence for the user. */
endpoint ListMail GET /mail ?{q: String?, after: String?, account: String?} -> {
  200 -> MailList
  400 -> Problem
  424 -> Problem
}

/* The mails with a saved draft (ADR 0038), newest draft first, 25 a page. snippet is the draft. A mail that is
   not returned is listed with an empty from and date and a subject that says so, "Gmail did not return this mail" for
   Gmail, so its draft can still be discarded. capped is always false. */
endpoint ListMailDrafts GET /mail/drafts ?{after: String?} -> {
  200 -> MailList
}

endpoint GetMail GET /mail/{id: String} -> {
  200 -> MailMessage
  404 -> Problem
  424 -> Problem
}

/* The Notebook pages a mail is about (ADR 0072), at most five: the page of the person who holds the sender's address
   first (reason SENDER), then the Thread pages whose Facts match the subject and the start of the body (reason TOPIC).
   A display name never matches. No chat-model call; the mail's text goes to the local embedding model only and nothing
   of it is stored. sender.address is absent when the From header holds none; relationId and name are absent when no
   Relation holds the address. */
enum RelatedReason {
  SENDER,
  TOPIC
}

type RelatedPage {
  title: String,
  kind: NotebookPageKind,
  reason: RelatedReason
}

/* unconfirmed: the From header has an address, but Gmail's DMARC check did not pass for it, so no person is matched
   and address is absent (ADR 0072). */
type MailSender {
  address: String?,
  relationId: String?,
  name: String?,
  unconfirmed: Boolean
}

type RelatedPages {
  pages: RelatedPage[],
  sender: MailSender
}

endpoint RelatedMailPages GET /mail/{id: String}/related-pages -> {
  200 -> RelatedPages
  404 -> Problem
  424 -> Problem
}

enum MailAuth {
  pass,
  fail,
  missing
}

/* Mail assist (ADR 0038): what the local model writes about one mail, stored with a cap and a TTL. The model's flags
   and reason are hints written about text an attacker may write; a client never shows false and false as safe. auth is
   what Gmail found when it checked the sender. authDomain is the domain DMARC checked, absent without a DMARC result. */
type MailVerdictView {
  spamOrPhishing: Boolean,
  assistantInstructions: Boolean,
  auth: MailAuth,
  authDomain: String?,
  reason: String
}

/* The user's saved draft reply. The sweeper deletes it after keptUntil. */
type MailDraft {
  body: String,
  keptUntil: Instant
}

/* An act proposed for a mail (ADR 0066), with its reason. A hint for the user: a proposal never changes Gmail. The model
   proposes one of the first four and INFORM; a Mail Inbox Run adds WAITING_FOR when the user wrote the last message of the
   thread (ADR 0076), and UNSUBSCRIBE when the mail's own List-Unsubscribe header has an https link (ADR 0082). */
enum MailProposalAct {
  ARCHIVE,
  REPLY,
  TASK,
  KEEP,
  WAITING_FOR,
  UNSUBSCRIBE,
  INFORM
}

/* title and due are the Task of the proposal, for TASK and WAITING_FOR only: a line of text made from the mail, and the
   day (YYYY-MM-DD) it is due. Both are absent when the model gave none. link is the https link of UNSUBSCRIBE, taken
   from the mail's header and never from the model; the client opens it in the browser, the assistant never requests it.
   draft is the reply a Mail Inbox Run wrote, for REPLY only (ADR 0083): text made from the mail, shown read-only; Apply
   saves it as the local draft. note and text are those of an INFORM proposal in a Mail Inbox Run Report (ADR 0081): the
   Vault note, relative to the Vault, and the text to add to it, from the stored summary of the mail. Both are absent
   anywhere else. */
type MailProposal {
  act: MailProposalAct,
  reason: String,
  title: String?,
  due: String?,
  link: String?,
  draft: String?,
  note: String?,
  text: String?
}

/* Why the last try at a summary or a verdict failed: MAILBOX, Gmail did not answer; MODEL, the model did not answer
   with a usable result; NO_ROOM, the mail is too long for the model. */
enum MailAssistFailureCause {
  MAILBOX,
  MODEL,
  NO_ROOM
}

/* The last failure of a summary or a verdict that is not stored. tries counts the model and no-room failures; after 3
   the assistant no longer tries the mail on its own, until the failure expires with the TTL of its kind. A mailbox
   failure is not counted. */
type MailAssistFailure {
  cause: MailAssistFailureCause,
  tries: Integer,
  failedAt: Instant
}

/* What is stored for the mail; each part is absent when there is none. The proposal is absent too unless a stored
   verdict that does not flag the mail is there (decision #31). summaryFailure and verdictFailure: the last failure of
   that part, absent when it is stored or did not fail. */
type MailAssist {
  summary: String?,
  verdict: MailVerdictView?,
  draft: MailDraft?,
  proposal: MailProposal?,
  summaryFailure: MailAssistFailure?,
  verdictFailure: MailAssistFailure?
}

type MailSummaryText {
  summary: String
}

/* current: the user's draft to rewrite, absent for a new reply. instruction: what the user asks for, such as "shorter".
   The model gets current as text to rewrite, never as an instruction. */
type DraftRevisionRequest {
  current: String?,
  instruction: String?
}

type DraftRevision {
  body: String
}

type MailDraftBody {
  body: String
}

/* The stored summary, verdict and draft. No mailbox call and no model call. */
endpoint GetMailAssist GET /mail/{id: String}/assist -> {
  200 -> MailAssist
}

/* The stored summary, or one the model writes now and that is stored. 404 mail-not-found. 424 mail-unavailable: the
   mailbox did not answer. 503 model-unavailable: the model did not answer with a usable result. 422 mail-too-long: the
   model window cannot hold the mail, so no call is made; asking again gives the same answer. 409 mail-assist-off: Mail
   assist is switched off and nothing is stored. */
endpoint SummarizeMail POST /mail/{id: String}/summary -> {
  200 -> MailSummaryText
  404 -> Problem
  409 -> Problem
  422 -> Problem
  424 -> Problem
  503 -> Problem
}

/* The stored verdict, or one the model gives now and that is stored. Errors as SummarizeMail. */
endpoint CheckMail POST /mail/{id: String}/verdict -> {
  200 -> MailVerdictView
  404 -> Problem
  409 -> Problem
  422 -> Problem
  424 -> Problem
  503 -> Problem
}

/* A reply the model writes now: a new one, or current rewritten as instruction asks. Nothing is stored. Errors as
   SummarizeMail. */
endpoint ReviseMailDraft POST DraftRevisionRequest /mail/{id: String}/draft/revision -> {
  200 -> DraftRevision
  400 -> Problem
  404 -> Problem
  409 -> Problem
  422 -> Problem
  424 -> Problem
  503 -> Problem
}

/* Saves the user's draft over the one stored. 409 drafts-full: the drafts are at their cap; nothing is saved and none
   is deleted to make room. 404 mail-not-found. 424 mail-unavailable. */
endpoint SaveMailDraft PUT MailDraftBody /mail/{id: String}/draft -> {
  200 -> MailDraft
  400 -> Problem
  404 -> Problem
  409 -> Problem
  424 -> Problem
}

/* Deletes the draft, if there is one. */
endpoint DeleteMailDraft DELETE /mail/{id: String}/draft -> {
  204 -> Unit
}

/* The stored proposal, or one the model makes now, outside any Session, and that is stored. A mail without a stored
   verdict is checked first, also when a proposal is stored. Errors as SummarizeMail, 409 mail-assist-off, and 409 mail-flagged when the verdict flags the mail
   for spam or phishing or for assistant instructions: no proposal is made. */
endpoint ProposeMailAct POST /mail/{id: String}/proposal -> {
  200 -> MailProposal
  404 -> Problem
  409 -> Problem
  422 -> Problem
  424 -> Problem
  503 -> Problem
}

/* Archive and Move to inbox on one mail are button acts (ADR 0066): Outward Acts the user starts in the Mail tab.
   The first request has no choice. It answers DONE when an ALWAYS the user gave to this button covers the act, else
   APPROVAL_NEEDED with the exact request and the choices offered: ONCE, ALWAYS and DENY for a mail whose stored verdict
   flags nothing, ONCE and DENY for a flagged mail, a mail whose sender check failed (FLAGGED) or a mail without a
   verdict (UNCHECKED), and alwaysWithheld says which. The second
   request carries the user's choice; the backend decides again what it offers and refuses any other choice. Nothing is
   stored while the user decides. A request that is sent writes a Disclosure without a Session first. STAYS answers only
   the undo of Inform (ADR 0081): the text cannot be removed, so the backend dropped its record and sent nothing; the
   arguments name the note it stays in. */
enum MailActStatus {
  DONE,
  APPROVAL_NEEDED,
  DENIED,
  STAYS
}

/* NEVER: Report spam and Not spam never offer ALWAYS, whatever the verdict says (ADR 0078). */
enum AlwaysWithheld {
  FLAGGED,
  UNCHECKED,
  NEVER
}

type MailActAnswer {
  choice: ApprovalChoice?
}

type MailActOutcome {
  status: MailActStatus,
  connector: String,
  tool: String,
  arguments: String,
  offered: ApprovalChoice[],
  alwaysWithheld: AlwaysWithheld?
}

/* Removes the INBOX label of the mail. In an account other than Gmail, this and the three acts below move the mail to the
   archive, the inbox or Spam. 400 approval-choice-not-offered. 409 mail-act-refused: the Connector or the mail server
   refused the call after its Disclosure, for example because the server has no folder for it; nothing was changed. 424
   mail-unavailable: the mail account is not there or does not offer the act, or the id is not a mail id; nothing was
   sent. 424 mail-sign-in-refused: the mail server no longer takes the password of this account; nothing was changed. 424
   mail-act-failed: the call failed after its Disclosure, so the change may have been made. */
endpoint ArchiveMail POST MailActAnswer /mail/{id: String}/archive -> {
  200 -> MailActOutcome
  400 -> Problem
  409 -> Problem
  424 -> Problem
}

/* Adds the INBOX label of an archived mail: Undo after Archive, and Move to inbox. Errors as ArchiveMail. The Connector
   refuses a mail in Trash, Spam or Drafts before any change, which answers 409 mail-act-refused. */
endpoint UnarchiveMail POST MailActAnswer /mail/{id: String}/unarchive -> {
  200 -> MailActOutcome
  400 -> Problem
  409 -> Problem
  424 -> Problem
}

/* Moves the mail to Spam in Gmail: adds SPAM and removes INBOX (ADR 0078). Only ONCE and DENY are offered, for every
   mail; ALWAYS answers 400 approval-choice-not-offered. Gmail deletes mail in Spam after 30 days. Errors as ArchiveMail. */
endpoint ReportSpam POST MailActAnswer /mail/{id: String}/spam -> {
  200 -> MailActOutcome
  400 -> Problem
  409 -> Problem
  424 -> Problem
}

/* Moves a mail in Spam back to the inbox: Undo after Report spam, and Not spam. Errors as ArchiveMail. The Connector
   refuses a mail without the SPAM label before any change, which answers 409 mail-act-refused. The backend reads the
   mail first: for a mail that is not in Spam it asks nothing, writes no Disclosure and answers 409 mail-not-in-spam. */
endpoint UnreportSpam POST MailActAnswer /mail/{id: String}/unspam -> {
  200 -> MailActOutcome
  400 -> Problem
  409 -> Problem
  424 -> Problem
}

/* The Mail Inbox Run (ADR 0074): a pass over a batch of inbox mail that proposes and changes nothing. It ends in a report: one
   short summary of the batch, and for each mail its Proposals: Waiting-for, Task, Archive, or Keep when nothing else fits.
   proposals is empty for a row without a Proposal; applied lists the Tasks Apply made for the row and Undo all has not
   removed. The report holds the rows of the latest
   run and the open rows of earlier runs, oldest first. A mail that left the inbox elsewhere is not listed; one archived
   from the report stays, closed as ARCHIVED, with Undo. Sender, subject and date are read from Gmail when the report is
   shown; found is false, and they are empty, when Gmail did not return the mail. */
enum MailRunOutcome {
  DONE,
  STOPPED,
  REFUSED,
  MAILBOX_ERROR,
  FAILED
}

/* PROPOSED: proposal is set (for spam or phishing it is ARCHIVE with an empty reason). INSTRUCTING: the check flagged the
   mail as instructing the assistant, so it has no Proposal and the client says the assistant does not process it.
   NO_VERDICT: the check failed, so it has no Proposal; failure says why when it is stored. NO_PROPOSAL: the check is
   clean and the Proposal could not be made. */
enum MailRunRowState {
  PROPOSED,
  INSTRUCTING,
  NO_VERDICT,
  NO_PROPOSAL
}

/* What the user did with the row: ARCHIVED after the Archive act, SPAM after Report spam (ADR 0078), KEPT and SKIPPED
   after Keep and Skip, APPLIED after Apply made the Tasks and the mail stayed in the inbox. */
enum MailRunRowClosed {
  ARCHIVED,
  KEPT,
  SKIPPED,
  APPLIED,
  SPAM,
  GONE
}

type MailRunRow {
  mailId: String,
  runId: Integer,
  from: String,
  subject: String,
  date: String,
  found: Boolean,
  state: MailRunRowState,
  proposals: MailProposal[],
  applied: MailProposalAct[],
  spam: Boolean,
  failure: MailAssistFailureCause?,
  closed: MailRunRowClosed?,
  informNote: String?
}

/* id, startedAt and outcome are those of the latest run. endedAt and outcome are absent while it runs, and for a run the
   backend lost. summary is absent when the run stopped before it. olderNotRead is true when the inbox holds more mails than
   the 200 the listing reaches. open counts the rows no act, Keep or Skip closed. running is true while a run goes; the
   rows then are those of the report so far, and the first run has id 0 until it took a mail. */
type MailRunReport {
  id: Integer,
  startedAt: Instant,
  endedAt: Instant?,
  outcome: MailRunOutcome?,
  summary: String?,
  olderNotRead: Boolean,
  open: Integer,
  running: Boolean,
  rows: MailRunRow[]
}

enum MailRunClose {
  KEPT,
  SKIPPED
}

type MailRunCloseRequest {
  closed: MailRunClose
}

/* Starts a run in the background and answers 202 with the report as it is, with running set; the client reads
   GetMailRun until running is false. A run with no mail to take answers the report as it is, not running. 404
   mail-run-not-found: no run left a report. 409 mail-run-running, mail-run-off, mail-run-turn (a reply is running) or
   mail-run-memory: nothing is queued. 424 mail-unavailable. */
endpoint RunMailInbox POST /mail/runs -> {
  202 -> MailRunReport
  404 -> Problem
  409 -> Problem
  424 -> Problem
}

/* The report of the latest run. 404 mail-run-not-found before the first run. */
endpoint GetMailRun GET /mail/runs/latest -> {
  200 -> MailRunReport
  404 -> Problem
}

/* Marks the row of the mail as kept or skipped and answers the report. Sends nothing to Gmail. 404 mail-run-not-found:
   the mail is in no run. */
endpoint CloseMailRunRow POST MailRunCloseRequest /mail/runs/mails/{id: String}/close -> {
  200 -> MailRunReport
  400 -> Problem
  404 -> Problem
}

/* The Task of a Proposal the user ticked, with the title and due day after any change. act is TASK or WAITING_FOR; REPLY
   asks for the draft the run wrote (ADR 0083): the client sends a fixed title, which is not read, and no due; the text comes from the stored Proposal. */
type MailRunApplyTask {
  act: MailProposalAct,
  title: String,
  due: String?
}

type MailRunApplyRequest {
  tasks: MailRunApplyTask[]
}

/* Makes one local Task for each of tasks, in no Project, with the link to the mail (#/mail/<id>) as its description, and
   closes the row as APPLIED unless the mail was archived. It asks no Approval: a Task stays on this machine. Archive is
   not part of it: the client sends ArchiveMail after it, which asks its own Approval. Answers the report. 400
   invalid-fields (no Task, a blank title, an act that makes no Task, or a due that is not a day): nothing was made.
   404 mail-run-not-found. 409 mail-run-apply-refused: the row has no Proposal, was closed by Keep or Skip, or was applied
   already (Undo all first). 500 mail-run-apply-failed: a Task could not be made; the ones made before it are removed
   again and the row stays open. 409 mail-run-drafts-full: a REPLY was asked and the drafts are at their cap; the whole set is
   refused, nothing was made or deleted, and the row stays open. */
endpoint ApplyMailRunRow POST MailRunApplyRequest /mail/runs/mails/{id: String}/apply -> {
  200 -> MailRunReport
  400 -> Problem
  404 -> Problem
  409 -> Problem
  500 -> Problem
}

/* Removes every Task Apply made for the mail, also one the user changed since, and opens an APPLIED row again. A row
   closed as ARCHIVED stays so: the client sends UnarchiveMail first. Answers the report. 404 mail-run-not-found. 500
   mail-run-undo-failed: a Task could not be removed; the others stay recorded. 409 mail-run-undo-archived: a Task is in
   an archived Project; the user brings the Project back first, and the others stay recorded. 409 mail-run-undo-linked:
   a Task is also at a Connector (or its create waits to be sent); it is left as it is, the others are removed, the row
   stays applied, and the user deletes the Task in Tasks first. */
endpoint UndoMailRunRow POST /mail/runs/mails/{id: String}/undo -> {
  200 -> MailRunReport
  404 -> Problem
  409 -> Problem
  500 -> Problem
}

/* The note and the text of an Inform the user ticked, after any change, and the user's answer once asked. Like the button acts
   of ArchiveMail, the first request has no choice and answers APPROVAL_NEEDED with the exact request: connector vault, tool
   write (the note is new) or edit (the text is added at its end), and in arguments the note and the text. Only ONCE and DENY
   are offered. The second request carries the choice. */
type MailRunInformRequest {
  note: String,
  text: String,
  choice: ApprovalChoice?
}

/* Adds text to a Vault note, or makes the note (ADR 0081), after an Approval; the Vault's own change shows the same text.
   Records it so that UndoInformMailRunRow can take it out, and closes an open row as APPLIED. 404 mail-run-not-found. 409
   mail-inform-refused: the row is closed by Keep, Skip or Archive, has an Inform already or no Proposal, the mail is flagged,
   unchecked or failed its sender check, or the note is too long to change. 424 mail-unavailable: no Vault is in use, or
   a folder of it cannot be read. 400
   invalid-fields (the note or the text) and approval-choice-not-offered. 409 mail-act-refused: the Vault refused, such as
   when the note changed since it was read; nothing was changed. 424 mail-act-failed. */
endpoint InformMailRunRow POST MailRunInformRequest /mail/runs/mails/{id: String}/inform -> {
  200 -> MailActOutcome
  400 -> Problem
  404 -> Problem
  409 -> Problem
  424 -> Problem
}

/* Takes the text Inform wrote out of the note, after an Approval: a note Inform made and nobody changed moves to .trash,
   else the text is removed from the note. Tool trash or edit. A row Apply closed stays APPLIED while its Tasks remain.
   200 with status STAYS: the text cannot be removed (the user changed it, it is not in the note once, or the note is
   too long to change); nothing was sent and the Inform record is dropped. 404 mail-run-not-found: no Inform recorded
   for the mail. 424 mail-unavailable: no Vault is in use, or a folder of it cannot be read; the record stays, and the client undoes the Tasks and the Archive anyway. STAYS also answers a note that is no longer there. Errors as
   InformMailRunRow. */
endpoint UndoInformMailRunRow POST MailActAnswer /mail/runs/mails/{id: String}/inform/undo -> {
  200 -> MailActOutcome
  400 -> Problem
  404 -> Problem
  409 -> Problem
  424 -> Problem
}

/* Opens a new Session with the mail, and the saved draft if there is one, attached to its opening Message for the model to read (ADR 0058). No model call; the reply comes when the user writes. Like any Session, it is left out of ListSessions until the user writes in it. 404 mail-not-found. 424 mail-unavailable. */
endpoint DiscussMail POST /mail/{id: String}/discuss -> {
  200 -> Session
  404 -> Problem
  424 -> Problem
}

/* The user's Vault (ADR 0037): their own folder of notes, such as an Obsidian vault, which the assistant reads and writes new notes in, only inside writableFolder. path is the folder as given, absent when the Vault is off. source: SAVED when the user chose it here, CONFIGURATION when config.toml or PA_VAULT_PATH names it, NONE otherwise. available is true when the folder exists now. */
enum VaultSource {
  SAVED,
  CONFIGURATION,
  NONE
}

type VaultSetting {
  path: String?,
  writableFolder: String,
  source: VaultSource,
  available: Boolean
}

/* A blank path turns the Vault off, also when the configuration names one. writableFolder is relative to the Vault; absent means Assistant. */
type VaultChoice {
  path: String,
  writableFolder: String?
}

endpoint GetVault GET /vault -> {
  200 -> VaultSetting
}

/* 400 with code vault-not-a-folder when path is not an existing folder, vault-writable-folder when writableFolder is not a folder inside the Vault. */
endpoint ChooseVault PUT VaultChoice /vault -> {
  200 -> VaultSetting
  400 -> Problem
}

/* Forgets the Vault chosen here, so the configured one is used again. */
endpoint ForgetVault DELETE /vault -> {
  200 -> VaultSetting
}

/* A project at the Connector. chosen: the Sync keeps its tasks as Linked Tasks. */
type SyncProject {
  projectId: String,
  name: String,
  chosen: Boolean
}

/* A task Extension and its Sync (ADR 0047). id is the Connector's name as a link stores it (the linked of a Project, Task
   or Subtask) and what the paths below take; name is what the client shows the user. tokenSet: a token is stored for the
   Extension (ADR 0051), with the account it is for when needsAccount; the token is never in a view. False: connect is refused.
   needsAccount: the token needs an account beside it, which the user enters on the Features page.
   connected: the user confirmed what the Extension reads and changes. changesApproved: that answer covers the current text; false for an answer given to an earlier text, and then nothing is sent, completions, new tasks
   and deletes included, until the user confirms again with ConnectSync. keepAll: every project is kept,
   also one created later. keptIds: the ids of the kept projects when keepAll is false, also those the Connector no
   longer lists. running: a Sync is requested or under way. problem: why the last Sync read nothing, one sentence.
   deletesWaiting: Tasks the Connector named as deleted that the next Sync deletes. shared: the items belong to a team, and
   a delete here is not carried out at the Connector. */
type SyncView {
  id: String,
  name: String,
  shared: Boolean,
  tokenSet: Boolean,
  needsAccount: Boolean,
  connected: Boolean,
  changesApproved: Boolean,
  syncedAt: Instant?,
  problem: String?,
  deletesWaiting: Integer,
  intervalMinutes: Integer,
  keepAll: Boolean,
  keptIds: String[],
  running: Boolean,
  projects: SyncProject[]
}

/* 1 to 1440 minutes between Syncs; the backend enforces both bounds. */
type SyncInterval = Integer(1, 1440)

enum UnkeptTasks {
  keep,
  remove
}

/* keepAll true keeps every project and ignores projectIds. keepAll false with no projectIds, or with them left out,
   keeps none. intervalMinutes is 1 to 1440. unkept answers what happens to the Tasks of a project that has a local
   Project and is no longer kept: keep leaves them as Tasks that are not linked, remove deletes them with the local
   Project. The Connector keeps everything either way. Absent when no such project is dropped. */
type SyncSettings {
  keepAll: Boolean,
  projectIds: String[]?,
  intervalMinutes: SyncInterval,
  unkept: UnkeptTasks?
}

/* Every task Extension the backend has, also one with no token, each with its own Sync. An Extension the backend no
   longer has but that stored Projects, Tasks, changes or an answer still name is listed after them: its id is its
   name, it reads and sends nothing, and it can be disconnected and its projects stopped being kept.
   The paths below name one by its id; an id no Extension has and nothing stored names is 404. */
endpoint GetSyncs GET /sync -> {
  200 -> SyncView[]
}

/* The user's answer to what the Extension reads and changes: the standing Approval for the Sync, and for what the
   dialog says now. Also the answer to the prompt that asks again after a text changed. Requests a Sync.
   409 with code no-token: the backend has no token for the Connector. */
endpoint ConnectSync POST /sync/{extension: String}/connect -> {
  200 -> SyncView
  404 -> Problem
  409 -> Problem
}

/* Removes that answer. No Sync runs after it. The kept projects, the interval and the Linked Tasks stay. */
endpoint DisconnectSync POST /sync/{extension: String}/disconnect -> {
  200 -> SyncView
  404 -> Problem
}

/* Saves the settings and requests a Sync. 400 with code invalid-fields. 409 with code not-connected, or choice-needed when a
   project with a local Project is dropped and unkept is absent: nothing is saved. */
endpoint SaveSyncSettings PUT SyncSettings /sync/{extension: String}/settings -> {
  200 -> SyncView
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* The token the user enters for an Extension (ADR 0051). It is stored in the Extension's own storage and shown nowhere. */
type SyncToken {
  token: String
}

/* Stores the token for the Extension, trimmed, in place of one stored before. 400 with code invalid-fields when it is
   blank, or when needsAccount and no account is stored. 409 with code connected while the Extension is
   connected: a different token can be a different account, and the links would then point at the wrong tasks. Disconnect first. */
endpoint SetSyncToken PUT SyncToken /sync/{extension: String}/token -> {
  200 -> SyncView
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Removes the Extension's token, also for an Extension the backend no longer has. 409 with code connected, as above.
   Disconnecting keeps the token. Erase Everything keeps it. */
endpoint RemoveSyncToken DELETE /sync/{extension: String}/token -> {
  200 -> SyncView
  404 -> Problem
  409 -> Problem
}

/* Requests a Sync now and answers at once: running tells whether it is under way, syncedAt when one last finished. */
endpoint RunSync POST /sync/{extension: String}/run -> {
  200 -> SyncView
  404 -> Problem
}

/* Features (ADR 0069): the optional parts of the assistant the user installs, sets up and switches on, on the Features
   page. The build ships them; nothing is fetched to list them. A Feature describes its settings as typed fields and
   what can be done with it as actions, so the client shows each one without knowing it. The routes of /sync,
   /transcription and /harness stay, over the same services. */
enum FeatureGroup {
  CONNECTORS,
  VOICE,
  LOCAL
}

/* NOT_INSTALLED: its runtime pieces are not on this machine. INSTALLING: an install runs. NOT_SET_UP: a value or a
   secret it needs is missing. READY: it can be switched on. */
enum FeatureStage {
  NOT_INSTALLED,
  INSTALLING,
  NOT_SET_UP,
  READY
}

enum FeatureFieldKind {
  SWITCH,
  NUMBER,
  CHOICE,
  MULTI,
  TEXT,
  LONG_TEXT,
  PATH,
  SECRET,
  PASSWORD,
  FIXED,
  PROSE,
  LINK
}

/* SETTINGS: offered with the settings. REMOVE: offered under Remove, on the Privacy tab. */
enum FeatureActionPlace {
  SETTINGS,
  REMOVE
}

/* What a Feature reaches, in words: kind is a short heading such as Reads or Changes. */
type FeatureReach {
  kind: String,
  text: String
}

/* A screenshot the build carries, read with GetFeatureMedia by its name. */
type FeatureMedia {
  name: String,
  caption: String
}

type FeatureFieldOption {
  value: String,
  label: String,
  meta: String?,
  note: String?
}

/* Shown only while the field under key, in the same section, holds one of values. */
type FeatureFieldCondition {
  key: String,
  values: String[]
}

enum FeatureSecretSource {
  STORED,
  ENVIRONMENT
}

/* One setting. value: of every kind but MULTI, which has values ("true" or "false" for a SWITCH). min, max and unit:
   of a NUMBER. secretSource: of a SECRET that is set; absent when none is set. A secret's value is never sent. PASSWORD: a secret that SaveFeatureSettings takes with the other fields; its value is never sent either.
   locked: why it cannot be changed now. FIXED, PROSE and LINK are shown, not changed; the value of a LINK is
   the https address it opens. section: the heading of
   the part of the settings it is in, saved on its own; absent for the one part without a heading. */
type FeatureField {
  key: String,
  label: String,
  kind: FeatureFieldKind,
  value: String?,
  values: String[],
  options: FeatureFieldOption[],
  min: Integer?,
  max: Integer?,
  unit: String?,
  secretSource: FeatureSecretSource?,
  note: String?,
  locked: String?,
  section: String?,
  shownWhen: FeatureFieldCondition?
}

/* argument: sent back with the action, such as the name of a model. primary: the next step the Feature needs, which
   the client also offers in its header. confirm: the question the client asks before it runs it. section: as a
   field's. */
type FeatureAction {
  id: String,
  argument: String?,
  label: String,
  note: String?,
  place: FeatureActionPlace,
  primary: Boolean,
  enabled: Boolean,
  confirm: String?,
  section: String?
}

/* icon: the name of its icon for GetFeatureMedia. requires: the ids of the Features it needs on. waitingFor: the names
   of those that are off now; while any is, it does nothing, whatever on says. crosses: something it does leaves the
   Custody Boundary, and switching it on needs the user's confirmation of reach. confirmed: the user confirmed reach as
   it is now. appliesAtRestart: its switch applies when the backend starts again; waitsForRestart: a change of it waits
   for that. busy: its state changes on its own, such as during an install: read it again soon. statusAt: the time
   status speaks of. */
type FeatureView {
  id: String,
  name: String,
  summary: String,
  group: FeatureGroup,
  overview: String,
  icon: String?,
  screenshots: FeatureMedia[],
  surfaces: String[],
  requires: String[],
  waitingFor: String[],
  reach: FeatureReach[],
  crosses: Boolean,
  appliesAtRestart: Boolean,
  stage: FeatureStage,
  on: Boolean,
  confirmed: Boolean,
  waitsForRestart: Boolean,
  busy: Boolean,
  status: String?,
  statusAt: Instant?,
  problem: String?,
  fields: FeatureField[],
  actions: FeatureAction[]
}

/* What the user must decide before a save goes on. The client saves the same values again with the answer as the value
   under key. */
type FeatureQuestion {
  key: String,
  text: String,
  options: FeatureFieldOption[]
}

/* A Problem that may carry a question: code question when it does. */
type FeatureProblem {
  code: String,
  description: String?,
  question: FeatureQuestion?
}

/* confirmed: the user confirmed the reach the client showed. Absent reads as false. */
type FeatureSwitch {
  on: Boolean,
  confirmed: Boolean?
}

/* value for every kind but MULTI, values for MULTI. An absent values reads as empty. */
type FeatureFieldInput {
  key: String,
  value: String?,
  values: String[]?
}

type FeatureSettings {
  values: FeatureFieldInput[]
}

type FeatureSecret {
  value: String
}

type FeatureActionRequest {
  argument: String?
}

/* Every Feature of the build, in the order it lists them. */
endpoint GetFeatures GET /features -> {
  200 -> FeatureView[]
}

/* 404 feature-not-found. */
endpoint GetFeature GET /features/{id: String} -> {
  200 -> FeatureView
  404 -> Problem
}

/* Switches a Feature on or off. Switching on is refused with 409: not-ready (not installed or set up), requires (the
   description names the Features that are off), confirm-needed (it crosses the Custody Boundary and confirmed is
   false), or a code of the Feature's own. Switching on what is on records the confirmation again. */
endpoint SwitchFeature POST FeatureSwitch /features/{id: String}/switch -> {
  200 -> FeatureView
  400 -> Problem
  404 -> Problem
  409 -> FeatureProblem
}

/* All or none. 400 invalid-fields: the description starts with the key that refused it, then ": ". 409 question: the
   user must answer the question first; nothing was saved. */
endpoint SaveFeatureSettings PUT FeatureSettings /features/{id: String}/settings -> {
  200 -> FeatureView
  400 -> Problem
  404 -> Problem
  409 -> FeatureProblem
}

/* Stores a secret of the Feature. It is never sent back. 400 invalid-fields when blank; 409 when the Feature refuses it
   now, such as while it is on. */
endpoint SetFeatureSecret PUT FeatureSecret /features/{id: String}/secrets/{key: String} -> {
  200 -> FeatureView
  400 -> Problem
  404 -> Problem
  409 -> FeatureProblem
}

endpoint RemoveFeatureSecret DELETE /features/{id: String}/secrets/{key: String} -> {
  200 -> FeatureView
  400 -> Problem
  404 -> Problem
  409 -> FeatureProblem
}

/* Runs one of the Feature's actions, such as its install; one that takes long runs in the background and the view says
   busy. 404 unknown-action. */
endpoint RunFeatureAction POST FeatureActionRequest /features/{id: String}/actions/{action: String} -> {
  200 -> FeatureView
  400 -> Problem
  404 -> Problem
  409 -> FeatureProblem
}

/* The icon or a screenshot of a Feature, with its type. */
endpoint GetFeatureMedia GET /features/{id: String}/media/{name: String} -> {
  200 -> Bytes # {`Content-Type`: String}
  404 -> Problem
}

/* Rounds (ADR 0040): a background pass, while the user is idle, over the changed Vault notes, their open note tasks, the
   calendar of the next 24 hours and, when switched on, the newest inbox mails. It writes the Latest developments, a
   short brief the next turn reads next to today's focus. It never acts. 
   BRIEFED: the Round wrote new Latest developments. NOTHING: the model wrote an empty brief. YIELDED: a turn started
   and the Round stored nothing; it does not count for the interval. UNCHANGED: the Round read what the current brief
   was written from, or nothing at all, so no model call was made. */
enum RoundOutcome {
  BRIEFED,
  NOTHING,
  UNCHANGED,
  YIELDED,
  EXPIRED,
  FAILED
}

type Round {
  id: String,
  startedAt: Instant,
  endedAt: Instant,
  outcome: RoundOutcome,
  notes: Integer,
  tasks: Integer,
  events: Integer,
  mails: Integer,
  model: String?
}

/* The newest Latest developments. current is false once they are from an earlier day or a day old: a turn then
   leaves them out. fromMail is true when they were written from mail. */
type RoundBrief {
  writtenAt: Instant,
  text: String,
  fromMail: Boolean,
  current: Boolean
}

/* nextDueAt is absent while Rounds are off. quiet is true in the quiet hours. */
type RoundStatus {
  enabled: Boolean,
  last: Round?,
  nextDueAt: Instant?,
  quiet: Boolean,
  brief: RoundBrief?
}

/* skipped says why no Round ran: turn, memory, no-source or running. */
type RoundRunResult {
  ran: Boolean,
  round: Round?,
  skipped: String?
}

endpoint GetRounds GET /rounds -> {
  200 -> RoundStatus
}

/* Runs a Round now, also while Rounds are off or in the quiet hours. It gives way to a turn. */
endpoint RunRound POST /rounds/run -> {
  200 -> RoundRunResult
}

/* Matters (ADR 0102): what is stuck on a decision of the user. The client calls them decisions. */
enum MatterSourceKind {
  TASK,
  NOTE,
  EVENT,
  MAIL,
  SOURCE
}

/* target is what to open: the id of a Task or a mail, the path of a note, or an address in the client for a SOURCE, a part
   of the assistant that waits for the answer. */
type MatterSource {
  kind: MatterSourceKind,
  label: String,
  target: String?
}

/* What the program does when the user picks the option. NONE: it records the answer. WRITE_MESSAGE: it keeps the message
   of the answer, as a draft reply when the Matter is about one mail, else in a Task. PLAN_EVENT: it puts an Event with
   the label as its title in a Local Calendar. Neither sends anything. */
enum MatterAct {
  NONE,
  CREATE_TASK,
  COMPLETE_TASK,
  POSTPONE_TASK,
  WRITE_MESSAGE,
  PLAN_EVENT
}

/* days: how many days after today POSTPONE_TASK moves the due day to; 0 for any other act. */
type MatterOption {
  label: String,
  consequence: String,
  act: MatterAct,
  days: Integer
}

enum MatterState {
  OPEN,
  ANSWERED,
  DISMISSED,
  SETTLED
}

/* waitingFor: who has to act, absent when it is the user. recommended: the position of an option. due: a day,
   YYYY-MM-DD. answerOption, answerText, answerMessage and outcome are there once it is closed, as far as they apply. */
type Matter {
  id: String,
  title: String,
  context: String,
  sources: MatterSource[],
  waitingFor: String?,
  options: MatterOption[],
  recommended: Integer?,
  reason: String,
  due: String?,
  state: MatterState,
  openedAt: Instant,
  closedAt: Instant?,
  answerOption: Integer?,
  answerText: String?,
  answerMessage: String?,
  outcome: String?
}

/* outcome: raised, nothing, unchanged, full, yielded, expired, failed or unusable. */
type MatterSweep {
  at: Instant,
  outcome: String,
  read: Integer,
  raised: Integer
}

/* on: the switch of the Feature. The open Matters come first, the most pressing first, then the closed ones, the last
   closed first. */
type MatterList {
  on: Boolean,
  matters: Matter[],
  last: MatterSweep?
}

/* A start and an end as in EventInput: a day, YYYY-MM-DD, with the end exclusive, or a wall time, YYYY-MM-DDTHH:MM. */
type MatterEvent {
  start: String,
  end: String,
  allDay: Boolean
}

/* option is a position in the options. It or a text is needed. message: what a WRITE_MESSAGE keeps. event: when the Event
   of a PLAN_EVENT is. */
type MatterAnswer {
  option: Integer?,
  text: String?,
  message: String?,
  event: MatterEvent?
}

/* text: what the user adds to the choice. */
type MatterMessageRequest {
  option: Integer,
  text: String?
}

type MatterMessage {
  text: String
}

/* skipped says why no sweep ran: turn, memory or running. */
type MatterSweepResult {
  ran: Boolean,
  sweep: MatterSweep?,
  skipped: String?
}

endpoint ListMatters GET /matters -> {
  200 -> MatterList
}

/* 400 invalid-fields: no option and no text, no such option, a text over 2000 characters, a message over 10000, or no
   message or event for an option that needs it. 409 matter-closed: it is not
   open any more. 409 matter-refused: the act could not be done; description says why, and it stays open. */
endpoint AnswerMatter POST MatterAnswer /matters/{id: String}/answer -> {
  200 -> Matter
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* The model writes the message of a WRITE_MESSAGE option, for the user to read and change. Nothing is stored. 409
   matter-refused: description says why there is none. */
endpoint WriteMatterMessage POST MatterMessageRequest /matters/{id: String}/message -> {
  200 -> MatterMessage
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* It needs no decision. */
endpoint DismissMatter POST /matters/{id: String}/dismiss -> {
  200 -> Matter
  404 -> Problem
  409 -> Problem
}

/* Puts a DISMISSED one back. */
endpoint ReopenMatter POST /matters/{id: String}/reopen -> {
  200 -> Matter
  404 -> Problem
  409 -> Problem
}

/* Looks for Matters now, also while the Feature is off or in the quiet hours. It gives way to a turn. */
endpoint SweepMatters POST /matters/sweep -> {
  200 -> MatterSweepResult
}

/* Streaming (docs/spec/streaming.md). SNAPSHOT: the reply so far, sent when a client connects mid-reply. DELTA: the next
   piece of the reply, to append. DONE: the stored reply, whole, which GetSession returns from now on. FAILED: the reply
   failed before it was stored, and what was streamed of it is void; a client that connects later gets it too, for the
   Messages no reply is queued or running for. answers names the user messages the reply answers.
   APPROVAL_NEEDED: the model asked for a call that leaves the machine and the turn ended without a reply (ADR 0020);
   what was streamed of the turn is void, and approval holds the request to show in full. The user answers it with
   AnswerApproval; the reply then streams as usual. With FAILED, failure says why and shortfall what did not fit. */
enum ReplyEventKind {
  SNAPSHOT,
  DELTA,
  DONE,
  FAILED,
  APPROVAL_NEEDED
}

/* Approvals (ADR 0020). A Connector tool is either a Lookup or an Outward Act. The choices a tool offers are declared in
   code; DENY is always offered. */
type ApprovalId = String

enum ApprovalChoice {
  ONCE,
  SESSION,
  ALWAYS,
  DENY
}

enum ToolKind {
  LOOKUP,
  OUTWARD_ACT
}

enum ApprovalStatus {
  PENDING,
  ALLOWED,
  DENIED,
  WITHDRAWN
}

/* What the user is asked to approve. arguments is the exact JSON the Connector receives, keys sorted, to be shown in
   full, never shortened. The backend binds the Approval to the Session, connector, tool and a hash of these arguments;
   it never reads this copy back as authority. diff is what the call changes, computed by the backend for display only,
   such as the lines of a Vault note before (-) and after (+) an edit and the note a pair moves to .trash (ADR 0064).
   group is the approvalId of the first request the turn stored with this one: the task writes the model asks for in
   one turn wait together, the client shows them as one card, and the turn goes on once each is answered (ADR 0070).
   A request alone is its own group. */
type ApprovalRequest {
  approvalId: ApprovalId,
  group: ApprovalId,
  sessionId: SessionId,
  connector: String,
  tool: String,
  kind: ToolKind,
  arguments: String,
  diff: String?,
  offered: ApprovalChoice[],
  requestedAt: Instant
}

/* The meters (tok/s and the context bar). promptTokens is the model input: the server's estimate until the model
   reports its own count at DONE. window is the context window Context Assembly fills. tokensPerSecond counts from the
   first token, so the time before it (a cold model loading) does not count against the speed. */
type ReplyStats {
  promptTokens: Integer,
  completionTokens: Integer,
  window: Integer,
  tokensPerSecond: Number
}

/* Why a reply FAILED (ADR 0052). OUT_OF_MEMORY: the model server had no memory to load the model. CANCELLED: the user
   stopped the reply with CancelReply. OTHER: anything else; the client is told no more. */
enum FailureReason {
  OUT_OF_MEMORY,
  CANCELLED,
  OTHER
}

type ReplyEvent {
  kind: ReplyEventKind,
  sessionId: SessionId,
  answers: MessageId[],
  text: String,
  stats: ReplyStats,
  approval: ApprovalRequest?,
  failure: FailureReason?,
  shortfall: MemoryShortfall?
}

/* Pushed over the WebSocket that OpenReplyStream opens, one ReplyEvent per text frame; approval, failure and
   shortfall are absent when there is none. The stream is a view: the stored reply stays the one GetSession returns, so
   a client that skips an event it cannot read, such as one of a kind it does not know, still gets the reply from
   GetSession. */
channel ReplyStream -> ReplyEvent

/* The WebSocket handshake of the ReplyStream. A channel carries no path in Wirespec (wirespec#803, issue 9), so the
   path, its parameter and the refusal are this endpoint; the socket itself is transport. 101 is the upgrade, written by
   the transport, not by the generated code. 404: no such Session. A browser never sees the 404, as a WebSocket that
   fails its handshake only closes. */
endpoint OpenReplyStream GET /sessions/{id: SessionId}/stream -> {
  101 -> Unit
  404 -> Problem
}

/* The user's answer to an ApprovalRequest. reason is only kept with DENY and goes to the model with the refusal. */
type ApprovalAnswer {
  choice: ApprovalChoice,
  reason: String?
}

/* The recorded answer. choice is absent for WITHDRAWN: a new Message from the user withdrew the request. */
type ApprovalDecision {
  approvalId: ApprovalId,
  status: ApprovalStatus,
  choice: ApprovalChoice?,
  reason: String?
}

/* Only the first answer counts. 400 approval-choice-not-offered: the tool does not offer that choice. 409: the request
   was answered or withdrawn already; the body is the recorded decision, to show instead of the second answer. The
   reply to an ALLOWED or DENIED answer is not in this response: it streams over the ReplyStream and is stored. */
endpoint AnswerApproval POST ApprovalAnswer /approvals/{id: ApprovalId}/answer -> {
  200 -> ApprovalDecision
  400 -> Problem
  404 -> Problem
  409 -> ApprovalDecision
}

/* Requests waiting for an answer, oldest first, for a device that missed the APPROVAL_NEEDED event. They never expire. */
endpoint ListPendingApprovals GET /approvals/pending -> {
  200 -> ApprovalRequest[]
}

/* Who an ALWAYS Approval was given to (ADR 0066): MODEL for a request the model made in a Session, BUTTON for a button
   act in the Mail tab. One never covers the other. */
enum ApprovalOrigin {
  MODEL,
  BUTTON
}

/* An ALWAYS Approval: keyed by connector, tool and origin, not by arguments. */
type StandingApproval {
  standingId: ApprovalId,
  connector: String,
  tool: String,
  origin: ApprovalOrigin,
  grantedAt: Instant
}

endpoint ListStandingApprovals GET /approvals/standing -> {
  200 -> StandingApproval[]
}

/* A revoke applies to the next call. */
endpoint RevokeStandingApproval DELETE /approvals/standing/{id: ApprovalId} -> {
  200 -> StandingApproval
  404 -> Problem
}

/* One thing that left the machine (ADR 0020): the exact arguments sent, written before the call. replyId is the reply
   the call was made for; it can be absent from the Session when the turn did not end in a reply. sessionId and replyId
   are both absent for a send of a Sync, which runs outside any Session (ADR 0049), and for a button act in the Mail
   tab (ADR 0066). approvalId names the answer or
   standing Approval the call went out under, and choice what it allowed. destination is where a Vault act put a note:
   the path of a written note, or the path in .trash/ (ADR 0064). Personal Data. */
type Disclosure {
  disclosureId: String,
  sessionId: SessionId?,
  replyId: MessageId?,
  connector: String,
  tool: String,
  arguments: String,
  destination: String?,
  approvalId: ApprovalId,
  choice: ApprovalChoice,
  disclosedAt: Instant
}

/* Every Disclosure, newest first. */
endpoint ListDisclosures GET /disclosures -> {
  200 -> Disclosure[]
}

/* The user erases a Disclosure. Erasing a Fact does not reach it, because the Connector still holds what it received. */
endpoint EraseDisclosure DELETE /disclosures/{id: String} -> {
  200 -> Disclosure
  404 -> Problem
}

/* Erase (ADR 0013). Who said so: asserted by the user, inferred by the assistant, confirmed by the user agreeing with
   an inference. */
enum Provenance {
  ASSERTED,
  INFERRED,
  CONFIRMED
}

/* A Fact as the erase confirmation shows it. validTo is set on a superseded Fact, which the store still holds. */
type ErasableFact {
  factId: String,
  statement: String,
  provenance: Provenance,
  validFrom: Instant,
  validTo: Instant?
}

/* request: what the user wants gone, in their own words, for example "what I said about Mary". */
type FindFactsRequest {
  request: String
}

/* The find step: the Facts that match the request, best match first, superseded ones included. It erases nothing and
   is not a Message: the request is not stored and does not enter Recall. A Fact the find step misses stays in the
   store, so the client shows exactly what this returns. */
endpoint FindFacts POST FindFactsRequest /facts/find -> {
  200 -> ErasableFact[]
  400 -> Problem
}

/* The Facts the user confirmed in the client, in a control the model cannot trigger. */
type EraseFactsRequest {
  factIds: String[]
}

/* erased: the ids that named a Fact, each destroyed now. */
type ErasedFacts {
  erased: String[]
}

/* Destroys each Fact, its full-text entry and its embedding, and writes again the Thread summaries and Notebook pages
   made from it, before it answers (ADR 0001, ADR 0025). It cannot be undone. An id of no Fact is left out of erased.
   400 with code invalid-fields: an id is not a UUID. */
endpoint EraseFacts POST EraseFactsRequest /facts/erase -> {
  200 -> ErasedFacts
  400 -> Problem
}

/* Erase Everything (ADR 0041): confirmation is the word the user typed in the client, ERASE. 
   vaultNotes: also erase the notes the assistant wrote in the Vault, those whose text is still what it wrote. Off when
   left out. */
type EraseEverythingRequest {
  confirmation: String,
  vaultNotes: Boolean?
}

/* What Erase Everything destroyed, counted: Sessions, Messages, Facts, Relations and Disclosures from the store, the
   files the assistant owned in the Notebook folder and, when asked, the notes it wrote in the Vault. vaultNotesKept:
   notes it wrote that stayed, because the user changed them or they could not be removed. */
type ErasedEverything {
  sessions: Integer,
  messages: Integer,
  facts: Integer,
  relations: Integer,
  disclosures: Integer,
  notebookFiles: Integer,
  vaultNotes: Integer,
  vaultNotesKept: Integer
}

/* Destroys every Session with its Messages, session state and Connector exchanges, every Fact, Thread, Thread summary
   and Relation, every request for an Approval and every Approval for one Session, every Disclosure, every Blocked Call
   and every page the assistant owns in the Notebook folder, so the assistant starts again as for a new user. It
   waits for the reply or Extraction under way and cannot be undone. The Connectors, the Approvals that stand for every
   Session, the Harness Settings, the Vault and the assistant's name stay. No model tool reaches it.
   400 with code not-confirmed: confirmation is not ERASE; nothing is erased. */
endpoint EraseEverything POST EraseEverythingRequest /personal-data/erase -> {
  200 -> ErasedEverything
  400 -> Problem
}

/* Blocked Calls (ADR 0031): attempts to reach outside the machine that nothing the user allowed covers, stopped before
   anything was sent. TOOL: the model asked for a tool that is not on offer; target is the tool name, arguments what the
   model gave it, sessionId the Session it asked in. HOST: a request or redirect to an origin outside the Egress
   Allowlist; target is that origin, with no path or query. Personal Data. */
enum BlockedKind {
  TOOL,
  HOST
}

type BlockedCall {
  kind: BlockedKind,
  target: String,
  arguments: String,
  sessionId: SessionId?,
  blockedAt: Instant
}

type ErasedCount {
  erased: Integer
}

/* Every Blocked Call, newest first. */
endpoint ListBlockedCalls GET /blocked-calls -> {
  200 -> BlockedCall[]
}

/* The user erases every Blocked Call. */
endpoint EraseBlockedCalls DELETE /blocked-calls -> {
  200 -> ErasedCount
}

/* Relations (ADR 0033). A link as seen from one Relation: the current link Fact (statement, factId) and the other
   Relation it joins (relationId, name). A link is undone by erasing its Fact with EraseFacts; both Relations and
   their other Facts stay. */
type RelationLink {
  factId: String,
  statement: String,
  relationId: String,
  name: String
}

/* A person in the user's life. facts counts the Facts about the Relation that are not links, superseded ones
   included. links are the current links only: a superseded link joins nothing. addresses are the mail addresses the
   user gave the Relation, in lower case (ADR 0072). mailQuery is the search for the mail from or to the
   addresses of the Relation and of the Relations linked to it; absent when no mail account is connected or none has
   an address. */
type RelationSummary {
  relationId: String,
  name: String,
  facts: Integer,
  links: RelationLink[],
  addresses: String[],
  mailQuery: String?
}

/* Every Relation, by name. */
endpoint ListRelations GET /relations -> {
  200 -> RelationSummary[]
}

/* What erasing the Relation destroys: the Facts about it and the link Facts that name it, in any state, oldest first.
   It erases nothing. */
endpoint RelationFacts GET /relations/{id: String}/facts -> {
  200 -> ErasableFact[]
  404 -> Problem
}

/* factIds: the Facts the confirmation listed, from RelationFacts. Destroys them, the Relation and the Thread
   summaries and Notebook pages made from them, before it answers (ADR 0001, ADR 0007). The user's own Facts that
   mention the person stay. It cannot be undone.
   409 with code relation-changed: the Relation holds a Fact the confirmation did not list; nothing is erased.
   400 with code invalid-fields: an id is not a UUID. */
endpoint EraseRelation POST EraseFactsRequest /relations/{id: String}/erase -> {
  200 -> ErasedFacts
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

type RelationName {
  name: String
}

type RenamedRelation {
  relationId: String,
  name: String
}

/* Correct applied to a misheard name: the name is rewritten in place and the old one is not kept. The Facts and
   links stay; their Statements are not rewritten. The Notebook page moves to the new name before it answers.
   400 with code invalid-fields: the name is blank.
   409 with code name-taken: another Relation has the name, ignoring case. The user says the two names are one
   person, or erases one. */
endpoint RenameRelation PUT RelationName /relations/{id: String}/name -> {
  200 -> RenamedRelation
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* The user gives the Relation a mail address (ADR 0072). It is stored in lower case. It is not a Fact: it never
   reaches the model, Recall or the Notebook. Adding an address the Relation holds changes nothing.
   400 with code invalid-address: not an address this backend stores (it could change a Gmail search).
   409 with code address-taken: another Relation holds the address; the description names it. */
endpoint AddRelationAddress PUT /relations/{id: String}/addresses/{address: String} -> {
  200 -> RelationSummary
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* 404 with code address-not-held when the Relation does not hold the address, relation-not-found when there is no
   such Relation. */
endpoint RemoveRelationAddress DELETE /relations/{id: String}/addresses/{address: String} -> {
  200 -> RelationSummary
  404 -> Problem
}

enum DeleteNotice {
  delete-failed,
  changed-at-connector
}

/* Projects in the order of priority the user gives them, and every Task in one global rank across Projects, first
   priority first. A Task is in at most one Project: projectId absent is none. linked names the Connector a Project,
   Task or Subtask is the local copy of, such as the id of a task Extension; absent for one that stays on this machine. repeats is that
   Connector's rule for a Linked Task that repeats, as text. pending: the user completed, reopened or edited the Linked
   Task or linked Subtask here and the Sync has not sent it to the Connector yet; for a Task or Subtask without linked
   it says that its create waits, so it has no counterpart yet (a Task in a linked Project without linked and with pending
   false stays on this machine only). deleting: the user deleted the Linked Task or linked Subtask here and the
   Connector has not answered: it is in no list, and is true only in the answer to the delete. notice: what the Sync
   tells about a delete the user made, until the user dismisses it or changes the item: "delete-failed" (the Connector
   did not carry it out in three tries; the item is here again) or "changed-at-connector" (the Connector's copy was
   changed since the last Sync, so the delete was not sent; the item is here again with the Connector's values).
   replaced: the user's values that a Sync replaced with the Connector's because both sides changed the field; until
   the user dismisses it or changes the item again. */
type Project {
  projectId: String,
  title: String,
  description: String,
  archived: Boolean,
  linked: String?
}

type Task {
  taskId: String,
  projectId: String?,
  title: String,
  description: String,
  done: Boolean,
  due: String?,
  linked: String?,
  pending: Boolean,
  deleting: Boolean,
  notice: DeleteNotice?,
  repeats: String?,
  replaced: ReplacedFields?
}

/* The user's values that were replaced. A field that was not replaced is left out; due is the day, or the empty string for a
   due day the user had cleared. */
type ReplacedFields {
  title: String?,
  description: String?,
  due: String?
}

/* One piece of a Task, with the fields of a Task but no Project: it shows under its Task. It is ordered among the
   Subtasks of its Task and has no place in the global rank. A Subtask has no Subtasks. below: the ids of the Subtasks
   that go with it when it is deleted: a linked Subtask is deleted at the Connector with the sub-tasks below it, which
   are Subtasks next to it here; empty for any other. */
type Subtask {
  subtaskId: String,
  taskId: String,
  title: String,
  description: String,
  done: Boolean,
  due: String?,
  linked: String?,
  pending: Boolean,
  deleting: Boolean,
  notice: DeleteNotice?,
  repeats: String?,
  replaced: ReplacedFields?,
  below: String[]
}

/* title must not be blank; both are trimmed. An absent description reads as empty. An edit of a Task takes
   TaskChange. */
type ProjectDraft {
  title: String,
  description: String?
}

/* due is a day as YYYY-MM-DD, no time, or null for none; anything else is 400 with code invalid-fields and
   description due. An absent description reads as empty. */
type TaskDraft {
  title: String,
  description: String?,
  projectId: String?,
  due: String?
}

/* Replaces all three: a due left out or null clears the due day. base: the values the edit form was opened with. A field
   sent unchanged from base keeps the value stored now, so a Sync's change made while the form was open is not written
   back; left out, every field sent counts as changed. Only EditTask and EditSubtask read it. An absent description
   reads as empty. */
type TaskChange {
  title: String,
  description: String?,
  due: String?,
  base: TaskBase?
}

type TaskBase {
  title: String,
  description: String,
  due: String?
}

type ProjectArchived {
  archived: Boolean
}

type TaskDone {
  done: Boolean
}

type TaskProject {
  projectId: String?
}

/* 0-based index; a value past the end moves the item last. The backend enforces the lower bound. */
type Ordinal = Integer(0, _)

/* The place to move to in the order, 0 first. A position past the end moves it last. A negative one is 400 with code
   invalid-fields and description position. */
type Position {
  position: Ordinal
}

endpoint ListProjects GET /projects -> {
  200 -> Project[]
}

/* A new Project, last in the order. 400 with code invalid-fields: the title is blank. */
endpoint CreateProject POST ProjectDraft /projects -> {
  200 -> Project
  400 -> Problem
}

/* Rewrites the title and description. 400 with code invalid-fields: the title is blank. */
endpoint EditProject PUT ProjectDraft /projects/{id: String} -> {
  200 -> Project
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Deletes the Project, not its Tasks: they are in none after, keeping their place in the global rank. Answers the
   deleted Project. 409 with code linked-project: the Project comes from a Connector and is read-only here. Every
   change to a Linked Task, a linked Subtask or a linked Project answers 409 with code linked-task, linked-subtask or
   linked-project, except moving in the order, marking a Linked Task or a linked Subtask done or not done, editing
   its title, description and due day, adding a Subtask to a Linked Task and deleting a Linked Task or a linked
   Subtask (ADR 0049). The description of each of these 409s, and of repeating-task and local-subtasks, is the id of the
   task Extension the item belongs to. */
endpoint DeleteProject DELETE /projects/{id: String} -> {
  200 -> Project
  404 -> Problem
  409 -> Problem
}

/* Archives the Project, or brings it back for false. It and its Tasks are kept: the Tasks leave ListTasks for
   ListArchivedTasks and keep their place in the global rank. While archived, the Project cannot be edited and none of
   its Tasks or Subtasks can be changed, or others put into it: 409 with code project-archived. It can be deleted. */
endpoint ArchiveProject PUT ProjectArchived /projects/{id: String}/archived -> {
  200 -> Project
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Answers every Project in the order after the move. */
endpoint MoveProject PUT Position /projects/{id: String}/position -> {
  200 -> Project[]
  400 -> Problem
  404 -> Problem
}

/* Every Task of a Project that is not archived, in the global rank. */
endpoint ListTasks GET /tasks -> {
  200 -> Task[]
}

/* The Tasks of the archived Projects, in the global rank. */
endpoint ListArchivedTasks GET /archived-tasks -> {
  200 -> Task[]
}

/* A new Task, last in the global rank, in the Project or in none. 400 with code invalid-fields: the title is blank.
   404: the Project is unknown. In a linked Project of a connected Connector the Task is added at the Connector by the
   next Sync, so the answer has pending true and no linked until then (ADR 0049). */
endpoint CreateTask POST TaskDraft /tasks -> {
  200 -> Task
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Rewrites the title, description and due day, keeping its Project, done state and place in the global rank. 400 with
   code invalid-fields: the title is blank or the due day malformed. A Linked Task is changed too: the change is stored
   and the next Sync sends the fields that changed, so the answer has pending true until then (ADR 0049). 409 with
   code repeating-task: the due day of a Linked Task that repeats is changed at the Connector. */
endpoint EditTask PUT TaskChange /tasks/{id: String} -> {
  200 -> Task
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Clears the mark that a Sync replaced a change of the user's with the Connector's value. Answers the Task. 404 for an
   unknown Task or one that is not linked. */
endpoint DismissReplaced DELETE /tasks/{id: String}/replaced -> {
  200 -> Task
  404 -> Problem
}

/* Answers the deleted Task. Its Subtasks are deleted with it. A Linked Task is deleted at the Connector too, with its
   sub-tasks: the answer is 200 with deleting true, the Task and its Subtasks are in no list from then on, and the
   Sync deletes them here when the Connector has answered. 409 with code local-subtasks: it has a Subtask that exists
   only here, which the user deletes first. */
endpoint DeleteTask DELETE /tasks/{id: String} -> {
  200 -> Task
  404 -> Problem
  409 -> Problem
}

/* Marks the Task done, or not done for false, keeping its place in the global rank. Done also completes the Task's
   open Subtasks; not done leaves them as they are. A Linked Task is changed too: the change is stored with its key and
   the next Sync sends it, so the answer has pending true until then (ADR 0049). */
endpoint SetTaskDone PUT TaskDone /tasks/{id: String}/done -> {
  200 -> Task
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Moves the Task to the position in the global rank. Answers every Task in the order after the move. */
endpoint MoveTask PUT Position /tasks/{id: String}/position -> {
  200 -> Task[]
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Puts the Task in the Project, or in none for null, keeping its place in the global rank. 404 with code
   task-not-found or project-not-found. */
endpoint AssignTask PUT TaskProject /tasks/{id: String}/project -> {
  200 -> Task
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Every Subtask of every Task, grouped by Task in the order of the Task's Subtasks. None are in ListTasks. */
endpoint ListSubtasks GET /subtasks -> {
  200 -> Subtask[]
}

/* A new Subtask, last among the Subtasks of the Task, not done. 400 with code invalid-fields: the title is blank or
   the due day malformed. 404: the Task is unknown. Under a Linked Task, or a Task whose create waits, the Subtask is
   added at the Connector by the Sync after its Task, so the answer has pending true and no linked until then. */
endpoint CreateSubtask POST TaskChange /tasks/{id: String}/subtasks -> {
  200 -> Subtask
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Rewrites the title, description and due day, keeping the done mark and the place. 400 with code invalid-fields: the
   title is blank or the due day malformed. 404 with code subtask-not-found. A linked Subtask is sent as a Linked Task
   is (pending); 409 with code repeating-task as for EditTask. */
endpoint EditSubtask PUT TaskChange /subtasks/{id: String} -> {
  200 -> Subtask
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* As DismissReplaced, for a Subtask. */
endpoint DismissReplacedSubtask DELETE /subtasks/{id: String}/replaced -> {
  200 -> Subtask
  404 -> Problem
}

/* Answers the deleted Subtask. A linked Subtask is deleted at the Connector too: the answer is 200 with deleting true,
   and it is in no list from then on. */
endpoint DeleteSubtask DELETE /subtasks/{id: String} -> {
  200 -> Subtask
  404 -> Problem
  409 -> Problem
}

/* Marks the Subtask done, or not done for false. A linked Subtask is sent as a Linked Task is (pending). */
endpoint SetSubtaskDone PUT TaskDone /subtasks/{id: String}/done -> {
  200 -> Subtask
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Moves the Subtask to the position among the Subtasks of its Task. Answers those Subtasks in the order after the
   move. The global rank is not touched. */
endpoint MoveSubtask PUT Position /subtasks/{id: String}/position -> {
  200 -> Subtask[]
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

enum DelegationState {
  DRAFT,
  WAITING,
  WORKING,
  FINISHED,
  FAILED,
  STOPPED,
  INTERRUPTED
}

/* Work for an external agent (ADR 0103). agent is the id of a DelegationAgent; it and folder are absent while a draft
   has none. sessionId is the Session it was asked in, source what proposed the draft. branch holds what the agent
   changed, absent when it changed nothing; changes says where that is in one sentence. result is the agent's answer, or
   why it failed. */
type Delegation {
  id: String,
  sessionId: SessionId?,
  source: String?,
  agent: String?,
  folder: String?,
  brief: String,
  state: DelegationState,
  branch: String?,
  changes: String?,
  result: String?,
  createdAt: Instant,
  startedAt: Instant?,
  endedAt: Instant?
}

type DelegationAgent {
  id: String,
  name: String
}

/* enabled is the switch of the Agents Feature. agents are the ones installed here, folders the ones the user listed.
   delegations are newest first. */
type Delegations {
  enabled: Boolean,
  agents: DelegationAgent[],
  folders: String[],
  delegations: Delegation[]
}

enum DelegationStepKind {
  SAID,
  DID
}

/* One thing the agent said, or a tool it used with its file or command. text is plain text, written by the agent. */
type DelegationStep {
  at: Instant,
  kind: DelegationStepKind,
  text: String
}

/* resume is the command that opens the agent's own session in a terminal, absent while it works and when it took no
   step. */
type DelegationProgress {
  steps: DelegationStep[],
  resume: String?
}

type DelegationBrief {
  brief: String
}

type DelegationStart {
  agent: String,
  folder: String,
  brief: String
}

endpoint ListDelegations GET /delegations -> {
  200 -> Delegations
}

/* The steps so far, oldest first. Poll it while the agent works. 404 delegation-not-found. */
endpoint GetDelegationProgress GET /delegations/{id: String}/progress -> {
  200 -> DelegationProgress
  404 -> Problem
}

/* Stores a draft. Nothing is sent. 409 delegations-off. 400 invalid-brief: blank or longer than 20000 characters. */
endpoint DraftDelegation POST DelegationBrief /delegations -> {
  200 -> Delegation
  400 -> Problem
  409 -> Problem
}

/* The user's Approval of this draft with exactly this agent, folder and brief: the agent starts, or waits for the one
   that works. 400 invalid-brief, unknown-agent or unknown-folder. 404 delegation-not-found. 409 delegations-off or
   delegation-started. */
endpoint StartDelegation POST DelegationStart /delegations/{id: String}/start -> {
  200 -> Delegation
  400 -> Problem
  404 -> Problem
  409 -> Problem
}

/* Stops one that waits or works. The answer can still say WORKING: poll ListDelegations until it is STOPPED. One that
   ended stays as it is. */
endpoint StopDelegation POST /delegations/{id: String}/stop -> {
  200 -> Delegation
  404 -> Problem
}

/* Deletes a draft or one that ended. Its git branch stays. 409 delegation-active: stop it first. */
endpoint DeleteDelegation DELETE /delegations/{id: String} -> {
  204 -> Unit
  404 -> Problem
  409 -> Problem
}
