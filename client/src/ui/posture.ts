/**
 * The cat's two states (DESIGN.md, "The entity — the cat", rule 3). The
 * function signature is the enforcement: it takes exactly the two layout
 * booleans DESIGN.md names and nothing else, so there is no parameter for
 * message content, reply latency or any inference to leak through. Content-
 * or latency-driven posture is a defect, not a style choice — see
 * build-decisions.md §CONSCIENCE 4.
 *
 * ATTENDING is composerFocused (the user is writing, so the cat's gaze has
 * something to land on) or sessionHasUtterances (a reply exists to attend
 * to). WAITING is the remaining case: a cold, unfocused, empty session.
 */

export type Posture = "WAITING" | "ATTENDING";

export function derivePosture(sessionHasUtterances: boolean, composerFocused: boolean): Posture {
  return sessionHasUtterances || composerFocused ? "ATTENDING" : "WAITING";
}
