/**
 * The assistant's entity. A Mykonos
 * street cat, tabby orange and white, flat colour with a keyline.
 *
 * Three rules are drawn into the markup, not left to intention:
 *
 * 1. Strict profile, one solid dot eye, no mouth, no brow. There is exactly
 *    one `<circle>` in this file and it is the eye. No path here describes a
 *    mouth or a brow, and the cat is never mirrored to face the viewer.
 * 2. The gaze lands on the text, never on the user: the cat faces right,
 *    toward wherever this layout places its status plate or instruction
 *    line, and is never flipped to face outward.
 * 3. Two states only. `Posture` is exactly the union `derivePosture`
 *    (./posture.ts) returns; nothing here can be fed a third value or a
 *    free-form string. The reply indicator draws the same cat in motion
 *    (CatSprites.tsx, ReplyStage.tsx); those are sprites of the indicator,
 *    not postures. They keep to rules 1 and 2 with two noted exceptions:
 *    the trip back to the ring mirrors the running cat to face left, and
 *    the seated cat watches the windmill from behind. Neither faces the
 *    user or shows a face.
 */

import type { Posture } from "./posture";
import { Plate } from "./Plate";

// Theme tokens, so the cat stays readable in every theme.
const FUR = "var(--color-cat-fur)";
const FUR_LIGHT = "var(--color-cat-light)";
const KEYLINE = "var(--color-cat-keyline)";

// WAITING sits low and still; ATTENDING lifts the ear and straightens the
// spine slightly, toward whatever the composer or reply just produced. The
// difference is posture, not an expression — no path below touches the face.
const EAR_TILT: Record<Posture, number> = {
  WAITING: 4,
  ATTENDING: -3,
};

/** The cat alone, no wall or plate. Sized by its container. */
export function CatGlyph({ posture, className }: { posture: Posture; className?: string }) {
  return (
    <svg viewBox="0 0 200 200" className={className} role="img" aria-label={`Assistant, ${posture.toLowerCase()}`}>
      {/* Tail, curled around the seated haunches. */}
      <path
        d="M150,170 C182,166 190,138 172,120 C160,108 150,118 156,130 C162,142 156,154 138,158"
        fill="none"
        stroke={KEYLINE}
        strokeWidth="3"
        strokeLinecap="round"
      />
      {/* Body: a seated silhouette, haunches down, spine rising to the neck. */}
      <path
        d="M60,178 C48,178 42,160 46,140 C50,112 62,88 92,74 C112,64 128,70 132,88 C136,104 128,116 118,120 C132,130 140,148 136,166 C134,176 124,180 112,180 Z"
        fill={FUR}
        stroke={KEYLINE}
        strokeWidth="3"
        strokeLinejoin="round"
      />
      {/* White chest / belly patch. */}
      <path
        d="M78,178 C68,178 62,164 66,148 C70,132 80,120 94,116 C100,132 98,152 92,168 C88,178 84,180 78,178 Z"
        fill={FUR_LIGHT}
        stroke={KEYLINE}
        strokeWidth="2"
        strokeLinejoin="round"
      />
      {/* Tabby stripes on the back — flat colour, no shading. */}
      <g stroke={KEYLINE} strokeWidth="2.5" strokeLinecap="round" opacity="0.55">
        <path d="M84,92 L92,104" />
        <path d="M98,80 L104,94" />
        <path d="M112,76 L116,90" />
      </g>
      {/* Head, in strict profile, facing right. */}
      <g transform={`rotate(${EAR_TILT[posture]} 132 62)`}>
        <path
          d="M108,80 C104,62 110,44 128,38 C146,32 162,42 164,58 C166,72 158,84 144,88 C132,91 114,90 108,80 Z"
          fill={FUR}
          stroke={KEYLINE}
          strokeWidth="3"
          strokeLinejoin="round"
        />
        {/* Ear. One only is drawn — the far ear is hidden by the head in a
            true profile, which is part of what makes the profile strict. */}
        <path d="M118,42 L114,20 L134,36 Z" fill={FUR} stroke={KEYLINE} strokeWidth="3" strokeLinejoin="round" />
        {/* The one solid dot eye. No mouth, no brow. */}
        <circle cx="150" cy="56" r="4" fill={KEYLINE} />
        {/* Muzzle line — a single stroke marking the nose bridge, stopping
            short of anywhere a mouth or brow could read. */}
        <path d="M162,62 L170,64" stroke={KEYLINE} strokeWidth="2.5" strokeLinecap="round" />
      </g>
    </svg>
  );
}

/*
 * Mykonos draws the cat as produced rasters under /public/scene, each
 * carrying its generation prompt (`impeccable embed-prompt --scan
 * client/public/scene`). The three rules above are checked on the artwork
 * itself, not on markup: a generated image cannot be grepped for a mouth,
 * so every asset was inspected before it shipped, and any replacement has
 * to be inspected the same way. The cat-*.webp sprite sheets the reply
 * indicator uses (CatSprites.tsx) are produced and inspected frame by
 * frame the same way before they replace the keyline stand-ins.
 *
 * Terminal keeps CatGlyph. A painted cat in a terminal would be a costume,
 * and the SVG recolours from each flavour's own tokens where a raster
 * cannot.
 */

/** Where the wall top stays empty, as a share of the objects' own width. */
const PLATE_LEFT = 64;

/**
 * The header and reply medallion: the same cat's head, in profile. `empty`
 * leaves the ring without its cat while the reply choreography has the cat
 * out on the strip; the portrait ducks down out of the frame as the cat
 * starts to climb out (ReplyStage.tsx reads the ring's position from the
 * data attributes to start the cat's fall from it).
 */
export function CatMedallion({ posture, empty = false }: { posture: Posture; empty?: boolean }) {
  return (
    <span
      data-cat-medallion
      data-departed={empty || undefined}
      className="inline-flex h-9 w-9 shrink-0 overflow-hidden rounded-full border-2 border-accent bg-page"
    >
      <img
        src="/scene/medallion.png"
        alt={`Assistant, ${posture.toLowerCase()}`}
        className={`h-full w-full object-cover ${empty ? "medallion-duck" : ""}`}
        width={260}
        height={260}
      />
    </span>
  );
}

/**
 * The cold open: the cat and the pots standing on a wall that runs past
 * both edges of the screen, with the posture plate on the wall beside them.
 *
 * The plate is anchored to the objects' box, whose bottom edge is the
 * wall's top edge, so the sign stands on the wall with everything else —
 * in the span the artwork's own prompt reserved empty for exactly this.
 * That is rule 2 made geometric: the cat looks at its own plate, never out
 * of the frame.
 */
export function ColdOpenScene({ posture }: { posture: Posture }) {
  return (
    <div className="stage">
      <div className="relative">
        <img
          src="/scene/objects.webp"
          alt={`Assistant, ${posture.toLowerCase()}, sitting on a wall`}
          className="block h-auto w-full"
          width={1120}
          height={510}
        />
        <Plate className="absolute bottom-0" style={{ left: `${PLATE_LEFT}%` }}>
          {posture}
        </Plate>
      </div>
      <div className="wall" aria-hidden="true" />
    </div>
  );
}
