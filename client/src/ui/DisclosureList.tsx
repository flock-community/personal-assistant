import type { Disclosure } from "../capture/port";
import { DISCLOSED_LABEL, formatArguments } from "./approvals";
import { formatClock } from "./Transcript";

/** Opens what left the machine for the reply. Next to the recalled-Facts dot; open by default, because it is not a hint. */
export function DisclosureDot({
  count,
  expanded,
  controls,
  onToggle,
}: {
  count: number;
  expanded: boolean;
  controls: string;
  onToggle: () => void;
}) {
  if (count === 0) return null;
  return (
    <button
      type="button"
      aria-expanded={expanded}
      aria-controls={controls}
      aria-label={`${count} ${count === 1 ? "Disclosure" : "Disclosures"}`}
      onClick={onToggle}
      className="hud-dot hud-dot-egress"
    >
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4">
        <circle cx="8" cy="8" r="6.5" fill="none" stroke="currentColor" strokeWidth="1.2" />
        <path d="M4.5 8h6M8 5l3 3-3 3" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="square" />
      </svg>
      <span aria-hidden="true" className="tabular-nums">
        {count}
      </span>
    </button>
  );
}

export function DisclosureList({ id, disclosures, hidden, className = "" }: { id: string; disclosures: Disclosure[]; hidden: boolean; className?: string }) {
  return (
    <ul id={id} hidden={hidden} aria-label="Disclosures" className={`feed feed-egress m-0 list-none p-0 ${className}`}>
      {disclosures.map((disclosure) => (
        <li key={disclosure.disclosureId} className="max-w-full">
          <DisclosureEntry disclosure={disclosure} />
        </li>
      ))}
    </ul>
  );
}

/** The one Gmail tool the Mail Inbox Run calls itself, under the user's standing Approval (ADR 0075). */
export const LABEL_TOOL = "label_assistant";

/** One call that left the machine: where, when, under which answer, and the arguments in full. */
export function DisclosureEntry({ disclosure }: { disclosure: Disclosure }) {
  return (
    <>
      <span className="text-ink">
        Sent to {disclosure.connector} · {disclosure.tool}
        {/* A button act in the Mail tab has no Session (ADR 0066); a Sync's send has none either, from a task Extension. */}
        {disclosure.sessionId === undefined && (disclosure.connector === "gmail" || disclosure.connector.startsWith("mail-")) && (disclosure.tool === LABEL_TOOL ? " · Mail inbox run" : " · Mail tab")}
      </span>{" "}
      · <span className="tabular-nums">{formatClock(disclosure.disclosedAt)}</span> · {DISCLOSED_LABEL[disclosure.choice]}
      <pre className="code-block mt-1">
        {formatArguments(disclosure.arguments)}
      </pre>
      {disclosure.destination && <span className="block">Put at {disclosure.destination}</span>}
    </>
  );
}
