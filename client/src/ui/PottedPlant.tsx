/**
 * A potted olive plant flanking the cold open, per cyc-coldopen.png's row of
 * terracotta pots along the wall. Decorative and `aria-hidden`. Terracotta
 * and olive are illustration-only colours, not interface roles — they don't
 * belong in DESIGN.md's token table and aren't reused anywhere else in the
 * UI, the same treatment the cat's fur colours get in Cat.tsx.
 */
export function PottedPlant({ mirrored = false, className = "" }: { mirrored?: boolean; className?: string }) {
  return (
    <svg
      viewBox="0 0 60 100"
      aria-hidden="true"
      className={`${mirrored ? "-scale-x-100" : ""} ${className}`}
    >
      <path d="M14,74 L46,74 L40,96 L20,96 Z" fill="#c3703f" stroke="#1b1d21" strokeWidth="2" strokeLinejoin="round" />
      <path d="M10,66 L50,66 L46,76 L14,76 Z" fill="#a85a32" stroke="#1b1d21" strokeWidth="2" strokeLinejoin="round" />
      <ellipse cx="30" cy="67" rx="16" ry="3" fill="#5c4636" />
      <g stroke="#7d6a4a" strokeWidth="1.6" fill="none" strokeLinecap="round">
        <path d="M30,66 C28,50 22,38 16,26" />
        <path d="M30,66 C31,48 34,34 38,20" />
        <path d="M30,66 C30,46 29,30 28,16" />
      </g>
      <g fill="#8a9a6b" stroke="#1b1d21" strokeWidth="1.1" strokeLinejoin="round">
        <ellipse cx="17" cy="24" rx="5" ry="2.4" transform="rotate(-40 17 24)" />
        <ellipse cx="22" cy="33" rx="5" ry="2.4" transform="rotate(-55 22 33)" />
        <ellipse cx="13" cy="34" rx="5" ry="2.4" transform="rotate(-15 13 34)" />
        <ellipse cx="39" cy="19" rx="5" ry="2.4" transform="rotate(35 39 19)" />
        <ellipse cx="35" cy="28" rx="5" ry="2.4" transform="rotate(50 35 28)" />
        <ellipse cx="41" cy="32" rx="5" ry="2.4" transform="rotate(15 41 32)" />
        <ellipse cx="28" cy="15" rx="5" ry="2.4" transform="rotate(-5 28 15)" />
        <ellipse cx="26" cy="26" rx="5" ry="2.4" transform="rotate(10 26 26)" />
        <ellipse cx="29" cy="40" rx="5" ry="2.4" transform="rotate(-70 29 40)" />
      </g>
    </svg>
  );
}
