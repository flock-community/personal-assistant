import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { BackendRejected, ServerFailed, Unreachable, type ApprovalChoice, type HarnessValues, type MailAccount, type MailActOutcome, type MailLabel, type MailLabelListing, type MailListing, type MailMessage, type MailSummary } from "../capture/port";
import { BusyButton, MailAssistPane, type MailAssistActions } from "./MailAssist";
import { GMAIL, MailActsPanel, useMailActs, type MailAct, type MailActsView } from "./MailActs";
import { RelatedPagesPanel, type RelatedPagesActions } from "./RelatedPages";
import { MailRun, type MailRunActions, type RunMailProps } from "./MailRun";
import { LoadingRows } from "./LoadingRows";
import { SegmentedTabs } from "./SegmentedTabs";
import { useMediaQuery } from "./motion";
import { LoadError } from "./FeaturesView";
import { DRAFT_REPLIES, INBOX_RUN, PLAIN_FOLDERS, fullDate, folders, inGmail, initials, listDate, paragraphs, parseSender, stepSelection, summaryOf, unchanged, withMail, withoutMail } from "./mail";

export interface MailViewProps {
  /** The mail accounts, Gmail first. */
  onAccounts: () => Promise<MailAccount[]>;
  onLabels: () => Promise<MailLabelListing>;
  onList: (query: string, after?: string, account?: string) => Promise<MailListing>;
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
  /** Opens the Features page on one Feature: Gmail or the other mail accounts, while Mail is off. */
  onOpenFeature?: (id: string) => void;
}

const INBOX = "in:inbox";

interface Shown {
  messages: MailSummary[];
  next?: string;
  capped: boolean;
}

// In memory only, keyed by the backend call, so the tab opens on the last list and refreshes it; a reload forgets it.
const shownLists = new WeakMap<MailViewProps["onList"], Map<string, Shown>>();
const shownAccounts = new WeakMap<MailViewProps["onAccounts"], { accounts: MailAccount[]; chosen?: string }>();
const shownLabels = new WeakMap<MailViewProps["onLabels"], MailLabel[]>();

function listsOf(onList: MailViewProps["onList"]): Map<string, Shown> {
  let lists = shownLists.get(onList);
  if (!lists) shownLists.set(onList, (lists = new Map()));
  return lists;
}

/** The server of the account no longer takes its password. The backend's message says where to fix it. */
const SIGN_IN_REFUSED = "mail-sign-in-refused";

/** Where a list is kept. Draft replies are the same list in every account. */
function listKey(account: string, query: string): string {
  return query === DRAFT_REPLIES.query ? query : `${account} ${query}`;
}

/** The accounts to choose from; nothing with one account. */
export function AccountSwitch({ accounts, selected, onSelect }: { accounts: MailAccount[]; selected?: string; onSelect: (id: string) => void }) {
  if (accounts.length < 2) return null;
  return (
    <SegmentedTabs
      label="Mail accounts"
      manual
      panelId="mail-folder-panel"
      idPrefix="mail-account"
      tabs={accounts.map(({ id, name, address }) => ({
        id,
        label: (
          <>
            {name}
            {address && <span className="ml-2 hidden font-normal text-muted @3xl:inline">{address}</span>}
          </>
        ),
      }))}
      selected={selected}
      onSelect={onSelect}
    />
  );
}

function typing(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

/**
 * The Mail tab (ADR 0034): the user's own mailboxes, read for the user, one account at a time. Folders, the list of a
 * search and one mail in a reading pane. The mailbox is read-only; the reading pane asks the local model about the open mail (ADR 0038).
 */
export function MailView({ onAccounts, onLabels, onList, onDrafts, onGet, assist, onAct, run, openId, onOpenId, openQuery, related, onOpenFeature }: MailViewProps) {
  /** Undefined until the backend answered: only then is it known which account to list. */
  const [accounts, setAccounts] = useState(() => shownAccounts.get(onAccounts)?.accounts);
  /** The account the user chose; without a choice, the first. */
  const [chosen, setChosen] = useState(() => shownAccounts.get(onAccounts)?.chosen);
  const account = accounts?.find((known) => known.id === chosen) ?? accounts?.[0];
  const accountId = account?.id ?? GMAIL;
  const [labels, setLabels] = useState<MailLabel[]>(() => shownLabels.get(onLabels) ?? []);
  const [configured, setConfigured] = useState<boolean | undefined>(undefined);
  const [query, setQuery] = useState(openQuery ?? INBOX);
  const [draft, setDraft] = useState(openQuery ?? "");
  const [messages, setMessages] = useState<MailSummary[]>([]);
  const [next, setNext] = useState<string | undefined>(undefined);
  const [capped, setCapped] = useState(false);
  const [more, setMore] = useState(false);
  const [loading, setLoading] = useState(true);
  /** Why there is no list; `retry` when asking again can help. */
  const [failed, setFailed] = useState<{ text: string; retry: boolean } | undefined>(undefined);
  /** Counts Retry presses: each one reads the list again. */
  const [attempt, setAttempt] = useState(0);
  const [selected, setSelected] = useState(-1);
  const [open, setOpen] = useState<MailMessage | undefined>(undefined);
  const [openFailed, setOpenFailed] = useState(false);
  const [reading, setReading] = useState(false);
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
  /** Where each mail archived here stood in `inbox`, its account's, so Undo puts it back there and Next mail opens the one after. */
  const archived = useRef(new Map<string, { mail: MailSummary; at: number; inbox: string }>());
  const now = useMemo(() => new Date(), [messages]);
  const hasLabels = account?.labels ?? true;
  const folderList = useMemo(() => (hasLabels ? folders(labels) : PLAIN_FOLDERS), [labels, hasLabels]);
  /** The example in the search placeholder only fits a wide pane. */
  const wide = useMediaQuery("(min-width: 768px)");
  /** Which ends of the sideways-scrolling folder chips have more chips past them: those ends fade out. */
  const chipsRef = useRef<HTMLDivElement>(null);
  const [chipsMore, setChipsMore] = useState({ start: false, end: false });
  const measureChips = useCallback(() => {
    const row = chipsRef.current;
    if (!row) return;
    const start = row.scrollLeft > 1;
    const end = row.scrollLeft + row.clientWidth < row.scrollWidth - 1;
    setChipsMore((now) => (now.start === start && now.end === end ? now : { start, end }));
  }, []);
  useEffect(() => {
    measureChips();
    window.addEventListener("resize", measureChips);
    return () => window.removeEventListener("resize", measureChips);
  }, [measureChips, folderList]);
  // The selected folder's chip is scrolled into the row on open, whenever the folder changes and when the row shows
  // again after reading a mail on a phone. A chip under an end's fade (2.5rem) counts as out of view.
  useEffect(() => {
    const row = chipsRef.current;
    const chip = row?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (!row || !chip || row.clientWidth === 0) return;
    const rowBox = row.getBoundingClientRect();
    const chipBox = chip.getBoundingClientRect();
    const fade = 40;
    if (chipBox.left < rowBox.left + fade || chipBox.right > rowBox.left + row.clientWidth - fade)
      row.scrollLeft += chipBox.left - rowBox.left - (row.clientWidth - chipBox.width) / 2;
    measureChips();
  }, [query, folderList, measureChips, reading]);
  const queryRef = useRef(query);
  const runRef = useRef(run);
  runRef.current = run;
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
          : onList(wanted, after, accountId),
    [onList, onDrafts, accountId],
  );
  const failure = useCallback(
    (error: unknown) =>
      error instanceof Unreachable && !(error instanceof ServerFailed)
        ? { text: "The backend is unreachable, so no mail could be read.", retry: true }
        : error instanceof BackendRejected && ["mail-search-refused", SIGN_IN_REFUSED].includes(error.code)
        ? { text: error.message, retry: error.code === SIGN_IN_REFUSED }
        : {
            text: accountId === GMAIL ? "Gmail did not answer. Check the Connector and try again." : `The mail account ${account?.name} did not answer. Try again.`,
            retry: true,
          },
    [accountId, account?.name],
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

  useEffect(() => {
    let live = true;
    onAccounts().then(
      (listed) => live && setAccounts(listed),
      () => live && setAccounts((known) => known ?? []),
    );
    return () => {
      live = false;
    };
  }, [onAccounts]);

  useEffect(() => {
    if (accounts) shownAccounts.set(onAccounts, { accounts, chosen });
  }, [onAccounts, accounts, chosen]);

  // The search of the address replaces the list; the address stays, so a reload runs it again. The search field takes
  // the focus: the link that opened it left with its view. It searches the account on screen.
  useEffect(() => {
    if (openQuery === undefined) return;
    setDraft(openQuery);
    setQuery(openQuery);
    setReading(false);
    searchRef.current?.focus();
  }, [openQuery]);

  const ready = accounts !== undefined;
  useEffect(() => {
    if (!ready || !hasLabels) return;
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
  }, [onLabels, ready, hasLabels]);

  // Another list empties the pane. Not when the accounts arrive: a mail opened from its address may be there already.
  useEffect(() => {
    setOpen(undefined);
    setOpenFailed(false);
    readId.current = undefined;
    reads.current++;
    setReading(false);
    setNotice("");
  }, [query, chosen, onList, attempt]);

  useEffect(() => {
    if (!ready) return;
    const request = ++requests.current;
    const lists = listsOf(onList);
    const cached = lists.get(listKey(accountId, query));
    setFailed(undefined);
    setMore(false);
    setSelected(-1);
    // Without a cached list the rows and the page token of the previous list go at once: they belong to that list only.
    setMessages(cached?.messages ?? []);
    setNext(cached?.next);
    setCapped(cached?.capped ?? false);
    setLoading(!cached);
    listOf(query).then(
      (listing) => {
        if (request !== requests.current) return;
        setConfigured(listing.configured);
        setLoading(false);
        const shown = shownRef.current;
        if (cached && unchanged(shown, listing)) return;
        // shortcut: a changed first page replaces the pages loaded so far; merge them if users miss them.
        requests.current++;
        lists.set(listKey(accountId, query), { messages: listing.messages, next: listing.next, capped: listing.capped });
        setMessages(listing.messages);
        setNext(listing.next);
        setCapped(listing.capped);
        setMore(false);
        const openId = shown[selectedRef.current]?.id;
        setSelected(openId === undefined ? -1 : listing.messages.findIndex((hit) => hit.id === openId));
      },
      (error: unknown) => {
        if (request !== requests.current) return;
        // The last list stays over a passing failure, not over one the user must repair.
        if (cached && !(error instanceof BackendRejected && error.code === SIGN_IN_REFUSED)) return;
        requests.current++; // a next page still under way belongs to the list that goes
        setMessages([]);
        setNext(undefined);
        setCapped(false);
        setFailed(failure(error));
        setMore(false);
        setLoading(false);
      },
    );
  }, [query, onList, listOf, failure, accountId, ready, attempt]);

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
          listsOf(onList).set(listKey(accountId, query), { messages, next: listing.next, capped: listing.capped });
          return messages;
        });
        setNext(listing.next);
        setCapped(listing.capped);
        setMore(false);
      },
      (error: unknown) => {
        if (request !== requests.current) return;
        setFailed(failure(error));
        setMore(false);
      },
    );
  }

  const read = useCallback(
    (id: string) => {
      const request = ++reads.current;
      readId.current = id;
      setOpenFailed(false);
      // The pane of another mail goes at once: text typed in its Draft box would go to that mail and be lost.
      setOpen((current) => (current?.id === id ? current : undefined));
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
    if (openId === undefined || openId === readId.current || queryRef.current === INBOX_RUN.query) return; // a Run card opens its own
    let stale = false;
    setReading(true); // at once, so an Escape while the report is read closes the open (and drops the answer, see close())
    const inInbox = () => {
      if (stale) return;
      fromAddress.current = true;
      read(openId);
    };
    // A mail of the latest run opens as a card in the Run folder; any other mail opens in the pane.
    runRef.current.onReport().then(
      (report) => {
        if (stale) return;
        if (report?.rows.some((row) => row.mailId === openId && row.found)) {
          setChosen(undefined); // a run reads Gmail
          setQuery(INBOX_RUN.query);
        } else inInbox();
      },
      inInbox,
    );
    return () => {
      stale = true;
    };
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

  // The handler is renewed on every render and listened to once: a key pressed while React swaps listeners is not lost.
  const onKey = useRef<(event: KeyboardEvent) => void>(() => undefined);
  onKey.current = (event: KeyboardEvent) => {
    // Taken already, as the letter of a G sequence (App).
    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    if (typing(event.target)) {
      if (event.key === "Escape") (event.target as HTMLElement).blur();
      return;
    }
    if (event.key !== "/" && queryRef.current === INBOX_RUN.query) return; // the Run view has its own keys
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
  useEffect(() => {
    const forward = (event: KeyboardEvent) => onKey.current(event);
    window.addEventListener("keydown", forward);
    return () => window.removeEventListener("keydown", forward);
  }, []);

  /** The mail leaves the shown and the cached inbox on archive and report spam, and comes back to both. Other lists keep it until they are read again. */
  function acted(act: MailAct, message: MailMessage) {
    const lists = listsOf(onList);
    const inbox = listKey(message.account, INBOX);
    const cached = lists.get(inbox);
    const shownInbox = query === INBOX && accountId === message.account ? messages : undefined;
    if (act === "archive" || act === "spam") {
      const at = withoutMail(shownInbox ?? cached?.messages ?? [], message.id).at;
      archived.current.set(message.id, { mail: summaryOf(message), at, inbox });
      if (cached) lists.set(inbox, { ...cached, messages: withoutMail(cached.messages, message.id).messages });
      if (shownInbox) {
        setMessages(withoutMail(shownInbox, message.id).messages);
        setSelected(-1);
      }
    } else {
      const known = archived.current.get(message.id);
      archived.current.delete(message.id);
      const back = (list: MailSummary[]) => withMail(list, known?.mail ?? summaryOf(message), known?.at ?? -1);
      if (cached) lists.set(inbox, { ...cached, messages: back(cached.messages) });
      if (shownInbox) {
        const restored = back(shownInbox);
        setMessages(restored);
        setSelected(restored.findIndex((hit) => hit.id === message.id));
      }
    }
  }

  /** The index of the mail after this one in the shown list, by its old place when it left that same list; -1 for none. */
  function nextIndex(id: string): number {
    const index = messages.findIndex((hit) => hit.id === id);
    const left = archived.current.get(id);
    const next = index >= 0 ? index + 1 : left?.inbox === listKey(accountId, query) ? left.at : -1;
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

  function chooseAccount(id: string) {
    if (id === accountId) return;
    setChosen(id);
    // The search a person or a page linked to is asked of the other account too.
    if (query === openQuery) return;
    setDraft("");
    setQuery(INBOX);
    onOpenId?.(undefined);
  }

  if (configured === false) {
    return (
      <article aria-labelledby="view-title-mail" className="page">
        <div className="view-head">
          <h2 id="view-title-mail" className="page-heading page-heading-repeat">
            Mail
          </h2>
        </div>
        <p className="m-0 mb-4">Mail is off. Connect Gmail, or add a mail account at another service, in Features.</p>
        {onOpenFeature && (
          <div className="flex flex-wrap gap-2">
            <button type="button" onClick={() => onOpenFeature("gmail")} className="hud-button hud-button-primary">
              Open Gmail in Features
            </button>
            <button type="button" onClick={() => onOpenFeature("mail-accounts")} className="hud-button hud-button-primary">
              Open other mail accounts in Features
            </button>
          </div>
        )}
      </article>
    );
  }

  // Both the chips and the rail are rendered (one hidden by width), so each has its own tab ids.
  const folderTabs = (vertical: boolean, rows = false) => (
    <SegmentedTabs
      label="Folders"
      vertical={vertical}
      rows={rows}
      manual
      panelId="mail-folder-panel"
      idPrefix={rows ? "mail-folder" : "mail-chip"}
      tabs={folderList.map((folder) => ({ id: folder.query, label: folder.name }))}
      selected={folderList.some((folder) => folder.query === query) ? query : undefined}
      onSelect={choose}
    />
  );
  const folderName = folderList.find((folder) => folder.query === query)?.name;

  const inRun = query === INBOX_RUN.query;
  return (
    <section aria-labelledby="view-title-mail" className="mail page-wide @container flex min-h-0 flex-1 flex-col">
      {/* The top offset of a .page's 1.25rem padding (the 1rem margin is .page-wide's own), so the rule lands where it does on the other views. */}
      {/* A mail open on a phone takes the screen: its Back returns to the search and the folders. */}
      <div className={`${reading ? "hidden @3xl:flex" : "flex"} flex-none flex-col gap-2 border-b border-line px-[var(--gutter)] pt-5 pb-3 @3xl:mx-[var(--gutter)] @3xl:px-0`}>
        {/*
          The title row: the page title with the search beside it; the pane's own rule below stands for the view-head's.
          As tall as a view-head's row without its padding and rule.
        */}
        <div className="view-head m-0 min-h-[calc(2.75rem-1px)] border-0 p-0">
          <h2 id="view-title-mail" className="page-heading page-heading-repeat">
            Mail
          </h2>
          <form role="search" onSubmit={search} className="flex min-w-[min(100%,14rem)] flex-1 items-center gap-2">
            <input
              ref={searchRef}
              type="search"
              aria-label="Search mail"
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              placeholder={!wide ? "Search mail" : accountId === GMAIL ? "Search, e.g. from:anna" : "Search inbox, archive and sent, e.g. from:anna"}
              className="hud-input min-w-0 flex-1 text-sm"
              enterKeyHint="search"
            />
            <button type="submit" className="hud-button flex-none">
              Search
            </button>
          </form>
        </div>
        <AccountSwitch accounts={accounts ?? []} selected={accountId} onSelect={chooseAccount} />
        <div
          ref={chipsRef}
          onScroll={measureChips}
          data-more-start={chipsMore.start || undefined}
          data-more-end={chipsMore.end || undefined}
          className="mail-chips overflow-x-auto @5xl:hidden"
        >
          {folderTabs(false)}
        </div>
      </div>
      {/* On a wide pane the three columns keep the gutter of the search row above them, so both share their edges. */}
      <div className="flex min-h-0 flex-1 @3xl:mx-[var(--gutter)]">
        <nav aria-label="Folders" className="hidden w-44 flex-none flex-col gap-0.5 overflow-y-auto border-r border-line py-2 pr-2 @5xl:flex">
          {folderTabs(true, true)}
        </nav>
        <div
          id="mail-folder-panel"
          role="tabpanel"
          // A label of its own: the folder tabs are a list on a wide pane and chips on a phone, with different ids.
          aria-label={folderName ? `${folderName} messages` : "Search results"}
          className={`min-h-0 w-full flex-none flex-col border-line @3xl:flex ${inRun ? "@3xl:flex-1" : "@3xl:w-[22rem] @3xl:border-r"} ${reading && !inRun ? "hidden" : "flex"}`}
        >
          {inRun ? (
            <MailRun
              actions={run}
              onAct={onAct}
              renderMail={(props) => (
                <RunMail
                  id={props.id}
                  key={`${props.id}:${props.version}`}
                  onGet={onGet}
                  assist={assistHere}
                  settings={settings}
                  related={related}
                />
              )}
              onOpenDrafts={() => choose(DRAFT_REPLIES.query)}
              openId={openId}
              onOpenId={onOpenId}
            />
          ) : (
            <>
          {loading && <LoadingRows label="Loading mail." row={<MailRowSkeleton />} />}
          {failed &&
            (failed.retry ? (
              <LoadError text={failed.text} onRetry={async () => setAttempt((count) => count + 1)} />
            ) : (
              <p role="alert" className="m-0 p-4 text-sm text-danger">
                {failed.text}
              </p>
            ))}
          {!loading && !failed && messages.length === 0 && (
            <p ref={emptyRef} tabIndex={-1} className="m-0 p-4 text-sm text-muted">
              {query === DRAFT_REPLIES.query
                ? "No draft replies. A reply you save under a mail is listed here."
                : folderName
                  ? `Nothing in ${folderName}.`
                  : query === INBOX
                  ? "Your inbox is empty."
                  : `No mail matches this search. ${accountId === GMAIL || /(^|\s)in:/i.test(query) ? "" : "It looked in the inbox, the archive and the sent mail. "}Try fewer words, or pick a folder.`}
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
                        <span className="flex-none font-mono text-xs text-muted">{listDate(message.date, now)}</span>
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
              <li className="m-0 p-3 text-center font-mono text-xs tracking-[0.1em] text-muted uppercase">
                Showing the 200 most recent mails. Narrow the search to reach older ones.
              </li>
            )}
          </ul>
            </>
          )}
        </div>
        {!inRun && (
        <article
          ref={paneRef}
          aria-label="Message"
          className={`mail-reading min-h-0 min-w-0 flex-1 flex-col overflow-y-auto @3xl:flex ${reading ? "flex" : "hidden"}`}
        >
          <ReadingPane
            message={open}
            accounts={accounts ?? []}
            failed={openFailed}
            failedId={readId.current}
            loading={openId !== undefined}
            onBack={close}
            backLabel={`Back to ${folderName ?? "search results"}`}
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
        )}
      </div>
    </section>
  );
}

interface OpenMailProps {
  accounts: MailAccount[];
  onBack?: () => void;
  /** What Back returns to: the folder or the search results. */
  backLabel: string;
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
  failedId,
  loading,
  onDiscardUnread,
  ...rest
}: { message?: MailMessage; failed: boolean; failedId?: string; loading: boolean; onDiscardUnread?: () => Promise<void> } & OpenMailProps) {
  if (failed) {
    return (
      <div className="flex flex-col gap-4 p-4">
        <button type="button" onClick={rest.onBack} className="hud-button back-button self-start @3xl:hidden">
          {rest.backLabel}
        </button>
        <p role="alert" tabIndex={-1} className="m-0 text-sm text-danger">
          That mail could not be read.
        </p>
        {onDiscardUnread && <DiscardUnread mailId={failedId} onDiscard={onDiscardUnread} />}
      </div>
    );
  }
  if (!message) {
    return loading ? (
      <LoadingRows
        label="Loading…"
        count={1}
        className="p-4 @3xl:p-6"
        row={
          <div className="flex flex-col gap-3">
            <span className="skeleton h-6 w-3/4" />
            <span className="skeleton h-4 w-1/3" />
            <span className="skeleton mt-3 h-24 w-full" />
          </div>
        }
      />
    ) : (
      <div className="flex flex-1 flex-col items-center justify-center gap-1 p-6 text-center">
        <p className="m-0 text-sm text-muted">Select a mail to read it.</p>
        <p aria-hidden="true" className="m-0 text-xs text-muted">
          J/K to move · Enter to open · / to search · Esc to go back
        </p>
      </div>
    );
  }
  return <OpenMail key={message.id} message={message} {...rest} />;
}

/** The mail of a Run card: read when the card opens it, with the related pages and the assist of the reading pane. */
function RunMail({
  id,
  onGet,
  assist,
  settings,
  related,
}: Pick<RunMailProps, "id"> & Pick<MailViewProps, "onGet" | "related"> & { assist: MailAssistActions; settings: Promise<HarnessValues> }) {
  const [found, setFound] = useState<{ message?: MailMessage } | undefined>(undefined);
  useEffect(() => {
    let live = true;
    onGet(id).then(
      (message) => live && setFound({ message }),
      () => live && setFound({}),
    );
    return () => {
      live = false;
    };
  }, [id, onGet]);
  if (!found) return <p className="m-0 text-sm text-muted">Loading…</p>;
  if (!found.message)
    return (
      <p role="alert" className="m-0 text-sm text-danger">
        That mail could not be read.
      </p>
    );
  return (
    <article aria-label="Message" className="mail-reading flex min-w-0 flex-col gap-4">
      <MailContent message={found.message} assist={assist} settings={settings} related={related} />
    </article>
  );
}

/** The shape of one mail row while the list loads. */
function MailRowSkeleton() {
  return (
    <div className="flex gap-3 border-b border-line px-[var(--gutter)] py-2.5">
      <span className="skeleton h-8 w-8 flex-none" />
      <span className="flex min-w-0 flex-1 flex-col gap-1.5 pt-0.5">
        <span className="skeleton h-3.5 w-2/5" />
        <span className="skeleton h-3.5 w-4/5" />
        <span className="skeleton h-3 w-3/5" />
      </span>
    </div>
  );
}

/** Discards the draft reply of a mail its account did not return, which has no reading pane to discard it from. */
function DiscardUnread({ mailId, onDiscard }: { mailId?: string; onDiscard: () => Promise<void> }) {
  const [state, setState] = useState<"idle" | "busy" | "failed">("idle");
  return (
    <>
      <p className="m-0 text-sm text-muted">It may be deleted, or {inGmail(mailId) ? "Gmail" : "the mail server"} may be down. Its draft reply is kept until you discard it.</p>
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
function OpenMail({ message, accounts, onBack, backLabel, assist, settings, onAct, related, onActed, nextIndex, onOpenIndex }: { message: MailMessage } & OpenMailProps) {
  const acts = useMailActs(message.id, message.inInbox, message.archived, onAct, (act) => onActed(act, message), message.inSpam);
  const own = accounts.find((account) => account.id === message.account);
  const canAct = own === undefined || own.archive || own.spam;
  // The report offers it for Gmail; it does not cover another account.
  const reportSpam = !inGmail(message.id) && own?.spam === true;
  const next = nextIndex(message.id);
  const openNext = next >= 0 ? () => onOpenIndex(next) : undefined;
  return (
    <div className="flex flex-col gap-4 p-4 @3xl:p-6">
      <button type="button" onClick={onBack} className="hud-button back-button self-start @3xl:hidden">
        {backLabel}
      </button>
      <MailContent message={message} assist={assist} settings={settings} related={related} acts={canAct ? acts : undefined} reportSpam={reportSpam} onNext={openNext} />
    </div>
  );
}

/**
 * The mail itself: header, the acts when `acts` is given, the related pages and the assist with the body. A Run card
 * has its own acts, so it passes none.
 */
function MailContent({
  message,
  assist,
  settings,
  related,
  acts,
  reportSpam = false,
  onNext,
}: {
  message: MailMessage;
  assist: MailAssistActions;
  settings: Promise<HarnessValues>;
  related?: RelatedPagesActions;
  acts?: MailActsView;
  reportSpam?: boolean;
  onNext?: () => void;
}) {
  const sender = parseSender(message.from);
  return (
    <>
      <header className="flex flex-col gap-3 border-b border-line pb-4">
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
      {/* The Archive is in the assist row: with nothing else to show, the group takes no gap either. */}
      {acts && <MailActsPanel acts={acts} onNext={onNext} hideArchive reportSpam={reportSpam} className={acts.inInbox && !reportSpam && acts.state.kind === "idle" ? "-mb-4" : ""} />}
      {/* The related pages follow the mail, so its first lines show without a scroll. */}
      {related && (
        <RelatedPagesPanel
          mailId={message.id}
          senderName={sender.name}
          actions={related}
          className="order-1 border-t pt-4"
        />
      )}
      <MailAssistPane
        mailId={message.id}
        subject={message.subject}
        actions={assist}
        settings={settings}
        onArchive={acts?.inInbox ? acts.archive : undefined}
        archiveWaiting={acts !== undefined && (acts.state.kind === "busy" || acts.state.kind === "asking")}
        onKeep={onNext}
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
    </>
  );
}
