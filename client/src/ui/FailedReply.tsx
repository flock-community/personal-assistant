import { useState } from "react";
import type { FailureReason, MemoryShortfall } from "../capture/port";
import { modelOffers, shortfallSentence } from "./memory";

/**
 * A reply that failed before it was stored, drawn where the reply would have been (ADR 0052). For a model server with
 * no memory for the model it says what did not fit and offers a way on: free memory and retry, or switch to a model
 * that fits and retry. A red alert: the turn is lost until the user acts.
 */
export function FailedReply({
  failure,
  shortfall,
  problem,
  onRetry,
  onSwitchAndRetry,
}: {
  failure?: FailureReason;
  shortfall?: MemoryShortfall;
  /** Why the last retry or switch did not go through. */
  problem?: string;
  onRetry: () => Promise<void>;
  onSwitchAndRetry: (model: string) => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const memory = failure === "OUT_OF_MEMORY";
  const media = failure === "MEDIA_UNSUPPORTED";

  async function run(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    try {
      await action();
    } finally {
      setBusy(false);
    }
  }

  return (
    <section aria-label="Reply failed" data-failed-reply className="failed-reply hud-frame w-full text-ink">
      <header className="mb-2 flex flex-wrap items-center gap-x-3 gap-y-1">
        <span aria-hidden="true" className="failed-glyph" />
        <span className="font-display text-lg font-bold tracking-[0.12em] text-danger uppercase">
          {memory ? "Out of memory" : "Reply failed"}
        </span>
      </header>
      <p role="alert" className="m-0 mb-1 text-[1.0625rem] leading-[1.45] break-words">
        {memory && shortfall
          ? shortfallSentence(shortfall)
          : memory
            ? "Not enough memory to load the model."
            : media
              ? "The model cannot read the attached image or video."
              : "The reply failed before it was stored."}
      </p>
      {memory && <p className="m-0 mb-3 text-sm text-muted">Close other apps to free memory, then retry, or use a smaller model.</p>}
      {media && (
        <p className="m-0 mb-3 text-sm text-muted">
          Serve the model with its vision projector (mmproj), or switch to a model that reads images, then retry.
        </p>
      )}
      <div className={`flex flex-wrap gap-2 ${memory || media ? "" : "mt-2"}`}>
        <button type="button" disabled={busy} onClick={() => void run(onRetry)} className="hud-button hud-button-danger">
          Retry
        </button>
        {memory &&
          shortfall &&
          modelOffers(shortfall).map((offer) => (
            <button
              key={offer.name}
              type="button"
              disabled={busy}
              onClick={() => void run(() => onSwitchAndRetry(offer.name))}
              className="hud-button"
            >
              {offer.label}
            </button>
          ))}
      </div>
      {problem && (
        <p role="status" className="m-0 mt-2 text-sm break-words text-danger">
          {problem}
        </p>
      )}
    </section>
  );
}
