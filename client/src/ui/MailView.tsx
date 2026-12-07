import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ApprovalChoice, HarnessValues, MailActOutcome, MailLabel, MailLabelListing, MailListing, MailMessage, MailRunRow, MailSummary } from "../capture/port";
import { BusyButton, MailAssistPane, type MailAssistActions } from "./MailAssist";
import { MailActsPanel, useMailActs, type MailAct } from "./MailActs";
import { RelatedPagesPanel, type RelatedPagesActions } from "./RelatedPages";
import { MailRun, type MailRunActions } from "./MailRun";
import { nextOpenRow } from "./runView";
import { DRAFT_REPLIES, INBOX_RUN, fullDate, folders, initials, listDate, paragraphs, parseSender, stepSelection, summaryOf, unchanged, withMail, withoutMail } from "./mail";

export interface MailViewProps {
  onLabels: () => Promise<MailLabelListing>;
  onList: (query: string, after?: string) => Promise<MailListing>;
  /** The mails with a saved draft, the list of the Draft replies folder. */
  onDrafts: (after?: string) => Promise<MailListing>;
  onGet: (id: string) => Promise<MailMessage | undefined>;
  assist: MailAssistActions;
  /** A button act on a mail (ADR 0066): Archive, Undo and Move to inbox. */
  onAct: (id: string, act: MailAct, choice?: ApprovalChoice) => Promise<MailActOutcome>;
  /** The Run view of the Inbox run folder (ADR 0074). */
  run: MailRunActions;
  /** The mail of the address (#/mail/<id>): read into the reading pane. */
  openId?: string;
  /** The mail the user opened here, for the address; undefined when it is closed or the folder changes. */
  onOpenId?: (id: string | undefined) => void;
  /** The search of the address (#/mail?q=...), from the People page or a Thread page: run and shown in the field. */
  openQuery?: string;
  /** The Notebook pages of the open mail (ADR 0072). */
  related?: RelatedPagesActions;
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
export function MailView({ onLabels, onList, onDrafts, onGet, assist, onAct, run, openId, onOpenId, openQuery, related }: MailViewProps) {
  const [labels, setLabels] = useState<MailLabel[]>(() => shownLabels.get(onLabels) ?? []);
  const [configured, setConfigured] = useState<boolean | undefined>(undefined);
  const [query, setQuery] = useState(openQuery ?? INBOX);
  const [draft, setDraft] = useState(openQuery ?? "");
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
  /** Changes when a mail was archived or undone in the reading pane, so the Run view reads its report again. */
  const [runVersion, setRunVersion] = useState(0);
  /** The rows of the Run view as last reported, for Next and Keep in the reading pane. */
  const [runRows, setRunRows] = useState<MailRunRow[]>([]);
  const [keepFailed, setKeepFailed] = useState(false);
  /** The last act in the reading pane on a mail of the Run view, for its Undo toast; cleared when the view is left. */
  const [paneActed, setPaneActed] = useState<{ id: string; act: MailAct; n: number } | undefined>(undefined);
  useEffect(() => {
    if (query !== INBOX_RUN.query) setPaneActed(undefined);
  }, [query]);
  /** Said in the status line under the list, e.g. after a discard that closed the pane. */
  const [notice, setNotice] = useState("");
  /** The index of the row to focus once the list is on screen again; past the end, the last row or the empty state. */
  const [focusRow, setFocusRow] = useState<number | undefined>(undefined);
  const emptyRef = useRef<HTMLParagraphElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const requests = useRef(0);
  const shownRef = useRef<MailSummary[]>([]);
  const selectedRef = useRef(-1);
  const reads = useRef(0);
  /** The mail last asked for, so the address of a mail opened here does not read it again. */
  const readId = useRef<string | undefined>(undefined);
  /** True from a mail's address until it is read: focus then goes to its subject, or to why it could not be read. */
  const fromAddress = useRef(false);
  const paneRef = useRef<HTMLElement>(null);
  /** Where each mail archived here stood in the inbox, so Undo puts it back there and Next mail opens the one after. */
  const archived = useRef(new Map<string, { mail: MailSummary; at: number }>());
  const now = useMemo(() => new Date(), [messages]);
  const folderList = useMemo(() => folders(labels), [labels]);
  const queryRef = useRef(query);
  shownRef.current = messages;
  selectedRef.current = selected;
  queryRef.current = query;
  const settings = useMemo(() => assist.onSettings().catch((): HarnessValues => ({})), [assist]);
  const listOf = useCallback(
    (wanted: string, after?: string): Promise<MailListing> =>
      wanted === INBOX_RUN.query
        ? Promise.resolve({ configured: true, messages: [], capped: false }) // the Run view reads its own report
        : wanted === DRAFT_REPLIES.query
          ? onDrafts(after)
          : onList(wanted, after),
    [onList, onDrafts],
  );

  /** The draft is gone: out of the shown Draft replies, which the folder reads again when it opens. */
  const discarded = useCallback(
    (id: string) => {
      listsOf(onList).delete(DRAFT_REPLIES.query);
      if (queryRef.current !== DRAFT_REPLIES.query) return;
      // shortcut: the next page is read from an offset, so after a discard Load more skips one draft; reopen to see it.
      const shown = shownRef.current;
      const openRow = shown[selectedRef.current]?.id;
      const left = withoutMail(shown, id).messages;
      setMessages(left);
      setSelected(left.findIndex((hit) => hit.id === openRow));
    },
    [onList],
  );
  const assistHere = useMemo<MailAssistActions>(
    () => ({
      ...assist,
      onSave: (id, body) =>
        assist.onSave(id, body).then((draft) => {
          listsOf(onList).delete(DRAFT_REPLIES.query);
          // In Draft replies the saved draft is the row's snippet, and the newest save is listed first.
          const shown = shownRef.current;
          const { messages: others, at } = withoutMail(shown, id);
          if (queryRef.current === DRAFT_REPLIES.query && at >= 0) {
            const openRow = shown[selectedRef.current]?.id;
            const moved = [{ ...shown[at]!, snippet: body.replace(/\s+/g, " ").trim() }, ...others];
            setMessages(moved);
            setSelected(moved.findIndex((hit) => hit.id === openRow));
          }
          return draft;
        }),
      onDiscard: (id) => assist.onDiscard(id).then(() => discarded(id)),
    }),
    [assist, onList, discarded],
  );

  // The search of the address replaces the list; the address stays, so a reload runs it again. The search field takes
  // the focus: the link that opened it left with its view.
  useEffect(() => {
    if (openQuery === undefined) return;
    setDraft(openQuery);
    setQuery(openQuery);
    setReading(false);
    searchRef.current?.focus();
  }, [openQuery]);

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
    setOpenFailed(false);
    readId.current = undefined;
    reads.current++;
    setReading(false);
    setNotice("");
    if (cached) {
      setMessages(cached.messages);
      setNext(cached.next);
      setCapped(cached.capped);
      setLoading(false);
    } else {
      setLoading(true);
    }
    listOf(query).then(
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
  }, [query, onList, listOf]);

  useEffect(() => {
    if (focusRow === undefined) return;
    setFocusRow(undefined);
    const rows = listRef.current?.querySelectorAll<HTMLElement>(".mail-row") ?? [];
    const at = Math.min(focusRow, rows.length - 1);
    setSelected(at); // so j and k go on from the focused row
    (rows[at] ?? emptyRef.current)?.focus();
  }, [focusRow]);

  function loadMore() {
    if (next === undefined || more) return;
    const request = requests.current;
    setMore(true);
    listOf(query, next).then(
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
      readId.current = id;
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

  // A mail opened from its address (#/mail/<id>) need not be in the list on screen.
  useEffect(() => {
    if (openId === undefined || openId === readId.current) return;
    fromAddress.current = true;
    setReading(true);
    read(openId);
  }, [openId, read]);

  useEffect(() => {
    if (!fromAddress.current || (!open && !openFailed)) return;
    fromAddress.current = false;
    paneRef.current?.querySelector<HTMLElement>("h2, [role=alert]")?.focus();
  }, [open, openFailed]);

  /** Clears the address and empties the pane, so the two agree on a wide screen, where the pane stays in view. */
  function close() {
    setReading(false);
    setOpen(undefined);
    setOpenFailed(false);
    readId.current = undefined;
    reads.current++; // a read still under way must not put the mail back
    onOpenId?.(undefined);
  }

  const select = useCallback(
    (index: number, show: boolean) => {
      const hit = messages[index];
      if (!hit) return;
      setSelected(index);
      if (show) setReading(true);
      if (open?.id !== hit.id) read(hit.id);
      onOpenId?.(hit.id);
      listRef.current?.children[index]?.scrollIntoView({ block: "nearest" });
    },
    [messages, open, read, onOpenId],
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
        select(selected, true);
      } else if (event.key === "Escape" && reading) {
        event.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [select, selected, messages.length, reading]);

  /** The mail leaves the shown and the cached inbox on archive, and comes back to both. Other lists keep it: it is in All Mail. */
  function acted(act: MailAct, message: MailMessage) {
    setRunVersion((version) => version + 1);
    if (query === INBOX_RUN.query) setPaneActed((last) => ({ id: message.id, act, n: (last?.n ?? 0) + 1 }));
    if (act === "archive" && query === INBOX_RUN.query) {
      const following = nextOpenRow(runRows, message.id);
      if (following) openRun(following);
    }
    const lists = listsOf(onList);
    const cached = lists.get(INBOX);
    const shownInbox = query === INBOX ? messages : undefined;
    if (act === "archive") {
      const at = withoutMail(shownInbox ?? cached?.messages ?? [], message.id).at;
      archived.current.set(message.id, { mail: summaryOf(message), at });
      if (cached) lists.set(INBOX, { ...cached, messages: withoutMail(cached.messages, message.id).messages });
      if (shownInbox) {
        setMessages(withoutMail(shownInbox, message.id).messages);
        setSelected(-1);
      }
    } else {
      const known = archived.current.get(message.id);
      archived.current.delete(message.id);
      const back = (list: MailSummary[]) => withMail(list, known?.mail ?? summaryOf(message), known?.at ?? -1);
      if (cached) lists.set(INBOX, { ...cached, messages: back(cached.messages) });
      if (shownInbox) {
        const restored = back(shownInbox);
        setMessages(restored);
        setSelected(restored.findIndex((hit) => hit.id === message.id));
      }
    }
  }

  function openRun(id: string) {
    setReading(true);
    read(id);
    onOpenId?.(id);
  }

  /** Keep on the open run row marks it kept and opens the next open mail. */
  function keepRunRow(id: string) {
    const following = nextOpenRow(runRows, id);
    setKeepFailed(false);
    run.onClose(id, "KEPT").then(
      () => {
        setRunVersion((version) => version + 1);
        if (following) openRun(following);
      },
      () => setKeepFailed(true),
    );
  }

  /** The index of the mail after this one in the shown list, by its old place when it left the list; -1 for none. */
  function nextIndex(id: string): number {
    const index = messages.findIndex((hit) => hit.id === id);
    const next = index >= 0 ? index + 1 : (archived.current.get(id)?.at ?? -1);
    return next >= 0 && next < messages.length ? next : -1;
  }

  /** Discards the draft of a mail that could not be read and closes it; the focus goes to the row now in its place. */
  function discardUnread(id: string) {
    return () => {
      const at = Math.max(0, withoutMail(shownRef.current, id).at);
      setNotice(""); // a repeat of the same text is announced only after a change
      return assistHere.onDiscard(id).then(() => {
        setNotice("Draft reply discarded.");
        if (readId.current !== id) return; // another mail was opened meanwhile
        setFocusRow(at);
        close();
      });
    };
  }

  /** Another list closes the open mail, so its address goes too. */
  function list(wanted: string) {
    if (wanted === query) return;
    setQuery(wanted);
    onOpenId?.(undefined);
  }

  function search(event: React.FormEvent) {
    event.preventDefault();
    list(draft.trim() === "" ? INBOX : draft.trim());
  }

  function choose(folderQuery: string) {
    setDraft("");
    list(folderQuery);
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

  const runRow = query === INBOX_RUN.query ? runRows.find((row) => row.mailId === open?.id) : undefined;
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
          {query === INBOX_RUN.query ? (
            <MailRun
              actions={run}
              onAct={onAct}
              version={runVersion}
              openId={open?.id}
              onOpen={openRun}
              onRows={setRunRows}
              actedInPane={paneActed}
            />
          ) : (
            <>
          {loading && <p role="status" className="m-0 p-4 text-sm text-muted">Loading…</p>}
          {failed && (
            <p role="alert" className="m-0 p-4 text-sm text-danger">
              Gmail did not answer. Check the Connector and try again.
            </p>
          )}
          {!loading && !failed && messages.length === 0 && (
            <p ref={emptyRef} tabIndex={-1} className="m-0 p-4 text-sm text-muted">
              {query === DRAFT_REPLIES.query ? "No draft replies. A reply you save under a mail is listed here." : "Nothing found."}
            </p>
          )}
          {/* Out of the flow while empty, but kept in the tree, so the first announcement is read out. */}
          <p role="status" className="m-0 px-4 pt-3 text-sm text-muted empty:absolute">
            {notice}
          </p>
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
                        <span className="min-w-0 flex-1 truncate text-sm font-semibold text-ink">{sender.name || "(unknown sender)"}</span>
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
            </>
          )}
        </div>
        <article
          ref={paneRef}
          aria-label="Message"
          className={`min-h-0 min-w-0 flex-1 flex-col overflow-y-auto @3xl:flex ${reading ? "flex" : "hidden"}`}
        >
          {runRow && runRow.closed === undefined && (
            <div role="group" aria-label="Run row" className="flex flex-wrap gap-2 border-b border-line-soft p-3">
              {runRow.state === "PROPOSED" && !runRow.spam && (
                <button type="button" className="hud-button" onClick={() => keepRunRow(runRow.mailId)}>
                  Keep
                </button>
              )}
              {nextOpenRow(runRows, runRow.mailId) && (
                <button type="button" className="hud-button" onClick={() => openRun(nextOpenRow(runRows, runRow.mailId)!)}>
                  Next
                </button>
              )}
              {keepFailed && (
                <p role="alert" className="m-0 text-sm text-danger">
                  The row was not marked. Try again.
                </p>
              )}
            </div>
          )}
          <ReadingPane
            message={open}
            failed={openFailed}
            loading={openId !== undefined}
            onBack={close}
            onDiscardUnread={
              openFailed && query === DRAFT_REPLIES.query && readId.current !== undefined
                ? discardUnread(readId.current)
                : undefined
            }
            assist={assistHere}
            settings={settings}
            onAct={onAct}
            related={related}
            onActed={acted}
            nextIndex={nextIndex}
            onOpenIndex={(index) => select(index, true)}
          />
        </article>
      </div>
    </section>
  );
}

interface OpenMailProps {
  onBack: () => void;
  assist: MailAssistActions;
  settings: Promise<HarnessValues>;
  onAct: MailViewProps["onAct"];
  related?: RelatedPagesActions;
  onActed: (act: MailAct, message: MailMessage) => void;
  nextIndex: (id: string) => number;
  onOpenIndex: (index: number) => void;
}

function ReadingPane({
  message,
  failed,
  loading,
  onDiscardUnread,
  ...rest
}: { message?: MailMessage; failed: boolean; loading: boolean; onDiscardUnread?: () => Promise<void> } & OpenMailProps) {
  if (failed) {
    return (
      <div className="flex flex-col gap-4 p-4">
        <button type="button" onClick={rest.onBack} className="hud-button back-button self-start @3xl:hidden">
          Back
        </button>
        <p role="alert" tabIndex={-1} className="m-0 text-sm text-danger">
          That mail could not be read.
        </p>
        {onDiscardUnread && <DiscardUnread onDiscard={onDiscardUnread} />}
      </div>
    );
  }
  if (!message) {
    return loading ? (
      <p role="status" className="m-0 p-6 text-sm text-muted">
        Loading…
      </p>
    ) : (
      <p className="m-0 p-6 text-sm text-muted">Select a mail to read it.</p>
    );
  }
  return <OpenMail key={message.id} message={message} {...rest} />;
}

/** Discards the draft reply of a mail Gmail did not return, which has no reading pane to discard it from. */
function DiscardUnread({ onDiscard }: { onDiscard: () => Promise<void> }) {
  const [state, setState] = useState<"idle" | "busy" | "failed">("idle");
  return (
    <>
      <p className="m-0 text-sm text-muted">It may be deleted, or Gmail may be down. Its draft reply is kept until you discard it.</p>
      <BusyButton
        busy={state === "busy"}
        running={state === "busy"}
        onClick={() => {
          setState("busy");
          onDiscard().catch(() => setState("failed"));
        }}
        className="hud-button hud-button-danger self-start"
      >
        Discard draft
      </BusyButton>
      {state === "failed" && (
        <p role="alert" className="m-0 text-sm text-danger">
          The draft reply was not discarded. Try again.
        </p>
      )}
    </>
  );
}

/** One open mail, keyed by it: the acts and what the model wrote about it start again for each mail. */
function OpenMail({ message, onBack, assist, settings, onAct, related, onActed, nextIndex, onOpenIndex }: { message: MailMessage } & OpenMailProps) {
  const acts = useMailActs(message.id, message.inInbox, message.archived, onAct, (act) => onActed(act, message));
  const next = nextIndex(message.id);
  const openNext = next >= 0 ? () => onOpenIndex(next) : undefined;
  const sender = parseSender(message.from);
  return (
    <div className="flex flex-col gap-4 p-4 @3xl:p-6">
      <button type="button" onClick={onBack} className="hud-button back-button self-start @3xl:hidden">
        Back
      </button>
      <header className="flex flex-col gap-3 border-b border-line-soft pb-4">
        <h2 tabIndex={-1} className="m-0 text-xl leading-snug font-semibold break-words text-ink">
          {message.subject || "(no subject)"}
        </h2>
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
      <MailActsPanel acts={acts} onNext={openNext} />
      {related && <RelatedPagesPanel mailId={message.id} senderName={sender.name} actions={related} />}
      <MailAssistPane
        mailId={message.id}
        subject={message.subject}
        actions={assist}
        settings={settings}
        onArchive={acts.inInbox ? acts.archive : undefined}
        archiveWaiting={acts.state.kind === "busy" || acts.state.kind === "asking"}
        onKeep={openNext}
      >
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
