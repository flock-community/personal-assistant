import type { CSSProperties } from "react";
import { CatSprite, CELL, type Pose } from "./CatSprites";
import { PHASE_MS, type Phase } from "./choreography";
import { Windmill } from "./Mykonos";

/** The one place a phase picks a pose. */
const POSE: Record<Exclude<Phase, "home">, Pose> = {
  leaving: "dive",
  landing: "land",
  "running-out": "run",
  arriving: "run",
  watching: "sit",
  "running-back": "run",
  entering: "leap",
};

// The timers in useReplyChoreography and the keyframes in app.css read the
// same table, through these properties; the cell size places the ring.
const STAGE_VARS = {
  "--cell-w": `${CELL.width}px`,
  "--cell-h": `${CELL.height}px`,
  "--leave-ms": `${PHASE_MS.leaving}ms`,
  "--land-ms": `${PHASE_MS.landing}ms`,
  "--run-out-ms": `${PHASE_MS["running-out"]}ms`,
  "--arrive-ms": `${PHASE_MS.arriving}ms`,
  "--run-back-ms": `${PHASE_MS["running-back"]}ms`,
  "--enter-ms": `${PHASE_MS.entering}ms`,
} as CSSProperties;

/**
 * The Mykonos reply indicator: the strip under the user's message where the
 * cat waits for the reply. The cat dives out of the previous reply's
 * medallion, or the header's when that one is off screen or there is none
 * (App.tsx measures which and sets --dx-from/--dy-from), and lands on the
 * strip; for the trip home a ring appears at the top left, the same box as
 * CatMedallion at the same place in the row, so the revealed reply's
 * medallion lands where the cat jumped in.
 *
 * The cat runs mostly in place; it is the world that moves. The windmill
 * looms in from the right, large, and shrinks with everything else as the
 * camera pulls back to half scale; it settles left of centre, standing to
 * the right of the cat and a little further back and higher, so the cat
 * sits in the foreground with its ear tips at the bottom of the wheel. When
 * the cat turns and runs back left, the windmill goes out the way it came.
 * Both stand in the world, which scales about its bottom left, so the
 * ground line holds. Decoration only: the text equivalent is the status
 * text in ReplyIndicator.
 */
export function ReplyStage({ phase }: { phase: Exclude<Phase, "home"> }) {
  return (
    <div data-reply-stage data-phase={phase} aria-hidden="true" className="reply-stage relative h-24 w-full" style={STAGE_VARS}>
      <span className="ring absolute top-0 left-0 h-9 w-9 rounded-full border-2 border-accent bg-page" />
      <div className="world absolute inset-0">
        <div className="windmill-slot absolute left-0">
          <Windmill className="h-36 w-36" />
        </div>
        <div className="cat absolute bottom-0 left-0">
          <CatSprite pose={POSE[phase]} />
        </div>
      </div>
    </div>
  );
}
