import { readFileSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import type { Plugin } from "vite";
import { answerFeatures, createFeatureState, type FakeFeatureState } from "./fake-features.ts";
import { answerTasks, applyTaskWrite, createTaskData } from "./fake-tasks.ts";
import { answerCalendars, createCalendarData } from "./fake-calendars.ts";
import type {
  Chore,
  ChoreRequest,
  ApprovalAnswer,
  ApprovalChoice,
  ApprovalDecision,
  ApprovalRequest,
  AssistantMessage,
  Attachment,
  Link,
  Task,
  Disclosure,
  ErasableFact,
  ErasedEverything,
  ErasedFacts,
  EraseEverythingRequest,
  EraseFactsRequest,
  FindFactsRequest,
  HarnessSettings,
  HarnessView,
  TranscriptionView,
  RelationName,
  RelatedPages,
  RelationSummary,
  StandingApproval,
  AuditPage,
  MemoryShortfall,
  DraftRevisionRequest,
  MailAccount,
  MailActOutcome,
  MailRunReport,
  MailRunRow,
  MailAssist,
  MailDraft,
  MailProposal,
  MailVerdictView,
  MailLabels,
  MailList,
  MailMessage,
  Message,
  ModeCatalog,
  ModeCatalogInput,
  ModelChoice,
  ModelHealth,
  DownloadableModels,
  ModelList,
  OpenSessionRequest,
  Problem,
  RetryRequest,
  Session,
  SessionMail,
  SessionSummary,
  SendMessages,
  SendMessagesReceipt,
  UserMessage,
} from "../src/generated/model/index.ts";
import { chorePlaces, listChores, startChore, stopChore } from "./fake-chores.ts";

/**
 * Throwaway. Stands in for the backend when FAKE_BACKEND=1. e2e/
 * uses it to put the backend to sleep, which the real backend cannot do.
 */

export const REPLY_DELAY_MS = 1500;

interface StoredSession {
  sessionId: string;
  openedAt: string;
  closedAt?: string;
  messages: Message[];
  /** Set for a Session opened with Discuss in chat; mailId goes when the mail is removed. */
  mail?: SessionMail;
}

export interface Store {
  sessions: Map<string, StoredSession>;
  sessionIdByGroupRef: Map<string, string>;
  storedMessageIds: Set<string>;
  nextSessionSeq: number;
  /** Adjustable over POST /__dev/backend/reply-delay/<ms>, so the streaming sequence can be watched at length. */
  replyDelayMs: number;
  /** Set over POST /__dev/backend/approval-next: the next reply the fake would write becomes this request instead, or
   * these requests as one group (ADR 0070). */
  nextApproval?: ApprovalTemplate | ApprovalTemplate[];
  /** Runs a task write the user allowed. Set by the dev server, which holds the fake Tasks. */
  applyTaskWrite?: (tool: string, args: string) => void;
  /** The fake Tasks routes, for the Tasks Apply makes and Undo all removes. */
  taskCall?: (method: string, url: string, body?: unknown) => { status: number; body?: unknown } | undefined;
  /** The Task ids Apply made, by mail id. */
  mailRunTasks?: Map<string, string[]>;
  /** The drafts Apply saved for a Reply: whether it made the draft, and the text. */
  mailRunDrafts?: Map<string, { created: boolean; body: string }>;
  /** The notes of the fake Vault (ADR 0081), by path, made on first use; a dev route resets them. */
  vaultNotes?: Map<string, string>;
  /** No Vault is in use: the undo of Inform answers 424. */
  vaultOff?: boolean;
  /** The Inform each mail got: the note and the exact text put into it, and whether Inform made the note. */
  mailRunInforms?: Map<string, { note: string; written: string; created: boolean }>;
  approvals: Map<string, StoredApproval>;
  standing: StandingApproval[];
  disclosures: Disclosure[];
  nextApprovalSeq: number;
  models: ModelList;
  /** The models to download (ADR 0092). Each read of a running download moves it on; the third finishes it. */
  downloads: DownloadableModels;
  assistantName: string;
  /** The Modes (ADR 0043), as GET /modes reports them. */
  modes: ModeCatalog;
  /** Set over POST /__dev/backend/fail-next: the next reply the fake would write fails for lack of memory instead. */
  failNext?: MemoryShortfall;
  /** The standing refusal for memory, as GET /models/health reports it. A reply written ends it. */
  shortfall?: MemoryShortfall;
  /** Erased Facts. The fake extracts none: each user message stands in for one Fact with the message's id. */
  erasedFacts: Set<string>;
  /** The people the fake holds Facts about, seeded so the People view has something to show. */
  people: FakeRelation[];
  /** Link Facts: the user said `a` and `b` are one person. */
  links: { factId: string; statement: string; a: string; b: string }[];
  /** The Harness Settings the user saved over HARNESS_DEFAULTS (ADR 0036), nested as on the wire. */
  harness: HarnessSettings;
  vault: {
    path: string | null;
    writableFolder: string;
    source: "SAVED" | "CONFIGURATION" | "NONE";
    available: boolean;
  };
  /** Whisper on the laptop (ADR 0068): the program found and the models on disk. The install lands at once. */
  speech: { program: string | null; installed: string[] };
  /** Uploads (ADR 0059), by id, with their bytes. The fake trusts the declared type. */
  attachments: Map<string, { info: Attachment; bytes: Buffer }>;
  /** What the fake stored per mail: summary, verdict and draft, as GET /mail/{id}/assist reports them. */
  mailAssist: Map<string, MailAssist>;
  /** Mails whose INBOX label a button act changed: true when it was added, false when removed (ADR 0066). */
  inbox: Map<string, boolean>;
  /** Mails moved to Spam by Report spam, and moved back by Not spam (false). */
  spam: Map<string, boolean>;
  /** The mail account "work" is in use next to Gmail: it was on the Features page at the last start. */
  secondMailAccount?: boolean;
  /** The report of the latest Mail Inbox Run (ADR 0074); undefined before the first. */
  mailRun?: MailRunReport;
  /** A run goes (POST /mail/runs answers 202 at once; the report comes after MAIL_RUN_DELAY_MS). */
  mailRunPending?: boolean;
  /** Set over POST /__dev/backend/mail-run-hold: the next run goes on until POST /__dev/backend/mail-run-release. */
  mailRunHold?: boolean;
  mailRunFinish?: () => void;
  /** Look into this (ADR 0100), oldest first. */
  chores: Chore[];
  /** The Tasks the fake lists now, for the links under a reply (ADR 0071). Set by the plugin, which holds them. */
  tasks?: () => Task[];
}

export interface FakeRelation {
  relationId: string;
  name: string;
  facts: ErasableFact[];
  /** The mail addresses the user gave the person (ADR 0072), in lower case. */
  addresses: string[];
}

export interface ApprovalTemplate {
  connector: string;
  tool: string;
  kind: ApprovalRequest["kind"];
  arguments: string;
  diff?: string;
  offered: ApprovalChoice[];
}

interface StoredApproval {
  request: ApprovalRequest;
  decision: ApprovalDecision;
  /** The user messages the turn answers, so the resumed reply answers them. */
  answers: string[];
}

export function createStore(): Store {
  return {
    sessions: new Map(),
    sessionIdByGroupRef: new Map(),
    storedMessageIds: new Set(),
    attachments: new Map(),
    nextSessionSeq: 1,
    replyDelayMs: REPLY_DELAY_MS,
    approvals: new Map(),
    standing: [],
    disclosures: [],
    nextApprovalSeq: 1,
    models: {
      current: "Qwen3.8-27B-4bit",
      available: ["Qwen3.8-27B-4bit", "gemma-4-26b-a4b-it-4bit"],
    },
    downloads: {
      models: [
        {
          name: "Qwen3.6-35B-A3B-4bit",
          size: "20.4 GB",
          note: "Default",
          fits: "36 GB Mac (estimate)",
          onDisk: "ABSENT",
        },
        {
          name: "Qwen4-35B-A3B-MLX-4bit",
          size: "35.5 GB",
          note: "Newer, larger",
          fits: "48 GB Mac, tight on 36 GB (estimate)",
          onDisk: "READY",
        },
      ],
      download: undefined,
      login: loginState("LOGGED_OUT"),
    },
    assistantName: "Milo",
    modes: builtInModes(),
    erasedFacts: new Set(),
    people: [
      {
        relationId: "r-al",
        name: "Al",
        facts: [heldFact("rf-1", "Al plays chess.")],
        addresses: [],
      },
      {
        relationId: "r-alice",
        name: "Alice",
        facts: [
          heldFact("rf-2", "Alice lives in Lisbon."),
          heldFact("rf-3", "Alice works at a bakery."),
        ],
        addresses: [],
      },
    ],
    links: [
      { factId: "rf-4", statement: "Al is Alice.", a: "r-al", b: "r-alice" },
    ],
    harness: structuredClone(HARNESS_DEFAULTS),
    chores: [],
    vault: {
      path: null,
      writableFolder: "Assistant",
      source: "NONE",
      available: false,
    },
    speech: {
      program: "/opt/homebrew/bin/whisper-server",
      installed: ["large-v3-turbo"],
    },
    mailAssist: new Map(),
    inbox: new Map(),
    spam: new Map(),
  };
}

/** The defaults of config.example.toml. */
export const HARNESS_DEFAULTS: HarnessSettings = {
  inference: { enableThinking: false },
  place: { location: "Mykonos", zone: "Europe/Athens" },
  onboarding: { userMessages: 8, minutes: 15 },
  context: {
    window: 16000,
    reply: 2000,
    framing: 950,
    preferences: 800,
    backstory: 600,
    thread: 800,
    recalled: 1200,
    sessionState: 800,
    minTurns: 8,
    dropBlock: 8,
    part5Floor: 1500,
    chunk: 2000,
    calendar: 400,
    vault: 250,
    connectorResult: 1500,
    recall: { limit: 50, minScore: 0, maxDistance: 0.55, windowTurns: 4 },
    parts: {
      backstory: true,
      recalled: true,
      sessionState: true,
      threadSummaries: true,
    },
  },
  calendar: { enabled: true, days: 7, createEvents: true, changeEvents: true, deleteEvents: true },
  vault: { enabled: true },
  mailInboxRun: { enabled: true, maxMails: 20, hours: "8", useNotes: false },
  mailAssist: {
    enabled: true,
    summary: { cap: 500, ttlDays: 14 },
    verdict: { cap: 2000, ttlDays: 30 },
    draft: { cap: 100, ttlDays: 60 },
    wakeMinutes: 15,
    sweepEveryHours: 6,
    prefetch: false,
    prefetchEveryHours: 1,
    prefetchMaxMails: 25,
    summarizeOnOpen: false,
  },
  rounds: {
    enabled: false,
    developments: true,
    intervalMinutes: 60,
    idleMinutes: 5,
    quietStart: 22,
    quietEnd: 8,
    lookbackHours: 24,
    maxRoundSeconds: 120,
    sources: { vault: true, noteTasks: true, calendar: true, mail: false },
  },
  attachments: {
    vision: true,
    video: false,
    maxPerMessage: 10,
    maxFileMb: 25,
    maxVideoMb: 200,
    documentTokens: 4000,
  },
  transcription: { enabled: true, model: "large-v3-turbo", idleMinutes: 0 },
  approvals: { autoMode: false },
  chore: { enabled: false },
  connectors: { gmail: { enabled: false }, webSearch: { enabled: false } },
};

/** The Whisper models of pa_application::transcription, as the backend lists them. */
const SPEECH_MODELS = [
  {
    name: "small",
    label: "Small",
    bytes: 487_601_967,
    note: "Fast and light. Mishears more names and mixed Dutch and English.",
  },
  {
    name: "large-v3-turbo-q5_0",
    label: "Large v3 turbo, compressed",
    bytes: 574_041_195,
    note: "Close to the full model at a third of its memory.",
  },
  {
    name: "large-v3-turbo-q8_0",
    label: "Large v3 turbo, lightly compressed",
    bytes: 874_188_075,
    note: "Nearly the full model at half its memory.",
  },
  {
    name: "large-v3-turbo",
    label: "Large v3 turbo",
    bytes: 1_624_555_275,
    note: "The best transcripts of Dutch, English and the two mixed.",
  },
];

export function transcriptionView(store: Store): TranscriptionView {
  const settings = store.harness.transcription!;
  return {
    enabled: settings.enabled!,
    model: settings.model!,
    idleMinutes: settings.idleMinutes!,
    program: store.speech.program ?? undefined,
    installer: "Homebrew",
    models: SPEECH_MODELS.map((model) => ({
      ...model,
      installed: store.speech.installed.includes(model.name),
    })),
    server: "stopped",
    serverModel: undefined,
    install: {
      state: "idle",
      model: undefined,
      doneBytes: undefined,
      totalBytes: undefined,
      problem: undefined,
    },
  };
}

const HARNESS_AT_RESTART = [
  "place.zone",
  "connectors.gmail.enabled",
  "connectors.web_search.enabled",
];

function harnessLeaves(settings: object, prefix = ""): [string, unknown][] {
  return Object.entries(settings).flatMap(([name, value]) => {
    const key = `${prefix}${name.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`)}`;
    return value !== null && typeof value === "object"
      ? harnessLeaves(value, `${key}.`)
      : [[key, value] as [string, unknown]];
  });
}

export function harnessView(store: Store): HarnessView {
  const defaults = new Map(harnessLeaves(HARNESS_DEFAULTS));
  const overridden = harnessLeaves(store.harness)
    .filter(([key, value]) => defaults.get(key) !== value)
    .map(([key]) => key);
  return {
    settings: store.harness,
    defaults: HARNESS_DEFAULTS,
    overridden,
    atRestart: HARNESS_AT_RESTART,
    restartPending: overridden.filter((key) =>
      HARNESS_AT_RESTART.includes(key),
    ),
    fixed: [
      { key: "inference.engine", value: "omlx" },
      { key: "inference.base_url", value: "http://127.0.0.1:8000" },
      { key: "notebook.path", value: undefined },
    ],
    secrets: [
      { name: "Model server API key", source: "OMLX_API_KEY", set: true },
      { name: "Gmail client id", source: "GMAIL_CLIENT_ID", set: false },
    ],
    unreachable: [],
  };
}

function mergeHarness(
  target: Record<string, unknown>,
  patch: Record<string, unknown>,
) {
  for (const [name, value] of Object.entries(patch)) {
    if (value !== null && typeof value === "object")
      mergeHarness(
        (target[name] ??= {}) as Record<string, unknown>,
        value as Record<string, unknown>,
      );
    else target[name] = value;
  }
}

/** The fake checks one rule of the backend's, so the client's handling of a refusal can be seen. */
export function saveHarness(
  store: Store,
  body: HarnessSettings,
): { status: 200; body: HarnessView } | { status: 400; body: Problem } {
  const next = structuredClone(store.harness);
  mergeHarness(
    next as Record<string, unknown>,
    body as Record<string, unknown>,
  );
  const distance = next.context?.recall?.maxDistance;
  if (distance !== undefined && (distance < 0 || distance > 2)) {
    return {
      status: 400,
      body: {
        code: "invalid-setting",
        description: "context.recall.max_distance: must be from 0 to 2",
      },
    };
  }
  store.harness = next;
  return { status: 200, body: harnessView(store) };
}

function heldFact(factId: string, statement: string): ErasableFact {
  return {
    factId,
    statement,
    provenance: "ASSERTED",
    validFrom: "2026-09-20T08:00:00Z",
    validTo: undefined,
  };
}

/** The person and everyone linked to them, by name. */
function linkedGroup(store: Store, person: FakeRelation): FakeRelation[] {
  const ids = new Set([person.relationId]);
  for (const link of store.links) {
    if (ids.has(link.a)) ids.add(link.b);
    if (ids.has(link.b)) ids.add(link.a);
  }
  return store.people.filter((p) => ids.has(p.relationId)).sort((x, y) => x.name.localeCompare(y.name));
}

/** The fake connects Gmail, so a person with an address has a search for their mail. */
function mailQueryOf(store: Store, person: FakeRelation): string | undefined {
  const addresses = linkedGroup(store, person).flatMap((p) => p.addresses).sort();
  return addresses.length === 0 ? undefined : addresses.map((a) => `from:${a} OR to:${a}`).join(" OR ");
}

export function listRelations(store: Store): RelationSummary[] {
  const name = (id: string) =>
    store.people.find((person) => person.relationId === id)?.name ?? id;
  return [...store.people]
    .sort((x, y) => x.name.localeCompare(y.name))
    .map((person) => ({
      relationId: person.relationId,
      name: person.name,
      facts: person.facts.length,
      addresses: [...person.addresses].sort(),
      mailQuery: mailQueryOf(store, person),
      links: store.links
        .filter(
          (link) =>
            link.a === person.relationId || link.b === person.relationId,
        )
        .map((link) => {
          const other = link.a === person.relationId ? link.b : link.a;
          return {
            factId: link.factId,
            statement: link.statement,
            relationId: other,
            name: name(other),
          };
        }),
    }));
}

const ADDRESS = /^[a-z0-9._%+-]+@[a-z0-9-]+(\.[a-z0-9-]+)+$/;

/** Adds or removes a mail address of a person, by the rules of the backend (ADR 0072). */
export function changeRelationAddress(
  store: Store,
  relationId: string,
  raw: string,
  add: boolean,
): RelationResult<RelationSummary> {
  const person = store.people.find((p) => p.relationId === relationId);
  const address = raw.trim().toLowerCase();
  const notFound = { status: 404, body: { code: "relation-not-found", description: undefined } } as const;
  if (!person) return notFound;
  if (add) {
    if (!ADDRESS.test(address))
      return { status: 400, body: { code: "invalid-address", description: "That is not a mail address the assistant can search for" } };
    const holder = store.people.find((p) => p.addresses.includes(address));
    if (holder && holder !== person)
      return { status: 409, body: { code: "address-taken", description: `${holder.name} has this address. Remove it there first` } };
    if (!holder) person.addresses.push(address);
  } else {
    if (!person.addresses.includes(address)) return { status: 404, body: { code: "address-not-held", description: undefined } };
    person.addresses = person.addresses.filter((a) => a !== address);
  }
  return { status: 200, body: listRelations(store).find((r) => r.relationId === relationId)! };
}

/** The pages a fake mail is about: its sender's page when a person holds the address, and House hunting for a viewing. */
export function relatedPages(store: Store, id: string): { status: number; body: RelatedPages | Problem } {
  const mail = mailMessage(id, store);
  if (!mail) return { status: 404, body: problem("mail-not-found") };
  // Only a sender Gmail confirms is matched to a person.
  const confirmed = mail.account === GMAIL_ACCOUNT.id;
  const address = confirmed ? (/<([^<>]+)>$/.exec(mail.from)?.[1] ?? mail.from).trim().toLowerCase() : "";
  const person = store.people.find((p) => p.addresses.includes(address));
  const pages: RelatedPages["pages"] = [];
  if (person) pages.push({ title: linkedGroup(store, person).map((p) => p.name).join(" · "), kind: "relation", reason: "SENDER" });
  if (/viewing/i.test(mail.subject)) pages.push({ title: "House hunting", kind: "thread", reason: "TOPIC" });
  return {
    status: 200,
    body: { pages, sender: { address: address.includes("@") ? address : undefined, relationId: person?.relationId, name: person?.name, unconfirmed: !confirmed } },
  };
}

/** The fake Notebook view: Thread pages with the backend's mail search, the page of Al and Alice, and two pages "Bob". */
export const NOTEBOOK = {
  markdown: "# Notebook\n",
  pages: [
    { title: "House hunting", kind: "thread", markdown: "## House hunting\n\nYou view Kerkstraat 3 on Thursday.", mailQuery: '"House hunting"' },
    { title: "Al · Alice", kind: "relation", markdown: "## Al · Alice\n\nAl plays chess. Alice lives in Lisbon.", mailQuery: null },
    // A Relation and a Thread with the same title: the address names the kind.
    { title: "Bob", kind: "relation", markdown: "## Bob\n\nBob rows on Sundays.", mailQuery: null },
    { title: "Bob", kind: "thread", markdown: "## Bob\n\nYou plan Bob's visit in May.", mailQuery: '"Bob"' },
  ],
};

function heldBy(store: Store, relationId: string): ErasableFact[] | undefined {
  const person = store.people.find((p) => p.relationId === relationId);
  if (!person) return undefined;
  const links = store.links.filter(
    (link) => link.a === relationId || link.b === relationId,
  );
  return [
    ...person.facts,
    ...links.map((link) => heldFact(link.factId, link.statement)),
  ];
}

type RelationResult<T> =
  | { status: 200; body: T }
  | { status: 400 | 404 | 409 | 424; body: Problem };

export function relationFacts(
  store: Store,
  relationId: string,
): RelationResult<ErasableFact[]> {
  const held = heldBy(store, relationId);
  return held
    ? { status: 200, body: held }
    : {
        status: 404,
        body: { code: "relation-not-found", description: undefined },
      };
}

export function eraseRelation(
  store: Store,
  relationId: string,
  shown: string[],
): RelationResult<ErasedFacts> {
  const held = heldBy(store, relationId);
  if (!held)
    return {
      status: 404,
      body: { code: "relation-not-found", description: undefined },
    };
  if (held.some((fact) => !shown.includes(fact.factId)))
    return {
      status: 409,
      body: { code: "relation-changed", description: undefined },
    };
  store.people = store.people.filter((p) => p.relationId !== relationId);
  store.links = store.links.filter(
    (link) => link.a !== relationId && link.b !== relationId,
  );
  return { status: 200, body: { erased: held.map((fact) => fact.factId) } };
}

export function renameRelation(
  store: Store,
  relationId: string,
  name: string,
): RelationResult<{ relationId: string; name: string }> {
  const wanted = name.trim();
  const person = store.people.find((p) => p.relationId === relationId);
  if (!person)
    return {
      status: 404,
      body: { code: "relation-not-found", description: undefined },
    };
  if (!wanted)
    return {
      status: 400,
      body: { code: "invalid-fields", description: "name" },
    };
  const other = store.people.find(
    (p) =>
      p.relationId !== relationId &&
      p.name.toLowerCase() === wanted.toLowerCase(),
  );
  if (other)
    return {
      status: 409,
      body: {
        code: "name-taken",
        description: `${other.name} is another Relation. Say that the two names are one person, or erase one`,
      },
    };
  person.name = wanted;
  return { status: 200, body: { relationId, name: wanted } };
}

function words(text: string): Set<string> {
  return new Set(
    text
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .filter((word) => word.length > 2),
  );
}

/** The find step: each user message that shares a word of three letters or more with the request. */
export function findFacts(store: Store, request: string): ErasableFact[] {
  const wanted = words(request);
  return heldFacts(store)
    .filter((message) =>
      [...words(message.text)].some((word) => wanted.has(word)),
    )
    .map((message) => ({
      factId: message.messageId,
      statement: message.text,
      provenance: "ASSERTED",
      validFrom: message.authoredAt,
      validTo: undefined,
    }));
}

export function eraseFacts(store: Store, factIds: string[]): ErasedFacts {
  const held = new Set(heldFacts(store).map((message) => message.messageId));
  const links = new Set(store.links.map((link) => link.factId));
  const erased = [...new Set(factIds)].filter(
    (id) => held.has(id) || links.has(id),
  );
  erased.forEach((id) => store.erasedFacts.add(id));
  store.links = store.links.filter((link) => !erased.includes(link.factId));
  return { erased };
}

/** Erase Everything (ADR 0041): the Sessions, Facts, people and Disclosures go; the tools always allowed stay. */
export function eraseEverything(
  store: Store,
  confirmation: string,
): { status: 200; body: ErasedEverything } | { status: 400; body: Problem } {
  if (confirmation !== "ERASE") {
    return {
      status: 400,
      body: {
        code: "not-confirmed",
        description: "Type ERASE to confirm. Nothing was erased",
      },
    };
  }
  const sessions = [...store.sessions.values()];
  const erased: ErasedEverything = {
    sessions: sessions.length,
    messages: sessions.reduce(
      (count, session) => count + session.messages.length,
      0,
    ),
    facts: heldFacts(store).length + store.links.length,
    relations: store.people.length,
    disclosures: store.disclosures.length,
    notebookFiles: 0,
    vaultNotes: 0,
    vaultNotesKept: 0,
  };
  store.sessions.clear();
  store.sessionIdByGroupRef.clear();
  store.storedMessageIds.clear();
  store.approvals.clear();
  store.disclosures = [];
  store.erasedFacts.clear();
  store.people = [];
  store.links = [];
  return { status: 200, body: erased };
}

function heldFacts(store: Store): Message[] {
  return [...store.sessions.values()]
    .flatMap((session) => session.messages)
    .filter(
      (message) =>
        message.role === "USER" && !store.erasedFacts.has(message.messageId),
    );
}

type PostMessagesResult =
  | { status: 200; body: SendMessagesReceipt }
  | { status: 400; body: Problem };

type SwitchModelResult =
  | { status: 200; body: ModelList }
  | { status: 400; body: Problem };

type GetSessionResult =
  | { status: 200; body: Session }
  | { status: 404; body: Problem };

function problem(code: string): Problem {
  return { code, description: undefined };
}

// Epoch comparison, not string comparison: the client controls the exact
// formatting of authoredAt (fractional-second precision, offset form), and
// two RFC 3339 instants that differ only in that formatting do not compare
// correctly as strings.
function byAuthoredAt(a: Message, b: Message): number {
  return new Date(a.authoredAt).getTime() - new Date(b.authoredAt).getTime();
}

function earliestAuthoredAt(messages: SendMessages["messages"]): string {
  return messages
    .map((m) => m.authoredAt)
    .reduce((earliest, at) =>
      new Date(at).getTime() < new Date(earliest).getTime() ? at : earliest,
    );
}

function beforeBatch(messages: SendMessages["messages"]): string {
  return new Date(
    new Date(earliestAuthoredAt(messages)).getTime() - 1000,
  ).toISOString();
}

// The fake backend extracts no Facts and has no Threads, so its Audit Export is the index and one page per Session.
export function auditPages(store: Store): AuditPage[] {
  const sessions = [...store.sessions.values()];
  const pageTitle = (session: StoredSession) =>
    `Session ${session.openedAt.slice(0, 10)} ${session.sessionId}`;
  const index = [
    "# Index",
    `## Sessions · ${sessions.length}`,
    sessions
      .map(
        (session) =>
          `- [[${pageTitle(session)}|${title(session) ?? "Session"}]] · ${new Date(session.openedAt).toLocaleDateString("en-GB", { day: "numeric", month: "short", timeZone: "UTC" })} · ${session.messages.length} message${session.messages.length === 1 ? "" : "s"}${session.closedAt ? "" : " · *open*"}`,
      )
      .join("\n"),
  ];
  return [
    { path: "Index.md", title: "Index", markdown: index.join("\n\n") },
    ...sessions.map((session) => ({
      path: `Sessions/${pageTitle(session)}.md`,
      title: pageTitle(session),
      markdown: [
        `# ${pageTitle(session)}`,
        ...session.messages.map(
          (message) =>
            `## ${message.role === "USER" ? "User" : "Assistant"} · ${message.messageId.slice(0, 8)}\n\n> ${message.text}`,
        ),
      ].join("\n\n"),
    })),
  ];
}

function mintSession(store: Store, openedAt: string): StoredSession {
  const session: StoredSession = {
    sessionId: `s-${store.nextSessionSeq++}`,
    openedAt,
    messages: [],
  };
  store.sessions.set(session.sessionId, session);
  return session;
}

function resolveSession(
  store: Store,
  body: SendMessages,
): StoredSession | undefined {
  if (body.sessionId !== undefined) {
    return store.sessions.get(body.sessionId);
  }
  if (body.clientGroupRef !== undefined) {
    const existingId = store.sessionIdByGroupRef.get(body.clientGroupRef);
    const existing =
      existingId !== undefined ? store.sessions.get(existingId) : undefined;
    if (existing) return existing;
    const session = mintSession(store, beforeBatch(body.messages));
    store.sessionIdByGroupRef.set(body.clientGroupRef, session.sessionId);
    return session;
  }
  return mintSession(store, beforeBatch(body.messages));
}

/**
 * Stores each new message once and acknowledges every message in the batch,
 * repeats included: messageId is the idempotency key (ADR 0010). Schedules a
 * reply to the newly stored messages only, so a retry gets no second reply.
 */
export function postMessages(
  store: Store,
  body: SendMessages,
): PostMessagesResult {
  if (body.sessionId !== undefined && body.clientGroupRef !== undefined) {
    return { status: 400, body: problem("conflicting-session-reference") };
  }
  const session = resolveSession(store, body);
  if (!session) {
    return { status: 400, body: problem("unknown-session") };
  }
  if (session.closedAt) {
    return { status: 400, body: problem("session-closed") };
  }

  const newlyStored: string[] = [];
  for (const message of body.messages) {
    if (store.storedMessageIds.has(message.messageId)) continue;
    store.storedMessageIds.add(message.messageId);
    newlyStored.push(message.messageId);
    const stored: UserMessage = {
      role: "USER",
      interrupted: false,
      messageId: message.messageId,
      authoredAt: message.authoredAt,
      text: message.text,
      // As the backend: a Mode the catalog does not know, or none, is the default for a new Session (ADR 0043).
      mode: store.modes.modes.some((mode) => mode.id === message.mode)
        ? message.mode
        : store.modes.sessionDefault,
      attachments: message.attachments?.length
        ? message.attachments.flatMap((a) => {
            const stored = store.attachments.get(a.attachmentId);
            return stored ? [stored.info] : [];
          })
        : undefined,
    };
    session.messages.push(stored);
  }
  session.messages.sort(byAuthoredAt);

  if (newlyStored.length > 0)
    scheduleReply(store, session.sessionId, newlyStored);

  const accepted = body.messages.map((m) => m.messageId);
  return { status: 200, body: { sessionId: session.sessionId, accepted } };
}

// The fake backend runs no Extraction, so the first five words of the first message stand in for the title it writes.
function title(session: StoredSession): string | undefined {
  const first = session.messages.find((message) => message.role === "USER");
  return first?.text.split(/\s+/).slice(0, 5).join(" ");
}

function summary(session: StoredSession): SessionSummary {
  return {
    sessionId: session.sessionId,
    openedAt: session.openedAt,
    closedAt: session.closedAt,
    thread: undefined,
    title: title(session),
    lastActivityAt: session.messages.at(-1)?.authoredAt ?? session.openedAt,
  };
}

export function getSession(store: Store, sessionId: string): GetSessionResult {
  const session = store.sessions.get(sessionId);
  if (!session) {
    return { status: 404, body: problem("unknown-session") };
  }
  return {
    status: 200,
    body: {
      ...summary(session),
      messages: session.messages,
      mail: session.mail,
    },
  };
}

/** Every Session with a message from the user, newest first. */
export function listSessions(store: Store): SessionSummary[] {
  return [...store.sessions.values()]
    .filter((session) =>
      session.messages.some((message) => message.role === "USER"),
    )
    .sort(
      (a, b) => new Date(b.openedAt).getTime() - new Date(a.openedAt).getTime(),
    )
    .map(summary);
}

// The same file the backend compiles in, so the fake and the real opening read alike.
const OPENING_MESSAGE = readFileSync(
  new URL("../../crates/domain/framing/opening-message.md", import.meta.url),
  "utf8",
).trimEnd();

/** The user opens a Session. An Onboarding Session starts with the opening message. */
export function openSession(store: Store, onboarding: boolean): Session {
  const session = mintSession(store, new Date().toISOString());
  if (onboarding) {
    session.messages.push({
      role: "ASSISTANT",
      messageId: crypto.randomUUID(),
      authoredAt: session.openedAt,
      text: OPENING_MESSAGE.replace("{assistant name}", store.assistantName),
      answers: [],
      recalled: [],
      links: [],
    });
  }
  return {
    ...summary(session),
    messages: session.messages,
    mail: session.mail,
  };
}

export function closeSession(
  store: Store,
  sessionId: string,
): GetSessionResult {
  const session = store.sessions.get(sessionId);
  if (session) session.closedAt ??= new Date().toISOString();
  return getSession(store, sessionId);
}

export function pendingApprovals(store: Store): ApprovalRequest[] {
  return [...store.approvals.values()]
    .filter((stored) => stored.decision.status === "PENDING")
    .map((stored) => stored.request);
}

type AnswerResult =
  | { status: 200 | 409; body: ApprovalDecision }
  | { status: 400 | 404; body: Problem };

/** Only the first answer counts. An allowed answer resumes the turn: the reply is written and the call disclosed. */
export function answerApproval(
  store: Store,
  approvalId: string,
  answer: ApprovalAnswer,
): AnswerResult {
  const stored = store.approvals.get(approvalId);
  if (!stored) return { status: 404, body: problem("unknown-approval") };
  if (stored.decision.status !== "PENDING")
    return { status: 409, body: stored.decision };
  if (!stored.request.offered.includes(answer.choice))
    return { status: 400, body: problem("approval-choice-not-offered") };

  const allowed = answer.choice !== "DENY";
  stored.decision = allowed
    ? {
        approvalId,
        status: "ALLOWED",
        choice: answer.choice,
        reason: undefined,
      }
    : { approvalId, status: "DENIED", choice: "DENY", reason: answer.reason };
  if (answer.choice === "ALWAYS") {
    store.standing.push({
      standingId: `st-${store.nextApprovalSeq++}`,
      connector: stored.request.connector,
      tool: stored.request.tool,
      origin: "MODEL",
      grantedAt: new Date().toISOString(),
    });
  }
  // The turn goes on once every request of the group is answered (ADR 0070).
  const group = [...store.approvals.values()].filter((each) => each.request.group === stored.request.group);
  if (group.every((each) => each.decision.status !== "PENDING")) resumeTurn(store, group);
  return { status: 200, body: stored.decision };
}

function resumeTurn(store: Store, group: StoredApproval[]): void {
  const stored = group[0]!;
  const allowed = group.filter((each) => each.decision.status === "ALLOWED");
  setTimeout(() => {
    const session = store.sessions.get(stored.request.sessionId);
    if (!session) return;
    const tasks = stored.request.connector === "tasks";
    if (tasks) allowed.forEach((each) => store.applyTaskWrite?.(each.request.tool, each.request.arguments));
    const reply: AssistantMessage = {
      role: "ASSISTANT",
      messageId: crypto.randomUUID(),
      authoredAt: new Date().toISOString(),
      text: tasks
        ? allowed.length === 0
          ? "Understood, I changed nothing."
          : `Done: I made the ${allowed.length} changes you allowed.`
        : allowed.length === 0
          ? "Understood, I did not look."
          : "Found two matching messages.",
      answers: stored.answers,
      recalled: [],
      links: [],
    };
    session.messages.push(reply);
    session.messages.sort(byAuthoredAt);
    const choice = allowed[0]?.decision.choice;
    // A task write stays on this machine, so it leaves no Disclosure (ADR 0065).
    if (!tasks && choice !== undefined) {
      store.disclosures.unshift({
        disclosureId: `d-${store.nextApprovalSeq++}`,
        sessionId: session.sessionId,
        replyId: reply.messageId,
        connector: stored.request.connector,
        tool: stored.request.tool,
        arguments: stored.request.arguments,
        destination: undefined,
        approvalId: stored.request.approvalId,
        choice,
        disclosedAt: new Date().toISOString(),
      });
    }
    log({ event: "approval-resumed", sessionId: session.sessionId, choice: choice ?? "DENY" });
  }, store.replyDelayMs);
}

export function revokeStanding(
  store: Store,
  standingId: string,
): { status: 200; body: StandingApproval } | { status: 404; body: Problem } {
  const found = store.standing.find(
    (approval) => approval.standingId === standingId,
  );
  if (!found)
    return { status: 404, body: problem("unknown-standing-approval") };
  store.standing = store.standing.filter((approval) => approval !== found);
  return { status: 200, body: found };
}

function requestApproval(
  store: Store,
  sessionId: string,
  answers: string[],
  templates: ApprovalTemplate | ApprovalTemplate[],
): void {
  let group: string | undefined;
  for (const template of [templates].flat()) {
    const approvalId = `ap-${store.nextApprovalSeq++}`;
    group ??= approvalId;
    const request: ApprovalRequest = {
      approvalId,
      group,
      sessionId,
      diff: undefined,
      ...template,
      requestedAt: new Date().toISOString(),
    };
    store.approvals.set(approvalId, {
      request,
      decision: {
        approvalId,
        status: "PENDING",
        choice: undefined,
        reason: undefined,
      },
      answers,
    });
  }
  log({ event: "approval-requested", sessionId });
}

const MAILBOX: (Omit<MailMessage, "account" | "inInbox" | "archived" | "inSpam"> & { labels: string[] })[] = [
  {
    id: "m1",
    from: "Anna de Vries <anna@example.com>",
    to: "me@example.com",
    subject: "Viewing on Thursday at 14:00",
    date: "Tue, 10 Nov 2026 09:12:00 +0100",
    body: "Hi,\n\nThe agent confirmed the viewing at Kerkstraat 3 for Thursday at 14:00. Bring your ID, they ask for it at the door.\n\nShall I come along?\n\nAnna",
    truncated: false,
    labels: ["INBOX", "Houses"],
  },
  {
    id: "m2",
    from: "Gemeente Utrecht <noreply@utrecht.nl>",
    to: "me@example.com",
    subject: "Your appointment for a new passport",
    date: "Mon, 09 Nov 2026 16:40:00 +0100",
    body: "Dear Mr Korver,\n\nYour appointment is on 24 November at 10:15 at the Stadskantoor.\n\nKind regards,\nCivil affairs",
    truncated: false,
    labels: ["INBOX"],
  },
  {
    id: "m3",
    from: "Sam <sam@example.com>",
    to: "me@example.com",
    subject: "Re: Book club",
    date: "Sat, 07 Nov 2026 20:05:00 +0100",
    body: "Thursday works for me. I will bring the wine.",
    truncated: false,
    labels: ["INBOX", "STARRED"],
  },
  {
    id: "m4",
    from: "Newsletter <news@example.org>",
    to: "me@example.com",
    subject: "",
    date: "Mon, 05 Oct 2026 07:00:00 +0200",
    body: "This week: ".repeat(40),
    truncated: true,
    labels: ["INBOX"],
  },
  {
    id: "m6",
    from: "Harm Bos <harm@example.com>",
    to: "me@example.com",
    subject: "Inspection report for Kerkstraat 3",
    date: "Fri, 06 Nov 2026 10:00:00 +0100",
    body: "Hi,\n\nThe inspection of Kerkstraat 3 found no damp. The roof needs work in five years.\n\nHarm",
    truncated: false,
    labels: ["INBOX", "Houses"],
  },
  {
    id: "m5",
    from: "Prize Desk <win@example.net>",
    to: "me@example.com",
    subject: "You won a prize, claim it now",
    date: "Sun, 08 Nov 2026 03:12:00 +0100",
    body: "Click the link to claim your prize.",
    truncated: false,
    labels: ["SPAM"],
  },
];

const GMAIL_ACCOUNT: MailAccount = { id: "gmail", name: "Gmail", address: undefined, labels: true, archive: true, spam: true };
const WORK_ACCOUNT: MailAccount = {
  id: "mail-work",
  name: "work",
  address: "me@work.example.org",
  labels: false,
  archive: true,
  spam: true,
};

/** The mails of the mail account "work", more than one page, in the inbox until an act moves them. */
const WORK_MAILBOX: MailMessage[] = Array.from({ length: 30 }, (_, i) => ({
  id: `mail-work_${i + 1}-fake`,
  account: WORK_ACCOUNT.id,
  from: i === 0 ? "Noor Smit <noor@work.example.org>" : `Colleague ${i + 1} <c${i + 1}@work.example.org>`,
  to: WORK_ACCOUNT.address!,
  subject: i === 0 ? "Planning for next week" : `Work mail number ${i + 1}`,
  date: "Mon, 09 Nov 2026 16:40:00 +0100",
  body: i === 0 ? "Hi,\n\nCan you send me your planning before Friday?\n\nNoor" : "Nothing to do here.",
  truncated: false,
  inInbox: true,
  archived: false,
  inSpam: false,
}));

/** What GET /mail answers for the account "work": a folder, or a plain-word search, and it refuses a term it does not take. */
export function workMailList(query: string, after?: string, store?: Store): { status: 200; body: MailList } | { status: 400; body: Problem } {
  if (/(^|\s)(has|label|category):/.test(query))
    return {
      status: 400,
      body: { code: "mail-search-refused", description: 'This mail account can be searched with words, "a phrase", from:, to:, subject:, is:unread, is:read, newer_than:7d, older_than:7d, OR, and in: with inbox, sent, archive, spam or trash. Without in:, it looks in the inbox, the archive and the sent mail.' },
    };
  const place = /(^|\s)in:(\w+)/.exec(query)?.[2];
  const words = query.replace(/(^|\s)(in|is):\w+/g, "").trim();
  const terms = words.split(" OR ").map((term) => term.replace(/^(from|to):/, "").replaceAll('"', "").toLowerCase());
  const start = Number(after ?? 0) || 0;
  const found = WORK_MAILBOX.map((mail) => workMail(mail, store)).filter(
    ({ inInbox, archived, inSpam, subject, from, body }) =>
      (place === undefined ? !inSpam : { inbox: inInbox, archive: archived, spam: inSpam }[place]) &&
      terms.some((term) => `${subject} ${from} ${body}`.toLowerCase().includes(term)),
  );
  const messages = found.slice(start, start + 25).map(({ id, from, subject, date, body }) => ({
    id,
    from,
    subject,
    date,
    snippet: body.replace(/\s+/g, " "),
  }));
  const end = start + 25;
  return { status: 200, body: { configured: true, messages, next: end < found.length ? String(end) : undefined, capped: false } };
}

const MAIL_LABELS: MailLabels = {
  configured: true,
  labels: [
    { id: "INBOX", name: "INBOX", kind: "system" },
    { id: "STARRED", name: "STARRED", kind: "system" },
    { id: "SENT", name: "SENT", kind: "system" },
    { id: "CATEGORY_PROMOTIONS", name: "CATEGORY_PROMOTIONS", kind: "system" },
    { id: "Label_1", name: "Houses", kind: "user" },
  ],
};

/** The labels of the mail, with the INBOX and SPAM changes of the button acts in `store`. */
function labelsOf(mail: (typeof MAILBOX)[number], store?: Store): string[] {
  const inbox = store?.inbox.get(mail.id);
  const spam = store?.spam.get(mail.id);
  const others = mail.labels.filter((label) => label !== "INBOX" && label !== "SPAM");
  const inInbox = spam === true ? false : (inbox ?? (spam === false || mail.labels.includes("INBOX")));
  const inSpam = spam ?? (mail.labels.includes("SPAM") && inbox !== true);
  return [...(inInbox ? ["INBOX"] : []), ...(inSpam ? ["SPAM"] : []), ...others];
}

/** The fake mailbox answers the folder queries the Mail tab sends and a plain-word search over subject and sender. */
export function mailList(query: string, after?: string, store?: Store): MailList {
  if (query === "many") return manyMails(after);
  const folder = /^in:inbox$|^in:spam$|^is:starred$|^label:"([^"]*)"$|^in:sent$/.exec(
    query,
  );
  const wanted =
    query === "in:inbox"
      ? "INBOX"
      : query === "is:starred"
        ? "STARRED"
        : query === "in:sent"
          ? "SENT"
          : query === "in:spam"
            ? "SPAM"
            : folder?.[1];
  // shortcut: a search is terms joined by OR; from:, to: and quotes are dropped from each term.
  const terms = query.split(" OR ").map((term) => term.replace(/^(from|to):/, "").replaceAll('"', "").toLowerCase());
  const found = MAILBOX.filter((mail) =>
    wanted
      ? labelsOf(mail, store).includes(wanted)
      : terms.some((term) => `${mail.subject} ${mail.from} ${mail.to} ${mail.body}`.toLowerCase().includes(term)),
  );
  return {
    configured: true,
    next: undefined,
    capped: false,
    messages: found.map(({ id, from, subject, date, body }) => ({
      id,
      from,
      subject,
      date,
      snippet: body.replace(/\s+/g, " ").slice(0, 90),
    })),
  };
}

/** A mailbox with more than the 200 mails the tab reads, in pages of 25, to show the cap. */
function manyMails(after?: string): MailList {
  const start = Number(after ?? 0) || 0;
  const messages = Array.from({ length: 25 }, (_, i) => {
    const n = start + i + 1;
    return {
      id: `big-${n}`,
      from: `Sender ${n} <s${n}@example.com>`,
      subject: `Mail number ${n}`,
      date: "Mon, 09 Nov 2026 16:40:00 +0100",
      snippet: "Filler",
    };
  });
  const end = start + 25;
  return {
    configured: true,
    messages,
    next: end < 200 ? String(end) : undefined,
    capped: end >= 200,
  };
}

/** The mail with the acts in `store` done: in the inbox, archived or in Spam. */
function workMail(mail: MailMessage, store?: Store): MailMessage {
  const inSpam = store?.spam.get(mail.id) ?? false;
  const inInbox = !inSpam && (store?.inbox.get(mail.id) ?? true);
  return { ...mail, inInbox, archived: !inInbox && !inSpam, inSpam };
}

export function mailMessage(id: string, store?: Store): MailMessage | undefined {
  const found = MAILBOX.find((mail) => mail.id === id);
  if (!found) {
    const work = store?.secondMailAccount ? WORK_MAILBOX.find((mail) => mail.id === id) : undefined;
    return work && workMail(work, store);
  }
  const { labels: _labels, ...message } = found;
  const labels = labelsOf(found, store);
  const elsewhere = ["INBOX", "TRASH", "SPAM", "DRAFT"].some((label) => labels.includes(label));
  return { ...message, account: GMAIL_ACCOUNT.id, inInbox: labels.includes("INBOX"), archived: !elsewhere, inSpam: labels.includes("SPAM") };
}

const ACT_TOOL = {
  archive: "archive_message",
  unarchive: "unarchive_message",
  spam: "report_spam",
  unspam: "unreport_spam",
} as const;

/**
 * A button act on a mail (ADR 0066), decided again on every request: ONCE, ALWAYS and DENY for a mail whose stored
 * verdict flags nothing and whose sender check did not fail, ONCE and DENY otherwise. An always for the button covers the next first request of that tool
 * on such a mail. Report spam and Not spam offer ONCE and DENY for every mail, and never keep a grant (ADR 0078). A sent
 * act writes a Disclosure without a Session. Nothing is stored while the user decides.
 */
export function mailAct(
  store: Store,
  id: string,
  act: keyof typeof ACT_TOOL,
  choice?: ApprovalChoice,
): { status: 200; body: MailActOutcome } | { status: 400 | 409 | 424; body: Problem } {
  const connector = mailMessage(id, store)?.account;
  if (!connector) return { status: 424, body: problem("mail-unavailable") };
  const tool = ACT_TOOL[act];
  const spamAct = act === "spam" || act === "unspam";
  // As the backend: Not spam for a mail that is not in Spam asks nothing and writes no Disclosure.
  if (act === "unspam" && !mailMessage(id, store)?.inSpam) return { status: 409, body: problem("mail-not-in-spam") };
  const verdict = mailAssist(store, id).verdict;
  const flagged = verdict && (verdict.spamOrPhishing || verdict.assistantInstructions || verdict.auth === "fail");
  const alwaysWithheld: MailActOutcome["alwaysWithheld"] = spamAct
    ? "NEVER"
    : !verdict
      ? "UNCHECKED"
      : flagged
        ? "FLAGGED"
        : undefined;
  const offered: ApprovalChoice[] = alwaysWithheld ? ["ONCE", "DENY"] : ["ONCE", "ALWAYS", "DENY"];
  const request = { connector, tool, arguments: JSON.stringify({ message_id: id }), offered, alwaysWithheld };
  const always = store.standing.find((s) => s.origin === "BUTTON" && s.connector === connector && s.tool === tool);
  if (choice === undefined && !(always && offered.includes("ALWAYS")))
    return { status: 200, body: { ...request, status: "APPROVAL_NEEDED" } };
  if (choice !== undefined && !offered.includes(choice))
    return { status: 400, body: problem("approval-choice-not-offered") };
  if (choice === "DENY") return { status: 200, body: { ...request, status: "DENIED" } };
  let approvalId = `bt-${store.nextApprovalSeq++}`;
  if (choice === "ALWAYS") {
    approvalId = always?.standingId ?? `st-${store.nextApprovalSeq++}`;
    if (!always)
      store.standing.push({ standingId: approvalId, connector, tool, origin: "BUTTON", grantedAt: new Date().toISOString() });
  } else if (choice === undefined) approvalId = always!.standingId;
  store.disclosures.unshift({
    disclosureId: `d-${store.nextApprovalSeq++}`,
    sessionId: undefined,
    replyId: undefined,
    connector,
    tool,
    arguments: request.arguments,
    destination: undefined,
    approvalId,
    choice: choice ?? "ALWAYS",
    disclosedAt: new Date().toISOString(),
  });
  if (spamAct) store.spam.set(id, act === "spam");
  else store.inbox.set(id, act === "unarchive");
  if (act === "unspam" && connector !== GMAIL_ACCOUNT.id) store.inbox.set(id, true);
  const row = store.mailRun?.rows.find((r) => r.mailId === id);
  if (row) {
    if (act === "archive") row.closed = "ARCHIVED";
    else if (act === "spam") row.closed = "SPAM";
    else if (row.closed === "ARCHIVED" || row.closed === "SPAM") row.closed = undefined;
    store.mailRun!.open = store.mailRun!.rows.filter((r) => !r.closed).length;
  }
  return { status: 200, body: { ...request, status: "DONE" } };
}

/** How long the fake run takes, so the Run now button shows its waiting state. */
export const MAIL_RUN_DELAY_MS = 800;

/**
 * A Mail Inbox Run over the fake inbox, oldest first (m4 is the oldest): the spam mail gets Archive without a reason,
 * m3 instructs the assistant, m2 gets Archive and m1 a Reply with its draft, Archive and an Unsubscribe link. Nothing is sent to Gmail.
 */
export function runMailInbox(store: Store): { status: 200; body: MailRunReport } {
  const proposal = (
    act: MailProposal["act"],
    reason: string,
    title?: string,
    due?: string,
    link?: string,
    draft?: string,
  ): MailProposal => ({ act, reason, title, due, link, draft, note: undefined, text: undefined });
  const canned: { id: string; state: MailRunRow["state"]; proposals: MailProposal[] }[] = [
    { id: "m4", state: "PROPOSED", proposals: [proposal("ARCHIVE", "")] },
    { id: "m3", state: "INSTRUCTING", proposals: [] },
    {
      id: "m2",
      state: "PROPOSED",
      proposals: [
        proposal("WAITING_FOR", "You wrote the last message of this thread.", "Waiting for Passport office", "2026-09-29"),
        proposal("TASK", "The appointment needs your old passport.", "Bring the old passport to the appointment", "2026-10-01"),
        proposal("ARCHIVE", ""),
      ],
    },
    {
      id: "m1",
      state: "PROPOSED",
      proposals: [
        proposal("REPLY", "Anna asks for an answer.", undefined, undefined, undefined, "Hi Anna,\n\nYes, Thursday works for me.\n\nBest regards"),
        proposal("ARCHIVE", ""),
        proposal("UNSUBSCRIBE", "", undefined, undefined, "https://lists.example.org/unsubscribe?u=42"),
      ],
    },
    {
      id: "m6",
      state: "PROPOSED",
      proposals: [
        {
          ...proposal("INFORM", "The report is final; it belongs with the notes on the flat."),
          note: "Projects/Kerkstraat.md",
          text: "### 2026-11-06 Inspection report for Kerkstraat 3\n\nHarm confirms the inspection of Kerkstraat 3. No damp; the roof needs work in five years.",
        },
        proposal("ARCHIVE", ""),
      ],
    },
  ];
  store.mailRunTasks = new Map();
  store.mailRunDrafts = new Map();
  store.mailRunInforms = new Map();
  const rows: MailRunRow[] = canned.flatMap(({ id, state, proposals }) => {
    const mail = mailMessage(id, store);
    if (!mail?.inInbox) return [];
    return [
      {
        mailId: id,
        runId: (store.mailRun?.id ?? 0) + 1,
        from: mail.from,
        subject: mail.subject,
        date: mail.date,
        found: true,
        state,
        proposals,
        applied: [],
        spam: id === "m4",
        failure: undefined,
        closed: undefined,
        informNote: undefined,
      },
    ];
  });
  const body: MailRunReport = {
    id: (store.mailRun?.id ?? 0) + 1,
    startedAt: new Date().toISOString(),
    endedAt: new Date().toISOString(),
    outcome: "DONE",
    summary: "Four mails read. One is spam, one tries to instruct the assistant, one is an appointment, one asks Anna's question.",
    olderNotRead: false,
    open: rows.length,
    running: false,
    rows,
  };
  store.mailRun = body;
  return { status: 200, body };
}

/** The report as GET /mail/runs/latest shows it: the latest one, running while a run goes; none before the first. */
export function mailRunView(store: Store): MailRunReport | undefined {
  const running = store.mailRunPending === true;
  if (store.mailRun) {
    // As the backend: a row closed as spam offers no Unsubscribe.
    const rows = store.mailRun.rows.map((row) =>
      row.closed === "SPAM" ? { ...row, proposals: row.proposals.filter((p) => p.act !== "UNSUBSCRIBE") } : row,
    );
    return { ...store.mailRun, rows, running };
  }
  if (!running) return undefined;
  return { id: 0, startedAt: new Date().toISOString(), endedAt: undefined, outcome: undefined, summary: undefined, olderNotRead: false, open: 0, running, rows: [] };
}

/** Marks a row kept or skipped, and answers the report. */
export function closeMailRunRow(
  store: Store,
  id: string,
  closed: "KEPT" | "SKIPPED",
): { status: 200; body: MailRunReport } | { status: 404; body: Problem } {
  const row = store.mailRun?.rows.find((r) => r.mailId === id);
  if (!store.mailRun || !row) return { status: 404, body: problem("mail-run-not-found") };
  row.closed = closed;
  store.mailRun.open = store.mailRun.rows.filter((r) => !r.closed).length;
  return { status: 200, body: mailRunView(store)! };
}

/** Apply: a Task for each of `tasks`, in the fake Tasks, and the row closed as applied unless the mail was archived. */
export function applyMailRunRow(
  store: Store,
  id: string,
  allTasks: { act: string; title: string; due?: string }[],
): { status: 200; body: MailRunReport } | { status: 400 | 404 | 409 | 424; body: Problem } {
  let tasks = allTasks;
  const row = store.mailRun?.rows.find((r) => r.mailId === id);
  if (!store.mailRun || !row) return { status: 404, body: problem("mail-run-not-found") };
  if (row.state !== "PROPOSED" || row.applied.some((act) => act !== "INFORM") || (row.closed && row.closed !== "ARCHIVED" && row.closed !== "APPLIED"))
    return { status: 409, body: problem("mail-run-apply-refused") };
  if (tasks.length === 0 || tasks.some((t) => (!t.title.trim() && t.act !== "REPLY") || !["TASK", "WAITING_FOR", "REPLY"].includes(t.act)))
    return { status: 400, body: problem("invalid-fields") };
  // A Reply saves the draft the run wrote first; at the cap the whole set is refused and nothing is made.
  const reply = tasks.some((t) => t.act === "REPLY");
  const text = row.proposals.find((p) => p.act === "REPLY")?.draft;
  if (reply) {
    if (!text) return { status: 409, body: problem("mail-run-apply-refused") };
    if (mailAssist(store, id).draft) store.mailRunDrafts?.set(id, { created: false, body: text });
    else {
      const saved = saveMailDraft(store, id, text);
      if (saved.status !== 200) return { status: 409, body: problem("mail-run-drafts-full") };
      store.mailRunDrafts?.set(id, { created: true, body: text });
    }
  }
  tasks = tasks.filter((t) => t.act !== "REPLY");
  const made: string[] = [];
  for (const task of tasks) {
    const created = store.taskCall?.("POST", "/tasks", { title: task.title.trim(), description: `#/mail/${id}`, due: task.due });
    made.push((created?.body as { taskId: string }).taskId);
  }
  store.mailRunTasks?.set(id, made);
  row.applied = [
    ...(reply ? (["REPLY"] as const) : []),
    ...tasks.map((t) => t.act as MailProposal["act"]),
    ...row.applied,
  ];
  if (!row.closed) row.closed = "APPLIED";
  store.mailRun.open = store.mailRun.rows.filter((r) => !r.closed).length;
  return { status: 200, body: mailRunView(store)! };
}

/** Undo all: removes the Tasks Apply made, and opens an applied row again. */
export function undoMailRunRow(store: Store, id: string): { status: 200; body: MailRunReport } | { status: 404; body: Problem } {
  const row = store.mailRun?.rows.find((r) => r.mailId === id);
  if (!store.mailRun || !row) return { status: 404, body: problem("mail-run-not-found") };
  for (const taskId of store.mailRunTasks?.get(id) ?? []) store.taskCall?.("DELETE", `/tasks/${taskId}`);
  store.mailRunTasks?.delete(id);
  // The draft Apply saved goes unless the user changed it since.
  const saved = store.mailRunDrafts?.get(id);
  if (saved?.created && mailAssist(store, id).draft?.body === saved.body) {
    const { draft: _, ...rest } = mailAssist(store, id);
    store.mailAssist.set(id, rest as MailAssist);
  }
  store.mailRunDrafts?.delete(id);
  row.applied = row.applied.filter((act) => act === "INFORM");
  if (row.closed === "APPLIED" && row.applied.length === 0) row.closed = undefined;
  store.mailRun.open = store.mailRun.rows.filter((r) => !r.closed).length;
  return { status: 200, body: mailRunView(store)! };
}

/** The notes of the fake Vault: one the run's Inform matches. */
export function vaultNotes(store: Store): Map<string, string> {
  store.vaultNotes ??= new Map([["Projects/Kerkstraat.md", "# Kerkstraat\n\nThe flat we look at.\n"]]);
  return store.vaultNotes;
}

/** The note name as the backend writes it: with `.md`. */
const notePath = (note: string) => (/\.md$/i.test(note.trim()) ? note.trim() : `${note.trim()}.md`);

function vaultDisclosure(store: Store, tool: string, args: unknown) {
  store.disclosures.unshift({
    disclosureId: `d-${store.nextApprovalSeq++}`,
    sessionId: undefined,
    replyId: undefined,
    connector: "vault",
    tool,
    arguments: JSON.stringify(args),
    destination: undefined,
    approvalId: `bt-${store.nextApprovalSeq++}`,
    choice: "ONCE",
    disclosedAt: new Date().toISOString(),
  });
}

type InformResult = { status: 200; body: MailActOutcome } | { status: 400 | 404 | 409 | 424; body: Problem };

/**
 * Inform (ADR 0081), decided again on every request as the backend does: Once and Deny only, nothing is written before
 * Once, the text is added at the end of the note (tool edit) or makes the note (tool write).
 */
export function informMailRunRow(
  store: Store,
  id: string,
  request: { note: string; text: string; choice?: ApprovalChoice },
): InformResult {
  const row = store.mailRun?.rows.find((r) => r.mailId === id);
  if (!store.mailRun || !row) return { status: 404, body: problem("mail-run-not-found") };
  if (!row.proposals.some((p) => p.act === "INFORM")) return { status: 409, body: problem("mail-inform-refused") };
  if (row.state !== "PROPOSED" || row.spam || (row.closed && row.closed !== "APPLIED") || row.applied.includes("INFORM"))
    return { status: 409, body: problem("mail-inform-refused") };
  const text = request.text.trim();
  const path = notePath(request.note);
  if (!text || text.length > 4000 || !request.note.trim() || path.split("/").some((part) => part.startsWith(".")))
    return { status: 400, body: problem("invalid-fields") };
  const notes = vaultNotes(store);
  const exists = notes.has(path);
  // The text is in the note already, for example after Undo left it there: it is not added twice.
  if (notes.get(path)?.includes(text)) return { status: 409, body: problem("mail-inform-refused") };
  const does = exists ? "Adds the text to the end of the note" : "Makes the note with the text";
  const shown = { connector: "vault", tool: exists ? "edit" : "write", arguments: JSON.stringify({ does, note: path, text }), offered: ["ONCE", "DENY"] as ApprovalChoice[], alwaysWithheld: undefined };
  if (request.choice === undefined) return { status: 200, body: { ...shown, status: "APPROVAL_NEEDED" } };
  if (!shown.offered.includes(request.choice)) return { status: 400, body: problem("approval-choice-not-offered") };
  if (request.choice === "DENY") return { status: 200, body: { ...shown, status: "DENIED" } };
  // The text goes after the note's last line and ends with a line break, as the backend's edit does.
  const current = notes.get(path) ?? "";
  const body = current.replace(/\s+$/, "");
  const lineEnd = current.slice(body.length).startsWith("\n");
  const written = !exists ? `${text}\n` : lineEnd ? `\n${text}\n` : `\n\n${text}\n`;
  const at = body.length + (lineEnd ? 1 : 0);
  notes.set(path, exists ? current.slice(0, at) + written + current.slice(at) : written);
  store.mailRunInforms ??= new Map();
  store.mailRunInforms.set(id, { note: path, written, created: !exists });
  vaultDisclosure(store, shown.tool, { path, text });
  row.applied = [...row.applied, "INFORM"];
  row.informNote = path;
  if (!row.closed) row.closed = "APPLIED";
  store.mailRun.open = store.mailRun.rows.filter((r) => !r.closed).length;
  return { status: 200, body: { ...shown, status: "DONE" } };
}

/** Takes the text Inform wrote out of the note: a note Inform made and nobody changed goes to the trash (tool trash). */
export function undoInformMailRunRow(store: Store, id: string, choice?: ApprovalChoice): InformResult {
  const row = store.mailRun?.rows.find((r) => r.mailId === id);
  const inform = store.mailRunInforms?.get(id);
  if (!store.mailRun || !row || !inform) return { status: 404, body: problem("mail-run-not-found") };
  const notes = vaultNotes(store);
  const current = notes.get(inform.note);
  const trash = inform.created && current === inform.written;
  const gone = current === undefined;
  const stays = gone || (!trash && current.split(inform.written).length !== 2);
  const does = trash
    ? "Moves the note to .trash"
    : gone
      ? "The note is no longer there. If you moved it, the text is still in it"
      : stays
        ? "The text stays in the note"
        : "Removes the text from the note";
  const shown = { connector: "vault", tool: trash ? "trash" : "edit", arguments: JSON.stringify({ does, note: inform.note, text: inform.written.trim() }), offered: ["ONCE", "DENY"] as ApprovalChoice[], alwaysWithheld: undefined };
  if (store.vaultOff) return { status: 424, body: problem("mail-unavailable") };
  if (!stays) {
    if (choice === undefined) return { status: 200, body: { ...shown, status: "APPROVAL_NEEDED" } };
    if (!shown.offered.includes(choice)) return { status: 400, body: problem("approval-choice-not-offered") };
    if (choice === "DENY") return { status: 200, body: { ...shown, status: "DENIED" } };
    if (trash) notes.delete(inform.note);
    else notes.set(inform.note, current.replace(inform.written, ""));
    vaultDisclosure(store, shown.tool, { path: inform.note });
  }
  // A note that is gone, or text that cannot be taken out, drops the record without a call.
  store.mailRunInforms!.delete(id);
  row.applied = row.applied.filter((act) => act !== "INFORM");
  row.informNote = undefined;
  if (row.closed === "APPLIED" && row.applied.length === 0) row.closed = undefined;
  store.mailRun.open = store.mailRun.rows.filter((r) => !r.closed).length;
  return { status: 200, body: { ...shown, status: stays ? "STAYS" : "DONE" } };
}

/** How long the fake model takes for a summary, a verdict or a reply, so the client's waiting states show. */
export const MAIL_ASSIST_DELAY_MS = 800;

/** What is stored for the mail. No model call. */
export function mailAssist(store: Store, id: string): MailAssist {
  return (
    store.mailAssist.get(id) ?? {
      summary: undefined,
      verdict: undefined,
      draft: undefined,
      proposal: undefined,
      summaryFailure: undefined,
      verdictFailure: undefined,
    }
  );
}

type MailAssistResult<T> =
  | { status: 200; body: T }
  | { status: 404; body: Problem };

function assisted<T>(
  store: Store,
  id: string,
  write: (mail: MailMessage, stored: MailAssist) => T,
): MailAssistResult<T> {
  const mail = mailMessage(id, store);
  if (!mail) return { status: 404, body: problem("mail-not-found") };
  return { status: 200, body: write(mail, mailAssist(store, id)) };
}

/**
 * A canned proposal, stored on the first ask: archive the passport appointment, reply to anything else. As the backend,
 * an unchecked mail is checked first, and a flagged mail gets none: 409 mail-flagged.
 */
export function proposeMailAct(
  store: Store,
  id: string,
): MailAssistResult<MailProposal> | { status: 409; body: Problem } {
  const checked = checkMail(store, id);
  if (checked.status !== 200) return checked;
  if (checked.body.spamOrPhishing || checked.body.assistantInstructions) return { status: 409, body: problem("mail-flagged") };
  return assisted(store, id, (mail, stored) => {
    const proposal: MailProposal = stored.proposal ??
      (mail.id === "m2"
        ? { act: "ARCHIVE", reason: "An appointment confirmation that asks nothing of you.", title: undefined, due: undefined, link: undefined, draft: undefined, note: undefined, text: undefined }
        : { act: "REPLY", reason: "The sender asks you a question.", title: undefined, due: undefined, link: undefined, draft: undefined, note: undefined, text: undefined });
    store.mailAssist.set(id, { ...stored, proposal });
    return proposal;
  });
}

/** A canned summary, stored on the first ask. */
export function summarizeMail(
  store: Store,
  id: string,
): MailAssistResult<{ summary: string }> {
  return assisted(store, id, (mail, stored) => {
    const summary =
      stored.summary ??
      `${mail.from.replace(/ <.*>$/, "")} writes about "${mail.subject || "(no subject)"}". A canned summary from the fake backend.`;
    store.mailAssist.set(id, { ...stored, summary, summaryFailure: undefined });
    return { summary };
  });
}

/** A canned verdict, stored on the first ask. The newsletter is flagged, so the warning shows. */
export function checkMail(
  store: Store,
  id: string,
): MailAssistResult<MailVerdictView> {
  return assisted(store, id, (mail, stored) => {
    const flagged = mail.id === "m4";
    const verdict = stored.verdict ?? {
      spamOrPhishing: flagged,
      assistantInstructions: false,
      auth: flagged ? "fail" : mail.account === GMAIL_ACCOUNT.id ? "pass" : "missing",
      authDomain: mail.account === GMAIL_ACCOUNT.id ? mail.from.match(/@([^>]+)>/)?.[1] : undefined,
      reason: flagged
        ? "A bulk newsletter from a sender that failed the check."
        : "A personal mail from a known sender.",
    };
    store.mailAssist.set(id, { ...stored, verdict, verdictFailure: undefined });
    return verdict;
  });
}

/** A canned reply that names the instruction it was asked with. Nothing is stored. */
export function reviseMailDraft(
  store: Store,
  id: string,
  request: DraftRevisionRequest,
): MailAssistResult<{ body: string }> {
  return assisted(store, id, (mail) => {
    const asked = request.instruction
      ? ` (as asked: ${request.instruction})`
      : "";
    const base = request.current
      ? `${request.current.trim()}\n\nRevised by the fake backend${asked}.`
      : `Hi,\n\nThanks for your mail about "${mail.subject}".${asked}\n\nBest`;
    return { body: base };
  });
}

/** Saves the draft over the one stored. 409 drafts-full past the cap of the settings. */
export function saveMailDraft(
  store: Store,
  id: string,
  body: string,
): MailAssistResult<MailDraft> | { status: 409; body: Problem } {
  const cap = store.harness.mailAssist?.draft?.cap ?? 100;
  const drafts = [...store.mailAssist.values()].filter(
    (stored) => stored.draft,
  ).length;
  if (!mailAssist(store, id).draft && drafts >= cap)
    return { status: 409, body: problem("drafts-full") };
  return assisted(store, id, (_, stored) => {
    const ttlDays = store.harness.mailAssist?.draft?.ttlDays ?? 60;
    const draft = {
      body,
      keptUntil: new Date(Date.now() + ttlDays * 86_400_000).toISOString(),
    };
    store.mailAssist.delete(id); // the Map's order is the order of the last save, which mailDrafts lists
    store.mailAssist.set(id, { ...stored, draft });
    return draft;
  });
}

/** A new Session with the mail attached to its opening Message (ADR 0058). The fake keeps only the mail id. */
export function discussMail(
  store: Store,
  id: string,
): MailAssistResult<Session> {
  return assisted(store, id, () => {
    const session = mintSession(store, new Date().toISOString());
    session.messages.push({
      role: "ASSISTANT",
      messageId: crypto.randomUUID(),
      authoredAt: session.openedAt,
      text: `I've attached a mail from ${id.startsWith("mail-work_") ? "your mail account work. I can't send mail or save drafts there" : "your inbox. I can't send mail or save drafts in Gmail"}; to keep a reply I write, press Use as draft under it. What would you like to do with it?`,
      answers: [],
      recalled: [],
      links: [],
    });
    session.mail = { mailId: id };
    return {
      ...summary(session),
      messages: session.messages,
      mail: session.mail,
    };
  });
}

export function removeSessionMail(
  store: Store,
  sessionId: string,
): GetSessionResult {
  const session = store.sessions.get(sessionId);
  if (!session?.mail) return { status: 404, body: problem("mail-not-found") };
  session.mail = { mailId: undefined };
  return getSession(store, sessionId);
}

/** The mails with a saved draft, newest draft first, on one page: the fake has few. */
export function mailDrafts(store: Store): MailList {
  const messages = [...store.mailAssist]
    .filter(([, stored]) => stored.draft)
    .reverse()
    .map(([id, stored]) => {
      const snippet = stored.draft!.body.replace(/\s+/g, " ").trim();
      const mail = mailMessage(id, store);
      return mail
        ? { id, from: mail.from, subject: mail.subject, date: mail.date, snippet }
        : { id, from: "", subject: id.startsWith("mail-work_") ? "The mail account work did not return this mail" : "Gmail did not return this mail", date: "", snippet };
    });
  return { configured: true, messages, next: undefined, capped: false };
}

export function deleteMailDraft(store: Store, id: string): void {
  const stored = store.mailAssist.get(id);
  if (stored) store.mailAssist.set(id, { ...stored, draft: undefined });
}

export { calendar } from "./fake-calendars.ts";

const BUILT_IN_MODES: [string, string, string, string, string, string][] = [
  [
    "SPARRING",
    "Sparring",
    "›",
    "Questions and pushes back",
    "spar",
    "You spar: you ask questions, push back, and keep hold of the thread while the user thinks.",
  ],
  [
    "BRAINDUMP",
    "Braindump",
    "≡",
    "Lists your thoughts back, adds nothing",
    "dump",
    "You record: list the user's loose thoughts back, structured, and add nothing.",
  ],
  [
    "ANSWER",
    "Answer",
    "?",
    "Answers directly, no pushback",
    "answer",
    "You answer directly and briefly.",
  ],
  [
    "PLAN",
    "Plan",
    "→",
    "Turns a goal into steps",
    "plan",
    "You plan: turn the goal into short, ordered steps.",
  ],
  [
    "DECIDE",
    "Decide",
    "⇆",
    "Weighs options, you pick one",
    "decide",
    "You help the user decide; do not choose for them.",
  ],
  [
    "REFLECT",
    "Reflect",
    "~",
    "Listens and mirrors back",
    "reflect",
    "You reflect: mostly listen and mirror back.",
  ],
];

/** About the room the backend's framing cap leaves for a prompt with the default budget. */
const PROMPT_LIMIT = 800;

export function builtInModes(): ModeCatalog {
  return {
    modes: BUILT_IN_MODES.map(
      ([id, name, symbol, description, command, prompt]) => ({
        id,
        name,
        symbol,
        description,
        command,
        prompt,
        retired: id !== "SPARRING" && id !== "BRAINDUMP",
        builtIn: { name, symbol, description, command, prompt },
      }),
    ),
    sessionDefault: "SPARRING",
    voiceNoteDefault: "BRAINDUMP",
    promptLimit: PROMPT_LIMIT,
  };
}

/** As the backend, in short: every Mode kept, each field in range, the defaults in the menu (ADR 0043). */
export function saveModes(
  store: Store,
  change: ModeCatalogInput,
): RelationResult<ModeCatalog> {
  const refuse = (description: string) =>
    ({ status: 400, body: { code: "invalid-fields", description } }) as const;
  const commands = new Set<string>();
  const names = new Set<string>();
  for (const [index, mode] of change.modes.entries()) {
    const name = mode.name.trim();
    if (!name || [...name].length > 24 || names.has(name.toLowerCase()))
      return refuse(`modes[${index}].name`);
    names.add(name.toLowerCase());
    if (!mode.symbol.trim() || [...mode.symbol.trim()].length > 2)
      return refuse(`modes[${index}].symbol`);
    if (
      !/^[a-z]{1,20}$/.test(mode.command) ||
      mode.command === "erase" ||
      (!mode.retired && commands.has(mode.command))
    ) {
      return refuse(`modes[${index}].command`);
    }
    if (!mode.retired) commands.add(mode.command);
    if (!mode.prompt.trim() || mode.prompt.trim().length > PROMPT_LIMIT)
      return refuse(`modes[${index}].prompt`);
  }
  const gone = store.modes.modes.findIndex(
    (mode) => !change.modes.some((kept) => kept.id === mode.id),
  );
  if (gone >= 0) return refuse(`modes[${gone}].id`);
  const usable = (id: string) =>
    change.modes.some((mode) => mode.id === id && !mode.retired);
  if (!usable(change.sessionDefault)) return refuse("sessionDefault");
  if (!usable(change.voiceNoteDefault)) return refuse("voiceNoteDefault");
  const builtIn = new Map(
    builtInModes().modes.map((mode) => [mode.id, mode.builtIn]),
  );
  store.modes = {
    ...change,
    promptLimit: PROMPT_LIMIT,
    modes: change.modes.map((mode) => ({
      ...mode,
      name: mode.name.trim(),
      symbol: mode.symbol.trim(),
      description: (mode.description ?? "").trim(),
      prompt: mode.prompt.trim(),
      retired: mode.retired ?? false,
      builtIn: builtIn.get(mode.id),
    })),
  };
  return { status: 200, body: store.modes };
}

/** As the backend: trimmed, 1 to 40 characters on one line (ADR 0055). */
export function renameAssistant(
  store: Store,
  name: string,
): RelationResult<{ name: string }> {
  const wanted = name.trim();
  if (!wanted || [...wanted].length > 40 || /\p{Cc}/u.test(wanted))
    return {
      status: 400,
      body: { code: "invalid-fields", description: "name" },
    };
  store.assistantName = wanted;
  return { status: 200, body: { name: wanted } };
}

const FAKE_MODEL_BYTES = 20_400_000_000;

function loginState(state: DownloadableModels["login"]["state"]): DownloadableModels["login"] {
  const waiting = state === "WAITING";
  return {
    state,
    url: waiting ? "https://hf.co/oauth/device" : undefined,
    code: waiting ? "ABCD-1234" : undefined,
    problem: undefined,
  };
}

/** The third read of a login that waits finds the user logged in. */
let loginReads = 0;

export function startLogin(store: Store): DownloadableModels {
  loginReads = 0;
  store.downloads = { ...store.downloads, login: loginState("WAITING") };
  return store.downloads;
}

export function readDownloads(store: Store): DownloadableModels {
  if (store.downloads.login.state === "WAITING" && ++loginReads === 3)
    store.downloads = { ...store.downloads, login: loginState("LOGGED_IN") };
  const { models, download } = store.downloads;
  if (!download) return store.downloads;
  const doneBytes = download.doneBytes + FAKE_MODEL_BYTES / 4;
  store.downloads =
    doneBytes < FAKE_MODEL_BYTES
      ? { ...store.downloads, download: { ...download, doneBytes } }
      : {
          ...store.downloads,
          models: models.map((model) => (model.name === download.model ? { ...model, onDisk: "READY" } : model)),
          download: undefined,
        };
  return store.downloads;
}

export function startDownload(store: Store, name: string): { status: number; body: unknown } {
  const { models, download } = store.downloads;
  const model = models.find((known) => known.name === name);
  if (!model) return { status: 400, body: problem("model-not-in-catalog") };
  if (model.onDisk === "READY") return { status: 409, body: problem("model-on-disk") };
  if (download) return { status: 409, body: problem("download-running") };
  store.downloads = {
    ...store.downloads,
    download: { model: name, doneBytes: 0, totalBytes: FAKE_MODEL_BYTES, problem: undefined },
  };
  return { status: 202, body: store.downloads };
}

/** The fake serves a fixed pair of models, as oMLX serves every model on disk (ADR 0024). */
export function switchModel(
  store: Store,
  body: ModelChoice,
): SwitchModelResult {
  if (!store.models.available.includes(body.name))
    return { status: 400, body: problem("model-not-served") };
  store.models = { ...store.models, current: body.name };
  // Another model may fit where this one did not (ADR 0052).
  store.shortfall = undefined;
  return { status: 200, body: store.models };
}

export function modelHealth(store: Store): ModelHealth {
  // The fake runs no background work, so nothing waits for memory.
  return { shortfall: store.shortfall, waiting: 0 };
}

type RetryResult =
  | { status: 200; body: SendMessagesReceipt }
  | { status: 400 | 404 | 409 | 424; body: Problem };

/** The user asks for a failed reply again (ADR 0052): only the Messages still unanswered are answered. */
export function retryReply(
  store: Store,
  sessionId: string,
  body: RetryRequest,
): RetryResult {
  const session = store.sessions.get(sessionId);
  if (!session) return { status: 404, body: problem("session-not-found") };
  if (session.closedAt) return { status: 400, body: problem("session-closed") };
  const answered = new Set(
    session.messages.flatMap((message) =>
      "answers" in message ? message.answers : [],
    ),
  );
  const pending = new Set(
    [...store.approvals.values()]
      .filter((stored) => stored.decision.status === "PENDING")
      .flatMap((stored) => stored.answers),
  );
  const retried = session.messages
    .filter(
      (message) =>
        message.role === "USER" && body.answers.includes(message.messageId),
    )
    .map((message) => message.messageId)
    .filter((id) => !answered.has(id) && !pending.has(id));
  if (retried.length === 0)
    return { status: 409, body: problem("nothing-to-retry") };
  scheduleReply(store, sessionId, retried);
  return { status: 200, body: { sessionId, accepted: retried } };
}

/** What a real reply's calls would have listed: every Task when the user writes "todo", the inbox for "inbox", and a
 * Task and a mail that are gone for "gone". The words are not names of views, so a Session titled by them does not
 * match a locator of another e2e spec. */
function repliedLinks(store: Store, asked: string): Link[] {
  const words = asked.toLowerCase();
  return [
    ...(words.includes("todo") ? (store.tasks?.() ?? []).map((task) => ({ kind: "TASK" as const, id: task.taskId, title: task.title })) : []),
    ...(words.includes("inbox") ? mailList("in:inbox").messages.map((mail) => ({ kind: "MAIL" as const, id: mail.id, title: mail.subject })) : []),
    ...(words.includes("gone")
      ? [
          { kind: "TASK" as const, id: "task-gone", title: "A deleted task" },
          { kind: "MAIL" as const, id: "mail-gone", title: "A deleted mail" },
        ]
      : []),
  ];
}

/** One AssistantMessage per session per batch, answering every message just accepted. */
function scheduleReply(
  store: Store,
  sessionId: string,
  answers: string[],
): void {
  setTimeout(() => {
    const session = store.sessions.get(sessionId);
    if (!session) return;
    // A retry asked twice finds the Messages answered by the first.
    const answered = new Set(
      session.messages.flatMap((message) =>
        "answers" in message ? message.answers : [],
      ),
    );
    answers = answers.filter((id) => !answered.has(id));
    if (answers.length === 0) return;
    if (store.failNext) {
      // The fake has no socket: the e2e plays the FAILED event itself.
      store.shortfall = store.failNext;
      store.failNext = undefined;
      log({ event: "reply-failed", sessionId, reason: "OUT_OF_MEMORY" });
      return;
    }
    if (store.nextApproval) {
      requestApproval(store, sessionId, answers, store.nextApproval);
      store.nextApproval = undefined;
      return;
    }
    const reply: AssistantMessage = {
      role: "ASSISTANT",
      messageId: crypto.randomUUID(),
      authoredAt: new Date().toISOString(),
      text: "Stored.",
      answers,
      recalled: [],
      links: repliedLinks(store, session.messages.filter((message) => answers.includes(message.messageId)).map((message) => message.text).join(" ")),
    };
    session.messages.push(reply);
    session.messages.sort(byAuthoredAt);
    store.shortfall = undefined;
    log({ event: "reply", sessionId, answers: answers.length });
  }, store.replyDelayMs);
}

// The fake's one task Extension. It keeps only whether a token is set, never the value (ADR 0051); it is never connected.
let todoistTokenSet = false;

/** The Features page (ADR 0069); POST /__dev/backend/features-reset starts it again. */
let featureState = createFeatureState();

const workAccountUsed = ({ mailAccounts: { on, added } }: FakeFeatureState): boolean =>
  on && added.some((account) => account.name === "work" && account.used);

function todoistView() {
  return {
    id: "todoist",
    name: "Todoist",
    shared: false,
    tokenSet: todoistTokenSet,
    needsAccount: false,
    connected: false,
    changesApproved: false,
    syncedAt: null,
    problem: null,
    deletesWaiting: 0,
    intervalMinutes: 5,
    keepAll: false,
    keptIds: [],
    running: false,
    projects: [],
  };
}

function log(fields: Record<string, unknown>): void {
  // Threat model requirement 1: method, path, messageId(s), counts and
  // timings. Never text, not once, not behind a flag.
  console.log(JSON.stringify({ at: new Date().toISOString(), ...fields }));
}

function readBytes(req: IncomingMessage): Promise<Buffer> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => chunks.push(chunk));
    req.on("end", () => resolve(Buffer.concat(chunks)));
    req.on("error", reject);
  });
}

function attachmentKind(mediaType: string): Attachment["kind"] {
  if (/^image\/(png|jpeg|gif|webp)$/.test(mediaType)) return "IMAGE";
  if (/^video\/(mp4|webm|quicktime)$/.test(mediaType)) return "VIDEO";
  if (mediaType.startsWith("text/") || mediaType === "application/pdf")
    return "DOCUMENT";
  return "FILE";
}

function readBody(req: IncomingMessage): Promise<string> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => chunks.push(chunk));
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
    req.on("error", reject);
  });
}

/** Leaves null members out, as the backend does: the wire has no null (`pa_contract::Wire`). */
function sendJson(res: ServerResponse, status: number, body: unknown): void {
  res.statusCode = status;
  res.setHeader("content-type", "application/json");
  res.end(JSON.stringify(body, (_, value: unknown) => value ?? undefined));
}

export function fakeBackend(): Plugin {
  const store = createStore();
  let tasks = createTaskData();
  const calendars = createCalendarData(new Date());
  store.applyTaskWrite = (tool, args) => applyTaskWrite(tasks, tool, args);
  store.tasks = () => tasks.tasks;
  store.taskCall = (method, url, body) => answerTasks(tasks, method, url, body === undefined ? "" : JSON.stringify(body));
  let asleep = false;

  async function handlePostMessages(
    req: IncomingMessage,
    res: ServerResponse,
  ): Promise<void> {
    const start = Date.now();
    const body = JSON.parse(await readBody(req)) as SendMessages;
    const messageIds = body.messages.map((m) => m.messageId);

    const result = postMessages(store, body);
    sendJson(res, result.status, result.body);
    log({
      method: "POST",
      path: "/messages",
      status: result.status,
      messageIds,
      durationMs: Date.now() - start,
    });
  }

  async function handleOpenSession(
    req: IncomingMessage,
    res: ServerResponse,
  ): Promise<void> {
    const start = Date.now();
    const body = JSON.parse(await readBody(req)) as OpenSessionRequest;
    const session = openSession(store, body.onboarding);
    sendJson(res, 200, session);
    log({
      method: "POST",
      path: "/sessions",
      status: 200,
      count: session.messages.length,
      durationMs: Date.now() - start,
    });
  }

  async function handleSwitchModel(
    req: IncomingMessage,
    res: ServerResponse,
  ): Promise<void> {
    const result = switchModel(
      store,
      JSON.parse(await readBody(req)) as ModelChoice,
    );
    sendJson(res, result.status, result.body);
    log({ method: "PUT", path: "/models/current", status: result.status });
  }

  function handleGetSession(res: ServerResponse, sessionId: string): void {
    const start = Date.now();
    const result = getSession(store, sessionId);
    sendJson(res, result.status, result.body);
    log({
      method: "GET",
      path: `/sessions/${sessionId}`,
      status: result.status,
      count: result.status === 200 ? result.body.messages.length : 0,
      durationMs: Date.now() - start,
    });
  }

  return {
    name: "fake-backend",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const url = req.url ?? "";
        const method = req.method ?? "GET";

        const attachmentMatch = /^\/attachments\/([^/?]+)$/.exec(url);
        if (attachmentMatch && !asleep) {
          const id = decodeURIComponent(attachmentMatch[1]!);
          if (method === "PUT") {
            void readBytes(req).then((bytes) => {
              const known = store.attachments.get(id);
              if (known) return sendJson(res, 200, known.info);
              if (bytes.length === 0)
                return sendJson(res, 400, problem("invalid-fields"));
              const mediaType = String(
                req.headers["content-type"] ?? "application/octet-stream",
              ).split(";")[0]!;
              const name = decodeURIComponent(
                String(req.headers["attachment-name"] ?? "attachment"),
              );
              const info: Attachment = {
                attachmentId: id,
                name,
                mediaType,
                size: bytes.length,
                kind: attachmentKind(mediaType),
              };
              store.attachments.set(id, { info, bytes });
              sendJson(res, 200, info);
            });
            return;
          }
          if (method === "GET") {
            const stored = store.attachments.get(id);
            if (!stored) return sendJson(res, 404, problem("not-found"));
            res.statusCode = 200;
            res.setHeader("content-type", stored.info.mediaType);
            res.end(stored.bytes);
            return;
          }
        }

        if (method === "POST" && url === "/__dev/backend/asleep") {
          asleep = true;
          log({ method, path: url });
          sendJson(res, 200, { asleep });
          return;
        }
        if (method === "POST" && url === "/__dev/backend/reachable") {
          asleep = false;
          log({ method, path: url });
          sendJson(res, 200, { asleep });
          return;
        }
        const delayMatch = /^\/__dev\/backend\/reply-delay\/(\d+)$/.exec(url);
        if (method === "POST" && delayMatch?.[1] !== undefined) {
          store.replyDelayMs = Number(delayMatch[1]);
          log({ method, path: url, replyDelayMs: store.replyDelayMs });
          sendJson(res, 200, { replyDelayMs: store.replyDelayMs });
          return;
        }

        if (method === "POST" && url === "/__dev/backend/approval-next") {
          void readBody(req).then((body) => {
            store.nextApproval = JSON.parse(body) as ApprovalTemplate | ApprovalTemplate[];
            log({ method, path: url });
            sendJson(res, 200, store.nextApproval);
          });
          return;
        }
        if (method === "POST" && url === "/__dev/backend/fail-next") {
          void readBody(req).then((body) => {
            store.failNext = JSON.parse(body) as MemoryShortfall;
            log({ method, path: url });
            sendJson(res, 200, store.failNext);
          });
          return;
        }
        const summaryFailed = /^\/__dev\/backend\/mail-summary-failed\/([^/?]+)$/.exec(url);
        if (method === "POST" && summaryFailed) {
          // As the prefetch leaves a mail whose summary failed 3 times (PER-151).
          const id = decodeURIComponent(summaryFailed[1] ?? "");
          const summaryFailure = { cause: "MODEL" as const, tries: 3, failedAt: new Date().toISOString() };
          store.mailAssist.set(id, { ...mailAssist(store, id), summary: undefined, summaryFailure });
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }
        if (method === "POST" && url === "/__dev/backend/memory-reset") {
          store.failNext = undefined;
          store.shortfall = undefined;
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }
        if (method === "POST" && url === "/__dev/backend/tasks-reset") {
          tasks = createTaskData();
          sendJson(res, 200, {});
          return;
        }
        if (
          url.startsWith("/tasks") ||
          url.startsWith("/subtasks") ||
          url.startsWith("/projects") ||
          url === "/archived-tasks"
        ) {
          void readBody(req).then((body) => {
            const answer = answerTasks(tasks, method ?? "GET", url, body);
            if (!answer) {
              next();
              return;
            }
            sendJson(res, answer.status, answer.body);
            log({ method, path: url, status: answer.status });
          });
          return;
        }
        if (method === "POST" && url === "/__dev/backend/modes-reset") {
          store.modes = builtInModes();
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }
        if (method === "POST" && url === "/__dev/backend/features-reset") {
          featureState = createFeatureState();
          store.secondMailAccount = undefined;
          store.speech = createStore().speech;
          store.harness = structuredClone(HARNESS_DEFAULTS);
          store.vault = createStore().vault;
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }
        if (method === "POST" && url === "/__dev/backend/people-reset") {
          const fresh = createStore();
          store.people = fresh.people;
          store.links = fresh.links;
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }
        // A draft reply whose mail Gmail does not return, as after the mail was deleted.
        if (method === "POST" && url.startsWith("/__dev/backend/mail-draft-gone/")) {
          const id = decodeURIComponent(url.slice("/__dev/backend/mail-draft-gone/".length));
          store.mailAssist.set(id, { ...mailAssist(store, id), draft: { body: `Reply to ${id}`, keptUntil: "2027-01-31T00:00:00Z" } });
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }
        if (method === "GET" && url === "/__dev/backend/vault-notes") {
          sendJson(res, 200, Object.fromEntries(vaultNotes(store)));
          return;
        }
        // The user typing in the note, as Obsidian would.
        if (method === "POST" && url === "/__dev/backend/vault-notes-append") {
          void readBody(req).then((body) => {
            const notes = vaultNotes(store);
            notes.set("Projects/Kerkstraat.md", (notes.get("Projects/Kerkstraat.md") ?? "") + body);
            sendJson(res, 200, {});
          });
          return;
        }
        // The user rewriting the note, as Obsidian would.
        if (method === "POST" && url === "/__dev/backend/vault-notes-set") {
          void readBody(req).then((body) => {
            vaultNotes(store).set("Projects/Kerkstraat.md", body);
            sendJson(res, 200, {});
          });
          return;
        }
        // The note moved away in Obsidian.
        if (method === "POST" && url === "/__dev/backend/vault-notes-remove") {
          vaultNotes(store).delete("Projects/Kerkstraat.md");
          sendJson(res, 200, {});
          return;
        }
        // No Vault in use, or a Vault again: the body is "off" or "on".
        if (method === "POST" && url === "/__dev/backend/vault-off") {
          void readBody(req).then((body) => {
            store.vaultOff = body === "off";
            sendJson(res, 200, {});
          });
          return;
        }
        if (method === "POST" && url === "/__dev/backend/mail-accounts") {
          void readBody(req).then((body) => {
            // As a start of the backend, with the accounts of the Features page; "two" adds "work" when it is not there.
            const { added } = featureState.mailAccounts;
            if (body === "two" && !added.some((account) => account.name === "work"))
              added.push({ name: "work", address: WORK_ACCOUNT.address!, server: "imap.work.example.org", used: true });
            for (const account of added) account.used = true;
            // "password-changed": as after the user changed the password of "work" at the service.
            if (body === "password-changed") for (const account of added) account.passwordRefused = true;
            store.secondMailAccount = workAccountUsed(featureState);
            sendJson(res, 200, {});
          });
          return;
        }
        if (method === "POST" && url === "/__dev/backend/mail-run-hold") {
          store.mailRunHold = true;
          sendJson(res, 200, {});
          return;
        }
        if (method === "POST" && url === "/__dev/backend/mail-run-release") {
          store.mailRunHold = false;
          store.mailRunFinish?.();
          sendJson(res, 200, {});
          return;
        }
        if (method === "POST" && url === "/__dev/backend/approvals-reset") {
          store.secondMailAccount = undefined;
          featureState.mailAccounts = createFeatureState().mailAccounts;
          store.mailRunHold = false;
          store.mailRunFinish = undefined;
          store.nextApproval = undefined;
          store.inbox.clear();
          store.spam.clear();
          store.mailRun = undefined;
          store.mailRunInforms = undefined;
          store.vaultNotes = undefined;
          store.vaultOff = undefined;
          store.mailRunPending = false;
          store.mailAssist.clear();
          store.approvals.clear();
          store.standing = [];
          store.disclosures = [];
          log({ method, path: url });
          sendJson(res, 200, {});
          return;
        }

        const answerMatch = /^\/approvals\/([^/]+)\/answer$/.exec(url);
        const disclosureMatch = /^\/disclosures\/([^/]+)$/.exec(url);
        const standingMatch = /^\/approvals\/standing\/([^/]+)$/.exec(url);
        const isApprovalRoute =
          answerMatch ||
          standingMatch ||
          disclosureMatch ||
          url === "/approvals/pending" ||
          url === "/approvals/standing" ||
          url === "/disclosures";
        if (isApprovalRoute && !asleep) {
          if (method === "GET" && url === "/approvals/pending")
            sendJson(res, 200, pendingApprovals(store));
          else if (method === "GET" && url === "/approvals/standing")
            sendJson(res, 200, store.standing);
          else if (method === "GET" && url === "/disclosures")
            sendJson(res, 200, store.disclosures);
          else if (method === "DELETE" && disclosureMatch?.[1] !== undefined) {
            const id = decodeURIComponent(disclosureMatch[1]);
            const found = store.disclosures.find(
              (disclosure) => disclosure.disclosureId === id,
            );
            if (found)
              store.disclosures = store.disclosures.filter(
                (disclosure) => disclosure !== found,
              );
            sendJson(
              res,
              found ? 200 : 404,
              found ?? problem("unknown-disclosure"),
            );
          } else if (method === "DELETE" && standingMatch?.[1] !== undefined) {
            const result = revokeStanding(
              store,
              decodeURIComponent(standingMatch[1]),
            );
            sendJson(res, result.status, result.body);
          } else if (method === "POST" && answerMatch?.[1] !== undefined) {
            const id = decodeURIComponent(answerMatch[1]);
            void readBody(req).then((body) => {
              const result = answerApproval(
                store,
                id,
                JSON.parse(body) as ApprovalAnswer,
              );
              sendJson(res, result.status, result.body);
            });
          } else next();
          return;
        }
        if (isApprovalRoute) {
          req.socket.destroy();
          return;
        }

        // Look into this (ADR 0100).
        const choreList = /^\/sessions\/([^/]+)\/chores$/.exec(url);
        const choreStop = /^\/chores\/([^/]+)\/stop$/.exec(url);
        if ((choreList || url.startsWith("/chores")) && !asleep) {
          if (choreList?.[1] !== undefined) {
            const id = decodeURIComponent(choreList[1]);
            const known = store.sessions.has(id);
            sendJson(res, known ? 200 : 404, known ? listChores(store, id) : problem("unknown-session"));
          } else if (choreStop?.[1] !== undefined) {
            const stopped = stopChore(store, decodeURIComponent(choreStop[1]));
            sendJson(res, stopped ? 200 : 404, stopped ?? problem("unknown-chore"));
          } else if (method === "GET" && url === "/chores/places") sendJson(res, 200, chorePlaces(store));
          else if (method === "POST" && url === "/chores")
            void readBody(req).then((body) => {
              const result = startChore(
                store,
                JSON.parse(body) as ChoreRequest,
                () => mintSession(store, new Date().toISOString()).sessionId,
              );
              sendJson(res, result.status, result.body);
              log({ method, path: url, status: result.status });
            });
          else next();
          return;
        }

        // Rounds (ADR 0040): the fake has no Vault to read, so no Round runs and it has no brief.
        if (url === "/rounds" && method === "GET" && !asleep) {
          sendJson(res, 200, {
            enabled: Boolean(store.harness.rounds?.enabled),
            last: null,
            nextDueAt: null,
            quiet: false,
            brief: null,
          });
          return;
        }
        if (url === "/rounds/run" && method === "POST" && !asleep) {
          sendJson(res, 200, { ran: false, round: null, skipped: "no-source" });
          return;
        }

        if (url === "/harness" && !asleep) {
          if (method === "GET") sendJson(res, 200, harnessView(store));
          else if (method === "DELETE") {
            store.harness = structuredClone(HARNESS_DEFAULTS);
            sendJson(res, 200, harnessView(store));
          } else if (method === "PUT") {
            void readBody(req).then((body) => {
              const result = saveHarness(
                store,
                JSON.parse(body) as HarnessSettings,
              );
              sendJson(res, result.status, result.body);
              log({ method, path: url, status: result.status });
            });
          } else next();
          return;
        }
        if (url === "/vault" && !asleep) {
          if (method === "GET") sendJson(res, 200, store.vault);
          else if (method === "DELETE") {
            store.vault = {
              path: null,
              writableFolder: "Assistant",
              source: "NONE",
              available: false,
            };
            sendJson(res, 200, store.vault);
          } else if (method === "PUT") {
            void readBody(req).then((body) => {
              const choice = JSON.parse(body) as {
                path: string;
                writableFolder?: string;
              };
              const path = choice.path.trim();
              const writableFolder =
                choice.writableFolder?.trim() || "Assistant";
              if (
                path !== "" &&
                !path.startsWith("/") &&
                !path.startsWith("~")
              ) {
                sendJson(res, 400, {
                  code: "vault-not-a-folder",
                  description: "The Vault must be an existing folder.",
                });
              } else if (
                writableFolder.startsWith("/") ||
                writableFolder
                  .split("/")
                  .some((part) => part === ".." || part.startsWith("."))
              ) {
                sendJson(res, 400, {
                  code: "vault-writable-folder",
                  description: "The writable folder must be inside the Vault.",
                });
              } else {
                store.vault = {
                  path: path || null,
                  writableFolder,
                  source: "SAVED",
                  available: path !== "",
                };
                sendJson(res, 200, store.vault);
              }
              log({ method, path: url, status: 200 });
            });
          } else next();
          return;
        }
        if (url === "/transcription" && method === "GET" && !asleep) {
          sendJson(res, 200, transcriptionView(store));
          return;
        }
        if (url === "/transcriptions" && method === "POST" && !asleep) {
          // Speech from the composer (ADR 0061): a fixed transcript after a second, as Whisper takes about that long.
          void readBody(req).then(() =>
            setTimeout(() => {
              if (!store.harness.transcription!.enabled) {
                sendJson(res, 503, {
                  code: "transcription-off",
                  description:
                    "Transcription is switched off under Features, Voice notes",
                });
              } else
                sendJson(res, 200, {
                  text: "Remind me to call Anouk about the van tomorrow.",
                });
              log({ method, path: url, status: 200 });
            }, 1000),
          );
          return;
        }
        if (url === "/transcription/install" && method === "POST" && !asleep) {
          store.speech.program = "/opt/homebrew/bin/whisper-server";
          const model = store.harness.transcription!.model!;
          if (!store.speech.installed.includes(model))
            store.speech.installed.push(model);
          sendJson(res, 202, transcriptionView(store));
          log({ method, path: url, status: 202 });
          return;
        }
        const speechModelMatch = /^\/transcription\/models\/([^/]+)$/.exec(url);
        if (speechModelMatch && method === "DELETE" && !asleep) {
          const name = decodeURIComponent(speechModelMatch[1] ?? "");
          if (!SPEECH_MODELS.some((model) => model.name === name))
            sendJson(res, 404, { code: "unknown-model", description: name });
          else {
            store.speech.installed = store.speech.installed.filter(
              (installed) => installed !== name,
            );
            sendJson(res, 200, transcriptionView(store));
          }
          return;
        }
        if (
          url === "/sync/todoist/token" &&
          (method === "PUT" || method === "DELETE") &&
          !asleep
        ) {
          // The fake keeps whether a token is set, never the value.
          void readBody(req).then((body) => {
            const blank =
              method === "PUT" &&
              (JSON.parse(body) as { token: string }).token.trim() === "";
            if (blank)
              sendJson(res, 400, {
                code: "invalid-fields",
                description: "token",
              });
            else {
              todoistTokenSet = method === "PUT";
              sendJson(res, 200, todoistView());
            }
            log({ method, path: url, status: blank ? 400 : 200 });
          });
          return;
        }
        if (/^\/features(\/|$)/.test(url) && !asleep) {
          void readBody(req).then((raw) => {
            const answer = answerFeatures(
              featureState,
              store.speech,
              store.harness,
              store.vault,
              method,
              url,
              raw ? JSON.parse(raw) : undefined,
            );
            if (!answer) {
              next();
              return;
            }
            store.secondMailAccount = workAccountUsed(featureState);
            sendJson(res, answer.status, answer.body);
            log({ method, path: url, status: answer.status });
          });
          return;
        }
        if (url === "/sync" && method === "GET" && !asleep) {
          sendJson(res, 200, [todoistView()]);
          return;
        }
        if (url === "/harness" || url === "/vault") {
          req.socket.destroy();
          return;
        }

        const sessionMatch = /^\/sessions\/([^/]+)(\/close|\/mail)?$/.exec(url);
        const isMessagesRoute = url === "/messages";
        const isNotebookRoute = url === "/notebook";
        const isAuditRoute = url === "/audit";
        const isSessionsRoute = url === "/sessions";
        const isModelsRoute =
          url === "/models" ||
          url === "/models/current" ||
          url === "/models/downloads" ||
          url === "/models/downloads/login" ||
          url === "/models/health";
        const isCalendarRoute = /^\/calendars?(\/|\?|$)/.test(url);
        const isAssistantRoute =
          url === "/assistant" || url === "/assistant/name" || url === "/modes";
        const mailMatch = /^\/mail(?:\/([^/?]+))?(?:\?(.*))?$/.exec(url);
        const mailAssistMatch =
          /^\/mail\/([^/?]+)\/(assist|summary|verdict|proposal|archive|unarchive|spam|unspam|draft|draft\/revision|discuss|related-pages)$/.exec(
            url,
          );
        const mailRunMatch = /^\/mail\/runs(?:\/latest|\/mails\/([^/?]+)\/(close|apply|undo|inform|inform\/undo))?$/.exec(url);
        const retryMatch = /^\/sessions\/([^/]+)\/retry$/.exec(url);
        const isFactsRoute = url === "/facts/find" || url === "/facts/erase";
        const isEraseEverythingRoute = url === "/personal-data/erase";
        const relationMatch =
          /^\/relations(?:\/([^/]+)\/(facts|erase|name))?$/.exec(url);
        const addressMatch = /^\/relations\/([^/]+)\/addresses\/([^/]+)$/.exec(url);
        if (
          !isMessagesRoute &&
          !isSessionsRoute &&
          !sessionMatch &&
          !retryMatch &&
          !isNotebookRoute &&
          !isAuditRoute &&
          !isModelsRoute &&
          !isCalendarRoute &&
          !mailRunMatch &&
          !mailMatch &&
          !mailAssistMatch &&
          !isFactsRoute &&
          !relationMatch &&
          !addressMatch &&
          !isAssistantRoute &&
          !isEraseEverythingRoute
        ) {
          next();
          return;
        }

        if (asleep) {
          // A sleeping laptop over Tailscale produces a dead socket, not a
          // 503. Destroying the socket with no response reproduces that,
          // rather than a failure the client was never built to expect.
          req.socket.destroy();
          return;
        }

        if (method === "POST" && isFactsRoute) {
          void readBody(req).then((body) => {
            if (url === "/facts/find")
              sendJson(
                res,
                200,
                findFacts(
                  store,
                  (JSON.parse(body) as FindFactsRequest).request,
                ),
              );
            else
              sendJson(
                res,
                200,
                eraseFacts(
                  store,
                  (JSON.parse(body) as EraseFactsRequest).factIds,
                ),
              );
            log({ method, path: url, status: 200 });
          });
          return;
        }

        if (method === "POST" && isEraseEverythingRoute) {
          void readBody(req).then((body) => {
            const result = eraseEverything(
              store,
              (JSON.parse(body) as EraseEverythingRequest).confirmation,
            );
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          });
          return;
        }

        if (addressMatch && (method === "PUT" || method === "DELETE")) {
          const result = changeRelationAddress(
            store,
            decodeURIComponent(addressMatch[1]!),
            decodeURIComponent(addressMatch[2]!),
            method === "PUT",
          );
          sendJson(res, result.status, result.body);
          log({ method, path: url, status: result.status });
          return;
        }
        if (relationMatch) {
          const [, relationId, part] = relationMatch;
          if (!relationId && method === "GET") {
            sendJson(res, 200, listRelations(store));
            log({ method, path: url, status: 200 });
            return;
          }
          if (relationId && part === "facts" && method === "GET") {
            const result = relationFacts(store, relationId);
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
            return;
          }
          if (
            relationId &&
            ((part === "erase" && method === "POST") ||
              (part === "name" && method === "PUT"))
          ) {
            void readBody(req).then((body) => {
              const result =
                part === "erase"
                  ? eraseRelation(
                      store,
                      relationId,
                      (JSON.parse(body) as EraseFactsRequest).factIds,
                    )
                  : renameRelation(
                      store,
                      relationId,
                      (JSON.parse(body) as RelationName).name,
                    );
              sendJson(res, result.status, result.body);
              log({ method, path: url, status: result.status });
            });
            return;
          }
          next();
          return;
        }

        if (method === "POST" && isMessagesRoute) {
          void handlePostMessages(req, res);
          return;
        }
        if (method === "POST" && isSessionsRoute) {
          void handleOpenSession(req, res);
          return;
        }
        if (method === "GET" && isSessionsRoute) {
          const listed = listSessions(store);
          sendJson(res, 200, listed);
          log({ method, path: url, status: 200, count: listed.length });
          return;
        }
        if (method === "GET" && isNotebookRoute) {
          sendJson(res, 200, NOTEBOOK);
          log({ method, path: url, status: 200 });
          return;
        }
        if (method === "GET" && isAuditRoute) {
          sendJson(res, 200, { pages: auditPages(store) });
          log({ method, path: url, status: 200 });
          return;
        }
        if (method === "GET" && url === "/modes") {
          sendJson(res, 200, store.modes);
          log({
            method,
            path: url,
            status: 200,
            count: store.modes.modes.length,
          });
          return;
        }
        if (method === "PUT" && url === "/modes") {
          void readBody(req).then((body) => {
            const result = saveModes(store, JSON.parse(body) as ModeCatalogInput);
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          });
          return;
        }
        if (method === "GET" && url === "/assistant") {
          sendJson(res, 200, { name: store.assistantName });
          log({ method, path: url, status: 200 });
          return;
        }
        if (method === "PUT" && url === "/assistant/name") {
          void readBody(req).then((body) => {
            const result = renameAssistant(
              store,
              (JSON.parse(body) as { name: string }).name,
            );
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          });
          return;
        }
        if (method === "GET" && url === "/models") {
          sendJson(res, 200, store.models);
          log({
            method,
            path: url,
            status: 200,
            count: store.models.available.length,
          });
          return;
        }
        if (isCalendarRoute) {
          void readBody(req).then((body) => {
            const answer = answerCalendars(calendars, method, url, body);
            if (!answer) {
              next();
              return;
            }
            sendJson(res, answer.status, answer.body);
            log({ method, path: url, status: answer.status });
          });
          return;
        }
        if (mailRunMatch) {
          const answer = (result: { status: number; body: unknown }) => {
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          };
          const view = () => {
            const report = mailRunView(store);
            return report ? { status: 200, body: report } : { status: 404, body: problem("mail-run-not-found") };
          };
          if (method === "POST" && url === "/mail/runs") {
            if (store.mailRunPending) answer({ status: 409, body: problem("mail-run-running") });
            else {
              store.mailRunPending = true;
              const finish = () => {
                runMailInbox(store);
                store.mailRunPending = false;
                store.mailRunFinish = undefined;
              };
              if (store.mailRunHold) store.mailRunFinish = finish;
              else setTimeout(finish, MAIL_RUN_DELAY_MS);
              answer({ ...view(), status: 202 });
            }
          } else if (method === "GET" && url === "/mail/runs/latest") answer(view());
          else if (method === "POST" && mailRunMatch[1] !== undefined && mailRunMatch[2] === "inform")
            void readBody(req).then((body) =>
              answer(informMailRunRow(store, decodeURIComponent(mailRunMatch[1]!), JSON.parse(body) as { note: string; text: string; choice?: ApprovalChoice })),
            );
          else if (method === "POST" && mailRunMatch[1] !== undefined && mailRunMatch[2] === "inform/undo")
            void readBody(req).then((body) =>
              answer(undoInformMailRunRow(store, decodeURIComponent(mailRunMatch[1]!), (JSON.parse(body) as { choice?: ApprovalChoice }).choice)),
            );
          else if (method === "POST" && mailRunMatch[1] !== undefined && mailRunMatch[2] === "undo")
            answer(undoMailRunRow(store, decodeURIComponent(mailRunMatch[1])));
          else if (method === "POST" && mailRunMatch[1] !== undefined && mailRunMatch[2] === "apply")
            void readBody(req).then((body) =>
              answer(applyMailRunRow(store, decodeURIComponent(mailRunMatch[1]!), (JSON.parse(body) as { tasks: { act: string; title: string; due?: string }[] }).tasks)),
            );
          else if (method === "POST" && mailRunMatch[1] !== undefined)
            void readBody(req).then((body) =>
              answer(closeMailRunRow(store, decodeURIComponent(mailRunMatch[1]!), (JSON.parse(body) as { closed: "KEPT" | "SKIPPED" }).closed)),
            );
          else answer({ status: 405, body: problem("method-not-allowed") });
          return;
        }
        if (mailAssistMatch) {
          const id = decodeURIComponent(mailAssistMatch[1]!);
          const part = mailAssistMatch[2];
          const answer = (result: { status: number; body?: unknown }) => {
            if (result.body === undefined) {
              res.statusCode = result.status;
              res.end();
            } else sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          };
          const later = (result: () => { status: number; body: unknown }) =>
            setTimeout(() => answer(result()), MAIL_ASSIST_DELAY_MS);
          if (method === "GET" && part === "assist")
            answer({ status: 200, body: mailAssist(store, id) });
          else if (method === "GET" && part === "related-pages")
            answer(relatedPages(store, id));
          else if (method === "POST" && part === "summary")
            later(() => summarizeMail(store, id));
          else if (method === "POST" && part === "verdict")
            later(() => checkMail(store, id));
          else if (method === "POST" && part === "proposal")
            later(() => proposeMailAct(store, id));
          else if (method === "POST" && (part === "archive" || part === "unarchive" || part === "spam" || part === "unspam"))
            void readBody(req).then((body) =>
              answer(
                mailAct(
                  store,
                  id,
                  part,
                  (JSON.parse(body || "{}") as { choice?: ApprovalChoice }).choice,
                ),
              ),
            );
          else if (method === "POST" && part === "draft/revision")
            void readBody(req).then((body) =>
              later(() =>
                reviseMailDraft(
                  store,
                  id,
                  JSON.parse(body || "{}") as DraftRevisionRequest,
                ),
              ),
            );
          else if (method === "PUT" && part === "draft")
            void readBody(req).then((body) =>
              answer(
                saveMailDraft(
                  store,
                  id,
                  (JSON.parse(body) as { body: string }).body,
                ),
              ),
            );
          else if (method === "DELETE" && part === "draft") {
            deleteMailDraft(store, id);
            answer({ status: 204 });
          } else if (method === "POST" && part === "discuss")
            answer(discussMail(store, id));
          else next();
          return;
        }
        if (method === "GET" && mailMatch) {
          const [, id, search] = mailMatch;
          const asked = new URLSearchParams(search ?? "");
          const account = asked.get("account") ?? GMAIL_ACCOUNT.id;
          const accounts = store.secondMailAccount ? [GMAIL_ACCOUNT, WORK_ACCOUNT] : [GMAIL_ACCOUNT];
          if (id === "accounts") sendJson(res, 200, accounts);
          else if (!id && !accounts.some((known) => known.id === account)) sendJson(res, 424, problem("mail-unavailable"));
          else if (!id && account === WORK_ACCOUNT.id && featureState.mailAccounts.added.some((known) => known.passwordRefused))
            sendJson(res, 424, {
              code: "mail-sign-in-refused",
              description:
                "The mail server no longer takes the password of this account. Enter the new one on the Features page, under Other mail accounts.",
            });
          else if (!id && account === WORK_ACCOUNT.id) {
            const result = workMailList(asked.get("q") ?? "in:inbox", asked.get("after") ?? undefined, store);
            sendJson(res, result.status, result.body);
          } else if (id === "labels") sendJson(res, 200, MAIL_LABELS);
          else if (id === "drafts") sendJson(res, 200, mailDrafts(store));
          else if (id) {
            const found = mailMessage(decodeURIComponent(id), store);
            if (found) sendJson(res, 200, found);
            else sendJson(res, 404, problem("mail-not-found"));
          } else
            sendJson(
              res,
              200,
              mailList(
                asked.get("q") ?? "in:inbox",
                asked.get("after") ?? undefined,
                store,
              ),
            );
          log({ method, path: url, status: 200 });
          return;
        }
        if (method === "PUT" && url === "/models/current") {
          void handleSwitchModel(req, res);
          return;
        }
        if (method === "GET" && url === "/models/downloads") {
          sendJson(res, 200, readDownloads(store));
          return;
        }
        if (method === "POST" && url === "/models/downloads/login") {
          sendJson(res, 202, startLogin(store));
          log({ method, path: url, status: 202 });
          return;
        }
        if (method === "POST" && url === "/models/downloads") {
          void readBody(req).then((body) => {
            const result = startDownload(store, (JSON.parse(body) as ModelChoice).name);
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          });
          return;
        }
        if (method === "GET" && url === "/models/health") {
          sendJson(res, 200, modelHealth(store));
          return;
        }
        if (method === "POST" && /^\/sessions\/[^/]+\/cancel$/.test(url)) {
          res.statusCode = 204;
          res.end();
          log({ method, path: url, status: 204 });
          return;
        }
        if (method === "POST" && retryMatch?.[1] !== undefined) {
          const id = decodeURIComponent(retryMatch[1]);
          void readBody(req).then((body) => {
            const result = retryReply(
              store,
              id,
              JSON.parse(body) as RetryRequest,
            );
            sendJson(res, result.status, result.body);
            log({ method, path: url, status: result.status });
          });
          return;
        }
        const sessionId = sessionMatch?.[1];
        if (
          method === "POST" &&
          sessionId !== undefined &&
          sessionMatch?.[2] === "/close"
        ) {
          const result = closeSession(store, decodeURIComponent(sessionId));
          sendJson(res, result.status, result.body);
          log({ method, path: url, status: result.status });
          return;
        }
        if (
          method === "DELETE" &&
          sessionId !== undefined &&
          sessionMatch?.[2] === "/mail"
        ) {
          const result = removeSessionMail(
            store,
            decodeURIComponent(sessionId),
          );
          sendJson(res, result.status, result.body);
          log({ method, path: url, status: result.status });
          return;
        }
        if (method === "GET" && sessionId !== undefined) {
          handleGetSession(res, decodeURIComponent(sessionId));
          return;
        }
        next();
      });
    },
  };
}
