/**
 * The cat's two states. The
 * function signature is the enforcement: it takes exactly the two layout
 * booleans below and nothing else, so there is no parameter for
 * message content, reply latency or any inference to leak through. Content-
 * or latency-driven posture is a defect, not a style choice.
 *
 * Amended 2026-09-23: `composerFocused` is replaced by `composerHasText`.
 * The cold open is a focused empty input, so `composerFocused` was always
 * true there and WAITING could never render. `composerHasText` reads
 * whether the field is blank, never what is in it, so the prohibition on
 * content and latency holds and arity stays at two.
 *
 * WAITING is neither sessionHasUtterances nor composerHasText. ATTENDING is
 * either.
 *
 * Amended 2026-09-24: PER-32's "posture identical with and without the
 * indicator" holds for posture. The reply choreography (choreography.ts,
 * ReplyStage.tsx) animates the indicator element, which is drawn as the
 * same cat but is not a posture and never reaches this function.
 */

export type Posture = "WAITING" | "ATTENDING";

export function derivePosture(sessionHasUtterances: boolean, composerHasText: boolean): Posture {
  return sessionHasUtterances || composerHasText ? "ATTENDING" : "WAITING";
}
