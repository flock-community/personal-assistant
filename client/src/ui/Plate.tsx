/**
 * The enamel street plate — Mykonos's signage class (DESIGN.md,
 * `--signage`). Carries every status label: Reachable, Pending, Waiting,
 * Attending, Unreachable. Built as the sign cyc-coldopen.png draws it: navy
 * enamel, a white inset keyline, a rivet in each corner, caps in the page's
 * own face.
 *
 * It is the one place `--color-signage` appears ("Signage, never speech"),
 * and it is separated from the speech cards by form before colour — small,
 * uppercase, white-bordered — because navy and Aegean sit close on purpose.
 *
 * Mykonos only. The Terminal family says the same things in words, in the
 * register a terminal uses, and never renders a plate.
 */
import type { CSSProperties, ReactNode } from "react";

const RIVET_POSITIONS = ["top-[3px] left-[3px]", "top-[3px] right-[3px]", "bottom-[3px] left-[3px]", "bottom-[3px] right-[3px]"];

/**
 * Two sizes, because a plate carries two jobs at two distances. `sign` is
 * the one that stands on the wall — read across the scene, so it is sized
 * to the object it names. `chip` rides beside something else, in the header
 * or under an utterance, where a sign-sized plate outweighs the thing it is
 * annotating and pushes the title into a truncation.
 */
const SIZES = {
  sign: { type: "text-[0.8125rem] tracking-[0.1em]", pad: "px-3 py-1.5" },
  chip: { type: "text-[0.6875rem] tracking-[0.09em]", pad: "px-2.5 py-1" },
} as const;

export function Plate({
  children,
  className = "",
  size = "sign",
  style,
}: {
  children: ReactNode;
  className?: string;
  size?: keyof typeof SIZES;
  style?: CSSProperties;
}) {
  return (
    <span
      className={`inline-flex rounded-[4px] border border-white/90 bg-signage text-center leading-none font-bold text-white uppercase shadow-[inset_0_0_0_2px_var(--color-signage),inset_0_0_0_3px_rgba(255,255,255,0.85),0_1px_2px_rgba(27,29,33,0.25)] ${SIZES[size].type} ${className}`}
      style={style}
    >
      <span className={`relative inline-flex w-full items-center justify-center ${SIZES[size].pad}`}>
        {RIVET_POSITIONS.map((position) => (
          <span
            key={position}
            aria-hidden="true"
            className={`absolute h-[3px] w-[3px] rounded-full bg-white/70 shadow-[0_0.5px_0.5px_rgba(0,0,0,0.5)] ${position}`}
          />
        ))}
        {children}
      </span>
    </span>
  );
}
