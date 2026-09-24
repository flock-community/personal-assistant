/**
 * The assistant cat in motion, for the reply indicator (ReplyStage.tsx).
 *
 * These are sprites, not postures: Cat.tsx rule 3 still holds (two postures,
 * from ./posture.ts) and rules 1 and 2 bind every frame here — strict right
 * profile, one dot eye, no mouth, never mirrored. That last rule is why the
 * choreography wraps the cat round the strip rather than turning it.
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
 *   cat-leap.webp  1 cell: airborne, stretched up-right
 *   cat-sit.webp   1 cell: seated, haunches down, no tail drawn
 *   cat-tail.webp  1 cell: the resting tail alone, same frame as cat-sit,
 *                  its root at TAIL_PIVOT, hidden under the haunch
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

const LEAP_FRAME = `<g transform="rotate(-14 32 28)">${runFrame([54, 8], 0)}</g>`;

// The seated cat: CatGlyph's paths (Cat.tsx) at 0.24, minus its tail.
const SIT_TRANSFORM = "translate(8 -1) scale(0.24)";
const SIT_FRAME = `<g transform="${SIT_TRANSFORM}" stroke="${KEYLINE}" stroke-linecap="round" stroke-linejoin="round">
    <path d="M60,178 C48,178 42,160 46,140 C50,112 62,88 92,74 C112,64 128,70 132,88 C136,104 128,116 118,120 C132,130 140,148 136,166 C134,176 124,180 112,180 Z" fill="${FUR}" stroke-width="6"/>
    <path d="M78,178 C68,178 62,164 66,148 C70,132 80,120 94,116 C100,132 98,152 92,168 C88,178 84,180 78,178 Z" fill="${FUR_LIGHT}" stroke-width="4"/>
    <g stroke-width="5" opacity="0.55"><path d="M84,92 L92,104"/><path d="M98,80 L104,94"/><path d="M112,76 L116,90"/></g>
    <path d="M108,80 C104,62 110,44 128,38 C146,32 162,42 164,58 C166,72 158,84 144,88 C132,91 114,90 108,80 Z" fill="${FUR}" stroke-width="6"/>
    <path d="M118,42 L114,20 L134,36 Z" fill="${FUR}" stroke-width="6"/>
    <circle cx="150" cy="56" r="4" fill="${KEYLINE}" stroke="none"/>
    <path d="M162,62 L170,64" stroke-width="5"/>
  </g>`;

// The tail alone, in the same frame as SIT_FRAME. Its root (138,158) in
// CatGlyph space is the wag pivot.
const TAIL_FRAME = `<g transform="${SIT_TRANSFORM}">
    <path d="M150,170 C182,166 190,138 172,120 C160,108 150,118 156,130 C162,142 156,154 138,158" fill="none" stroke="${KEYLINE}" stroke-width="6" stroke-linecap="round"/>
  </g>`;
const TAIL_PIVOT = `${((8 + 138 * 0.24) / DRAW.width) * 100}% ${((-1 + 158 * 0.24) / DRAW.height) * 100}%`;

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
  // Root at (39, 98) of the 160x120 cell.
  tail: { src: "/scene/cat-tail.webp", frames: 1, pivot: "24.2% 81.25%" },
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
