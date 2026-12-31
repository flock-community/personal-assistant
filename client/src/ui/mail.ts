import { BackendRejected, type HarnessValues, type MailAssist, type MailLabel, type MailListing, type MailMessage, type MailSummary, type MailVerdict } from "../capture/port";

export interface Sender {
  name: string;
  address: string;
}

/** Splits a From header such as `Anna de Vries <anna@example.com>` into the name shown and the address. */
export function parseSender(header: string): Sender {
  const text = header.trim();
  const match = /^(.*?)\s*<([^<>]+)>$/.exec(text);
  if (!match) return { name: text, address: text.includes("@") ? text : "" };
  const name = match[1]!.replace(/^"(.*)"$/, "$1").trim();
  const address = match[2]!.trim();
  return { name: name === "" ? address : name, address };
}

export function initials(name: string): string {
  const words = name
    .replace(/[^\p{L}\p{N}\s]/gu, " ")
    .split(/\s+/)
    .filter((word) => word !== "");
  if (words.length === 0) return "?";
  const first = words[0]!;
  const second = words.length > 1 ? words[words.length - 1]! : "";
  return (first.charAt(0) + second.charAt(0)).toUpperCase();
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/**
 * How the list shows a Date header: the time for today, the day and month this year, the full date before that. A
 * header that does not parse is shown as it came.
 */
export function listDate(header: string, now: Date): string {
  const date = new Date(header);
  if (Number.isNaN(date.getTime())) return header;
  if (date.toDateString() === now.toDateString()) {
    return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  }
  const day = `${date.getDate()} ${MONTHS[date.getMonth()]}`;
  return date.getFullYear() === now.getFullYear() ? day : `${day} ${date.getFullYear()}`;
}

/** The full date and time for the reading pane. */
export function fullDate(header: string): string {
  const date = new Date(header);
  if (Number.isNaN(date.getTime())) return header;
  const time = `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  return `${date.getDate()} ${MONTHS[date.getMonth()]} ${date.getFullYear()}, ${time}`;
}

/** The date a draft is kept until, without the time. */
export function dayDate(instant: string): string {
  const date = new Date(instant);
  if (Number.isNaN(date.getTime())) return instant;
  return `${date.getDate()} ${MONTHS[date.getMonth()]} ${date.getFullYear()}`;
}

const FOLDER_ORDER = ["INBOX", "STARRED", "IMPORTANT", "SENT", "DRAFT", "UNREAD"];
const FOLDER_NAMES: Record<string, string> = {
  INBOX: "Inbox",
  STARRED: "Starred",
  IMPORTANT: "Important",
  SENT: "Sent",
  DRAFT: "Drafts",
  UNREAD: "Unread",
};

export interface Folder {
  /** The Gmail search the folder runs. */
  query: string;
  name: string;
}

/**
 * The mails with a draft saved in the assistant (ADR 0038), listed by the backend, not by a Gmail search. Not "Drafts":
 * Gmail's DRAFT label is listed under that name above it, and two folders with one name could not be told apart. The key
 * starts with a space: a search is trimmed, so no search is this key.
 */
export const DRAFT_REPLIES: Folder = { query: " draft-replies", name: "Draft replies" };

/**
 * The report of the Mail Inbox Run (ADR 0074): a Run view in place of a list. The key starts with a space, as the one of
 * Draft replies does, so no search is this key.
 */
export const INBOX_RUN: Folder = { query: " inbox-run", name: "Inbox run" };

/**
 * The folders the label column shows: the few system labels a person reads from, in a fixed order, Draft replies,
 * then the user's labels by name. Gmail's categories, chat, spam and trash are left out.
 */
export function folders(labels: MailLabel[]): Folder[] {
  const system = FOLDER_ORDER.flatMap((id) => {
    const label = labels.find((l) => l.kind === "system" && l.id === id);
    return label ? [{ query: systemQuery(id), name: FOLDER_NAMES[id]! }] : [];
  });
  const user = labels
    .filter((l) => l.kind === "user")
    .sort((a, b) => a.name.localeCompare(b.name))
    .map((l) => ({ query: labelQuery(l.name), name: l.name }));
  return [...system, INBOX_RUN, DRAFT_REPLIES, ...user];
}

function systemQuery(id: string): string {
  switch (id) {
    case "INBOX":
      return "in:inbox";
    case "STARRED":
      return "is:starred";
    case "IMPORTANT":
      return "is:important";
    case "SENT":
      return "in:sent";
    case "DRAFT":
      return "in:drafts";
    default:
      return "is:unread in:inbox";
  }
}

/** `label:"Name"`, with the quotes inside a name removed: Gmail has no escape for them. */
export function labelQuery(name: string): string {
  return `label:"${name.replace(/"/g, "")}"`;
}

/** The folders of a mail account without labels. Draft replies holds the drafts of every account. */
export const PLAIN_FOLDERS: Folder[] = [
  ...["INBOX", "SENT", "UNREAD"].map((id) => ({ query: systemQuery(id), name: FOLDER_NAMES[id]! })),
  { query: "in:archive", name: "Archive" },
  { query: "in:spam", name: "Spam" },
  DRAFT_REPLIES,
];

/** The index j and k move to, kept inside the list. -1 means nothing is selected yet. */
export function stepSelection(current: number, length: number, delta: 1 | -1): number {
  if (length === 0) return -1;
  if (current < 0) return delta === 1 ? 0 : length - 1;
  return Math.min(length - 1, Math.max(0, current + delta));
}

/** Plain text split into paragraphs on blank lines, runs of whitespace inside a line kept as they came. */
export function paragraphs(body: string): string[] {
  return body
    .replace(/\r\n?/g, "\n")
    .split(/\n{2,}/)
    .map((p) => p.replace(/^\n+|\n+$/g, ""))
    .filter((p) => p.trim() !== "");
}

/** The two parts of a mail the model writes for the reading pane (ADR 0038). */
export type AssistPart = "verdict" | "summary";

/**
 * What the reading pane does when a mail opens: with summarize-on-open, ask for the parts not stored yet, verdict
 * first; without it, offer the button for them.
 */
export function onOpen(assist: MailAssist, summarizeOnOpen: boolean): { run: AssistPart[]; button: boolean } {
  const missing: AssistPart[] = [];
  if (!assist.verdict) missing.push("verdict");
  if (assist.summary === undefined) missing.push("summary");
  return summarizeOnOpen ? { run: missing, button: false } : { run: [], button: missing.length > 0 };
}

/** The warning's headings, one per flag that applies. Empty when none does: the pane then shows no warning. */
export function warningHeadings(verdict: MailVerdict): string[] {
  return [
    ...(verdict.spamOrPhishing ? ["Possible phishing"] : []),
    ...(verdict.assistantInstructions ? ["Contains instructions for the assistant"] : []),
    ...(verdict.auth === "fail" ? ["Sender check failed"] : []),
  ];
}

/** Whether the mail is in the account of the Feature Gmail: an account the user added starts its mail ids with its own name, `mail-<name>_`. */
export function inGmail(mailId?: string): boolean {
  return !mailId?.startsWith("mail-");
}

/** The check is made only for the account of the Feature Gmail (ADR 0096, ADR 0101). */
export function senderCheck(verdict: MailVerdict, mailId?: string): string {
  if (!inGmail(mailId)) return "Sender check: not done for this account";
  return `Sender check: DMARC ${verdict.auth}${verdict.authDomain ? ` (${verdict.authDomain})` : ""}`;
}

export const NOT_PROPOSED = "No act is proposed: the check flagged this mail.";

/** The verdict flags the mail for spam or phishing or for assistant instructions: no act is proposed (ADR 0066). */
export function flagsMail(verdict: MailVerdict): boolean {
  return verdict.spamOrPhishing || verdict.assistantInstructions;
}

/** A failed mail-assist call on the mail in words. `retry` is false where asking again gives the same answer. */
export function assistFailure(error: unknown, mailId?: string): { text: string; retry: boolean } {
  if (!(error instanceof BackendRejected)) return { text: "Backend unreachable.", retry: true };
  switch (error.code) {
    case "model-unavailable":
      return { text: "The model did not answer.", retry: true };
    case "mail-unavailable":
      return { text: `${inGmail(mailId) ? "Gmail" : "The mail account"} did not answer.`, retry: true };
    case "mail-too-long":
      return { text: "This mail is too long for the model.", retry: false };
    case "mail-assist-off":
      return { text: "Mail assist is switched off under Features.", retry: false };
    case "mail-flagged":
      return { text: NOT_PROPOSED, retry: false };
    default:
      return { text: error.message, retry: true };
  }
}

/** After this many counted failures the assistant no longer tries a part on its own (PER-151). */
const TRIES = 3;

/** The default days a failure is kept, as `mail_assist.<part>.ttl_days`; the prefetch tries the part again after. */
const TTL_DAYS: Record<AssistPart, number> = { summary: 14, verdict: 30 };

/**
 * The stored failure of each part that is not stored, in words, with a retry unless asking again gives the same
 * answer. `values` gives the days a failure is kept, to say when the assistant tries again on its own.
 */
export function storedFailures(assist: MailAssist, values: HarnessValues = {}, mailId?: string): Partial<Record<AssistPart, { text: string; retry: boolean }>> {
  const failures: Partial<Record<AssistPart, { text: string; retry: boolean }>> = {};
  for (const [part, failure, name] of [
    ["verdict", assist.verdictFailure, "The check"],
    ["summary", assist.summaryFailure, "The summary"],
  ] as const) {
    if (!failure) continue;
    const reason =
      failure.cause === "MAILBOX" ? `${inGmail(mailId) ? "Gmail" : "the mail account"} did not answer.` : failure.cause === "MODEL" ? "the model did not answer." : "this mail is too long for the model.";
    const ttl = values[`mail_assist.${part}.ttl_days`];
    const days = typeof ttl === "number" ? ttl : TTL_DAYS[part];
    const again = new Date(failure.failedAt);
    again.setDate(again.getDate() + days);
    // The sweep removes the row at its first run after failedAt + TTL; the prefetch tries at its next run after that.
    const next = values["mail_assist.prefetch"] === false ? "" : ` It tries again on or after ${dayDate(again.toJSON() ?? failure.failedAt)}.`;
    const given = failure.tries >= TRIES ? ` After ${TRIES} failed tries the assistant stopped trying this mail on its own.${next}` : "";
    failures[part] = { text: `${name} failed: ${reason}${given}`, retry: failure.cause !== "NO_ROOM" };
  }
  return failures;
}

/** Why a draft was not saved: the drafts are at their cap, `mail_assist.draft.cap` when the client could read it. */
export function draftsFullText(cap = 100): string {
  return `${cap} ${cap === 1 ? "draft is" : "drafts are"} saved, the most there can be. Discard one under Draft replies to save this.`;
}

/** A fresh first page that the shown list already starts with, row for row, so a refresh leaves the shown list as it is. */
export function unchanged(shown: MailSummary[], fresh: MailListing): boolean {
  const same = (a: MailSummary, b?: MailSummary) =>
    a.id === b?.id && a.from === b.from && a.subject === b.subject && a.date === b.date && a.snippet === b.snippet;
  return (
    fresh.messages.every((hit, index) => same(hit, shown[index])) &&
    (fresh.next !== undefined || shown.length === fresh.messages.length)
  );
}

/** The list without the mail, and the index it had; -1 when it was not in the list. */
export function withoutMail(messages: MailSummary[], id: string): { messages: MailSummary[]; at: number } {
  const at = messages.findIndex((hit) => hit.id === id);
  return { messages: at < 0 ? messages : messages.filter((hit) => hit.id !== id), at };
}

/** The list with the mail at `at`, or at the top when `at` is -1. A mail already in the list stays where it is. */
export function withMail(messages: MailSummary[], mail: MailSummary, at: number): MailSummary[] {
  if (messages.some((hit) => hit.id === mail.id)) return messages;
  const index = at < 0 ? 0 : Math.min(at, messages.length);
  return [...messages.slice(0, index), mail, ...messages.slice(index)];
}

/** A list entry for a mail that was opened outside the list it goes back to. */
export function summaryOf(message: MailMessage): MailSummary {
  const { id, from, subject, date } = message;
  return { id, from, subject, date, snippet: message.body.replace(/\s+/g, " ").trim().slice(0, 90) };
}
