import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { HarnessValues, MailLabel, MailLabelListing, MailListing, MailMessage, MailSummary } from "../capture/port";
import { MailAssistPane, type MailAssistActions } from "./MailAssist";
import { fullDate, folders, initials, listDate, paragraphs, parseSender, stepSelection, unchanged } from "./mail";

export interface MailViewProps {
  onLabels: () => Promise<MailLabelListing>;
  onList: (query: string, after?: string) => Promise<MailListing>;
  onGet: (id: string) => Promise<MailMessage | undefined>;
  assist: MailAssistActions;
}

const INBOX = "in:inbox";

interface Shown {
  messages: MailSummary[];
  next?: string;
  capped: boolean;
}

// In memory only, keyed by the backend call, so the tab opens on the last list and refreshes it; a reload forgets it.
const shownLists = new WeakMap<MailViewProps["onList"], Map<string, Shown>>();
const shownLabels = new WeakMap<MailViewProps["onLabels"], MailLabel[]>();

function listsOf(onList: MailViewProps["onList"]): Map<string, Shown> {
  let lists = shownLists.get(onList);
  if (!lists) shownLists.set(onList, (lists = new Map()));
  return lists;
}

function typing(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

/**
 * The Mail tab (ADR 0034): the user's own mailbox, read for the user. Folders, the list of a search and one mail in
 * a reading pane. The mailbox is read-only; the reading pane asks the local model about the open mail (ADR 0038).
 */
export function MailView({ onLabels, onList, onGet, assist }: MailViewProps) {
  const [labels, setLabels] = useState<MailLabel[]>(() => shownLabels.get(onLabels) ?? []);
  const [configured, setConfigured] = useState<boolean | undefined>(undefined);
  const [query, setQuery] = useState(INBOX);
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<MailSummary[]>([]);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [capped, setCapped] = useState(false);
  const [more, setMore] = useState(false);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [selected, setSelected] = useState(-1);
  const [open, setOpen] = useState<MailMessage | undefined>(undefined);
  const [openFailed, setOpenFailed] = useState(false);
  const [reading, setReading] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const requests = useRef(0);
  const shownRef = useRef<MailSummary[]>([]);
  const selectedRef = useRef(-1);
  const reads = useRef(0);
  const now = useMemo(() => new Date(), [messages]);
  const folderList = useMemo(() => folders(labels), [labels]);
  shownRef.current = messages;
  selectedRef.current = selected;
  const settings = useMemo(() => assist.onSettings().catch((): HarnessValues => ({})), [assist]);

  useEffect(() => {
    let live = true;
    onLabels().then(
      (listing) => {
        if (!live) return;
        shownLabels.set(onLabels, listing.labels);
        setLabels(listing.labels);
        if (!listing.configured) setConfigured(false);
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [onLabels]);

  useEffect(() => {
    const request = ++requests.current;
    const lists = listsOf(onList);
    const cached = lists.get(query);
    setFailed(false);
    setMore(false);
    setSelected(-1);
    setOpen(undefined);
    setReading(false);
    if (cached) {
      setMessages(cached.messages);
      setNext(cached.next);
      setCapped(cached.capped);
      setLoading(false);
    } else {
      setLoading(true);
    }
    onList(query).then(
      (listing) => {
        if (request !== requests.current) return;
        setConfigured(listing.configured);
        setLoading(false);
        const shown = shownRef.current;
        if (cached && unchanged(shown, listing)) return;
        // shortcut: a changed first page replaces the pages loaded so far; merge them if users miss them.
        requests.current++;
        lists.set(query, { messages: listing.messages, next: listing.next, capped: listing.capped });
        setMessages(listing.messages);
        setNext(listing.next);
        setCapped(listing.capped);
        setMore(false);
        const openId = shown[selectedRef.current]?.id;
        setSelected(openId === undefined ? -1 : listing.messages.findIndex((hit) => hit.id === openId));
      },
      () => {
        if (request !== requests.current || cached) return;
        setMessages([]);
        setNext(undefined);
        setCapped(false);
        setFailed(true);
        setMore(false);
        setLoading(false);
      },
    );
  }, [query, onList]);

  function loadMore() {
    if (next === undefined || more) return;
    const request = requests.current;
    setMore(true);
    onList(query, next).then(
      (listing) => {
        if (request !== requests.current) return;
        setMessages((current) => {
          const messages = [...current, ...listing.messages];
          listsOf(onList).set(query, { messages, next: listing.next, capped: listing.capped });
          return messages;
        });
        setNext(listing.next);
        setCapped(listing.capped);
        setMore(false);
      },
      () => {
        if (request !== requests.current) return;
        setFailed(true);
        setMore(false);
      },
    );
  }

  const read = useCallback(
    (id: string) => {
      const request = ++reads.current;
      setOpenFailed(false);
      onGet(id).then(
        (found) => {
          if (request !== reads.current) return;
          setOpen(found);
          setOpenFailed(found === undefined);
        },
        () => {
          if (request !== reads.current) return;
          setOpen(undefined);
          setOpenFailed(true);
        },
      );
    },
    [onGet],
  );

  const select = useCallback(
    (index: number, show: boolean) => {
      const hit = messages[index];
      if (!hit) return;
      setSelected(index);
      if (show) setReading(true);
      if (open?.id !== hit.id) read(hit.id);
      listRef.current?.children[index]?.scrollIntoView({ block: "nearest" });
    },
    [messages, open, read],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (typing(event.target)) {
        if (event.key === "Escape") (event.target as HTMLElement).blur();
        return;
      }
      if (event.key === "/") {
        event.preventDefault();
        searchRef.current?.focus();
      } else if (event.key === "j" || event.key === "ArrowDown") {
        event.preventDefault();
        select(stepSelection(selected, messages.length, 1), false);
      } else if (event.key === "k" || event.key === "ArrowUp") {
        event.preventDefault();
        select(stepSelection(selected, messages.length, -1), false);
      } else if (event.key === "Enter" && selected >= 0) {
        setReading(true);
      } else if (event.key === "Escape" && reading) {
        event.preventDefault();
        setReading(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [select, selected, messages.length, reading]);

  function search(event: React.FormEvent) {
    event.preventDefault();
    setQuery(draft.trim() === "" ? INBOX : draft.trim());
  }

  function choose(folderQuery: string) {
    setDraft("");
    setQuery(folderQuery);
  }

  if (configured === false) {
    return (
      <article aria-label="Mail" className="page hud-frame">
        <p aria-hidden="true" className="hud-label page-kicker">
          Mail <span className="text-accent">//</span> off
        </p>
        <h2 className="page-heading">Gmail is not connected</h2>
        <p className="m-0 text-muted">
          The Mail tab reads your mailbox through the Gmail Connector. Turn it on with <code>connectors.gmail.enabled</code>{" "}
          in <code>config.toml</code> and run <code>make gmail-consent</code> to grant access, then restart the backend.
        </p>
      </article>
    );
  }

  const folderButtons = (vertical: boolean) =>
    folderList.map((folder) => (
      <button
        key={folder.query}
        type="button"
        aria-pressed={query === folder.query}
        onClick={() => choose(folder.query)}
        className={vertical ? "mail-folder" : "mail-chip"}
      >
        {folder.name}
      </button>
    ));

  return (
    <section aria-label="Mail" className="mail @container flex min-h-0 flex-1 flex-col">
      <div className="flex flex-none flex-col gap-2 border-b border-line-soft px-4 py-3">
        <form role="search" onSubmit={search} className="flex items-center gap-2">
          <span aria-hidden="true" className="hud-label flex-none">
            Mail <span className="text-accent">//</span>
          </span>
          <input
            ref={searchRef}
            type="search"
            aria-label="Search mail"
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            placeholder="Search, e.g. from:anna"
            className="hud-input min-w-0 flex-1 text-sm"
            enterKeyHint="search"
          />
          <button type="submit" className="hud-button flex-none">
            Search
          </button>
        </form>
        <div className="mail-chips flex gap-2 overflow-x-auto @5xl:hidden" role="group" aria-label="Folders">
          {folderButtons(false)}
        </div>
        <p aria-hidden="true" className="m-0 hidden font-mono text-[0.625rem] tracking-[0.14em] text-muted uppercase @3xl:block">
          / search · j k move · ⏎ open · esc back
        </p>
      </div>
      <div className="flex min-h-0 flex-1">
        <nav aria-label="Folders" className="hidden w-44 flex-none flex-col gap-0.5 overflow-y-auto border-r border-line-soft p-2 @5xl:flex">
          {folderButtons(true)}
        </nav>
        <div
          className={`min-h-0 w-full flex-none flex-col border-line-soft @3xl:flex @3xl:w-[22rem] @3xl:border-r ${reading ? "hidden" : "flex"}`}
        >
          {loading && <p role="status" className="m-0 p-4 text-sm text-muted">Loading…</p>}
          {failed && (
            <p role="alert" className="m-0 p-4 text-sm text-danger">
              Gmail did not answer. Check the Connector and try again.
            </p>
          )}
          {!loading && !failed && messages.length === 0 && <p className="m-0 p-4 text-sm text-muted">Nothing found.</p>}
          <ul ref={listRef} aria-label="Messages" className="m-0 min-h-0 flex-1 list-none overflow-y-auto p-0">
            {messages.map((message, index) => {
              const sender = parseSender(message.from);
              return (
                <li key={message.id}>
                  <button
                    type="button"
                    aria-current={index === selected ? "true" : undefined}
                    onClick={() => select(index, true)}
                    className="mail-row"
                  >
                    <span aria-hidden="true" className="mail-avatar">
                      {initials(sender.name)}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="flex items-baseline gap-2">
                        <span className="min-w-0 flex-1 truncate text-sm font-semibold text-ink">{sender.name}</span>
                        <span className="flex-none font-mono text-[0.6875rem] text-muted">{listDate(message.date, now)}</span>
                      </span>
                      <span className="block truncate text-sm text-ink">{message.subject || "(no subject)"}</span>
                      <span className="block truncate text-xs text-muted">{message.snippet}</span>
                    </span>
                  </button>
                </li>
              );
            })}
            {next !== undefined && (
              <li className="p-3">
                <button type="button" disabled={more} onClick={loadMore} className="hud-button w-full">
                  {more ? "Loading…" : "Load more"}
                </button>
              </li>
            )}
            {capped && (
              <li className="m-0 p-3 text-center font-mono text-[0.6875rem] tracking-[0.1em] text-muted uppercase">
                Showing the 200 most recent mails. Narrow the search to reach older ones.
              </li>
            )}
          </ul>
        </div>
        <article
          aria-label="Message"
          className={`min-h-0 min-w-0 flex-1 flex-col overflow-y-auto @3xl:flex ${reading ? "flex" : "hidden"}`}
        >
          <ReadingPane message={open} failed={openFailed} onBack={() => setReading(false)} assist={assist} settings={settings} />
        </article>
      </div>
    </section>
  );
}

function ReadingPane({
  message,
  failed,
  onBack,
  assist,
  settings,
}: {
  message?: MailMessage;
  failed: boolean;
  onBack: () => void;
  assist: MailAssistActions;
  settings: Promise<HarnessValues>;
}) {
  if (failed) {
    return (
      <p role="alert" className="m-0 p-4 text-sm text-danger">
        That mail could not be read.
      </p>
    );
  }
  if (!message) {
    return <p className="m-0 p-6 text-sm text-muted">Select a mail to read it.</p>;
  }
  const sender = parseSender(message.from);
  return (
    <div className="flex flex-col gap-4 p-4 @3xl:p-6">
      <button type="button" onClick={onBack} className="hud-button back-button self-start @3xl:hidden">
        Back
      </button>
      <header className="flex flex-col gap-3 border-b border-line-soft pb-4">
        <h2 className="m-0 text-xl leading-snug font-semibold break-words text-ink">{message.subject || "(no subject)"}</h2>
        <div className="flex items-center gap-3">
          <span aria-hidden="true" className="mail-avatar">
            {initials(sender.name)}
          </span>
          <div className="min-w-0 flex-1">
            <p className="m-0 truncate text-sm font-semibold text-ink">{sender.name}</p>
            <p className="m-0 truncate font-mono text-xs text-muted">{sender.address}</p>
          </div>
          <time className="flex-none font-mono text-xs text-muted">{fullDate(message.date)}</time>
        </div>
        <p className="m-0 truncate text-xs text-muted">
          To <span className="text-ink">{message.to || "(unknown)"}</span>
        </p>
      </header>
      <MailAssistPane key={message.id} mailId={message.id} actions={assist} settings={settings}>
        <div className="mail-body flex flex-col gap-3 text-sm leading-relaxed break-words text-ink">
          {paragraphs(message.body).map((paragraph, index) => (
            <p key={index} className="m-0 whitespace-pre-wrap">
              {paragraph}
            </p>
          ))}
        </div>
        {message.truncated && <p className="m-0 text-xs text-warn">The mail is longer than this; the rest is cut off.</p>}
      </MailAssistPane>
    </div>
  );
}
