import { useEffect, useId, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import type { Mode, ModeCatalog } from "../capture/port";
import { useAssistantName } from "./assistantName";
import { menuModes, modeInfo } from "./modes";
import { ariaKeys, isMac, keysLabel } from "./shortcuts";

/** Mod+. opens the Mode menu from the field. */
const MODE_KEY = ".";

export function Composer({
  onCapture,
  mode,
  catalog,
  onModeChange,
  autoFocus,
  onHasTextChange,
  offered,
}: {
  /** Resolves true once the text is captured, or a command in it ran; the field clears only then. */
  onCapture: (text: string, mode: Mode) => Promise<boolean>;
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
}) {
  const name = useAssistantName();
  const [text, setText] = useState("");
  const [menuOpen, setMenuOpen] = useState(false);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const switchRef = useRef<HTMLButtonElement>(null);
  const menuId = useId();
  const current = modeInfo(catalog, mode);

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
  }, [text]);

  // The menu opens with the current Mode focused, so arrow keys and Enter pick from there.
  useLayoutEffect(() => {
    if (!menuOpen) return;
    menuRef.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus();
  }, [menuOpen]);

  function setTextAndReportEmptiness(value: string) {
    setText(value);
    onHasTextChange(value.length > 0);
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
    if (!trimmed) return;
    // The utterance is on screen before the capture resolves, so the user may already be typing the next one: clear
    // the field only while it still holds what was sent.
    if ((await onCapture(trimmed, mode)) && fieldRef.current?.value.trim() === trimmed) setTextAndReportEmptiness("");
    fieldRef.current?.focus();
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    void capture();
  }

  function closeMenu() {
    setMenuOpen(false);
    fieldRef.current?.focus();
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
      closeMenu();
    }
  }

  function isModeKey(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
    return mod && !event.altKey && !event.shiftKey && event.key === MODE_KEY;
  }

  // The honesty condition on Send: PENDING appears on the utterance as soon
  // as the capture is written (App.tsx sets it before the drain that
  // follows), and is never suppressed. Send is never dimmed for an empty
  // field; capture() itself is the no-op guard.
  return (
    <form aria-label="Composer" onSubmit={onSubmit} className="composer relative z-20 flex-none px-4 pt-2">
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
        <div className="command-bar hud-frame flex items-end gap-2 py-1.5 pr-1.5 pl-1.5" data-mode={mode}>
          <button
            ref={switchRef}
            type="button"
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            aria-controls={menuId}
            aria-keyshortcuts={ariaKeys(MODE_KEY)}
            aria-label={`Mode: ${current.name}. Change mode`}
            title={`${current.name}${current.description ? `: ${current.description}` : ""} (${keysLabel(MODE_KEY)})`}
            onClick={() => setMenuOpen((open) => !open)}
            className="mode-switch flex-none self-stretch"
          >
            <span aria-hidden="true" className="mode-symbol">
              {current.symbol}
            </span>
            <span aria-hidden="true" className="mode-caret">
              ▾
            </span>
          </button>
          <div className="min-w-0 flex-1">
            <textarea
              ref={fieldRef}
              aria-label="Message"
              className="max-h-32 min-h-11 w-full resize-none bg-transparent py-2.5 text-base text-ink outline-none placeholder:text-muted"
              placeholder="Say the thing"
              rows={1}
              autoFocus={autoFocus}
              value={text}
              onChange={(event) => setTextAndReportEmptiness(event.target.value)}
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
          <button type="submit" className="hud-button hud-button-primary send-button flex-none">
            Send
          </button>
        </div>
        <p
          aria-hidden="true"
          className="composer-hint hidden justify-between gap-4 pt-1 font-mono text-[0.625rem] tracking-[0.14em] text-muted uppercase md:flex"
        >
          <span>⏎ send · ⇧⏎ newline · /erase what to forget</span>
          <span className="whitespace-nowrap">
            {keysLabel(MODE_KEY)} Mode: <span className="mode-hint-name">{current.name}</span>
          </span>
        </p>
      </div>
    </form>
  );
}

/** The field's text with [offered] in it: on a line of its own after what the user already typed. */
export function takeOffered(typed: string, offered: string): string {
  return typed.trim().length === 0 ? offered : `${typed.replace(/\s+$/, "")}\n${offered}`;
}
