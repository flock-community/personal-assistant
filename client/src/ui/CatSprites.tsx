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
 *                  turns it nose-up for the leap back into the ring)
 *   cat-dive.webp  1 cell: the climb out and the fall, drawn level with the
 *                  head right (the CSS turns it head-down): forelegs reaching
 *                  together past the head, hind legs bunched as if still
 *                  gripping the edge, tail curling up behind
 *   cat-land.webp  1 cell: just landed, all four paws down, legs bent deep,
 *                  body low, head level, tail up for balance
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

export type Pose = "run" | "leap" | "dive" | "land" | "sit";

export interface SpriteSheet {
  src: string;
  frames: number;
  /** One cycle through the frames, for `run`. */
  cycleMs?: number;
}

export interface CatSprites {
  run: SpriteSheet;
  leap: SpriteSheet;
  dive: SpriteSheet;
  land: SpriteSheet;
  sit: SpriteSheet;
  tail: SpriteSheet & { pivot: string };
}

const RUN_CYCLE_MS = 480;

// Mykonos illustrations draw in their own colours (Mykonos.tsx); a data URI
// cannot read theme tokens anyway. Matched to the medallion: warm orange
// with darker tabby bands, cream-white chest and muzzle, pink inner ear,
// a fine dark keyline.
const FUR = "#e39447";
const FUR_DARK = "#c0692b";
const FUR_LIGHT = "#fbf3e8";
const EAR_PINK = "#eeb8a8";
const KEYLINE = "#2a2420";

const STROKE = `stroke="${KEYLINE}" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"`;

type Point = readonly [x: number, y: number];
/** A leg from hip to paw. */
type Leg = readonly [hip: Point, paw: Point];

/** A limb or tail as an outlined tube: a wide keyline stroke under a narrower fill stroke. */
function tube(d: string, width: number, fill: string): string {
  return `<path d="${d}" fill="none" stroke="${KEYLINE}" stroke-width="${width + 1.8}" stroke-linecap="round" stroke-linejoin="round"/>
    <path d="${d}" fill="none" stroke="${fill}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"/>`;
}

function leg([[x0, y0], [x1, y1]]: Leg, fill: string): string {
  return tube(`M${x0},${y0} L${x1},${y1}`, 3.6, fill);
}

/**
 * The cat in side view, facing right, in the medallion's style: a full body
 * with tabby bands, a white chest and belly, tall ears (the near one pink
 * inside), a white muzzle, one dot eye, a few whiskers, no mouth.
 * `near`/`far` are [front, back] legs; far legs are drawn behind the body
 * in the darker orange. `tail` is the tail's path; `dy` lowers the body.
 */
function sideCat({
  near,
  far,
  tail,
  dy = 0,
}: {
  near: readonly [front: Leg, back: Leg];
  far: readonly [front: Leg, back: Leg];
  tail: string;
  dy?: number;
}): string {
  return `${leg(far[0], FUR_DARK)}${leg(far[1], FUR_DARK)}
  ${tube(tail, 3.4, FUR)}
  <g transform="translate(0 ${dy})">
    <path d="M14,29 C12,21 22,16 34,16 C44,16 50,19 51,26 C52,33 45,37 33,37 C22,37 15,35 14,29 Z" fill="${FUR}" ${STROKE}/>
    <path d="M24,35 C30,37.5 40,37 46,32 C45,35.5 38,37.5 30,37.5 C27,37.5 25,36.5 24,35 Z" fill="${FUR_LIGHT}"/>
    <path d="M43,22 C48,24 51,29 49,34 C47,36 43,35 42,31 Z" fill="${FUR_LIGHT}"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.7" stroke-linecap="round">
      <path d="M22,18 C24,22 23,26 20,29"/>
      <path d="M29,16.5 C31,21 30,25 28,28"/>
      <path d="M36,16.5 C38,20 37.5,24 36,27"/>
    </g>
    <path d="M52,11 L56,1.5 L59,11 Z" fill="${FUR_DARK}" ${STROKE}/>
    <path d="M44,20 C42.5,12.5 47.5,8 54,8.5 C58.5,9 61,12 62,15 C62.3,16 63.2,17 63.8,18.3 C63.8,20.5 61,22.8 56.5,24.2 C50.5,26 45.5,24.2 44,20 Z" fill="${FUR}" ${STROKE}/>
    <path d="M54.5,16.8 C57.5,16.2 61.5,16.8 63.8,18.3 C63.8,20.5 61,22.8 56.5,24.2 C54,22.5 53.2,19 54.5,16.8 Z" fill="${FUR_LIGHT}"/>
    <path d="M47,17.5 C48.5,13.5 51.5,12 54,12.5" fill="none" stroke="${FUR_DARK}" stroke-width="1.4" stroke-linecap="round"/>
    <path d="M46.5,11.5 L47,0.5 L55,9 Z" fill="${FUR}" ${STROKE}/>
    <path d="M48.3,9.8 L48.6,4 L52.8,8.6 Z" fill="${EAR_PINK}"/>
    <circle cx="57.6" cy="14.2" r="1.45" fill="${KEYLINE}"/>
    <g stroke="${KEYLINE}" stroke-width="0.45" stroke-linecap="round" opacity="0.75">
      <path d="M59.5,19.5 L64,18.2"/><path d="M59.5,20.6 L64,20.6"/>
    </g>
  </g>
  ${leg(near[0], FUR_LIGHT)}${leg(near[1], FUR)}`;
}

const TAIL_UP = "M15,25 C8,23 4,16 7,8";

/** A running stride: `front`/`back` are where the near paws touch; `bob` lifts the body. */
function runFrame(front: number, back: number, bob: number): string {
  return `<g transform="translate(0 ${bob})">${sideCat({
    near: [[[44, 33], [front, 44]], [[20, 33], [back, 44]]],
    far: [[[47, 32], [front - 7, 44]], [[23, 32], [back + 7, 44]]],
    tail: TAIL_UP,
  })}</g>`;
}

const RUN_FRAMES = [
  runFrame(56, 6, 0), // full stretch
  runFrame(50, 12, 1), // landing
  runFrame(44, 20, 2), // contact, legs under
  runFrame(38, 28, 1), // gather
];

// Stretched out straight; the CSS turns it nose-up for the leap into the ring.
const LEAP_FRAME = sideCat({
  near: [[[44, 32], [61, 37]], [[20, 32], [4, 38]]],
  far: [[[47, 31], [59, 40]], [[23, 31], [7, 41]]],
  tail: "M15,25 C9,25 4,23 1,21",
});

// The climb out and the dive, drawn level and turned head-down by the CSS:
// forelegs reach together past the head toward the ground, the hind legs
// are still bunched from gripping the edge, the tail curls up behind.
const DIVE_FRAME = sideCat({
  near: [[[45, 31], [62, 33]], [[20, 33], [15, 42]]],
  far: [[[47, 30], [61, 37]], [[23, 32], [20, 43]]],
  tail: "M15,25 C8,24 3,18 5,9",
});

// Just landed: legs folded deep under a low body, tail up for balance.
const LAND_FRAME = sideCat({
  near: [[[44, 38], [50, 44]], [[20, 38], [15, 44]]],
  far: [[[47, 37], [45, 44]], [[23, 37], [23, 44]]],
  tail: "M15,31 C7,28 4,20 8,13",
  dy: 5,
});

// The seated cat from behind, looking up: a pear of a back, the haunches
// spread on the ground, the head tipped back so both ears show against the
// sky. No face is visible. Drawn smaller than the running cat: it sits at
// the foot of the windmill's tower, which has to stay in view above it.
const SEATED = "translate(32 44) scale(0.72) translate(-32 -44)";
const SIT_FRAME = `<g transform="${SEATED}" ${STROKE}>
    <path d="M17,44 C13,32 19,18 32,16 C45,18 51,32 47,44 Z" fill="${FUR}"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.8" stroke-linecap="round">
      <path d="M26,23 C30,25.5 34,25.5 38,23"/>
      <path d="M23.5,29 C29,32 35,32 40.5,29"/>
      <path d="M22,35.5 C28,38.5 36,38.5 42,35.5"/>
    </g>
    <path d="M32,17 L32,22" fill="none" stroke="${FUR_DARK}" stroke-width="1.6" stroke-linecap="round"/>
    <path d="M12,44 C12,38 17,36 21,40 C22,42 21,44 19,44 Z" fill="${FUR}"/>
    <path d="M52,44 C52,38 47,36 43,40 C42,42 43,44 45,44 Z" fill="${FUR}"/>
    <path d="M13,44 C13.5,42 16,41.5 18,43 L18,44 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M51,44 C50.5,42 48,41.5 46,43 L46,44 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M24.5,11 L21,-1 L31,6 Z" fill="${FUR}"/>
    <path d="M39.5,11 L43,-1 L33,6 Z" fill="${FUR}"/>
    <path d="M23,13 C23,5 41,5 41,13 C41,19 36,22 32,22 C28,22 23,19 23,13 Z" fill="${FUR}"/>
    <path d="M25.5,8.5 L23.3,1.8 L29,6 Z" fill="${EAR_PINK}" stroke="none"/>
    <path d="M38.5,8.5 L40.7,1.8 L35,6 Z" fill="${EAR_PINK}" stroke="none"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.5" stroke-linecap="round">
      <path d="M29,8 L29.5,12"/><path d="M32,7.5 L32,12"/><path d="M35,8 L34.5,12"/>
    </g>
  </g>`;

// The tail alone, in the same frame as SIT_FRAME, coming out from behind
// the right haunch and lying along the ground to the right. Its root sits
// inside the haunch, so the body (drawn on top) hides where it starts and
// the tail reads as behind the cat. The root is the wag pivot.
const TAIL_ROOT = { x: 44, y: 40 } as const;
const TAIL_PATH = `M${TAIL_ROOT.x},${TAIL_ROOT.y} C52,44 60,44 62,36`;
const TAIL_FRAME = `<g transform="${SEATED}" fill="none" stroke-linecap="round">
    ${tube(TAIL_PATH, 3.6, FUR)}
    <g stroke="${FUR_DARK}" stroke-width="1.6"><path d="M53,41.6 L54,43.6"/><path d="M58.6,40.2 L60.4,41.6"/></g>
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
  dive: { src: sheet([DIVE_FRAME]), frames: 1 },
  land: { src: sheet([LAND_FRAME]), frames: 1 },
  sit: { src: sheet([SIT_FRAME]), frames: 1 },
  tail: { src: sheet([TAIL_FRAME]), frames: 1, pivot: TAIL_PIVOT },
};

const PRODUCED: CatSprites = {
  run: { src: "/scene/cat-run.webp", frames: 8, cycleMs: RUN_CYCLE_MS },
  leap: { src: "/scene/cat-leap.webp", frames: 1 },
  dive: { src: "/scene/cat-dive.webp", frames: 1 },
  land: { src: "/scene/cat-land.webp", frames: 1 },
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
