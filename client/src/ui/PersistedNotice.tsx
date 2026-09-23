/**
 * The persisted() disclosure (ADR 0010; DESIGN.md, Copy). Its own place on
 * the page, plainly stated, never a toast and never advice to install to the
 * home screen. A notice card per cyc-session-v2.png — not the previous
 * world's shouted caps strip.
 *
 * No fill of its own: DESIGN.md's eight colour roles are each one job, and a
 * ninth ad hoc tint (an early draft used `bg-ink/5`) is not one of them.
 * `--color-ground` is the page's own colour, so the card is distinguished
 * only by its 1px rule — `--color-chrome`'s job ("card borders ... rules").
 */
export function PersistedNotice() {
  return (
    <div className="mx-4 mt-3 flex-none rounded-md border border-chrome/30 border-l border-l-chrome bg-ground px-3 py-2 text-sm text-ink">
      Storage not persisted — the browser may evict pending captures.
    </div>
  );
}
