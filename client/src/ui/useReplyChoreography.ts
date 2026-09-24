import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  AT_HOME,
  hasArrived,
  onSignals,
  onTimeout,
  phaseDuration,
  reducedPhase,
  withheld,
  type Machine,
  type Phase,
  type Signals,
} from "./choreography";
import type { LocalMessage } from "./messages";

const REDUCED_MOTION = "(prefers-reduced-motion: reduce)";

function subscribeReducedMotion(onChange: () => void): () => void {
  const query = window.matchMedia?.(REDUCED_MOTION);
  if (!query) return () => {};
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}

function readReducedMotion(): boolean {
  return window.matchMedia?.(REDUCED_MOTION).matches ?? false;
}

export function usePrefersReducedMotion(): boolean {
  return useSyncExternalStore(subscribeReducedMotion, readReducedMotion, () => false);
}

/**
 * Drives the reply choreography (choreography.ts) with timers, and holds
 * back replies until the cat has carried them home.
 *
 * `enabled` is the Mykonos family: Terminal draws no cat in motion. Under
 * reduced motion the machine stays home and the stage draws the still
 * `watching` frame while a reply is in progress; nothing is withheld.
 */
export function useReplyChoreography({
  active,
  messages,
  enabled,
}: {
  active: boolean;
  messages: LocalMessage[];
  enabled: boolean;
}): { phase: Phase; visible: LocalMessage[] } {
  const reduced = usePrefersReducedMotion();
  const motion = enabled && !reduced;
  const [machine, setMachine] = useState<Machine>(AT_HOME);
  const arrived = hasArrived(messages, machine.seen);

  // The timers read the latest signals rather than the ones closed over
  // when the phase began.
  const latest = useRef<{ signals: Signals; messages: LocalMessage[] }>({ signals: { active, arrived }, messages });
  latest.current = { signals: { active, arrived }, messages };

  useEffect(() => {
    if (!motion) {
      setMachine(AT_HOME);
      return;
    }
    setMachine((current) => onSignals(current, { active, arrived }, messages));
    // messages only matters at departure, where it is read through `latest`
    // on the next signal; listing it would re-run this on every poll.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [motion, active, arrived]);

  useEffect(() => {
    const duration = phaseDuration(machine.phase);
    if (!motion || duration === undefined) return;
    const handle = setTimeout(() => {
      setMachine((current) => {
        const next = onTimeout(current, latest.current.signals);
        // A timeout that lands the cat home may find the next reply already owed.
        return next.phase === "home" ? onSignals(next, latest.current.signals, latest.current.messages) : next;
      });
    }, duration);
    return () => clearTimeout(handle);
  }, [motion, machine.phase]);

  return motion
    ? { phase: machine.phase, visible: withheld(messages, machine.seen) }
    : { phase: reducedPhase(active), visible: messages };
}
