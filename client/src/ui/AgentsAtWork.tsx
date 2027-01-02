import { useEffect, useState } from "react";
import type { Delegation, Delegations, DelegationStep } from "../capture/port";
import type { AgentActions } from "./AgentsView";
import { folderName, isActive } from "./delegations";
import { viewHref } from "./route";
import { pollWhile } from "./runView";

/** "1 minute", "12 minutes": how long it is since then. */
export function minutes(since: string, now: Date): string {
  const count = Math.floor((now.getTime() - Date.parse(since)) / 60_000);
  if (count < 1) return "less than a minute";
  return count === 1 ? "1 minute" : `${count} minutes`;
}

/** What the agents work on now (ADR 0106), one line each, in Decisions. Nothing while none works. */
export function AgentsAtWork({ listing, onProgress }: { listing: Delegations; onProgress: AgentActions["onProgress"] }) {
  const active = listing.delegations.filter(isActive);
  if (active.length === 0) return null;
  return (
    <section aria-labelledby="decisions-agents">
      <h3 id="decisions-agents" className="hud-label m-0 mb-3">
        Agents at work <span className="tasks-count">{active.length}</span>
      </h3>
      <ul className="decisions-closed">
        {active.map((work) => (
          <AtWork key={work.id} work={work} name={listing.agents.find(({ id }) => id === work.agent)?.name ?? "The agent"} onProgress={onProgress} />
        ))}
      </ul>
    </section>
  );
}

function AtWork({ work, name, onProgress }: { work: Delegation; name: string; onProgress: AgentActions["onProgress"] }) {
  const working = work.state === "WORKING";
  const [step, setStep] = useState<DelegationStep>();
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    if (!working) return;
    let current = true;
    const read = async () => {
      const outcome = await onProgress(work.id);
      if (!current) return;
      if (outcome.ok) setStep(outcome.value.steps.at(-1));
      setNow(new Date());
    };
    void read();
    const stop = pollWhile(async () => {
      if (document.visibilityState === "visible") await read();
      return true;
    });
    return () => {
      current = false;
      stop();
    };
  }, [working, work.id, onProgress]);

  return (
    <li>
      <div className="min-w-0 flex-1">
        <p className="m-0 font-medium break-words">{work.brief.trim().split("\n")[0]}</p>
        <p className="m-0 text-sm break-words text-muted">
          {name} in {folderName(work.folder ?? "")}
          {working ? ` · works for ${minutes(work.startedAt ?? work.createdAt, now)}` : " · waits for the work before it"}
        </p>
        {step && (
          <p className="m-0 truncate text-sm text-muted" title={step.text}>
            Last step {minutes(step.at, now)} ago: {step.text}
          </p>
        )}
      </div>
      <a href={viewHref("agents")} className="hud-button hud-button-quiet">
        Open Agents
      </a>
    </li>
  );
}
