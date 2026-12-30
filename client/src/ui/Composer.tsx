import { useEffect, useId, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { BackendRejected, type AttachmentInfo, type ChorePlaces, type Mode, type ModeCatalog, type PendingAttachment } from "../capture/port";
import { MAX_ATTACHMENTS, filesOf, localInfo, pendingAttachment, readableSize, refusalText } from "./attachments";
import { useAssistantName } from "./assistantName";
import { DictationButton, insertSpoken } from "./DictationButton";
import { useDismiss } from "./dismiss";
import { Icon } from "./Icon";
import { LookInto } from "./LookInto";
import { menuModes, modeInfo } from "./modes";
import { useMediaQuery } from "./motion";
import { ariaKeys, isMac, keysLabel, useDesktop } from "./shortcuts";

/** Mod+. opens the Mode menu from the field. */
const MODE_KEY = ".";

/** A file in the composer. A "local" one sends fine: the drain uploads it again before the Message. */
interface Attached {
  pending: PendingAttachment;
  info: AttachmentInfo;
  state: "uploading" | "stored" | "local" | "refused";
  refusal?: string;
}

export function Composer({
  onCapture,
  onUpload,
  mode,
  catalog,
  onModeChange,
  autoFocus,
  onHasTextChange,
  offered,
  transcribe,
  replying,
  onCancel,
  places,
  onLookInto,
}: {
  /** Resolves true once the text and files are captured, or a command in it ran; the field clears only then. */
  onCapture: (text: string, mode: Mode, attachments: PendingAttachment[]) => Promise<boolean>;
  /** Uploads a file as soon as it is added, so a refusal shows before Send (ADR 0059). */
  onUpload?: (attachment: PendingAttachment) => Promise<AttachmentInfo>;
  /** The Mode the next Message is sent in (ADR 0042). */
  mode: Mode;
  /** The Modes the user set up (ADR 0043). */
  catalog: ModeCatalog;
  onModeChange: (mode: Mode) => void;
  autoFocus: boolean;
  /** Emptiness, not content: the reactor's listening state
   * reads whether the field is blank, never what is in it. */
  onHasTextChange: (hasText: boolean) => void;
  /**
   * Text from outside the field, such as what another app shared to the Android app: it goes into the field for the
   * user to send, after what they already typed. A new key offers again.
   */
  offered?: { key: number; text: string };
  /**
   * Transcribes speech recorded here with Whisper on the laptop (ADR 0061). Absent while the laptop cannot transcribe,
   * or inside the Android app: then the composer shows no microphone.
   */
  transcribe?: (wav: Blob) => Promise<string>;
  /** While a reply is under way, or the indicator says one is, Send turns into Stop, which calls [onCancel]. */
  replying?: boolean;
  onCancel?: () => void;
  /** Where Look into this can search (ADR 0100). Absent while the Feature is off or there is no place. */
  places?: ChorePlaces;
  /** Starts it with the typed question. Resolves to why it did not start; the field clears when it did. */
  onLookInto?: (question: string, notes: boolean, accounts: string[]) => Promise<string | undefined>;
}) {
  const name = useAssistantName();
  /** On a phone the field is narrow: a one-word placeholder stays on one line. */
  const phone = useMediaQuery("(max-width: 639px)");
  const [text, setText] = useState("");
  const [menuOpen, setMenuOpen] = useState(false);
  const [attached, setAttached] = useState<Attached[]>([]);
  const [dragging, setDragging] = useState(false);
  const [notice, setNotice] = useState<string>();
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const formRef = useRef<HTMLFormElement>(null);
  const draggedInside = useRef(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const switchRef = useRef<HTMLButtonElement>(null);
  useDismiss(menuOpen, [menuRef, switchRef], () => setMenuOpen(false));
  const [lookOpen, setLookOpen] = useState(false);
  const lookRef = useRef<HTMLButtonElement>(null);
  const lookId = useId();
  const openedFrom = useRef<Element | null>(null);
  useLayoutEffect(() => {
    if (menuOpen) openedFrom.current = document.activeElement;
  }, [menuOpen]);
  const menuId = useId();
  const sendHintId = useId();
  const empty = text.trim() === "" && attached.length === 0;
  const current = modeInfo(catalog, mode);
  const desktop = useDesktop();

  /*
   * A one-row field scrolls the moment an utterance wraps, and what
   * scrolls out of sight is the line the user just spoke. The field grows
   * to its own content instead, up to the max height CSS caps it at, after
   * which it scrolls with the caret still in view.
   */
  useLayoutEffect(() => {
    const field = fieldRef.current;
    if (!field) return;
    field.style.height = "auto";
    field.style.height = `${field.scrollHeight}px`;
    // The placeholder counts in the height too: measure again when it changes with the width.
  }, [text, phone]);

  // The menu opens with the current Mode focused, so arrow keys and Enter pick from there.
  useLayoutEffect(() => {
    if (!menuOpen) return;
    menuRef.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus();
  }, [menuOpen]);

  function setTextAndReportEmptiness(value: string) {
    setText(value);
    onHasTextChange(value.length > 0 || attached.length > 0);
  }

  /** What Whisper heard goes in at the cursor, for the user to read and send. */
  function takeSpoken(spoken: string) {
    const field = fieldRef.current;
    const next = insertSpoken(field?.value ?? text, spoken, field?.selectionStart ?? text.length);
    setTextAndReportEmptiness(next.text);
    setNotice(undefined);
    requestAnimationFrame(() => {
      field?.focus();
      field?.setSelectionRange(next.cursor, next.cursor);
    });
  }

  function settle(id: string, change: (a: Attached) => Attached) {
    setAttached((current) => current.map((a) => (a.pending.attachmentId === id ? change(a) : a)));
  }

  function addFiles(files: File[]) {
    if (files.length === 0) return;
    const room = MAX_ATTACHMENTS - attached.length;
    setNotice(files.length > room ? `At most ${MAX_ATTACHMENTS} files per message` : undefined);
    const added = files.slice(0, Math.max(room, 0)).map((file) => {
      const pending = pendingAttachment(file);
      return { pending, info: localInfo(pending), state: onUpload ? "uploading" : "local" } satisfies Attached;
    });
    setAttached((current) => [...current, ...added]);
    onHasTextChange(true);
    for (const { pending } of added) {
      if (!onUpload) continue;
      onUpload(pending).then(
        (stored) => settle(pending.attachmentId, (a) => ({ ...a, state: "stored", info: { ...stored, localUrl: a.info.localUrl } })),
        (error: unknown) =>
          settle(pending.attachmentId, (a) =>
            error instanceof BackendRejected
              ? { ...a, state: "refused", refusal: refusalText(error.code, error.message) }
              : { ...a, state: "local" },
          ),
      );
    }
  }

  function remove(id: string) {
    const next = attached.filter((a) => a.pending.attachmentId !== id);
    setAttached(next);
    onHasTextChange(text.length > 0 || next.length > 0);
  }

  const offeredKey = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!offered || offeredKey.current === offered.key) return;
    offeredKey.current = offered.key;
    setTextAndReportEmptiness(takeOffered(text, offered.text));
    fieldRef.current?.focus();
    // Only a new offer runs this: the text the user types after it is theirs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [offered]);

  async function capture() {
    const trimmed = text.trim();
    if (!trimmed && attached.length === 0) return;
    const blocked = sendBlocked(attached.map((a) => a.state));
    if (blocked) {
      setNotice(blocked);
      return;
    }
    const sending = attached;
    // The utterance is on screen before the capture resolves, so the user may already be typing the next one: clear
    // the field only while it still holds what was sent.
    if (await onCapture(trimmed, mode, sending.map((a) => a.pending))) {
      if (fieldRef.current?.value.trim() === trimmed) setTextAndReportEmptiness("");
      setAttached((current) => current.filter((a) => !sending.includes(a)));
      setNotice(undefined);
    }
    fieldRef.current?.focus();
  }

  // The whole window takes a dropped file: a miss of the composer would make the browser open the file over the app.
  useEffect(() => {
    const onDrag = (event: DragEvent) => {
      if (draggedInside.current || !event.dataTransfer?.types.includes("Files")) return;
      if (event.target instanceof HTMLInputElement && event.target.type === "file") return;
      event.preventDefault();
      // Under an open view the composer is hidden, and a file added to it would go unseen.
      const shown = (formRef.current?.getClientRects().length ?? 0) > 0;
      setDragging(shown && event.type === "dragover");
      if (shown && event.type === "drop") addFiles(filesOf(event.dataTransfer));
      else if (!shown) event.dataTransfer.dropEffect = "none";
    };
    // Chromium names an image of the page dragged within it "Files" too.
    const onDragStart = () => void (draggedInside.current = true);
    const onDragEnd = () => void (draggedInside.current = false);
    const onDragLeave = (event: DragEvent) => {
      if (!event.relatedTarget) setDragging(false);
    };
    window.addEventListener("dragover", onDrag);
    window.addEventListener("drop", onDrag);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("dragstart", onDragStart);
    window.addEventListener("dragend", onDragEnd);
    return () => {
      window.removeEventListener("dragover", onDrag);
      window.removeEventListener("drop", onDrag);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("dragstart", onDragStart);
      window.removeEventListener("dragend", onDragEnd);
    };
  });

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    void capture();
  }

  function closeMenu(back = false) {
    setMenuOpen(false);
    // Escape goes back where the menu was opened from (the field after ⌘., else the switch); a choice goes to the field.
    (back && openedFrom.current !== fieldRef.current ? switchRef : fieldRef).current?.focus();
  }

  function choose(choice: Mode) {
    onModeChange(choice);
    closeMenu();
  }

  function onMenuKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const options = [...(menuRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]') ?? [])];
    const at = options.indexOf(document.activeElement as HTMLButtonElement);
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step !== 0) {
      event.preventDefault();
      options[(at + step + options.length) % options.length]?.focus();
    } else if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      options[event.key === "Home" ? 0 : options.length - 1]?.focus();
    } else if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      closeMenu(true);
    }
  }

  function isModeKey(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
    return mod && !event.altKey && !event.shiftKey && event.key === MODE_KEY;
  }

  // The honesty condition on Send: PENDING appears on the utterance as soon
  // as the capture is written (App.tsx sets it before the drain that
  // follows), and is never suppressed. Send waits only for something to send;
  // files still uploading or refused are explained in the notice by capture().
  return (
    <form
      aria-label="Composer"
      onSubmit={onSubmit}
      ref={formRef}
      data-dragging={dragging || undefined}
      className="composer relative z-20 flex-none px-4 pt-2"
    >
      {/* The menu sits outside the command bar: the bar's cut corners clip whatever overflows it. */}
      <div
        className="relative mx-auto max-w-[76ch]"
        onBlur={(event) => {
          const to = event.relatedTarget as Node | null;
          if (menuOpen && !menuRef.current?.contains(to) && !switchRef.current?.contains(to)) setMenuOpen(false);
        }}
      >
        {menuOpen && (
          <div
            ref={menuRef}
            id={menuId}
            role="menu"
            aria-label="Mode"
            onKeyDown={onMenuKeyDown}
            // WebKit (Safari, the desktop app) does not focus a button on click: pressing an option would blur the
            // focused one with no relatedTarget, and the blur below would close the menu before the click lands.
            onMouseDown={(event) => event.preventDefault()}
            className="mode-menu hud-popover bottom-full left-0 mb-2 w-[25rem] max-w-full"
          >
            <p aria-hidden="true" className="hud-label m-0 px-3 pt-2 pb-1">
              How {name} answers
            </p>
            {menuModes(catalog).map((choice) => (
              <button
                key={choice.id}
                type="button"
                role="menuitemradio"
                aria-checked={choice.id === mode}
                onClick={() => choose(choice.id)}
                className="hud-option mode-option"
              >
                <span aria-hidden="true" className="mode-option-symbol">
                  {choice.symbol}
                </span>
                <span className="flex min-w-0 flex-1 flex-col">
                  <span>{choice.name}</span>
                  <span className="mode-option-blurb">{choice.description}</span>
                </span>
                <kbd className="palette-keys">/{choice.command}</kbd>
              </button>
            ))}
          </div>
        )}
        {lookOpen && places && onLookInto && (
          <LookInto
            id={lookId}
            button={lookRef}
            question={text}
            places={places}
            onStart={async (question, notes, accounts) => {
              const refused = await onLookInto(question, notes, accounts);
              if (refused === undefined && fieldRef.current?.value.trim() === question) setTextAndReportEmptiness("");
              return refused;
            }}
            onClose={() => setLookOpen(false)}
          />
        )}
        {(attached.length > 0 || notice) && (
          <div className="composer-attachments mb-2 flex flex-col gap-1">
            {attached.length > 0 && (
              <ul aria-label="Files to send" className="m-0 flex list-none flex-wrap gap-2 p-0">
                {attached.map(({ pending, info, state, refusal }) => (
                  <li key={pending.attachmentId} className="attachment-chip hud-chip" data-state={state} data-kind={info.kind}>
                    {info.kind === "IMAGE" && info.localUrl ? (
                      <img src={info.localUrl} alt="" className="attachment-thumb" />
                    ) : (
                      <span aria-hidden="true" className="attachment-thumb attachment-thumb-icon">
                        {info.kind === "VIDEO" ? "▶" : info.kind === "DOCUMENT" ? "▤" : "▢"}
                      </span>
                    )}
                    <span className="attachment-chip-text">
                      <span className="attachment-chip-name">{pending.name}</span>
                      <span className="attachment-chip-meta">
                        {state === "refused" ? refusal : state === "uploading" ? "Uploading…" : readableSize(pending.size)}
                      </span>
                    </span>
                    <button
                      type="button"
                      className="attachment-remove"
                      aria-label={`Remove ${pending.name}`}
                      onClick={() => remove(pending.attachmentId)}
                    >
                      ×
                    </button>
                  </li>
                ))}
              </ul>
            )}
            {notice && (
              <p role="status" className="m-0 text-sm text-muted">
                {notice}
              </p>
            )}
          </div>
        )}
        <div className="command-bar hud-frame flex items-end gap-0 py-1.5 pr-1.5 pl-1.5 sm:gap-2" data-mode={mode}>
          <button
            ref={switchRef}
            type="button"
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            aria-controls={menuId}
            aria-keyshortcuts={ariaKeys(MODE_KEY)}
            aria-label={`Mode: ${current.name}. Change mode`}
            title={`${current.name}${current.description ? `: ${current.description}` : ""}${desktop ? ` (${keysLabel(MODE_KEY)})` : ""}`}
            // As on the menu: in WebKit, pressing the switch would close the open menu on blur and the click reopen it.
            onMouseDown={(event) => menuOpen && event.preventDefault()}
            onClick={() => (menuOpen ? closeMenu() : setMenuOpen(true))}
            className="hud-button hud-button-quiet mode-switch flex-none self-stretch max-sm:gap-1 max-sm:px-1.5"
          >
            {current.name}
            <span aria-hidden="true">▾</span>
          </button>
          <input
            ref={fileRef}
            type="file"
            multiple
            hidden
            aria-hidden="true"
            tabIndex={-1}
            onChange={(event) => {
              addFiles(Array.from(event.target.files ?? []));
              event.target.value = "";
            }}
          />
          <button
            type="button"
            aria-label="Attach files"
            title="Attach images, videos or files (or drop or paste them)"
            onClick={() => fileRef.current?.click()}
            className="attach-button flex-none self-stretch max-sm:min-w-9 max-sm:px-1"
          >
            <svg aria-hidden="true" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 11.5 12.5 20a5.5 5.5 0 0 1-7.8-7.8l8.9-8.9a3.7 3.7 0 0 1 5.2 5.2l-8.9 8.9a1.8 1.8 0 0 1-2.6-2.6l8.2-8.2" />
            </svg>
          </button>
          {transcribe && <DictationButton transcribe={transcribe} onText={takeSpoken} onProblem={setNotice} />}
          <div className="min-w-0 flex-1">
            <textarea
              ref={fieldRef}
              aria-label="Message"
              className="block max-h-32 min-h-11 w-full min-w-0 resize-none bg-transparent py-2.5 max-sm:px-1 text-base text-ink outline-none placeholder:text-muted"
              placeholder={phone ? "Message" : `Message ${name}`}
              rows={1}
              autoFocus={autoFocus}
              value={text}
              onChange={(event) => setTextAndReportEmptiness(event.target.value)}
              onPaste={(event) => {
                const files = filesOf(event.clipboardData);
                if (files.length === 0) return;
                event.preventDefault();
                addFiles(files);
              }}
              onKeyDown={(event) => {
                if (isModeKey(event)) {
                  event.preventDefault();
                  setMenuOpen(true);
                } else if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  void capture();
                }
              }}
            />
          </div>
          {places && (
            <button
              ref={lookRef}
              type="button"
              aria-label="Look into this"
              aria-haspopup="dialog"
              aria-expanded={lookOpen}
              aria-controls={lookId}
              title="Look into this: search your notes and mail for the answer"
              onClick={() => setLookOpen(!lookOpen)}
              className="attach-button flex-none self-stretch max-sm:min-w-9 max-sm:px-1"
            >
              <Icon name="search" className="h-4.5 w-4.5" />
            </button>
          )}
          {replying && onCancel ? (
            <button
              type="button"
              aria-label="Stop the reply"
              title="Stop the reply"
              onClick={() => {
                onCancel();
                fieldRef.current?.focus();
              }}
              className="stop-button flex-none self-center"
            >
              <svg aria-hidden="true" viewBox="0 0 32 32" width="32" height="32">
                <circle cx="16" cy="16" r="16" fill="currentColor" />
                <rect x="11" y="11" width="10" height="10" rx="1.5" className="stop-square" />
              </svg>
            </button>
          ) : (
            <>
              <button
                type="submit"
                disabled={empty}
                aria-describedby={empty ? sendHintId : undefined}
                aria-label="Send"
                className="hud-button hud-button-primary send-button flex-none"
              >
                <span className="max-sm:hidden">Send</span>
                <Icon name="send" className="h-5 w-5 sm:hidden" />
              </button>
              <span id={sendHintId} hidden>
                Type a message or attach a file to send.
              </span>
            </>
          )}
        </div>
        <p
          aria-hidden="true"
          className="composer-hint hidden justify-between gap-4 pt-1 text-xs text-muted md:flex"
        >
          <span>⏎ to send · ⇧⏎ for a new line · drop or paste files</span>
          {desktop && <span className="whitespace-nowrap">{keysLabel(MODE_KEY)} to change the Mode</span>}
        </p>
      </div>
    </form>
  );
}

/** The field's text with [offered] in it: on a line of its own after what the user already typed. */
export function takeOffered(typed: string, offered: string): string {
  return typed.trim().length === 0 ? offered : `${typed.replace(/\s+$/, "")}\n${offered}`;
}

/**
 * Why Send waits, if it does. A file still uploading may yet be refused, and a refused one would hold its Message in
 * the buffer for good; one that could not reach the backend ("local") goes up with the drain.
 */
export function sendBlocked(states: Attached["state"][]): string | undefined {
  if (states.includes("refused")) return "Remove the files that were refused before sending";
  if (states.includes("uploading")) return "Wait for the files to finish uploading";
  return undefined;
}
