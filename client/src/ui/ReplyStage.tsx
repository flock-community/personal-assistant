import { useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { CatRig } from "./CatRig";
import {
  CatRun,
  CatTurn,
  CELL,
  FUR_LIGHT,
  KEYLINE,
  TURN_AROUND,
  TURN_LEFT,
  TURN_RIGHT,
  type SpriteSheet,
} from "./CatSprites";
import { PHASE_MS, type Phase } from "./choreography";
import { Windmill } from "./Mykonos";

/**
 * How far the cat's cell may hang off the strip's left edge when it lands
 * straight below a medallion near that edge: the cat itself is narrower
 * than its cell and stays on the strip.
 */
export const LAND_OVERHANG = 24;

/** The medallion ring's size (CatMedallion is h-9 w-9). */
export const RING = 36;

type StagePhase = Exclude<Phase, "home">;

type Turn = { sheet: SpriteSheet; reverse?: boolean };
type Drawing = "rig" | "run" | Turn;

/**
 * What the strip draws in each phase, in order. A phase with two drawings
 * hands over from the first to the second when the turn between them ends
 * (app.css, [data-slot]): the cat never changes view without the frames in
 * between. `from` is the phase before, for the one case it matters: a reply
 * so quick the cat turns back mid-run, round through its back view, without
 * sitting down first.
 */
function drawings(phase: StagePhase, from: StagePhase | undefined): Drawing[] {
  switch (phase) {
    case "leaving":
      return [];
    case "running-out":
      return [{ sheet: TURN_RIGHT }, "run"];
    case "arriving":
      return ["run", { sheet: TURN_RIGHT, reverse: true }];
    case "running-back":
      return [from === "running-out" ? { sheet: TURN_AROUND } : { sheet: TURN_LEFT }, "run"];
    case "readying":
      return [{ sheet: TURN_LEFT, reverse: true }, "rig"];
    default:
      return ["rig"];
  }
}

function draw(drawing: Drawing): ReactNode {
  if (drawing === "rig") return <CatRig />;
  if (drawing === "run") return <CatRun />;
  return <CatTurn sheet={drawing.sheet} reverse={drawing.reverse} />;
}

// The timers in useReplyChoreography and the keyframes in app.css read the
// same table, through these properties.
const DURATIONS = {
  "--cell-w": `${CELL.width}px`,
  "--cell-h": `${CELL.height}px`,
  "--ring": `${RING}px`,
  "--leave-ms": `${PHASE_MS.leaving}ms`,
  "--land-ms": `${PHASE_MS.landing}ms`,
  "--run-out-ms": `${PHASE_MS["running-out"]}ms`,
  "--arrive-ms": `${PHASE_MS.arriving}ms`,
  "--run-back-ms": `${PHASE_MS["running-back"]}ms`,
  "--ready-ms": `${PHASE_MS.readying}ms`,
  "--enter-ms": `${PHASE_MS.entering}ms`,
} as CSSProperties;

/**
 * A front paw hooked over the medallion's rim while the cat hangs below it.
 * The leg is the cat's own, reaching up behind the rim; only the paw is
 * drawn over the edge.
 */
function RimPaw({ side }: { side: "l" | "r" }) {
  return (
    <svg className={`rim-paw rim-${side}`} viewBox="0 0 12 18" width="12" height="18" aria-hidden="true">
      <ellipse cx="6" cy="4.4" rx="4.4" ry="3" fill={FUR_LIGHT} stroke={KEYLINE} strokeWidth="1" />
      <path d="M4.5,2.4 L4.5,4 M7.5,2.4 L7.5,4" stroke={KEYLINE} strokeWidth="0.6" strokeLinecap="round" />
    </svg>
  );
}

/**
 * The climb out of the medallion, drawn above everything: the medallion may
 * be the header's, outside the transcript that clips the strip. App.tsx
 * places this box over the medallion's ring and sets --land-x/--land-y, the
 * landing spot relative to the ring's centre (straight below it), so the
 * hand-over to the strip at touchdown is seamless.
 *
 * The pounce home (entering) played backwards: the cat's front paws come
 * over the rim, it lowers itself out from behind the frame's bottom edge,
 * hangs, lets go, and drops. Its body is drawn in a window clipped to
 * everything below the ring's middle except the ring itself, so what has not
 * climbed out yet is behind the medallion; the paws are drawn on the rim.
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
 * Down: seen from behind, the cat climbs out of the medallion it left (the
 * previous reply's, or the header's when that one is off screen): paws over
 * the rim, it lowers itself out, hangs, lets go, drops straight down, and
 * lands in a jiggling blob. Then it stands and turns side-on, and runs. The windmill looms in from
 * the right while the camera pulls back; the cat sits with its back to us,
 * wagging its tail at the sails. Up: it turns and runs back, turns its back again,
 * looks up at the new ring, crouches, wiggles, and leaps: it catches the rim
 * with its front paws, hangs, and hauls itself up behind the frame, and the
 * portrait rises back into it, so the revealed reply's medallion is where
 * it went.
 *
 * The cat runs mostly in place; it is the world that moves. Decoration
 * only: the text equivalent is the status text in ReplyIndicator.
 */
export function ReplyStage({ phase }: { phase: StagePhase }) {
  // The phase before this one (adjusted during render, React's pattern for
  // state derived from a changing prop).
  const [track, setTrack] = useState<{ phase: StagePhase; from?: StagePhase }>({ phase });
  if (track.phase !== phase) setTrack({ phase, from: track.phase });
  const list = drawings(phase, track.phase !== phase ? track.phase : track.from);
  const turn = list.find((drawing): drawing is Turn => typeof drawing === "object");
  const style = { ...DURATIONS, "--turn-ms": `${turn?.sheet.cycleMs ?? 0}ms` } as CSSProperties;
  return (
    <div data-reply-stage data-phase={phase} aria-hidden="true" className="reply-stage relative h-24 w-full" style={style}>
      <span className="ring absolute top-0 left-0 h-9 w-9 overflow-hidden rounded-full border-2 border-accent bg-page">
        <img src="/scene/medallion.png" alt="" className="ring-portrait h-full w-full object-cover" />
      </span>
      <div className="world absolute inset-0">
        <div className="windmill-slot absolute left-0">
          <Windmill className="h-36 w-36" />
        </div>
        <div className="cat absolute bottom-0 left-0">
          <div className="pose relative" style={{ width: CELL.width, height: CELL.height }}>
            {list.map((drawing, i) => (
              <div
                // The run and the rig carry on across phases; a turn is new each time.
                key={typeof drawing === "string" ? drawing : `turn-${phase}`}
                className="absolute inset-0"
                data-slot={list.length > 1 ? (i === 0 ? "first" : "then") : undefined}
              >
                {draw(drawing)}
              </div>
            ))}
          </div>
        </div>
      </div>
      {phase === "entering" && (
        <div className="grip absolute top-0 left-0 h-9 w-9">
          <RimPaw side="l" />
          <RimPaw side="r" />
        </div>
      )}
      {phase === "leaving" && <DropOverlay />}
    </div>
  );
}
