import { useEffect, useId, useState } from "react";
import type { Delegation, DelegationProgress, Delegations } from "../capture/port";
import { AGENT_REACH, MAX_BRIEF, STATE_LABEL, folderName, isActive } from "./delegations";
import { Icon } from "./Icon";
import { LoadingRows } from "./LoadingRows";
import type { Outcome } from "./outcome";
import { pollWhile } from "./runView";

export interface HandOver {
  agent: string;
  folder: string;
  brief: string;
}

export interface AgentActions {
  /** What the agent said and did so far. */
  onProgress: (id: string) => Promise<Outcome<DelegationProgress>>;
  /** Starts the work: a draft by its id, or a new one. The press is the user's Approval of exactly this text. */
  onStart: (work: HandOver, draft?: string) => Promise<Outcome<unknown>>;
  onSaveDraft: (brief: string) => Promise<Outcome<unknown>>;
  onStop: (id: string) => Promise<Outcome<unknown>>;
  onDelete: (id: string) => Promise<Outcome<unknown>>;
}

/**
 * The Agents view (ADR 0103): write a Brief and hand it to an agent, start or delete the drafts, and follow what was
 * handed over. In the menu while the Feature is on.
 */
export function AgentsView({
  listing,
  actions,
  onOpenFeature,
}: {
  listing?: Delegations;
  actions: AgentActions;
  /** The Feature on the Features page: its folders, Privacy and switch. */
  onOpenFeature: () => void;
}) {
  const ready = listing && listing.agents.length > 0 && listing.folders.length > 0;
  const drafts = listing?.delegations.filter(({ state }) => state === "DRAFT") ?? [];
  const started = listing?.delegations.filter(({ state }) => state !== "DRAFT") ?? [];
  return (
    <article aria-labelledby="view-title-agents" className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-agents" className="page-heading page-heading-repeat">
          Agents
        </h2>
        {listing?.enabled && (
          <button type="button" onClick={onOpenFeature} className="hud-button">
            <Icon name="features" />
            Open in Features
          </button>
        )}
      </div>
      {!listing ? (
        <LoadingRows
          label="Loading the work of the agents."
          count={2}
          className="flex flex-col gap-2"
          row={<span className="skeleton block h-16 w-full" />}
        />
      ) : !listing.enabled ? (
        <div>
          <div className="empty-list scheduled-off">
            <span className="scheduled-off-icon" aria-hidden="true">
              <Icon name="agents" className="h-6 w-6" />
            </span>
            <h3 className="hud-label m-0 text-accent">Agents are off</h3>
            <p className="m-0 max-w-[46ch] text-sm text-muted">
              Hand work in your code folders to Pi or Claude Code. Add a folder and turn it on, and it joins the menu.
            </p>
            <button type="button" onClick={onOpenFeature} className="hud-button hud-button-primary">
              Open in Features
            </button>
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-6">
          {ready ? (
            <section aria-label="New work">
              <h3 className="hud-label m-0 mb-2 text-accent">Hand over work</h3>
              <BriefForm listing={listing} actions={actions} />
            </section>
          ) : (
            <p className="m-0 text-sm text-warn">
              {listing.agents.length === 0
                ? "Neither Pi nor Claude Code was found on this computer. Install one of them first."
                : "No folder is listed. Add one on the Features page first."}
            </p>
          )}
          {drafts.length > 0 && (
            <section aria-label="Drafts">
              <h3 className="hud-label m-0 mb-2 text-accent">Drafts</h3>
              <ul className="m-0 flex list-none flex-col gap-3 p-0">
                {drafts.map((draft) => (
                  <li key={draft.id} className="border border-line-soft p-3">
                    {draft.source && <p className="m-0 mb-2 text-sm text-muted">Proposed by {draft.source}</p>}
                    <BriefForm listing={listing} actions={actions} draft={draft} canStart={ready} />
                  </li>
                ))}
              </ul>
            </section>
          )}
          {started.length > 0 && (
            <section aria-label="Handed over">
              <h3 className="hud-label m-0 mb-2 text-accent">Handed over</h3>
              <ul className="m-0 flex list-none flex-col gap-3 p-0">
                {started.map((work) => (
                  <Work key={work.id} work={work} listing={listing} actions={actions} />
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
    </article>
  );
}

function useAct() {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  async function act(work: () => Promise<Outcome<unknown>>): Promise<boolean> {
    setBusy(true);
    setProblem(undefined);
    const outcome = await work();
    setBusy(false);
    if (!outcome.ok) setProblem(outcome.problem);
    return outcome.ok;
  }
  return { busy, problem, act };
}

function Problem({ text }: { text?: string }) {
  return text ? (
    <p role="alert" className="m-0 text-sm break-words text-danger">
      {text}
    </p>
  ) : null;
}

/** A new Brief, or a draft to read, change and start. */
function BriefForm({
  listing,
  actions,
  draft,
  canStart = true,
}: {
  listing: Delegations;
  actions: AgentActions;
  draft?: Delegation;
  canStart?: boolean;
}) {
  const [brief, setBrief] = useState(draft?.brief ?? "");
  const [chosenAgent, setAgent] = useState(draft?.agent);
  const [chosenFolder, setFolder] = useState(draft?.folder);
  const { busy, problem, act } = useAct();
  const id = useId();
  // A choice that left the list falls back to the first one on it, which is the one shown.
  const agent = listing.agents.find((each) => each.id === chosenAgent)?.id ?? listing.agents[0]?.id ?? "";
  const folder = listing.folders.find((each) => each === chosenFolder) ?? listing.folders[0] ?? "";
  const empty = brief.trim() === "";

  async function start() {
    if (await act(() => actions.onStart({ agent, folder, brief }, draft?.id))) setBrief("");
  }

  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        void start();
      }}
    >
      <label htmlFor={`${id}-brief`} className="text-sm text-muted">
        What must the agent do? It gets exactly this text and knows nothing else of your conversations.
      </label>
      <textarea
        id={`${id}-brief`}
        rows={draft ? 5 : 4}
        maxLength={MAX_BRIEF}
        value={brief}
        onChange={(event) => setBrief(event.target.value)}
        className="hud-input w-full"
      />
      {canStart && (
        <>
          <div className="flex flex-wrap gap-3">
            <label className="flex flex-col gap-1 text-sm text-muted">
              Agent
              <select value={agent} onChange={(event) => setAgent(event.target.value)} className="hud-input">
                {listing.agents.map((each) => (
                  <option key={each.id} value={each.id}>
                    {each.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex min-w-0 flex-col gap-1 text-sm text-muted">
              Folder
              <select value={folder} title={folder} onChange={(event) => setFolder(event.target.value)} className="hud-input max-w-full">
                {listing.folders.map((each) => (
                  <option key={each} value={each}>
                    {each}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <p className="m-0 max-w-[70ch] text-sm text-muted">{AGENT_REACH}</p>
        </>
      )}
      <Problem text={problem} />
      <div className="flex flex-wrap gap-2">
        {canStart && (
          <button type="submit" disabled={busy || empty} className="hud-button hud-button-primary">
            Hand over
          </button>
        )}
        {draft ? (
          <button type="button" disabled={busy} onClick={() => void act(() => actions.onDelete(draft.id))} className="hud-button hud-button-danger">
            Delete draft
          </button>
        ) : (
          <button
            type="button"
            disabled={busy || empty}
            onClick={async () => {
              if (await act(() => actions.onSaveDraft(brief))) setBrief("");
            }}
            className="hud-button"
          >
            Save as draft
          </button>
        )}
      </div>
    </form>
  );
}

function when(instant: string): string {
  return new Date(instant).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

/** Open while the agent works, and then read again every few seconds. Closed afterwards, and read when it is opened. */
function Progress({ work, onProgress }: { work: Delegation; onProgress: AgentActions["onProgress"] }) {
  const working = work.state === "WORKING";
  const [open, setOpen] = useState(working);
  const [progress, setProgress] = useState<DelegationProgress>();
  const [problem, setProblem] = useState<string>();
  useEffect(() => {
    if (!open) return;
    let current = true;
    const read = async () => {
      const outcome = await onProgress(work.id);
      if (!current) return;
      setProblem(outcome.ok ? undefined : outcome.problem);
      if (outcome.ok) setProgress(outcome.value);
    };
    void read();
    const stop = working
      ? pollWhile(async () => {
          if (document.visibilityState === "visible") await read();
          return true;
        })
      : undefined;
    return () => {
      current = false;
      stop?.();
    };
  }, [open, working, work.id, onProgress]);

  if (work.state === "WAITING") return null;
  return (
    <details open={open} onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="hud-label text-accent">{working ? "What it does now" : "What it did"}</summary>
      <Problem text={problem} />
      {progress && <Steps progress={progress} working={working} branch={work.branch} />}
    </details>
  );
}

/** The steps, the newest in view while the agent works, and how to go on with its session in a terminal. */
export function Steps({ progress, working, branch }: { progress: DelegationProgress; working: boolean; branch?: string }) {
  const { steps, resume } = progress;
  return (
    <>
      {steps.length === 0 ? (
        <p className="m-0 mt-1 text-sm text-muted">{working ? "It has not said or done anything yet." : "No steps were kept."}</p>
      ) : (
        <div tabIndex={0} role="log" aria-label="Steps of the agent" className="mt-1 flex max-h-80 flex-col-reverse overflow-y-auto">
          {/* Reversed, the box stays at its end as steps come in; the list itself is in order. */}
          <ol className="m-0 flex list-none flex-col gap-1 p-0">
            {steps.map((step, index) => (
              <li key={index} className={`text-sm break-words whitespace-pre-wrap ${step.kind === "DID" ? "font-mono text-xs text-muted" : ""}`}>
                {step.text}
              </li>
            ))}
          </ol>
        </div>
      )}
      {resume && (
        <div className="mt-2">
          <p className="m-0 mb-1 text-sm text-muted">Go on with this session yourself: run this in a terminal.
            {branch && (
              <>
                {" "}
                Switch to <code className="font-mono">{branch}</code> first to have its changes.
              </>
            )}
          </p>
          <pre tabIndex={0} aria-label="Command to open the session" className="code-block m-0">
            {resume}
          </pre>
        </div>
      )}
    </>
  );
}

/** One that was handed over: where it stands, where its changes are, and the agent's answer as plain text. */
function Work({ work, listing, actions }: { work: Delegation; listing: Delegations; actions: AgentActions }) {
  const { busy, problem, act } = useAct();
  const active = isActive(work);
  const agent = listing.agents.find(({ id }) => id === work.agent)?.name ?? work.agent;
  return (
    <li className="flex flex-col gap-2 border border-line-soft p-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span role="status" className={`hud-chip ${active ? "hud-chip-pending" : work.state === "FINISHED" ? "" : "hud-chip-warn"}`}>
          {STATE_LABEL[work.state]}
        </span>
        <span className="text-sm">
          {agent} in <strong title={work.folder}>{folderName(work.folder ?? "")}</strong>
        </span>
        <span className="text-xs text-muted">{when(work.endedAt ?? work.startedAt ?? work.createdAt)}</span>
      </div>
      <p className="m-0 max-h-40 overflow-y-auto text-sm break-words whitespace-pre-wrap text-muted" tabIndex={0} aria-label="Brief">
        {work.brief}
      </p>
      {work.branch ? (
        <p className="m-0 text-sm break-words">
          Its changes are on the branch <code>{work.branch}</code>.
        </p>
      ) : (
        work.changes && <p className="m-0 text-sm break-words">{work.changes}</p>
      )}
      <Progress work={work} onProgress={actions.onProgress} />
      {work.result && (
        <details open={work.state === "FAILED"}>
          <summary className="hud-label text-accent">{work.state === "FAILED" ? "Why it failed" : "Its answer"}</summary>
          <p className="m-0 mt-1 text-sm break-words whitespace-pre-wrap">{work.result}</p>
        </details>
      )}
      <Problem text={problem} />
      <div>
        {active ? (
          <button type="button" disabled={busy} onClick={() => void act(() => actions.onStop(work.id))} className="hud-button hud-button-danger">
            Stop
          </button>
        ) : (
          <button type="button" disabled={busy} onClick={() => void act(() => actions.onDelete(work.id))} className="hud-button">
            Remove from list
          </button>
        )}
      </div>
    </li>
  );
}
