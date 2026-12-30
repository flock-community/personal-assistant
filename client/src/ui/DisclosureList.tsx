import type { Disclosure } from "../capture/port";
import { DISCLOSED_LABEL, formatArguments } from "./approvals";
import { describeDevice, parseSetPlan } from "./setPlan";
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

/** The arguments on one line, for the folded Disclosure: `query: weather`, its values only where they are short. */
export function argumentsPreview(argumentsJson: string, limit = 90): string {
  let text: string;
  try {
    const value = JSON.parse(argumentsJson) as unknown;
    text =
      value !== null && typeof value === "object" && !Array.isArray(value)
        ? Object.entries(value)
            .map(([key, field]) => `${key}: ${typeof field === "string" ? field : JSON.stringify(field)}`)
            .join(" · ")
        : JSON.stringify(value);
  } catch {
    text = argumentsJson;
  }
  text = text.replace(/\s+/g, " ").trim();
  return text.length > limit ? `${text.slice(0, limit - 1)}…` : text;
}

/**
 * One call that left the machine: where, when and under which answer, with the arguments in full one click away and a
 * line of them in view. A Set plan for Ableton Live reads as its tempo and tracks.
 */
export function DisclosureEntry({ disclosure }: { disclosure: Disclosure }) {
  const plan = disclosure.connector === "ableton" ? parseSetPlan(disclosure.arguments) : undefined;
  return (
    <>
      <span className="text-ink">
        Sent to {disclosure.connector} · {disclosure.tool}
        {/* A button act in the Mail tab has no Session (ADR 0066); a Sync's send has none either, from a task Extension. */}
        {disclosure.sessionId === undefined && (disclosure.connector === "gmail" || disclosure.connector.startsWith("mail-")) && (disclosure.tool === LABEL_TOOL ? " · Mail inbox run" : " · Mail tab")}
      </span>{" "}
      · <span className="tabular-nums">{formatClock(disclosure.disclosedAt)}</span> · {DISCLOSED_LABEL[disclosure.choice]}
      {plan && (
        <ul aria-label="The plan sent to Live" className="set-summary m-0 mt-1 list-none p-0">
          {plan.tempo !== undefined && <li>Tempo {plan.tempo} BPM</li>}
          {plan.tracks.map((track, index) => (
            <li key={index}>
              <span className="text-ink">{track.name}</span>: {describeDevice(track.instrument)}
              {track.effects.length > 0 && <> → {track.effects.map(describeDevice).join(", ")}</>}
            </li>
          ))}
        </ul>
      )}
      <details className="disclosure-exact mt-1">
        <summary className="cursor-pointer">
          <span className="hud-label">Exactly what was sent</span>
          {!plan && <span className="disclosure-preview"> {argumentsPreview(disclosure.arguments)}</span>}
        </summary>
        <pre className="code-block mt-1">
          {formatArguments(disclosure.arguments)}
        </pre>
      </details>
      {disclosure.destination && <span className="block">Put at {disclosure.destination}</span>}
    </>
  );
}
