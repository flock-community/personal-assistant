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
 *   .rig-leap   the whole body in mid-leap (Leap, below); hidden unless airborne
 *   .rig-arm-l  shoulder; drawn raised above the head, hidden while sitting
 *   .rig-arm-r
 *   .rig-body   the back, stripes and haunches; pivot at the bottom centre
 *     .rig-haunches  the folded hind legs, gone once it leaps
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

/**
 * The cat in mid-leap, from behind: long and narrow, front legs stretched up
 * past its ears, hind legs hanging, tail curled under. Drawn in the rig's
 * space around the same head, which stays .rig-head, so the swap from the
 * crouch at take-off keeps the head where it was.
 */
function Leap() {
  return (
    <g className="rig-leap">
      <g className="leap-hind-l">
        <Tube d="M27,54 C26,62 25.5,70 24.5,78" width={4.6} fill={FUR} />
        <ellipse cx={24.5} cy={79} rx={3.3} ry={2.3} fill={FUR_LIGHT} {...LINE} />
      </g>
      <g className="leap-hind-r">
        <Tube d="M37,54 C38,62 38.5,70 39.5,78" width={4.6} fill={FUR} />
        <ellipse cx={39.5} cy={79} rx={3.3} ry={2.3} fill={FUR_LIGHT} {...LINE} />
      </g>
      <g className="leap-arms">
        <Arm from={[26.5, 22]} to={[25, -18]} />
        <Arm from={[37.5, 22]} to={[39, -18]} />
      </g>
      <g {...LINE}>
        <path
          d="M26,17 C21,19 20.5,26 21.5,32 C22.5,38 24.5,42 24,47 C23.5,53 22.5,58 26,62 C29,64 35,64 38,62 C41.5,58 40.5,53 40,47 C39.5,42 41.5,38 42.5,32 C43.5,26 43,19 38,17 Z"
          fill={FUR}
        />
        <g fill="none" stroke={FUR_DARK} strokeWidth={1.8}>
          <path d="M25,25 C29,27.5 35,27.5 39,25" />
          <path d="M24.5,32 C29,34.5 35,34.5 39.5,32" />
          <path d="M26,39 C29.5,41 34.5,41 38,39" />
          <path d="M25.5,46 C29,48 35,48 38.5,46" />
          <path d="M25,53 C29,55.5 35,55.5 39,53" />
        </g>
        <path d="M32,18 L32,23" fill="none" stroke={FUR_DARK} strokeWidth={1.6} />
      </g>
      <g className="leap-tail">
        <Tube d="M32,61 C26,66 22,73 26,79 C29,83 35,81 34,76" width={3.8} fill={FUR} />
        <g stroke={FUR_DARK} strokeWidth={1.6} strokeLinecap="round">
          <path d="M25.6,68 L28,69.6" />
          <path d="M24,74.5 L26.8,74.8" />
        </g>
      </g>
    </g>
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
        <Leap />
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
          <g className="rig-haunches">
            <path d="M12,44 C12,38 17,36 21,40 C22,42 21,44 19,44 Z" fill={FUR} />
            <path d="M52,44 C52,38 47,36 43,40 C42,42 43,44 45,44 Z" fill={FUR} />
            <path d="M13,44 C13.5,42 16,41.5 18,43 L18,44 Z" fill={FUR_LIGHT} stroke="none" />
            <path d="M51,44 C50.5,42 48,41.5 46,43 L46,44 Z" fill={FUR_LIGHT} stroke="none" />
          </g>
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
