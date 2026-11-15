import type { RoundRunResult, RoundStatus, Suggestion } from "../capture/port";

const KINDS: Record<Suggestion["kind"], string> = {
  NEXT_STEP: "Next step",
  REPLY: "Reply",
  PREPARE: "Prepare",
  UNBLOCK: "Unblock",
  FOCUS: "Focus",
};

export function kindLabel(kind: Suggestion["kind"]): string {
  return KINDS[kind];
}

/** A reference as a chip shows it: the note's name, or the Task's text with its note. */
export function refLabel(ref: Suggestion["refs"][number]): string {
  const note = ref.path.split("/").pop()!.replace(/\.md$/i, "");
  return ref.kind === "TASK" && ref.text ? `☐ ${ref.text} · ${note}` : note;
}

/** The count a badge shows: nothing at zero, and 9+ above nine. */
export function badgeLabel(count: number): string | undefined {
  if (count <= 0) return undefined;
  return count > 9 ? "9+" : String(count);
}

const SKIPPED: Record<string, string> = {
  turn: "A reply is being written; try again when it is done.",
  memory: "The model server has no memory for the model now.",
  "no-source": "No Vault is chosen, so a Round has nothing to read. Choose one in Settings.",
  full: "Too many suggestions are open. Answer some first.",
  running: "A Round is already running.",
};

const OUTCOMES: Record<NonNullable<RoundStatus["last"]>["outcome"], string> = {
  SUGGESTED: "left suggestions",
  NOTHING: "found nothing worth your attention",
  UNCHANGED: "found nothing new since the last Round",
  YIELDED: "gave way to a reply",
  EXPIRED: "ran out of time",
  FAILED: "failed: the model did not answer",
};

/** What "Run now" came to, in words. */
export function runMessage(result: RoundRunResult): string {
  if (!result.ran) return SKIPPED[result.skipped] ?? "No Round ran.";
  const { round } = result;
  const read = `Read ${round.notes} ${round.notes === 1 ? "note" : "notes"} and ${round.tasks} ${round.tasks === 1 ? "task" : "tasks"}`;
  return `${read}; the Round ${OUTCOMES[round.outcome]}.`;
}

/** The status line above the list. */
export function statusLine(status: RoundStatus): string {
  const state = status.enabled ? (status.quiet ? "Rounds are on; it is the quiet hours." : "Rounds are on.") : "Rounds are off. Switch them on in Settings, or run one now.";
  return status.last ? `${state} The last Round ${OUTCOMES[status.last.outcome]}.` : state;
}
