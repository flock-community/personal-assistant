/**
 * The Mykonos decoration: the bougainvillea vine and the stray cat. All of it is aria-hidden and takes no pointer events. These are
 * illustrations, so they draw in their own colours, like the cat's fur in
 * Cat.tsx.
 */

const STEM = "#5b7a3a";
const LEAF = "#6f9a48";
const BRACTS = ["var(--color-send)", "#c2185b", "#e0457f"];
const FLOWER = "#fbf3dc";

// mulberry32: the vine draws from a fixed seed, so it is the same on every render.
function seeded(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const VINE_WIDTH = 64;

function growVine(length: number) {
  const random = seeded(33);
  const step = 24;
  const points: [number, number][] = [];
  for (let y = length; y >= 0; y -= step) {
    const t = (length - y) / length;
    points.push([VINE_WIDTH / 2 + Math.sin(t * 9) * 9 + (random() - 0.5) * 6, y]);
  }

  // The stem tapers from root to tip: each segment is drawn thinner than the last.
  const stem = points.slice(1).map(([x, y], i) => {
    const [px, py] = points[i]!;
    return { d: `M${px},${py} Q${px},${(py + y) / 2} ${x},${y}`, width: 4.5 - (3.5 * i) / points.length };
  });

  const leaves: { x: number; y: number; angle: number }[] = [];
  const flowers: { x: number; y: number; angle: number }[] = [];
  points.forEach(([x, y], i) => {
    if (i === 0) return;
    const side = i % 2 === 0 ? 1 : -1; // Leaves alternate sides.
    leaves.push({ x, y, angle: side * (50 + random() * 30) });
    // Flowers are denser toward the tip.
    if (random() < 0.15 + (0.7 * i) / points.length) {
      flowers.push({ x: x - side * (10 + random() * 6), y: y - random() * 10, angle: random() * 120 });
    }
  });
  return { length, stem, leaves, flowers };
}

const HANGING = growVine(900);
const CLIMBING = growVine(900);

/** Bougainvillea: three papery bracts around a small cream flower. */
function Bloom({ x, y, angle }: { x: number; y: number; angle: number }) {
  return (
    <g transform={`translate(${x} ${y}) rotate(${angle})`}>
      {BRACTS.map((fill, i) => (
        <path key={fill} d="M0,0 C-5,-4 -4,-11 0,-12 C4,-11 5,-4 0,0 Z" fill={fill} transform={`rotate(${i * 120})`} />
      ))}
      <circle r="1.8" fill={FLOWER} />
    </g>
  );
}

/**
 * Rooted at the bottom and climbing, or rooted at the top and hanging when
 * `hanging`. The drawing is taller than most screens and is cropped at the tip end.
 */
export function Vine({ hanging = false, className = "" }: { hanging?: boolean; className?: string }) {
  const { length, stem, leaves, flowers } = hanging ? HANGING : CLIMBING;
  return (
    <svg
      viewBox={`0 0 ${VINE_WIDTH} ${length}`}
      preserveAspectRatio={hanging ? "xMidYMin slice" : "xMidYMax slice"}
      aria-hidden="true"
      className={`pointer-events-none overflow-hidden ${className}`}
    >
      <g transform={hanging ? `translate(0 ${length}) scale(1 -1)` : undefined}>
        {stem.map(({ d, width }) => (
          <path key={d} d={d} fill="none" stroke={STEM} strokeWidth={width} strokeLinecap="round" />
        ))}
        {leaves.map(({ x, y, angle }) => (
          <path
            key={`${x},${y}`}
            d="M0,0 C4,-5 12,-5 16,0 C12,5 4,5 0,0 Z"
            fill={LEAF}
            transform={`translate(${x} ${y}) rotate(${angle})`}
          />
        ))}
        {flowers.map((flower) => (
          <Bloom key={`${flower.x},${flower.y}`} {...flower} />
        ))}
      </g>
    </svg>
  );
}

/** A grey tabby with white, curled asleep, eyes shut. Never changes with state; never the assistant. */
export function StrayCat({ className = "" }: { className?: string }) {
  const keyline = "#3a3f47";
  return (
    <svg viewBox="0 0 80 36" aria-hidden="true" className={`pointer-events-none ${className}`}>
      <g stroke={keyline} strokeWidth="1.5" strokeLinejoin="round" strokeLinecap="round">
        {/* Tail wrapped around the front of the body. */}
        <path d="M10,32 C4,28 6,20 14,22 C24,24 40,34 58,32" fill="none" strokeWidth="5" stroke="#8b9199" />
        <path d="M8,34 C2,30 4,20 14,21 C24,22 40,33 58,31" fill="none" />
        {/* Body, a low loaf. */}
        <path d="M14,33 C8,20 22,6 42,6 C60,6 72,18 68,33 Z" fill="#9aa0a8" />
        <path d="M40,33 C44,26 54,24 62,28 C64,30 64,32 63,33 Z" fill="#f2f0ea" />
        {/* Tabby stripes. */}
        <g fill="none" opacity="0.6">
          <path d="M30,10 L32,17" />
          <path d="M40,8 L41,16" />
          <path d="M50,9 L49,17" />
        </g>
        {/* Head tucked on the paws, ears back. */}
        <path d="M54,32 C50,22 58,15 67,17 C75,19 78,27 74,33 Z" fill="#9aa0a8" />
        <path d="M60,18 L60,11 L66,17 Z" fill="#9aa0a8" />
        <path d="M70,18 L74,12 L75,20 Z" fill="#9aa0a8" />
        <path d="M63,33 C66,29 72,29 75,33 Z" fill="#f2f0ea" />
        {/* Shut eye. */}
        <path d="M66,25 C68,27 70,27 72,25" fill="none" />
      </g>
    </svg>
  );
}

const SAIL_COUNT = 12;
const SAIL_RADIUS = 28;
const SAIL_ANGLES = Array.from({ length: SAIL_COUNT }, (_, i) => (360 / SAIL_COUNT) * i);
// The rope that ties the spoke tips together, as a closed polygon around the hub.
const RIM = SAIL_ANGLES.map((angle) => {
  const radians = (angle * Math.PI) / 180;
  return `${(SAIL_RADIUS * Math.sin(radians)).toFixed(2)},${(-SAIL_RADIUS * Math.cos(radians)).toFixed(2)}`;
}).join(" ");

/**
 * A Mykonos windmill: whitewashed tower, thatched cap, and a wheel of twelve
 * thin spokes on a rope rim, each with a small canvas sail reefed at its tip.
 * The wheel turns in gusts while the assistant replies. Under reduced motion
 * it stands still.
 */
export function Windmill({ className = "" }: { className?: string }) {
  const keyline = "var(--color-cat-keyline)";
  const wood = "#8a6a48";
  const canvas = "#f6f1e7";
  return (
    <svg viewBox="0 0 64 64" aria-hidden="true" className={className}>
      <g stroke={keyline} strokeWidth="1.5" strokeLinejoin="round" strokeLinecap="round">
        <path d="M11,63 L13,33 L37,33 L39,63 Z" fill="#ffffff" />
        <path d="M31,33 L37,33 L39,63 L33,63 Z" fill="#e6e1d8" stroke="none" />
        <path d="M11,63 L13,33 L37,33 L39,63 Z" fill="none" />
        <path
          d="M8,36 C8,21 42,21 42,36 Q40,38 38,35 Q35,39 32,35 Q29,39 26,35 Q23,39 20,35 Q17,39 14,35 Q11,39 8,36 Z"
          fill="#9c6b3f"
        />
        <g transform="translate(34 29)">
          <g className="windmill-sails">
            <polygon points={RIM} fill="none" stroke={wood} strokeWidth="0.5" />
            {SAIL_ANGLES.map((angle) => (
              <g key={angle} transform={`rotate(${angle})`}>
                <line x1="0" y1="0" x2="0" y2={-SAIL_RADIUS} stroke={wood} strokeWidth="0.9" />
                <path d="M0,-27 L0,-18 Q4,-21 7,-25 Z" fill={canvas} strokeWidth="0.6" />
              </g>
            ))}
            <circle r="2.5" fill={keyline} />
          </g>
        </g>
      </g>
    </svg>
  );
}
