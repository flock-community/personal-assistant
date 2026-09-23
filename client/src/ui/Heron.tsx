/**
 * The assistant's entity (shape-capture-sparring.md, "The Heron"). An
 * engineering drawing of a folded-paper bird: flat angular planes, mountain
 * creases solid, valley creases dashed blue, construction lines running past
 * the silhouette, facet ids sitting on their planes, one dot for an eye.
 * Line only, never shaded or filled as illustration.
 *
 * Ships two postures only: WAITING and ATTENDING. PUSHING and the inferred
 * trajectory are future state — this slice has no inference source, and
 * drawing one would fabricate it (build-decisions.md §CONSCIENCE 2).
 *
 * The brief requires the posture's name on a leader line so posture is never
 * the only signal — at the 56px status-strip size it is the *sole* signal,
 * since the geometry alone is illegible there. The label is real DOM text,
 * not embedded in the SVG (embedded text scales down to nothing at 56px).
 */

export type Posture = "WAITING" | "ATTENDING";

// The neck is two connected ribbon segments (folded planes), not a bare
// polyline: r4-entity-coldopen.png reads at a glance because the neck, the
// wing and the leg are all planes, none of them a single stroked line.
const NECK_SEGMENTS: Record<Posture, { top: string; bottom: string; crease: string; head: { x: number; y: number; rot: number } }> = {
  WAITING: {
    top: "M104,36 L112,33 L92,62 L84,64 Z",
    bottom: "M92,62 L100,60 L100,90 L90,92 Z",
    crease: "M84,64 L100,60",
    head: { x: 104, y: 36, rot: -10 },
  },
  ATTENDING: {
    top: "M100,20 L108,18 L94,52 L86,54 Z",
    bottom: "M94,52 L102,50 L100,90 L90,92 Z",
    crease: "M86,54 L102,50",
    head: { x: 100, y: 20, rot: 14 },
  },
};

const INK = "#1a1a18";
const VALLEY = "#6aa7ff";

/** The bird alone, no label. Sized by its container (width/height: 100%). */
export function HeronGlyph({ posture, className }: { posture: Posture; className?: string }) {
  const { top, bottom, crease, head } = NECK_SEGMENTS[posture];

  return (
    <svg viewBox="0 0 160 200" className={className} aria-hidden="true">
      <g stroke={INK} strokeWidth="0.75" fill="none" opacity="0.3">
        <path d="M30,140 L150,40" />
        <path d="M18,78 L92,172" />
        <path d="M122,175 L48,196" />
      </g>

      <g transform={`translate(${head.x - 104} ${head.y - 36}) rotate(${head.rot} 104 36)`}>
        <path d="M104,36 L146,26 L104,46 Z" stroke={INK} strokeWidth="2" fill="none" strokeLinejoin="round" />
        <circle cx="118" cy="32" r="2.4" fill={INK} />
      </g>

      {/* Neck: two folded ribbon planes meeting at a mountain fold, with the
          fold itself drawn as a valley crease across the ribbon's width. */}
      <path d={top} stroke={INK} strokeWidth="1.75" fill="none" strokeLinejoin="round" />
      <path d={bottom} stroke={INK} strokeWidth="1.75" fill="none" strokeLinejoin="round" />
      <path d={crease} stroke={VALLEY} strokeWidth="1.25" strokeDasharray="3 2" fill="none" />

      {/* Body + wing: one outer silhouette (mountain), two internal valley
          creases dividing it into three facets — chest, wing, underbody. */}
      <path
        d="M92,88 L110,100 L140,118 L108,158 L100,130 L70,128 L66,100 Z"
        stroke={INK}
        strokeWidth="1.75"
        fill="none"
        strokeLinejoin="round"
      />
      <path d="M92,88 L100,130" stroke={VALLEY} strokeWidth="1.25" strokeDasharray="4 3" fill="none" />
      <path d="M110,100 L100,130" stroke={VALLEY} strokeWidth="1.25" strokeDasharray="4 3" fill="none" />

      <text x="84" y="103" fontSize="7" fill={INK} opacity="0.55" aria-hidden="true">
        B01
      </text>
      <text x="113" y="128" fontSize="7" fill={INK} opacity="0.55" aria-hidden="true">
        B02
      </text>
      <text x="76" y="118" fontSize="7" fill={INK} opacity="0.55" aria-hidden="true">
        B03
      </text>

      {/* Leg: a narrow plane, not a bare line, with its own valley crease,
          standing on a drawn ground line rather than floating. */}
      <path d="M76,128 L86,128 L80,184 L70,184 Z" stroke={INK} strokeWidth="1.75" fill="none" strokeLinejoin="round" />
      <path d="M81,128 L75,184" stroke={VALLEY} strokeWidth="1.25" strokeDasharray="3 3" fill="none" />
      <path d="M60,188 L96,188" stroke={INK} strokeWidth="1.25" fill="none" strokeLinecap="round" />

      <text x="58" y="155" fontSize="7" fill={INK} opacity="0.55" aria-hidden="true">
        L01
      </text>
    </svg>
  );
}

/** The bird plus its tracked spec-mono label on a leader line. */
export function Heron({ posture, size }: { posture: Posture; size: "large" | "small" }) {
  return (
    <span className={`heron heron--${size}`}>
      <HeronGlyph posture={posture} className="heron__glyph" />
      <span className="heron__label mono">
        <span className="heron__leader" aria-hidden="true" />
        {posture}
      </span>
    </span>
  );
}
