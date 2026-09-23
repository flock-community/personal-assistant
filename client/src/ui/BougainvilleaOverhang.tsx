/**
 * The cold-open's one overhang (DESIGN.md, "Bougainvillea is fenced"): the
 * only other place `--color-commit` appears besides the Send control, and it
 * touches no text. Decorative, `aria-hidden`, cold open only.
 */
export function BougainvilleaOverhang() {
  return (
    <svg
      viewBox="0 0 160 140"
      aria-hidden="true"
      className="pointer-events-none absolute top-0 right-0 h-28 w-32 text-commit"
    >
      <g fill="currentColor">
        <circle cx="120" cy="18" r="16" />
        <circle cx="96" cy="8" r="13" />
        <circle cx="140" cy="42" r="14" />
        <circle cx="150" cy="10" r="10" />
        <circle cx="108" cy="40" r="11" />
      </g>
      <g fill="#4f7942" opacity="0.9">
        <path d="M70,0 C90,10 100,30 92,52 C82,44 70,26 70,0 Z" />
        <path d="M130,0 C120,16 116,34 128,50 C142,40 148,20 130,0 Z" />
      </g>
    </svg>
  );
}
