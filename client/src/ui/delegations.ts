import { useCallback, useEffect, useRef, useState } from "react";
import { BackendRejected, Unreachable, type Delegation, type DelegationState, type Delegations, type Transport } from "../capture/port";
import { pollWhile } from "./runView";

/** The id of the Feature that holds the folders and the switch (ADR 0103), and of the Connector on its Approvals. */
export const AGENTS = "agents";

export const MAX_BRIEF = 20_000;

/** What the user should know before each start. The text is the same on the Approval card and in the Agents view. */
export const AGENT_REACH =
  "The agent works in a copy of the folder, on a git branch of its own. It runs with your rights: it can read your other files and use the network, and the provider of its model gets what it reads.";

export const STATE_LABEL: Record<DelegationState, string> = {
  DRAFT: "Draft",
  WAITING: "Waiting",
  WORKING: "Working",
  FINISHED: "Finished",
  FAILED: "Failed",
  STOPPED: "Stopped",
  INTERRUPTED: "Interrupted",
};

export function isActive({ state }: Pick<Delegation, "state">): boolean {
  return state === "WAITING" || state === "WORKING";
}

/** The last part of a folder's path, which is how the user knows it. */
export function folderName(folder: string): string {
  return folder.split("/").filter(Boolean).at(-1) ?? folder;
}

/** What a hand-over sends, read from the arguments of its Approval. Undefined when they hold anything else. */
export function handOver(raw: string): { agent: string; folder: string; brief: string } | undefined {
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const { agent, folder, brief, ...rest } = parsed;
    if (typeof agent !== "string" || typeof folder !== "string" || typeof brief !== "string") return undefined;
    return Object.keys(rest).length === 0 ? { agent, folder, brief } : undefined;
  } catch {
    return undefined;
  }
}

const REFUSED: Record<string, string> = {
  "delegations-off": "Agents are switched off on the Features page.",
  "invalid-brief": `Write what the agent must do, in at most ${MAX_BRIEF} characters.`,
  "unknown-agent": "This agent is no longer on this computer.",
  "unknown-folder": "This folder is no longer on the list. Add it on the Features page.",
  "delegation-not-found": "This work was deleted.",
  "delegation-started": "This work was started already.",
  "delegation-active": "Stop it before you delete it.",
};

export function delegationRefusal(error: BackendRejected): string {
  return REFUSED[error.code] ?? error.message;
}

/** Those that were under way in `before` and have ended in `after`. */
export function ended(before: Delegation[], after: Delegation[]): Delegation[] {
  const active = new Set(before.filter(isActive).map(({ id }) => id));
  return after.filter((each) => active.has(each.id) && !isActive(each));
}

/**
 * The work handed to agents, read again while some of it is under way. [onEnded] gets what ended since the last read, so
 * the Session it was asked in can show the answer. Undefined until the first read.
 */
export function useDelegations(transport: Pick<Transport, "listDelegations">, onEnded: (ended: Delegation[]) => void) {
  const [listing, setListing] = useState<Delegations>();
  const held = useRef<Delegation[]>([]);
  const latest = useRef(onEnded);
  useEffect(() => {
    latest.current = onEnded;
  });

  const refresh = useCallback(async (): Promise<void> => {
    try {
      const found = await transport.listDelegations();
      const over = ended(held.current, found.delegations);
      held.current = found.delegations;
      setListing(found);
      if (over.length > 0) latest.current(over);
    } catch (error) {
      // A backend from before Delegations rejects the request; the menu then has no Agents.
      if (!(error instanceof Unreachable || error instanceof BackendRejected)) throw error;
    }
  }, [transport]);

  const active = listing?.delegations.some(isActive) ?? false;
  useEffect(() => {
    if (!active) return;
    return pollWhile(async () => {
      if (document.visibilityState === "visible") await refresh();
      return true;
    });
  }, [active, refresh]);

  return { listing, refresh };
}
