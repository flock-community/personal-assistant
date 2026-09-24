/**
 * The assistant cat running and turning, for the reply indicator
 * (ReplyStage.tsx). The climb out, the landing, the sitting and the pounce
 * are the back-view rig in CatRig.tsx; this file is the side-view run, the
 * turns between the two views, and the colours both share.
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
 *                  constant height (no bob; the gait carries the motion),
 *                  at 0.8 of the full side view (RUN_SCALE)
 *   cat-turn.webp  5 cells: the seated back view (the rig's pose, 0.72 of
 *                  the full side view), standing up from behind with the head
 *                  turning right, three-quarters from behind, nearly side-on
 *                  with the face still hidden, the standing profile (0.8);
 *                  the tail travels from the ground on the right, over the
 *                  back, to behind
 *   cat-turn-left.webp       the same with cells 2-5 mirrored (cell 1 not)
 *   cat-turn-around.webp     9 cells: cat-turn reversed, then cat-turn-left
 *                            without its repeated first cell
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

/** The far paws, in the shade of the body. */
const PAW_SHADE = "#e2cfb6";

/** A paw: a small white foot at the end of a leg, reaching a little forward. */
function foot([x, y]: Point, fill: string): string {
  return `<ellipse cx="${x + 1}" cy="${y - 0.3}" rx="2.9" ry="1.9" fill="${fill}" ${STROKE}/>
  <path d="M${x + 1.6},${y - 1.4} L${x + 1.9},${y + 0.3}" stroke="${KEYLINE}" stroke-width="0.5" stroke-linecap="round" opacity="0.6"/>`;
}

function leg([[x0, y0], [x1, y1]]: Leg, fill: string, near = true): string {
  return `${tube(`M${x0},${y0} L${x1},${y1}`, 3.6, fill)}${foot([x1, y1], near ? FUR_LIGHT : PAW_SHADE)}`;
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
  face = true,
}: {
  near: readonly [front: Leg, back: Leg];
  far: readonly [front: Leg, back: Leg];
  tail: string;
  dy?: number;
  /** False while the head is still turning round: the eye and whiskers are out of sight. */
  face?: boolean;
}): string {
  return `${leg(far[0], FUR_DARK, false)}${leg(far[1], FUR_DARK, false)}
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
    ${
      face
        ? `<circle cx="57.6" cy="14.2" r="1.45" fill="${KEYLINE}"/>
    <g stroke="${KEYLINE}" stroke-width="0.45" stroke-linecap="round" opacity="0.75">
      <path d="M59.5,19.5 L64,18.2"/><path d="M59.5,20.6 L64,20.6"/>
    </g>`
        : ""
    }
  </g>
  ${leg(near[0], FUR)}${leg(near[1], FUR)}`;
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

/**
 * The side view is drawn full size and shown at RUN_SCALE: close to the
 * seated cat (the rig sits at 0.72), so the cat does not grow when it gets
 * up from its landing and runs.
 */
const RUN_SCALE = 0.8;

const RUN_FRAMES = Array.from({ length: 8 }, (_, i) => sized(RUN_SCALE, runFrame(i / 8)));

function sheet(frames: string[]): string {
  const width = DRAW.width * frames.length;
  // Each cell is its own nested svg, which clips: a whisker at the edge must not show in the next frame.
  const cells = frames
    .map((frame, i) => `<svg x="${i * DRAW.width}" y="0" width="${DRAW.width}" height="${DRAW.height}">${frame}</svg>`)
    .join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${DRAW.height}" width="${CELL.width * frames.length}" height="${CELL.height}">${cells}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

export const RUN_SHEET: SpriteSheet = SPRITES_PRODUCED
  ? { src: "/scene/cat-run.webp", frames: 8, cycleMs: RUN_CYCLE_MS }
  : { src: sheet(RUN_FRAMES), frames: RUN_FRAMES.length, cycleMs: RUN_CYCLE_MS };

/*
 * The turn: real in-between frames from the seated back view (the rig's
 * pose, CatRig.tsx) round to the standing profile the run starts from. The
 * cat stands up, turns its head, swings its body round through a
 * three-quarter rear view, and its tail travels from the ground on its
 * right, up over its back, to where it rides behind it. Each frame grows a
 * little: the rig sits at 0.72 of the side view's size, the run at RUN_SCALE.
 */

/** Scales a frame about the middle of the floor, where the cat stands. */
function sized(scale: number, frame: string): string {
  return `<g transform="translate(32 44) scale(${scale}) translate(-32 -44)">${frame}</g>`;
}

/** The same frame facing left. */
function mirrored(frame: string): string {
  return `<g transform="translate(${DRAW.width} 0) scale(-1 1)">${frame}</g>`;
}

const LINE = STROKE;

/** T0: the seated back view. Keep in step with CatRig's tail, body and head. */
const BACK_SEATED = sized(
  0.72,
  `${tube("M44,40 C52,44 60,44 62,36", 3.6, FUR)}
  <g stroke="${FUR_DARK}" stroke-width="1.6" stroke-linecap="round"><path d="M53,41.6 L54,43.6"/><path d="M58.6,40.2 L60.4,41.6"/></g>
  <g ${LINE}>
    <path d="M17,44 C13,32 19,18 32,16 C45,18 51,32 47,44 C42,47 22,47 17,44 Z" fill="${FUR}"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.8">
      <path d="M26,23 C30,25.5 34,25.5 38,23"/><path d="M23.5,29 C29,32 35,32 40.5,29"/><path d="M22,35.5 C28,38.5 36,38.5 42,35.5"/>
    </g>
    <path d="M32,17 L32,22" fill="none" stroke="${FUR_DARK}" stroke-width="1.6"/>
    <path d="M12,44 C12,38 17,36 21,40 C22,42 21,44 19,44 Z" fill="${FUR}"/>
    <path d="M52,44 C52,38 47,36 43,40 C42,42 43,44 45,44 Z" fill="${FUR}"/>
    <path d="M13,44 C13.5,42 16,41.5 18,43 L18,44 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M51,44 C50.5,42 48,41.5 46,43 L46,44 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M24.5,11 L21,-1 L31,6 Z" fill="${FUR}"/>
    <path d="M39.5,11 L43,-1 L33,6 Z" fill="${FUR}"/>
    <path d="M23,13 C23,5 41,5 41,13 C41,19 36,22 32,22 C28,22 23,19 23,13 Z" fill="${FUR}"/>
    <path d="M25.5,8.5 L23.3,1.8 L29,6 Z" fill="${EAR_PINK}" stroke="none"/>
    <path d="M38.5,8.5 L40.7,1.8 L35,6 Z" fill="${EAR_PINK}" stroke="none"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.5"><path d="M29,8 L29.5,12"/><path d="M32,7.5 L32,12"/><path d="M35,8 L34.5,12"/></g>
  </g>`,
);

/** A leg seen from behind or three-quarters: a tube with a white paw at the foot. */
function standingLeg([[x0, y0], [x1, y1]]: Leg, fill: string): string {
  const pawFill = fill === FUR_DARK ? PAW_SHADE : FUR_LIGHT;
  return `${tube(`M${x0},${y0} L${x1},${y1 - 0.6}`, 3.8, fill)}
  <ellipse cx="${x1}" cy="${y1 - 0.6}" rx="2.7" ry="1.7" fill="${pawFill}" ${STROKE}/>`;
}

/**
 * T1: still from behind, rising onto all fours. The haunches have become
 * legs, the back is up off the ground, the head has turned a little right
 * (the right ear foreshortened, a sliver of white cheek), and the tail has
 * lifted off the ground. `overBack` is the right turn: the tail rises over
 * the back on its way to the left. Otherwise it curls up on the left, so the
 * mirrored frame (the left turn) keeps it on the right, where T0 had it.
 */
function backRising(overBack: boolean): string {
  const tail = overBack
    ? `${tube("M35,38 C42,36 45,29 42,21", 3.6, FUR)}<path d="M44.4,28 L42.3,27.4" stroke="${FUR_DARK}" stroke-width="1.6" stroke-linecap="round"/>`
    : `${tube("M22,37 C15,37 11,31 13,23", 3.6, FUR)}<path d="M12.4,27 L14.4,27.6" stroke="${FUR_DARK}" stroke-width="1.6" stroke-linecap="round"/>`;
  return sized(
    0.74,
    `${standingLeg([[26, 40], [25, 44]], FUR)}${standingLeg([[38, 40], [39, 44]], FUR)}
  ${overBack ? "" : tail}
  <g ${LINE}>
    <path d="M19,40 C16,29 21,17 32,15 C43,17 48,29 45,40 C40,43 24,43 19,40 Z" fill="${FUR}"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.8">
      <path d="M26.5,22 C30.5,24.5 34.5,24.5 38.5,22"/><path d="M24,28 C29.5,31 35.5,31 41,28"/><path d="M22.5,34 C28.5,37 36.5,37 42,34"/>
    </g>
    <path d="M32.5,16 L32.5,21" fill="none" stroke="${FUR_DARK}" stroke-width="1.6"/>
    <path d="M26,10 L23,-1.5 L33,5.5 Z" fill="${FUR}"/>
    <path d="M41.5,9.5 L44,-1 L36,5 Z" fill="${FUR}"/>
    <path d="M25,12 C25,4.5 43,4.5 43.5,12 C43.5,18 38.5,21 34,21 C29.5,21 25,18 25,12 Z" fill="${FUR}"/>
    <path d="M41.5,14 C43,13.5 43.6,13 43.5,12 C43.5,16.5 41.5,19.5 38.5,20.5 C40.5,18.5 41.5,16 41.5,14 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M27,7.5 L25,1.3 L30.5,5.3 Z" fill="${EAR_PINK}" stroke="none"/>
    <path d="M40.8,7.8 L42.3,2.2 L37.5,5.2 Z" fill="${EAR_PINK}" stroke="none"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.5"><path d="M30.5,7 L31,11"/><path d="M33.5,6.5 L33.5,11"/><path d="M36.5,7 L36,11"/></g>
  </g>
  ${overBack ? tail : ""}`,
  );
}

/**
 * T2: three-quarters from behind, facing right. The rump is near and large
 * at the left, the back runs away from us to the shoulders, and the head,
 * upper right, shows its back, both ears and the white of the far cheek.
 * The tail has come over to the rump and stands up behind.
 */
const REAR_THREE_QUARTER = sized(
  0.76,
  `${standingLeg([[30, 35], [30, 44]], FUR_DARK)}${standingLeg([[45, 32], [46, 43.5]], FUR_DARK)}
  ${tube("M16,27 C10,24 9,16 12,9", 3.5, FUR)}
  <g ${LINE}>
    <path d="M13,29 C11,19 21,14 31,15 C40,15.5 47,18 48,25 C49,32 41,36 30,36.5 C20,37 14,35 13,29 Z" fill="${FUR}"/>
    <path d="M36,35.5 C41,35 45,33 47,29.5 C47,33 43,36 37,36.5 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.8">
      <path d="M21,16.5 C23.5,21 23,26 20,30"/><path d="M28,15.2 C30.5,20 30,25 27.5,29"/><path d="M35,15.4 C37,19.5 37,23.5 35.5,27"/>
    </g>
  </g>
  ${standingLeg([[20, 33], [19, 44]], FUR)}${standingLeg([[40, 33], [41, 44]], FUR)}
  <g ${LINE}>
    <path d="M43,11 L41.5,-0.5 L50,6.5 Z" fill="${FUR}"/>
    <path d="M52,8.5 L57,-0.5 L58.5,10 Z" fill="${FUR_DARK}"/>
    <path d="M38.5,17 C37.5,9.5 43,6 50,6.5 C56.5,7 60,11 59.5,16 C59,21 54,23.5 48,23.5 C42.5,23.5 39,21 38.5,17 Z" fill="${FUR}"/>
    <path d="M56.5,13.5 C58.5,13.8 59.6,15 59.5,16 C59,20 55.5,22.8 51,23.4 C54,21 56,17.5 56.5,13.5 Z" fill="${FUR_LIGHT}" stroke="none"/>
    <path d="M44.2,8.6 L43.4,2.6 L48,6.6 Z" fill="${EAR_PINK}" stroke="none"/>
    <g fill="none" stroke="${FUR_DARK}" stroke-width="1.5"><path d="M45,9.5 L45.8,13.5"/><path d="M48.5,8.8 L48.8,13"/><path d="M52,9.2 L51.6,13"/></g>
  </g>`,
);

/** The standing profile the run starts from: all four paws down. */
function standingSide(face: boolean): string {
  return sideCat({
    near: [
      [HIP.front, [46, 44]],
      [HIP.back, [19, 44]],
    ],
    far: [
      [[HIP.front[0] + 3, HIP.front[1] - 1], [42, 44]],
      [[HIP.back[0] + 3, HIP.back[1] - 1], [24, 44]],
    ],
    tail: TAIL_UP,
    face,
  });
}

/** T3: nearly side-on, the face not yet round. T4: the profile. */
const SIDE_TURNING = sized(0.78, standingSide(false));
const SIDE_STANDING = sized(RUN_SCALE, standingSide(true));

const TURN = [BACK_SEATED, backRising(true), REAR_THREE_QUARTER, SIDE_TURNING, SIDE_STANDING];
/**
 * Facing left. The seated back view is not mirrored, and the rising frame
 * keeps the tail on the right: turning left, the tail never crosses over.
 */
const TURN_LEFT_FRAMES = [BACK_SEATED, ...[backRising(false), ...TURN.slice(2)].map(mirrored)];

/** How long one frame of a turn shows. */
const TURN_FRAME_MS = 80;

function turnSheet(frames: string[], file: string, frameMs = TURN_FRAME_MS): SpriteSheet {
  return {
    src: SPRITES_PRODUCED ? `/scene/${file}` : sheet(frames),
    frames: frames.length,
    cycleMs: frames.length * frameMs,
  };
}

/** Back view to profile facing right; played backwards, profile to back view. */
export const TURN_RIGHT = turnSheet(TURN, "cat-turn.webp");
/** Back view to profile facing left; played backwards, the reverse. */
export const TURN_LEFT = turnSheet(TURN_LEFT_FRAMES, "cat-turn-left.webp");
/** Running right to running left without stopping to sit: round through the back view, quicker. */
export const TURN_AROUND = turnSheet(
  [...[...TURN].reverse().slice(0, -1), ...TURN_LEFT_FRAMES],
  "cat-turn-around.webp",
  60,
);

/**
 * A turn, stepping through its frames once and holding the last. `reverse`
 * plays it backwards. When it starts and how long it takes is app.css's
 * (--turn-ms, --turn-delay), set per phase by ReplyStage.
 */
export function CatTurn({ sheet, reverse = false }: { sheet: SpriteSheet; reverse?: boolean }) {
  return (
    <span
      className="cat-sprite cat-turn block"
      data-reverse={reverse || undefined}
      style={
        {
          width: CELL.width,
          height: CELL.height,
          backgroundImage: `url("${sheet.src}")`,
          "--frames": sheet.frames,
          "--steps": sheet.frames - 1,
          "--cell-w": `${CELL.width}px`,
        } as CSSProperties
      }
    />
  );
}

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
