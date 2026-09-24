/**
 * The assistant cat running, for the reply indicator (ReplyStage.tsx). The
 * climb out, the landing, the sitting and the pounce are the back-view rig
 * in CatRig.tsx; this file is only the side-view run, plus the colours both
 * share.
 *
 * These are sprites, not postures: Cat.tsx rule 3 still holds (two postures,
 * from ./posture.ts) and rules 1 and 2 bind every frame here — strict
 * profile, one dot eye, no mouth, never facing the user. The run is drawn
 * mirrored for the trip back to the ring, a profile facing left; the rig
 * keeps its back to the user, so it shows no face at all.
 *
 * Mykonos draws the cat as produced rasters (see the note in Cat.tsx). The
 * run sheet and the rig layers are produced the same way, under
 * /public/scene, and inspected before SPRITES_PRODUCED flips. Until they
 * land, keyline SVG stands in, in the same geometry, so the switch is a URL
 * swap and nothing else changes.
 *
 * Geometry (CELL, in CSS px; produced files are 2x, 160x120 a cell):
 *   cat-run.webp   8 cells in one row: one even run cycle, paws on an
 *                  invisible ground 5px above the cell bottom, the body at a
 *                  constant height (no bob; the gait carries the motion)
 *   rig layers     one image per CatRig part (tail, left arm, right arm,
 *                  body with haunches, head), each in the full cell frame
 *                  so they stack; pivots as documented in CatRig.tsx
 */

import type { CSSProperties } from "react";

/** Flip once cat-run.webp and the rig layers are in /public/scene and inspected. */
export const SPRITES_PRODUCED = false;

export const CELL = { width: 80, height: 60 } as const;

/** The stand-in frames are drawn in these units and scaled to CELL. */
const DRAW = { width: 64, height: 48 } as const;

export interface SpriteSheet {
  src: string;
  frames: number;
  /** One cycle through the frames. */
  cycleMs: number;
}

const RUN_CYCLE_MS = 560;

// Mykonos illustrations draw in their own colours (Mykonos.tsx); a data URI
// cannot read theme tokens anyway. Matched to the medallion: warm orange
// with darker tabby bands, cream-white chest and muzzle, pink inner ear,
// a fine dark keyline.
export const FUR = "#e39447";
export const FUR_DARK = "#c0692b";
export const FUR_LIGHT = "#fbf3e8";
export const EAR_PINK = "#eeb8a8";
export const KEYLINE = "#2a2420";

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

const HIP = { front: [44, 33], back: [20, 33] } as const;
const STRIDE = 9;
const LIFT = 4.5;
const FAR_LAG = 0.12;

/**
 * Where a paw is at phase `t` of the cycle (0..1): on the ground it slides
 * back under the hip at an even pace, in the air it lifts and swings
 * forward. A cosine gives the even pace and a smooth turn at each end.
 */
function paw(hipX: number, t: number): Point {
  const angle = 2 * Math.PI * t;
  const x = hipX + 3 + STRIDE * Math.cos(angle);
  const y = 44 - LIFT * Math.max(0, -Math.sin(angle));
  return [Math.round(x * 10) / 10, Math.round(y * 10) / 10];
}

/** One frame of the run at phase `t`: the hind legs half a cycle from the front, far legs a little behind the near. */
function runFrame(t: number): string {
  return sideCat({
    near: [
      [HIP.front, paw(HIP.front[0], t)],
      [HIP.back, paw(HIP.back[0] - 3, t + 0.5)],
    ],
    far: [
      [[HIP.front[0] + 3, HIP.front[1] - 1], paw(HIP.front[0] - 4, t + FAR_LAG)],
      [[HIP.back[0] + 3, HIP.back[1] - 1], paw(HIP.back[0] + 1, t + 0.5 + FAR_LAG)],
    ],
    tail: TAIL_UP,
  });
}

const RUN_FRAMES = Array.from({ length: 8 }, (_, i) => runFrame(i / 8));

function sheet(frames: string[]): string {
  const width = DRAW.width * frames.length;
  const cells = frames.map((frame, i) => `<g transform="translate(${i * DRAW.width} 0)">${frame}</g>`).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${DRAW.height}" width="${CELL.width * frames.length}" height="${CELL.height}">${cells}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export const RUN_SHEET: SpriteSheet = SPRITES_PRODUCED
  ? { src: "/scene/cat-run.webp", frames: 8, cycleMs: RUN_CYCLE_MS }
  : { src: sheet(RUN_FRAMES), frames: RUN_FRAMES.length, cycleMs: RUN_CYCLE_MS };

/** The running cat, sized to its cell, stepping through the run sheet. */
export function CatRun() {
  return (
    <span
      className="cat-sprite cat-run block"
      style={
        {
          width: CELL.width,
          height: CELL.height,
          backgroundImage: `url("${RUN_SHEET.src}")`,
          "--frames": RUN_SHEET.frames,
          "--cell-w": `${CELL.width}px`,
          "--cycle-ms": `${RUN_SHEET.cycleMs}ms`,
        } as CSSProperties
      }
    />
  );
}
