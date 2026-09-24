import type { CSSProperties } from "react";
import { createPortal } from "react-dom";
import { CatRig } from "./CatRig";
import { CatRun, CELL, FUR, FUR_LIGHT, KEYLINE } from "./CatSprites";
import { PHASE_MS, type Phase } from "./choreography";
import { Windmill } from "./Mykonos";

/** Where the cat touches down on the strip: its cell's left edge, in px from the strip's left. */
export const LAND_X = 60;

/** The medallion ring's size (CatMedallion is h-9 w-9). */
export const RING = 36;

type StagePhase = Exclude<Phase, "home">;

/** Which drawing the strip shows in each phase. `leaving` draws nothing here: the drop overlay has the cat. */
const DRAWING: Record<StagePhase, "rig" | "run" | "none"> = {
  leaving: "none",
  landing: "rig",
  "running-out": "run",
  arriving: "run",
  watching: "rig",
  "running-back": "run",
  readying: "rig",
  entering: "rig",
};

// The timers in useReplyChoreography and the keyframes in app.css read the
// same table, through these properties.
const DURATIONS = {
  "--cell-w": `${CELL.width}px`,
  "--cell-h": `${CELL.height}px`,
  "--ring": `${RING}px`,
  "--x-land": `${LAND_X}px`,
  "--leave-ms": `${PHASE_MS.leaving}ms`,
  "--land-ms": `${PHASE_MS.landing}ms`,
  "--run-out-ms": `${PHASE_MS["running-out"]}ms`,
  "--arrive-ms": `${PHASE_MS.arriving}ms`,
  "--run-back-ms": `${PHASE_MS["running-back"]}ms`,
  "--ready-ms": `${PHASE_MS.readying}ms`,
  "--enter-ms": `${PHASE_MS.entering}ms`,
} as CSSProperties;

/** A hind paw hooked over the medallion's rim while the cat hangs below it. */
function RimPaw({ side }: { side: "l" | "r" }) {
  return (
    <svg className={`rim-paw rim-paw-${side}`} viewBox="0 0 12 10" width="12" height="10" aria-hidden="true">
      <path d="M3,10 L3,5" stroke={KEYLINE} strokeWidth="5.4" strokeLinecap="round" />
      <path d="M3,10 L3,5" stroke={FUR} strokeWidth="3.6" strokeLinecap="round" />
      <ellipse cx="6" cy="4.2" rx="4.6" ry="3.2" fill={FUR_LIGHT} stroke={KEYLINE} strokeWidth="1" />
      <path d="M4.4,2.2 L4.4,4 M7.6,2.2 L7.6,4" stroke={KEYLINE} strokeWidth="0.6" strokeLinecap="round" />
    </svg>
  );
}

/**
 * The climb out of the medallion, drawn above everything: the medallion may
 * be the header's, outside the transcript that clips the strip. App.tsx
 * places this box over the medallion's ring and sets --land-x/--land-y, the
 * landing spot relative to the ring's centre, so the hand-over to the strip
 * at touchdown is seamless.
 *
 * The cat's body is drawn in a window clipped to everything below the
 * ring's middle except the ring itself, so it comes out from behind the
 * frame's bottom edge. Its hind paws are drawn outside that window, on top
 * of the rim, where they grip before the cat lets go.
 */
function DropOverlay() {
  return createPortal(
    <div data-cat-drop aria-hidden="true" className="cat-drop" style={DURATIONS}>
      <div className="drop-window">
        <div className="drop">
          <CatRig />
        </div>
      </div>
      <RimPaw side="l" />
      <RimPaw side="r" />
    </div>,
    document.body,
  );
}

/**
 * The Mykonos reply indicator: the strip under the user's message where the
 * cat waits for the reply.
 *
 * Down: seen from behind, the cat pokes its paws out of the medallion it
 * left (the previous reply's, or the header's when that one is off screen),
 * scrabbles, slides out long and limp, drops, rights itself, and lands in a
 * jiggling blob. Then it turns side-on and runs. The windmill looms in from
 * the right while the camera pulls back; the cat sits with its back to us,
 * wagging its tail at the sails. Up: it runs back, turns its back again,
 * looks up at the new ring, crouches, wiggles, and pounces in, so the
 * revealed reply's medallion is where it landed.
 *
 * The cat runs mostly in place; it is the world that moves. Decoration
 * only: the text equivalent is the status text in ReplyIndicator.
 */
export function ReplyStage({ phase }: { phase: StagePhase }) {
  const drawing = DRAWING[phase];
  return (
    <div data-reply-stage data-phase={phase} aria-hidden="true" className="reply-stage relative h-24 w-full" style={DURATIONS}>
      <span className="ring absolute top-0 left-0 h-9 w-9 rounded-full border-2 border-accent bg-page" />
      <div className="world absolute inset-0">
        <div className="windmill-slot absolute left-0">
          <Windmill className="h-36 w-36" />
        </div>
        <div className="cat absolute bottom-0 left-0">
          <div className="pose">{drawing === "rig" ? <CatRig /> : drawing === "run" ? <CatRun /> : null}</div>
        </div>
      </div>
      {phase === "leaving" && <DropOverlay />}
    </div>
  );
}
