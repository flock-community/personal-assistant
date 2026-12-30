import { useEffect, useRef, useState } from "react";
import type { Link } from "../capture/port";
import { assistFailure } from "./mail";
import { linkHref, mailHref } from "./route";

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
      setFailure(assistFailure(error, mailId).text);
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
        <div className="flex flex-wrap items-center gap-3">
          <a href={mailHref(mailId)} className="hud-link chat-link text-sm">
            Open the mail
          </a>
          <button type="button" onClick={() => setConfirming(true)} className="hud-button">
            Remove mail from this chat
          </button>
        </div>
      )}
      {failure && (
        <p role="alert" className="m-0 text-sm text-danger">
          {failure}
        </p>
      )}
    </div>
  );
}

const SHOWN_LINKS = 5;

/**
 * Under a reply: the Tasks and mails its calls touched or listed (ADR 0071), each a link to its place in the Tasks or
 * Mail tab. The title is the one at the time of the reply; the tab says so when the Task or mail is gone. A listing
 * can link dozens of Tasks, so the first 5 show until the user asks for all. `all` is where that starts; the tests set it.
 */
export function ReplyLinks({ links, all: initial = false }: { links: Link[]; all?: boolean }) {
  const [all, setAll] = useState(initial);
  const list = useRef<HTMLUListElement>(null);
  const expanded = useRef(false);
  // The button is gone after its click: focus goes to the first link it added.
  useEffect(() => {
    if (expanded.current) list.current?.querySelectorAll("a")[SHOWN_LINKS]?.focus();
    expanded.current = false;
  }, [all]);
  if (links.length === 0) return null;
  const shown = all ? links : links.slice(0, SHOWN_LINKS);
  return (
    <ul ref={list} aria-label="Links" className="m-0 flex list-none flex-wrap items-center gap-x-4 gap-y-1 p-0 text-sm">
      {shown.map((link) => (
        <li key={`${link.kind}-${link.id}`}>
          <a href={linkHref(link)} className="hud-link chat-link">
            <span className="text-muted">{link.kind === "MAIL" ? "Mail: " : "Task: "}</span>
            {link.title.trim() || "(no subject)"}
          </a>
        </li>
      ))}
      {shown.length < links.length && (
        <li>
          <button
            type="button"
            onClick={() => {
              expanded.current = true;
              setAll(true);
            }}
            className="hud-button chat-link-more"
          >
            Show all {links.length}
          </button>
        </li>
      )}
    </ul>
  );
}

/** Where "Use as draft" is: the question whether to replace the saved draft, a call, done, or failed. */
export type DraftUse = "idle" | "busy" | "confirm" | "saved" | { failed: string };

/**
 * "Use as draft" under a reply in a Session with an attached mail (ADR 0058): the whole reply becomes the mail's saved
 * draft, after a question when a draft is saved. `initial` is where it starts; the tests set it.
 */
export function UseAsDraft({
  mailId,
  hasDraft,
  onSave,
  initial = "idle",
}: {
  mailId?: string;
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
      setUse({ failed: assistFailure(error, mailId).text });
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
