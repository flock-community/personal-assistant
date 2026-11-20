import { useState } from "react";
import { assistFailure } from "./mail";

/**
 * Under the opening Message of a Session opened with Discuss in chat (ADR 0058): a way to remove the mail, or the
 * line that says it was removed. `confirming` is where the question starts; the tests set it.
 */
export function AttachedMail({
  mailId,
  onRemove,
  confirming: initial = false,
}: {
  mailId?: string;
  onRemove: () => Promise<void>;
  confirming?: boolean;
}) {
  const [confirming, setConfirming] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | undefined>(undefined);
  if (mailId === undefined) return <p className="m-0 text-sm text-muted">The mail was removed from this chat.</p>;

  async function remove() {
    setBusy(true);
    setFailure(undefined);
    try {
      await onRemove();
    } catch (error) {
      setFailure(assistFailure(error).text);
    } finally {
      setBusy(false);
      setConfirming(false);
    }
  }

  return (
    <div className="flex flex-col gap-2">
      {confirming ? (
        <div role="group" aria-label="Confirm remove" className="danger-zone flex flex-wrap items-center gap-2 text-sm text-ink">
          <span>The mail is removed from this chat. Replies that quoted it stay.</span>
          <button type="button" aria-disabled={busy || undefined} onClick={busy ? undefined : () => void remove()} className="hud-button hud-button-danger">
            Remove
          </button>
          <button type="button" onClick={() => setConfirming(false)} className="hud-button">
            Cancel
          </button>
        </div>
      ) : (
        <button type="button" onClick={() => setConfirming(true)} className="hud-button self-start">
          Remove mail from this chat
        </button>
      )}
      {failure && (
        <p role="alert" className="m-0 text-sm text-danger">
          {failure}
        </p>
      )}
    </div>
  );
}

/** Where "Use as draft" is: the question whether to replace the saved draft, a call, done, or failed. */
export type DraftUse = "idle" | "busy" | "confirm" | "saved" | { failed: string };

/**
 * "Use as draft" under a reply in a Session with an attached mail (ADR 0058): the whole reply becomes the mail's saved
 * draft, after a question when a draft is saved. `initial` is where it starts; the tests set it.
 */
export function UseAsDraft({
  hasDraft,
  onSave,
  initial = "idle",
}: {
  hasDraft: () => Promise<boolean>;
  onSave: () => Promise<void>;
  initial?: DraftUse;
}) {
  const [use, setUse] = useState<DraftUse>(initial);

  async function step(work: () => Promise<DraftUse>) {
    setUse("busy");
    try {
      setUse(await work());
    } catch (error) {
      setUse({ failed: assistFailure(error).text });
    }
  }
  const save = () =>
    step(async () => {
      await onSave();
      return "saved";
    });
  const ask = () =>
    step(async () => {
      if (await hasDraft()) return "confirm";
      await onSave();
      return "saved";
    });

  if (use === "confirm") {
    return (
      <div role="group" aria-label="Confirm replace" className="flex flex-wrap items-center gap-2 text-sm text-ink">
        <span>Replace the saved draft?</span>
        <button type="button" onClick={() => void save()} className="hud-button hud-button-warn">
          Replace
        </button>
        <button type="button" onClick={() => setUse("idle")} className="hud-button">
          Cancel
        </button>
      </div>
    );
  }
  const busy = use === "busy";
  return (
    <div className="flex flex-wrap items-center gap-3">
      <button
        type="button"
        aria-disabled={busy || undefined}
        aria-busy={busy || undefined}
        onClick={busy ? undefined : () => void ask()}
        className="hud-button aria-disabled:cursor-default aria-disabled:opacity-40"
      >
        Use as draft
      </button>
      <span role="status" className="text-sm text-muted">
        {use === "saved" ? "Saved as the draft of the mail." : ""}
      </span>
      {typeof use === "object" && (
        <p role="alert" className="m-0 text-sm text-danger">
          {use.failed}
        </p>
      )}
    </div>
  );
}
