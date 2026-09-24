import { CELL, EAR_PINK, FUR, FUR_DARK, FUR_LIGHT, KEYLINE } from "./CatSprites";

/**
 * The cat from behind, as a rig: the seated back view split into parts that
 * CSS animates separately (app.css, "The reply choreography"). It climbs out
 * of the medallion, lands, sits at the windmill, and pounces back into the
 * ring. Its back is to the user the whole time, so no face is drawn.
 *
 * Parts, back to front, each with its pivot at its joint (transform-box is
 * the part's own bounding box):
 *   .rig-tail   root at the base of the spine
 *   .rig-arm-l  shoulder; drawn raised above the head, hidden while sitting
 *   .rig-arm-r
 *   .rig-body   the back, stripes and haunches; pivot at the bottom centre
 *   .rig-head   head and ears; pivot at the neck
 *
 * Produced art replaces these groups one for one, as separate raster layers
 * with the same pivots (see the spec in CatSprites.tsx).
 */

// The seated cat stands on the cell's floor, centred, at 0.72 of the side
// view's size: it sits in the foreground at the windmill's foot.
const SEATED = "translate(32 44) scale(0.72) translate(-32 -44)";
const LINE = { stroke: KEYLINE, strokeWidth: 1.1, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** An outlined tube: a wide keyline stroke under a narrower fill stroke. */
function Tube({ d, width, fill }: { d: string; width: number; fill: string }) {
  return (
    <>
      <path d={d} fill="none" stroke={KEYLINE} strokeWidth={width + 1.8} strokeLinecap="round" strokeLinejoin="round" />
      <path d={d} fill="none" stroke={fill} strokeWidth={width} strokeLinecap="round" strokeLinejoin="round" />
    </>
  );
}

/** A raised foreleg, shoulder to paw, with a white paw at the tip. */
function Arm({ from, to }: { from: [number, number]; to: [number, number] }) {
  const [x0, y0] = from;
  const [x1, y1] = to;
  const px = x1 + (x0 - x1) * 0.18;
  const py = y1 + (y0 - y1) * 0.18;
  return (
    <>
      <Tube d={`M${x0},${y0} L${x1},${y1}`} width={4} fill={FUR} />
      <path d={`M${px},${py} L${x1},${y1}`} stroke={FUR_LIGHT} strokeWidth={4} strokeLinecap="round" />
    </>
  );
}

export function CatRig() {
  return (
    <svg
      className="rig block overflow-visible"
      viewBox="0 0 64 48"
      width={CELL.width}
      height={CELL.height}
      aria-hidden="true"
    >
      <g transform={SEATED}>
        <g className="rig-tail">
          <Tube d="M44,40 C52,44 60,44 62,36" width={3.6} fill={FUR} />
          <g stroke={FUR_DARK} strokeWidth={1.6} strokeLinecap="round">
            <path d="M53,41.6 L54,43.6" />
            <path d="M58.6,40.2 L60.4,41.6" />
          </g>
        </g>
        <g className="rig-arm-l">
          <Arm from={[27, 20]} to={[18, -12]} />
        </g>
        <g className="rig-arm-r">
          <Arm from={[37, 20]} to={[46, -12]} />
        </g>
        <g className="rig-body" {...LINE}>
          <path d="M17,44 C13,32 19,18 32,16 C45,18 51,32 47,44 C42,47 22,47 17,44 Z" fill={FUR} />
          <g fill="none" stroke={FUR_DARK} strokeWidth={1.8}>
            <path d="M26,23 C30,25.5 34,25.5 38,23" />
            <path d="M23.5,29 C29,32 35,32 40.5,29" />
            <path d="M22,35.5 C28,38.5 36,38.5 42,35.5" />
          </g>
          <path d="M32,17 L32,22" fill="none" stroke={FUR_DARK} strokeWidth={1.6} />
          <path d="M12,44 C12,38 17,36 21,40 C22,42 21,44 19,44 Z" fill={FUR} />
          <path d="M52,44 C52,38 47,36 43,40 C42,42 43,44 45,44 Z" fill={FUR} />
          <path d="M13,44 C13.5,42 16,41.5 18,43 L18,44 Z" fill={FUR_LIGHT} stroke="none" />
          <path d="M51,44 C50.5,42 48,41.5 46,43 L46,44 Z" fill={FUR_LIGHT} stroke="none" />
        </g>
        <g className="rig-head" {...LINE}>
          <path d="M24.5,11 L21,-1 L31,6 Z" fill={FUR} />
          <path d="M39.5,11 L43,-1 L33,6 Z" fill={FUR} />
          <path d="M23,13 C23,5 41,5 41,13 C41,19 36,22 32,22 C28,22 23,19 23,13 Z" fill={FUR} />
          <path d="M25.5,8.5 L23.3,1.8 L29,6 Z" fill={EAR_PINK} stroke="none" />
          <path d="M38.5,8.5 L40.7,1.8 L35,6 Z" fill={EAR_PINK} stroke="none" />
          <g fill="none" stroke={FUR_DARK} strokeWidth={1.5}>
            <path d="M29,8 L29.5,12" />
            <path d="M32,7.5 L32,12" />
            <path d="M35,8 L34.5,12" />
          </g>
        </g>
      </g>
    </svg>
  );
}
