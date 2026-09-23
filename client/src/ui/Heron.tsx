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

const POSTURES: Record<Posture, { neck: string; head: { x: number; y: number; rot: number } }> = {
  WAITING: {
    neck: "M60,78 L50,55 L58,35 L54,22",
    head: { x: 54, y: 22, rot: -8 },
  },
  ATTENDING: {
    neck: "M60,78 L66,50 L58,30 L56,18",
    head: { x: 56, y: 18, rot: 12 },
  },
};

/** The bird alone, no label. Sized by its container (width/height: 100%). */
export function HeronGlyph({ posture, className }: { posture: Posture; className?: string }) {
  const { neck, head } = POSTURES[posture];

  return (
    <svg viewBox="0 0 120 200" className={className} aria-hidden="true">
      <g stroke="#1a1a18" strokeWidth="0.75" fill="none" opacity="0.3">
        <path d="M14,150 L104,26" />
        <path d="M6,70 L66,150" />
        <path d="M92,166 L34,196" />
      </g>

      <g transform={`translate(${head.x - 54} ${head.y - 22}) rotate(${head.rot} 54 22)`}>
        <path d="M54,22 L84,13 L54,31 Z" stroke="#1a1a18" strokeWidth="2" fill="none" strokeLinejoin="round" />
        <circle cx="62" cy="20" r="2.2" fill="#1a1a18" />
      </g>

      <path d={neck} stroke="#1a1a18" strokeWidth="2" fill="none" strokeLinejoin="round" strokeLinecap="round" />

      {/* Body: two facets sharing the crease from shoulder to tail. */}
      <path d="M48,120 L40,92 L60,78 Z" stroke="#1a1a18" strokeWidth="2" fill="none" strokeLinejoin="round" />
      <path d="M60,78 L82,90 L78,115 L48,120 Z" stroke="#1a1a18" strokeWidth="2" fill="none" strokeLinejoin="round" />
      <path d="M60,78 L48,120" stroke="#6aa7ff" strokeWidth="1.25" strokeDasharray="4 3" fill="none" />

      <text x="46" y="108" fontSize="7" fill="#1a1a18" opacity="0.55" aria-hidden="true">
        B01
      </text>
      <text x="63" y="102" fontSize="7" fill="#1a1a18" opacity="0.55" aria-hidden="true">
        B02
      </text>

      {/* Leg: a narrow plane, not a bare line, with its own valley crease. */}
      <path d="M44,120 L52,120 L46,190 L40,190 Z" stroke="#1a1a18" strokeWidth="2" fill="none" strokeLinejoin="round" />
      <path d="M48,120 L43,190" stroke="#6aa7ff" strokeWidth="1.25" strokeDasharray="3 3" fill="none" />
      <path d="M38,190 L48,190" stroke="#1a1a18" strokeWidth="2" fill="none" strokeLinecap="round" />

      <text x="30" y="158" fontSize="7" fill="#1a1a18" opacity="0.55" aria-hidden="true">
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
