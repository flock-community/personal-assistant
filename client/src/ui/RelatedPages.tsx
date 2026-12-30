import { useEffect, useRef, useState, type FormEvent } from "react";
import { BackendRejected, type RelatedPages, type RelationSummary } from "../capture/port";
import { InfoNote } from "./InfoDot";
import { inGmail } from "./mail";
import { BusyButton } from "./MailAssist";
import { pageHref } from "./route";

export interface RelatedPagesActions {
  onRelated: (mailId: string) => Promise<RelatedPages>;
  onPeople: () => Promise<RelationSummary[]>;
  onLink: (relationId: string, address: string) => Promise<unknown>;
}

/** The people whose name the sender's display name holds come first. The display name only orders the list. */
export function peopleFor(displayName: string, people: RelationSummary[]): RelationSummary[] {
  const shown = displayName.toLowerCase();
  const named = (person: RelationSummary) => (shown.includes(person.name.toLowerCase()) ? 0 : 1);
  return [...people].sort((a, b) => named(a) - named(b) || a.name.localeCompare(b.name));
}

const REASON: Record<RelatedPages["pages"][number]["reason"], string> = {
  SENDER: "about the sender",
  TOPIC: "same topic",
};

type State = { kind: "loading" } | { kind: "failed" } | { kind: "shown"; related: RelatedPages };

/**
 * The Notebook pages an open mail is about (ADR 0072), and who sent it. A mail is matched to a person by an address the
 * user gave that person, never by the display name; the user links the sender here, choosing among the people the
 * assistant already knows.
 */
export function RelatedPagesPanel({
  mailId,
  senderName,
  actions,
  className = "border-b pb-4",
}: {
  mailId: string;
  senderName: string;
  actions: RelatedPagesActions;
  /** Where its rule goes: under it by default. */
  className?: string;
}) {
  const [state, setState] = useState<State>({ kind: "loading" });
  const [reads, setReads] = useState(0);
  const [linked, setLinked] = useState<string | undefined>(undefined);
  const sectionRef = useRef<HTMLElement>(null);

  useEffect(() => setLinked(undefined), [mailId]);

  useEffect(() => {
    let live = true;
    setState({ kind: "loading" });
    actions.onRelated(mailId).then(
      (related) => live && setState({ kind: "shown", related }),
      () => live && setState({ kind: "failed" }),
    );
    return () => {
      live = false;
    };
  }, [mailId, actions, reads]);

  return (
    <section ref={sectionRef} tabIndex={-1} aria-label="Related pages" className={`flex flex-col gap-2 border-line ${className}`}>
      <h3 className="hud-label m-0">Related pages</h3>
      {linked && (
        <p role="status" className="m-0 text-sm text-ink">
          {linked}
        </p>
      )}
      {state.kind === "loading" && (
        <p role="status" className="m-0 text-sm text-muted">
          Looking in the Notebook…
        </p>
      )}
      {state.kind === "failed" && (
        <p role="alert" className="m-0 text-sm text-danger">
          The Notebook pages could not be found.
        </p>
      )}
      {state.kind === "shown" && (
        <RelatedPagesBody
          mailId={mailId}
          related={state.related}
          senderName={senderName}
          actions={actions}
          onLinked={(done) => {
            // The body reads again and its controls leave: the focus stays in the section.
            sectionRef.current?.focus();
            setLinked(done);
            setReads((n) => n + 1);
          }}
        />
      )}
    </section>
  );
}

/** What the mail is about, once read: its sender, linked or not, and the pages. */
export function RelatedPagesBody({
  mailId,
  related,
  senderName,
  actions,
  onLinked,
}: {
  mailId: string;
  related: RelatedPages;
  senderName: string;
  actions: RelatedPagesActions;
  /** [done] says what was linked, as a line for the user. */
  onLinked: (done: string) => void;
}) {
  return (
    <>
      {related.sender.name !== undefined ? (
        <p className="m-0 text-sm text-ink">
          From <span className="font-semibold">{related.sender.name}</span>
        </p>
      ) : (
        related.sender.address !== undefined && (
          <LinkSender address={related.sender.address} senderName={senderName} actions={actions} onLinked={onLinked} />
        )
      )}
      {related.sender.unconfirmed && (
        <div className="flex flex-wrap items-center gap-1 text-sm">
          <span className="text-muted">Sender not confirmed</span>
          <InfoNote
            label="Why no person is shown"
            text={
              inGmail(mailId)
                ? "A sender is matched to a person only when Gmail confirms the sender’s domain (DMARC). Gmail did not confirm the sender of this mail."
                : "The sender check is done for Gmail only, so a sender in this account is matched to no person."
            }
          />
        </div>
      )}
      {related.pages.length === 0 ? (
        <p className="m-0 text-sm text-muted">No Notebook page is about this mail.</p>
      ) : (
        <ul aria-label="Pages about this mail" className="m-0 flex list-none flex-col gap-1 p-0 text-sm">
          {related.pages.map((page) => (
            <li key={`${page.kind}/${page.title}`}>
              <a href={pageHref(page.title, page.kind)} className="hud-link related-link">
                {page.title}
              </a>{" "}
              <span className="text-muted">· {REASON[page.reason]}</span>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function LinkSender({
  address,
  senderName,
  actions,
  onLinked,
}: {
  address: string;
  senderName: string;
  actions: RelatedPagesActions;
  onLinked: (done: string) => void;
}) {
  const [people, setPeople] = useState<RelationSummary[] | undefined>(undefined);
  const [chosen, setChosen] = useState("");
  const [busy, setBusy] = useState(false);
  const [listing, setListing] = useState(false);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const openRef = useRef<HTMLButtonElement>(null);
  const cancelled = useRef(false);

  // Cancel brings the button back, and the focus with it.
  useEffect(() => {
    if (people !== undefined || !cancelled.current) return;
    cancelled.current = false;
    openRef.current?.focus();
  }, [people]);

  async function open() {
    setProblem(undefined);
    setListing(true);
    try {
      const listed = peopleFor(senderName, await actions.onPeople());
      setPeople(listed);
      setChosen(listed[0]?.relationId ?? "");
    } catch {
      setProblem("The people could not be listed.");
    } finally {
      setListing(false);
    }
  }

  async function link(event: FormEvent) {
    event.preventDefault();
    if (!chosen) return;
    setBusy(true);
    setProblem(undefined);
    try {
      await actions.onLink(chosen, address);
      onLinked(`Linked ${address} to ${people?.find((person) => person.relationId === chosen)?.name ?? "the person"}.`);
    } catch (error) {
      setProblem(error instanceof BackendRejected && error.message !== error.code ? `${error.message}.` : "The address was not linked.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex flex-col gap-2 text-sm">
      {people === undefined ? (
        <BusyButton ref={openRef} busy={listing} running={listing} onClick={() => void open()} className="hud-button self-start">
          Link the sender to a person
        </BusyButton>
      ) : people.length === 0 ? (
        <p className="m-0 text-muted">The assistant knows no people yet. A person is added when you name them in a chat.</p>
      ) : (
        <form aria-label="Link the sender to a person" onSubmit={(event) => void link(event)} className="flex flex-wrap items-center gap-2">
          <select autoFocus aria-label={`Person for ${address}`} value={chosen} onChange={(event) => setChosen(event.target.value)} className="hud-input">
            {people.map((person) => (
              <option key={person.relationId} value={person.relationId}>
                {person.name}
              </option>
            ))}
          </select>
          <button type="submit" disabled={busy} className="hud-button">
            Link {address}
          </button>
          <button
            type="button"
            onClick={() => {
              cancelled.current = true;
              setPeople(undefined);
            }}
            className="hud-button"
          >
            Cancel
          </button>
        </form>
      )}
      {problem && (
        <p role="alert" className="m-0 text-danger">
          {problem}
        </p>
      )}
    </div>
  );
}
