/**
 * The persisted() disclosure (ADR 0010; DESIGN.md, Copy). Its own place on
 * the page, plainly stated, never a toast and never advice to install to the
 * home screen. A notice card in pale ground with a teal left edge, per
 * cyc-session-v2.png — not the previous world's shouted caps strip.
 */
export function PersistedNotice() {
  return (
    <div className="mx-4 mt-3 flex-none rounded-md border-l-4 border-chrome bg-ink/5 px-3 py-2 text-sm text-ink">
      Storage not persisted — the browser may evict pending captures.
    </div>
  );
}
