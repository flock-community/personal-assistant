/**
 * The enamel street plate (DESIGN.md, `--signage`). Carries every status
 * label — REACHABLE, PENDING, WAITING, ATTENDING, BACKEND — UNREACHABLE.
 * Same exactness as a street sign, no alarm: navy fill, a white inset
 * border, small uppercase mono type. This is the one place `--signage`
 * appears (DESIGN.md: "Signage, never speech").
 */
import type { ReactNode } from "react";

export function Plate({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <span
      className={`inline-flex items-center justify-center rounded-md border border-white/70 bg-signage px-2 py-0.5 text-center font-mono text-[0.65rem] font-medium tracking-wide text-white uppercase shadow-[inset_0_0_0_1px_rgba(255,255,255,0.25)] ${className}`}
    >
      {children}
    </span>
  );
}
