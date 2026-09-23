/**
 * The assistant's entity (shape-capture-sparring.md, "The Heron"). An
 * engineering drawing of a folded-paper bird: flat planes, solid mountain
 * creases, dashed valley creases, construction lines past the silhouette,
 * facet ids, one dot for an eye. Line only, never filled as illustration.
 *
 * Ships two postures only: WAITING and ATTENDING. PUSHING and the inferred
 * trajectory are future state — this slice has no inference source, and
 * drawing one would fabricate it (build-decisions.md §CONSCIENCE 2).
 */

export type Posture = "WAITING" | "ATTENDING";

const POSTURES: Record<Posture, { neck: string; head: { x: number; y: number; rot: number } }> = {
  WAITING: {
    neck: "M64,40 L58,66 L70,92 L60,118",
    head: { x: 64, y: 40, rot: -6 },
  },
  ATTENDING: {
    neck: "M64,40 L74,58 L64,84 L60,118",
    head: { x: 64, y: 40, rot: 10 },
  },
};

export function Heron({ posture, className }: { posture: Posture; className?: string }) {
  const { neck, head } = POSTURES[posture];

  return (
    <svg
      viewBox="0 0 128 220"
      className={className}
      role="img"
      aria-label={`The assistant, ${posture.toLowerCase()}`}
    >
      <g stroke="#1a1a18" strokeWidth="1" fill="none" opacity="0.25">
        <path d="M40,120 L20,210" />
        <path d="M88,120 L108,210" />
        <path d="M50,30 L96,20" />
      </g>

      <g transform={`translate(${head.x - 64} ${head.y - 40}) rotate(${head.rot} 64 40)`}>
        <path d="M64,40 L96,32 L64,54 Z" stroke="#1a1a18" strokeWidth="1.5" fill="none" />
        <circle cx="80" cy="38" r="2" fill="#1a1a18" />
      </g>

      <path d={neck} stroke="#1a1a18" strokeWidth="1.5" fill="none" />
      <path
        d="M60,118 L44,136 L38,178 L50,120 Z"
        stroke="#1a1a18"
        strokeWidth="1.5"
        fill="none"
      />
      <path
        d="M50,120 L70,92 L92,110 L78,150 L56,150 Z"
        stroke="#1a1a18"
        strokeWidth="1.5"
        fill="none"
      />
      <path d="M60,118 L70,92" stroke="#6aa7ff" strokeWidth="1" strokeDasharray="4 3" fill="none" />
      <path d="M78,150 L92,110" stroke="#6aa7ff" strokeWidth="1" strokeDasharray="4 3" fill="none" />

      <path d="M56,150 L48,214" stroke="#1a1a18" strokeWidth="1.5" fill="none" />
      <path d="M56,150 L48,214" stroke="#6aa7ff" strokeWidth="1" strokeDasharray="3 3" fill="none" transform="translate(2,0)" />

      <text x="72" y="100" className="mono" fontSize="6" fill="#1a1a18" opacity="0.6">
        B02
      </text>
    </svg>
  );
}
