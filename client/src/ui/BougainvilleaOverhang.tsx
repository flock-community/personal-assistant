/**
 * The cold-open's one overhang (DESIGN.md, "Bougainvillea is fenced"): the
 * only other place `--color-commit` appears besides the Send control, and it
 * touches no text. Decorative, `aria-hidden`, cold open only.
 *
 * Drawn as leaf-and-bract clusters cascading from the corner, per
 * cyc-coldopen.png, rather than a scatter of plain dots: bougainvillea's
 * colour comes from papery bracts around a small true flower, so each
 * cluster is a handful of overlapping bract shapes with a dark fleck at
 * centre, over olive-green leaves.
 */
export function BougainvilleaOverhang() {
  return (
    <svg
      viewBox="0 0 160 140"
      aria-hidden="true"
      className="pointer-events-none absolute top-0 right-0 h-28 w-32"
    >
      <g stroke="#1b1d21" strokeWidth="1.2" strokeLinejoin="round">
        <g fill="#4f7942">
          <path d="M76,0 C96,10 108,30 100,54 C88,46 74,26 76,0 Z" />
          <path d="M132,0 C120,18 116,38 130,54 C146,42 150,20 132,0 Z" />
          <path d="M104,0 C112,8 116,18 112,28 C104,22 100,10 104,0 Z" />
        </g>
        <g className="fill-commit">
          <path d="M118,10 C124,4 132,4 136,10 C132,14 124,16 118,10 Z" />
          <path d="M120,8 C122,2 128,-2 134,0 C132,6 126,10 120,8 Z" />
          <path d="M112,14 C116,8 124,6 129,10 C126,15 118,18 112,14 Z" />
          <path d="M98,20 C104,14 112,14 116,20 C112,24 104,26 98,20 Z" />
          <path d="M100,17 C102,11 108,7 114,9 C112,15 106,19 100,17 Z" />
          <path d="M136,26 C142,20 150,20 154,26 C150,30 142,32 136,26 Z" />
          <path d="M138,23 C140,17 146,13 152,15 C150,21 144,25 138,23 Z" />
          <path d="M130,32 C134,26 142,24 147,28 C144,33 136,36 130,32 Z" />
          <path d="M108,34 C114,29 121,29 125,34 C121,38 114,39 108,34 Z" />
        </g>
        <g fill="#a3134a">
          <circle cx="127" cy="10" r="1.6" />
          <circle cx="107" cy="19" r="1.6" />
          <circle cx="145" cy="25" r="1.6" />
        </g>
      </g>
    </svg>
  );
}
