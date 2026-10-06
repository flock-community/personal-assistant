import type { Disclosure } from "../capture/port";
import { CHOICE_LABEL, formatArguments } from "./approvals";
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
      aria-label={`Sent ${count} ${count === 1 ? "call" : "calls"} to Connectors`}
      onClick={onToggle}
      className="inline-flex h-6 w-6 flex-none cursor-pointer items-center justify-center rounded-full border-0 bg-transparent p-0 text-accent focus-visible:outline-2 focus-visible:outline-accent"
    >
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4">
        <circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" strokeWidth="1.5" />
        <path d="M4.5 8h6M8 5l3 3-3 3" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    </button>
  );
}

export function DisclosureList({ id, disclosures, hidden, className = "" }: { id: string; disclosures: Disclosure[]; hidden: boolean; className?: string }) {
  return (
    <ul id={id} hidden={hidden} aria-label="Sent to Connectors" className={`m-0 list-none space-y-2 p-0 text-xs text-muted ${className}`}>
      {disclosures.map((disclosure) => (
        <li key={disclosure.disclosureId} className="max-w-full">
          <DisclosureEntry disclosure={disclosure} />
        </li>
      ))}
    </ul>
  );
}

/** One call that left the machine: where, when, under which answer, and the arguments in full. */
export function DisclosureEntry({ disclosure }: { disclosure: Disclosure }) {
  return (
    <>
      <span className="text-ink">
        Sent to {disclosure.connector} · {disclosure.tool}
      </span>{" "}
      · <span className="tabular-nums">{formatClock(disclosure.disclosedAt)}</span> · {CHOICE_LABEL[disclosure.choice]}
      <pre className="m-0 mt-1 rounded-sm border border-line bg-crust p-2 font-mono break-words whitespace-pre-wrap text-ink">
        {formatArguments(disclosure.arguments)}
      </pre>
    </>
  );
}
