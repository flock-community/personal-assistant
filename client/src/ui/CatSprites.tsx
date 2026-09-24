/**
 * The assistant cat in motion, for the reply indicator (ReplyStage.tsx).
 *
 * These are sprites, not postures: Cat.tsx rule 3 still holds (two postures,
 * from ./posture.ts) and rules 1 and 2 bind every frame here — strict
 * profile, one dot eye, no mouth, never facing the user. Two frames bend
 * the letter of those rules while keeping their point: the run and leap
 * frames are drawn mirrored for the trip back to the ring, a profile
 * facing left; and the seated pose watches the windmill from behind,
 * looking up, with its back to the user, so it shows no face at all — no
 * eye, and nothing that could read as an expression.
 *
 * Mykonos draws the cat as produced rasters (see the note in Cat.tsx). The
 * sprite sheets below are produced the same way, under /public/scene, and
 * inspected frame by frame before SPRITES_PRODUCED flips. Until they land,
 * STANDIN draws the same poses as inline keyline SVG, packed into the same
 * sheet geometry, so the switch is a URL swap and nothing else changes.
 *
 * Sheet geometry (CELL, in CSS px; the produced files are 2x, 160x120 a cell):
 *   cat-run.webp   8 cells in one row: one run cycle, paws on an invisible
 *                  ground 5px above the cell bottom
 *   cat-leap.webp  1 cell: airborne, stretched out straight and level,
 *                  forelegs reaching forward, hind legs trailing (the CSS
 *                  turns it head-down for the dive and nose-up for the leap)
 *   cat-sit.webp   1 cell: seated, seen from behind, head tilted up at the
 *                  sails, no tail drawn
 *   cat-tail.webp  1 cell: the tail alone, same frame as cat-sit, lying out
 *                  to the right on the ground; its root at TAIL_PIVOT, at
 *                  the bottom centre of the haunches
 */

import type { CSSProperties } from "react";

/** Flip once the four cat-*.webp sheets are in /public/scene and inspected. */
export const SPRITES_PRODUCED = false;

export const CELL = { width: 80, height: 60 } as const;

/** The stand-in frames are drawn in these units and scaled to CELL. */
const DRAW = { width: 64, height: 48 } as const;

export type Pose = "run" | "leap" | "sit";

export interface SpriteSheet {
  src: string;
  frames: number;
  /** One cycle through the frames, for `run`. */
  cycleMs?: number;
}

export interface CatSprites {
  run: SpriteSheet;
  leap: SpriteSheet;
  sit: SpriteSheet;
  tail: SpriteSheet & { pivot: string };
}

const RUN_CYCLE_MS = 480;

// Mykonos illustrations draw in their own colours (Mykonos.tsx); a data URI
// cannot read theme tokens anyway.
const FUR = "#d98a4a";
const FUR_LIGHT = "#fbf3e8";
const KEYLINE = "#1b1d21";

const STROKE = `stroke="${KEYLINE}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"`;

/**
 * A running cat, 64x48, facing right, in one of four leg positions.
 * `legs` are [front, back] end points on the ground; `bob` lifts the body.
 */
function runFrame(legs: [front: number, back: number], bob: number): string {
  const [front, back] = legs;
  return `<g transform="translate(0 ${bob})">
    <path d="M12,24 C6,20 4,13 9,9" fill="none" ${STROKE}/>
    <path d="M13,31 C10,20 28,14 42,17 C50,19 52,25 49,31 C44,38 20,40 13,31 Z" fill="${FUR}" ${STROKE}/>
    <path d="M22,34 C28,36 40,36 46,32 C42,36 28,38 22,34 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <g ${STROKE} opacity="0.55"><path d="M24,18 L26,24"/><path d="M32,16 L34,22"/></g>
    <path d="M44,34 L${front},44" fill="none" ${STROKE}/>
    <path d="M18,35 L${back},44" fill="none" ${STROKE}/>
    <path d="M45,21 C44,13 50,8 57,10 C62,12 63,18 60,23 C57,27 48,28 45,21 Z" fill="${FUR}" ${STROKE}/>
    <path d="M49,11 L48,3 L55,8 Z" fill="${FUR}" ${STROKE}/>
    <circle cx="57" cy="16" r="1.5" fill="${KEYLINE}"/>
    <path d="M62,19 L64,19.5" fill="none" ${STROKE}/>
  </g>`;
}

const RUN_FRAMES = [
  runFrame([56, 6], 0), // full stretch
  runFrame([50, 12], 1), // landing
  runFrame([44, 18], 2), // contact, legs under
  runFrame([38, 26], 1), // gather
];

// Stretched out straight; ReplyStage turns it head-down for the dive out of
// the medallion and nose-up for the leap back into the ring.
const LEAP_FRAME = runFrame([58, 4], 0);

// The seated cat from behind, looking up: a pear of a back, the haunches
// spread on the ground, the head tipped back so both ears show against the
// sky. No face is visible. Drawn smaller than the running cat: it sits at
// the foot of the windmill's tower, which has to stay in view above it.
const SEATED = "translate(32 44) scale(0.72) translate(-32 -44)";
const SIT_FRAME = `<g transform="${SEATED}" ${STROKE}>
    <path d="M17,44 C13,32 19,18 32,16 C45,18 51,32 47,44 Z" fill="${FUR}"/>
    <path d="M12,44 C12,38 17,36 21,40 C22,42 21,44 19,44 Z" fill="${FUR}"/>
    <path d="M52,44 C52,38 47,36 43,40 C42,42 43,44 45,44 Z" fill="${FUR}"/>
    <g opacity="0.55"><path d="M26,24 C30,26 34,26 38,24"/><path d="M24,30 C29,32 35,32 40,30"/><path d="M25,36 C29,38 35,38 39,36"/></g>
    <path d="M23,13 C23,5 41,5 41,13 C41,19 36,22 32,22 C28,22 23,19 23,13 Z" fill="${FUR}"/>
    <path d="M24,10 L21,1 L30,6 Z" fill="${FUR}"/>
    <path d="M40,10 L43,1 L34,6 Z" fill="${FUR}"/>
    <path d="M25,8 L23,3 L28,6 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M39,8 L41,3 L36,6 Z" fill="${FUR_LIGHT}" stroke="none"/>
  </g>`;

// The tail alone, in the same frame as SIT_FRAME, coming out from behind
// the right haunch and lying along the ground to the right. Its root sits
// inside the haunch, so the body (drawn on top) hides where it starts and
// the tail reads as behind the cat. The root is the wag pivot.
const TAIL_ROOT = { x: 44, y: 40 } as const;
const TAIL_PATH = `M${TAIL_ROOT.x},${TAIL_ROOT.y} C52,44 60,44 62,36`;
const TAIL_FRAME = `<g transform="${SEATED}" fill="none" stroke-linecap="round">
    <path d="${TAIL_PATH}" stroke="${KEYLINE}" stroke-width="5.2"/>
    <path d="${TAIL_PATH}" stroke="${FUR}" stroke-width="3"/>
    <g stroke="${KEYLINE}" stroke-width="1.2" opacity="0.55"><path d="M54,42 L55,44"/><path d="M59.5,40.5 L61,42"/></g>
  </g>`;
// The root after SEATED's scale about the cell's bottom centre.
const TAIL_PIVOT = `${((32 + (TAIL_ROOT.x - 32) * 0.72) / DRAW.width) * 100}% ${((44 + (TAIL_ROOT.y - 44) * 0.72) / DRAW.height) * 100}%`;

function sheet(frames: string[]): string {
  const width = DRAW.width * frames.length;
  const cells = frames.map((frame, i) => `<g transform="translate(${i * DRAW.width} 0)">${frame}</g>`).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${DRAW.height}" width="${CELL.width * frames.length}" height="${CELL.height}">${cells}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

const STANDIN: CatSprites = {
  run: { src: sheet(RUN_FRAMES), frames: RUN_FRAMES.length, cycleMs: RUN_CYCLE_MS },
  leap: { src: sheet([LEAP_FRAME]), frames: 1 },
  sit: { src: sheet([SIT_FRAME]), frames: 1 },
  tail: { src: sheet([TAIL_FRAME]), frames: 1, pivot: TAIL_PIVOT },
};

const PRODUCED: CatSprites = {
  run: { src: "/scene/cat-run.webp", frames: 8, cycleMs: RUN_CYCLE_MS },
  leap: { src: "/scene/cat-leap.webp", frames: 1 },
  sit: { src: "/scene/cat-sit.webp", frames: 1 },
  // Root at (95, 105) of the 160x120 cell: the bottom centre of the haunches.
  tail: { src: "/scene/cat-tail.webp", frames: 1, pivot: "59.4% 87.5%" },
};

export const CAT_SPRITES: CatSprites = SPRITES_PRODUCED ? PRODUCED : STANDIN;

function sheetStyle(sprite: SpriteSheet): CSSProperties {
  return {
    width: CELL.width,
    height: CELL.height,
    backgroundImage: `url("${sprite.src}")`,
    "--frames": sprite.frames,
    "--cell-w": `${CELL.width}px`,
    "--cycle-ms": `${sprite.cycleMs ?? 0}ms`,
  } as CSSProperties;
}

/** One pose of the cat, sized to its cell. The seated pose carries its tail behind it. */
export function CatSprite({ pose }: { pose: Pose }) {
  return (
    <span className="relative block" style={{ width: CELL.width, height: CELL.height }}>
      {pose === "sit" && (
        <span
          className="cat-sprite cat-tail absolute inset-0"
          style={{ ...sheetStyle(CAT_SPRITES.tail), transformOrigin: CAT_SPRITES.tail.pivot }}
        />
      )}
      <span className={`cat-sprite cat-${pose} absolute inset-0`} style={sheetStyle(CAT_SPRITES[pose])} />
    </span>
  );
}
