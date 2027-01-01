import { useEffect, useId, useRef } from "react";
import { usePrefersReducedMotion } from "./motion";
import { breathRate, spinRate, type ReactorState } from "./reactorState";

const TICKS = Array.from({ length: 72 }, (_, i) => i);
const COILS = Array.from({ length: 10 }, (_, i) => i);
// Pulses closer together than this merge: a fast model would otherwise flicker the core.
const PULSE_GAP_MS = 90;

/**
 * The arc reactor: the assistant's presence, drawn in SVG and turned by CSS (app.css, .reactor). The rings keep their
 * keyframes in every state; a state only changes their playback rate, so a change never makes a ring jump.
 *
 * `flow` is any number that changes when reply text arrives (the draft's length): each change flares the core while
 * the reactor is speaking. Decoration unless `label` is given; the state is said in words beside it.
 */
export function Reactor({
  state,
  flow = 0,
  tokensPerSecond = 0,
  label,
  className = "",
}: {
  state: ReactorState;
  flow?: number;
  tokensPerSecond?: number;
  label?: string;
  className?: string;
}) {
  const svgRef = useRef<SVGSVGElement>(null);
  const flareRef = useRef<SVGCircleElement>(null);
  const lastPulse = useRef(0);
  const reduced = usePrefersReducedMotion();
  const id = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const rate = spinRate(state, tokensPerSecond);
  const breath = breathRate(state, tokensPerSecond);
  const metal = `url(#${id}-metal)`;

  useEffect(() => {
    const svg = svgRef.current;
    if (!svg || reduced || typeof svg.getAnimations !== "function") return;
    const applyRate = () => {
      for (const animation of svg.getAnimations({ subtree: true })) {
        if (!(animation instanceof CSSAnimation)) continue;
        const target = (animation.effect as KeyframeEffect | null)?.target;
        animation.updatePlaybackRate(target?.classList.contains("r-ring") ? rate : breath);
      }
    };
    applyRate();
    svg.addEventListener("animationstart", applyRate);
    return () => svg.removeEventListener("animationstart", applyRate);
  }, [state, rate, breath, reduced]);

  useEffect(() => {
    const flare = flareRef.current;
    if (!flare || reduced || state !== "speaking" || typeof flare.animate !== "function") return;
    const now = performance.now();
    if (now - lastPulse.current < PULSE_GAP_MS) return;
    lastPulse.current = now;
    flare.animate(
      [
        { opacity: 0.85, transform: "scale(1.25)" },
        { opacity: 0, transform: "scale(1)" },
      ],
      { duration: 320, easing: "cubic-bezier(0.2, 0.7, 0.3, 1)" },
    );
  }, [flow, state, reduced]);

  return (
    <svg
      ref={svgRef}
      data-reactor
      data-state={state}
      viewBox="-100 -100 200 200"
      className={`reactor ${className}`}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    >
      <defs>
        {/* The rings' paint: a diagonal sheen across the metal. Flat in a theme whose shade and sheen are its colour. */}
        <linearGradient id={`${id}-metal`} gradientUnits="userSpaceOnUse" x1="-100" y1="-100" x2="100" y2="100">
          {/* The highlight sits off centre, so it never washes out the core. */}
          <stop offset="8%" stopColor="currentColor" />
          <stop offset="24%" style={{ stopColor: "var(--reactor-sheen)" }} />
          <stop offset="30%" style={{ stopColor: "var(--reactor-sheen)" }} />
          <stop offset="46%" stopColor="currentColor" />
          <stop offset="100%" style={{ stopColor: "var(--reactor-shade)" }} />
        </linearGradient>
        <radialGradient id={`${id}-halo`}>
          <stop offset="0%" stopOpacity="0.5" style={{ stopColor: "var(--reactor-light)" }} />
          <stop offset="40%" stopOpacity="0.14" style={{ stopColor: "var(--reactor-light)" }} />
          <stop offset="100%" stopOpacity="0" style={{ stopColor: "var(--reactor-light)" }} />
        </radialGradient>
        <radialGradient id={`${id}-core`}>
          <stop offset="0%" stopOpacity="1" style={{ stopColor: "var(--color-core)" }} />
          <stop offset="38%" stopOpacity="0.95" style={{ stopColor: "var(--reactor-light)" }} />
          <stop offset="100%" stopOpacity="0" style={{ stopColor: "var(--reactor-light)" }} />
        </radialGradient>
      </defs>
      <circle r="99" fill={`url(#${id}-halo)`} className="r-halo" />
      <circle r="93" fill="none" stroke={metal} strokeOpacity="0.35" strokeWidth="0.6" />
      <g className="r-ring r-ticks">
        <circle r="99" fill="none" />
        {TICKS.map((i) => (
          <line
            key={i}
            y1={-88}
            y2={i % 6 === 0 ? -79 : -84}
            transform={`rotate(${i * 5})`}
            stroke={metal}
            strokeOpacity={i % 6 === 0 ? 0.9 : 0.45}
            strokeWidth={i % 6 === 0 ? 1.4 : 0.8}
          />
        ))}
      </g>
      <g className="r-ring r-arcs">
        <circle r="99" fill="none" />
        <circle
          r="72"
          fill="none"
          stroke={metal}
          strokeOpacity="0.8"
          strokeWidth="5"
          pathLength={360}
          strokeDasharray="58 12 22 12 74 12 34 12 58 66"
        />
      </g>
      <g className="r-ring r-scan">
        <circle r="99" fill="none" />
        <circle r="84" fill="none" stroke={metal} strokeOpacity="0.3" strokeWidth="9" pathLength={360} strokeDasharray="34 326" />
      </g>
      <g className="r-ring r-dash">
        <circle r="99" fill="none" />
        <circle r="61" fill="none" stroke={metal} strokeOpacity="0.6" strokeWidth="3" pathLength={360} strokeDasharray="2 4" />
      </g>
      <g className="r-ring r-coils">
        <circle r="99" fill="none" />
        {COILS.map((i) => (
          <rect
            key={i}
            x={-7}
            y={-55}
            width={14}
            height={15}
            rx={1.5}
            transform={`rotate(${i * 36})`}
            fill={metal}
            fillOpacity="0.2"
            stroke={metal}
            strokeOpacity="0.75"
            strokeWidth="0.9"
          />
        ))}
      </g>
      <circle r="38" fill="none" stroke={metal} strokeOpacity="0.9" strokeWidth="1.5" />
      <g className="r-ring r-tri">
        <circle r="99" fill="none" />
        <polygon points="0,-31 26.8,15.5 -26.8,15.5" fill="none" stroke={metal} strokeOpacity="0.7" strokeWidth="2" />
      </g>
      <g className="r-core">
        <circle r="99" fill="none" />
        <circle r="32" fill={`url(#${id}-core)`} />
        <circle r="10" fillOpacity="0.95" style={{ fill: "var(--color-core)" }} />
      </g>
      <circle ref={flareRef} r="44" fill={`url(#${id}-core)`} opacity="0" className="r-flare" />
    </svg>
  );
}
