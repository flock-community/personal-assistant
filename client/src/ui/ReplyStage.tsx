import type { CSSProperties } from "react";
import { CatSprite, CELL, type Pose } from "./CatSprites";
import { PHASE_MS, type Phase } from "./choreography";
import { Windmill } from "./Mykonos";

/** The one place a phase picks a pose. */
const POSE: Record<Exclude<Phase, "home">, Pose> = {
  leaving: "leap",
  "running-out": "run",
  arriving: "run",
  watching: "sit",
  "running-back": "run",
  wrapping: "run",
  entering: "leap",
};

// The timers in useReplyChoreography and the keyframes in app.css read the
// same table, through these properties; the cell size places the ring.
const STAGE_VARS = {
  "--cell-w": `${CELL.width}px`,
  "--cell-h": `${CELL.height}px`,
  "--leave-ms": `${PHASE_MS.leaving}ms`,
  "--run-out-ms": `${PHASE_MS["running-out"]}ms`,
  "--arrive-ms": `${PHASE_MS.arriving}ms`,
  "--run-back-ms": `${PHASE_MS["running-back"]}ms`,
  "--wrap-ms": `${PHASE_MS.wrapping}ms`,
  "--enter-ms": `${PHASE_MS.entering}ms`,
} as CSSProperties;

/**
 * The Mykonos reply indicator: the strip the cat crosses between its
 * medallion and the windmill. The ring at the top left is the same box as
 * CatMedallion, at the same place in the row, so the revealed reply's
 * medallion lands where the cat jumped in.
 *
 * The windmill stands outside the scaled world so it keeps to the strip's
 * true right edge while the camera pulls back; the world scales about its
 * bottom left, so the ground line holds and the cat drifts left as it
 * shrinks. Decoration only: the text equivalent is the status text in
 * ReplyIndicator.
 */
export function ReplyStage({ phase }: { phase: Exclude<Phase, "home"> }) {
  return (
    <div data-reply-stage data-phase={phase} aria-hidden="true" className="reply-stage relative h-24 w-full overflow-hidden" style={STAGE_VARS}>
      <span className="absolute top-0 left-0 h-9 w-9 rounded-full border-2 border-accent bg-page" />
      <div className="windmill-slot absolute right-2 bottom-0">
        <Windmill className="h-16 w-16" />
      </div>
      <div className="world absolute inset-0">
        <div className="cat absolute bottom-0 left-0">
          <CatSprite pose={POSE[phase]} />
        </div>
      </div>
    </div>
  );
}
