import { useEffect, useState, useSyncExternalStore } from "react";

export function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const mq = window.matchMedia?.(query);
      if (!mq) return () => {};
      mq.addEventListener("change", onChange);
      return () => mq.removeEventListener("change", onChange);
    },
    () => window.matchMedia?.(query).matches ?? false,
    () => false,
  );
}

const REDUCED_MOTION = "(prefers-reduced-motion: reduce)";

function subscribeReducedMotion(onChange: () => void): () => void {
  const query = window.matchMedia?.(REDUCED_MOTION);
  if (!query) return () => {};
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}

export function prefersReducedMotion(): boolean {
  return window.matchMedia?.(REDUCED_MOTION).matches ?? false;
}

export function usePrefersReducedMotion(): boolean {
  return useSyncExternalStore(subscribeReducedMotion, prefersReducedMotion, () => false);
}

/** The longest exit animation: past it, an element whose animationend never came is removed anyway. */
const EXIT_LIMIT_MS = 400;

/**
 * Keeps an element mounted while its exit animation plays. `closing` is true from the moment `open` turns false until
 * `done` (its animationend) runs; with reduced motion, which turns animations off, it is removed at once.
 */
export function usePresence(open: boolean): { mounted: boolean; closing: boolean; done: () => void } {
  const [mounted, setMounted] = useState(open);
  if (open && !mounted) setMounted(true);
  useEffect(() => {
    if (open || !mounted) return;
    if (prefersReducedMotion()) {
      setMounted(false);
      return;
    }
    const timer = setTimeout(() => setMounted(false), EXIT_LIMIT_MS);
    return () => clearTimeout(timer);
  }, [open, mounted]);
  return {
    mounted: mounted || open,
    closing: mounted && !open,
    done: () => {
      if (!open) setMounted(false);
    },
  };
}

/**
 * A motion token from app.css, for an animation started from script: `--dur-*` as milliseconds, `--ease-*` as an
 * easing string. Falls back to the base duration or ease-out when the token is not defined.
 */
export function motionToken(name: `--dur-${string}`): number;
export function motionToken(name: `--ease-${string}`): string;
export function motionToken(name: string): number | string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  if (name.startsWith("--ease-")) return value || "cubic-bezier(0.2, 0.7, 0.3, 1)";
  const ms = value.endsWith("ms") ? parseFloat(value) : value.endsWith("s") ? parseFloat(value) * 1000 : NaN;
  return Number.isFinite(ms) ? ms : 200;
}
