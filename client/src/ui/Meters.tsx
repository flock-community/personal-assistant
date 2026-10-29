import type { ReplyStats } from "../capture/port";
import { CONTEXT_CELLS, contextLevel, filledCells, meters } from "./streaming";

const LEVEL_CLASS = { ok: "text-accent", filling: "text-pending", full: "text-danger" } as const;

/**
 * How full the context window was for the last reply, and how fast the model wrote it, as maat shows them: an
 * eight-cell bar and tok/s (docs/spec/streaming.md). Live while a reply streams.
 */
export function Meters({ stats }: { stats: ReplyStats }) {
  const shown = meters(stats);
  if (!shown) return null;
  const filled = filledCells(shown.contextPercent);
  return (
    <p className="m-0 flex items-center gap-2 font-mono text-[0.6875rem] tracking-[0.08em] tabular-nums" data-meters>
      <span aria-label={`Context ${shown.contextPercent}% full`}>
        <span aria-hidden="true">
          context {shown.contextPercent}%{" "}
          <span className={LEVEL_CLASS[contextLevel(shown.contextPercent)]}>
            {"▰".repeat(filled)}
            {"▱".repeat(CONTEXT_CELLS - filled)}
          </span>
        </span>
      </span>
      {shown.tokensPerSecond > 0 && (
        <>
          <span aria-hidden="true">·</span>
          <span>{shown.tokensPerSecond} tok/s</span>
        </>
      )}
    </p>
  );
}
