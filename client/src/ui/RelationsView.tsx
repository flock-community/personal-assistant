import { useEffect, useState, type FormEvent } from "react";
import type { RelationSummary } from "../capture/port";
import type { Outcome } from "./EraseView";
import { afterEraseRelation, afterRename, afterUnlink, confirmEraseRelation, confirmUnlink, factCount } from "./relations";

type Pending =
  | { kind: "erase"; relationId: string }
  | { kind: "unlink"; relationId: string; factId: string }
  | { kind: "rename"; relationId: string; name: string };

export function RelationsView({
  onList,
  onErase,
  onUnlink,
  onRename,
}: {
  onList: () => Promise<Outcome<RelationSummary[]>>;
  onErase: (relationId: string) => Promise<Outcome<string[]>>;
  onUnlink: (factId: string) => Promise<Outcome<string[]>>;
  onRename: (relationId: string, name: string) => Promise<Outcome<void>>;
}) {
  const [relations, setRelations] = useState<RelationSummary[] | undefined>(undefined);
  const [pending, setPending] = useState<Pending | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void onList().then((outcome) => (outcome.ok ? setRelations(outcome.value) : setProblem(outcome.problem)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function run<T>(attempt: Promise<Outcome<T>>, update: (current: RelationSummary[]) => RelationSummary[]) {
    setBusy(true);
    const outcome = await attempt;
    setBusy(false);
    if (!outcome.ok) {
      setProblem(outcome.problem);
      return;
    }
    setProblem(undefined);
    setPending(undefined);
    setRelations((current) => current && update(current));
  }

  function onRenameSubmit(event: FormEvent, relationId: string, name: string) {
    event.preventDefault();
    const trimmed = name.trim();
    if (trimmed) void run(onRename(relationId, trimmed), (current) => afterRename(current, relationId, trimmed));
  }

  function confirmGroup(text: string, onConfirm: () => void) {
    return (
      <div role="group" aria-label="Confirm erase" className="danger-zone mt-2 flex flex-col gap-2 text-ink">
        <span>{text}</span>
        <div className="flex flex-wrap gap-2">
          <button type="button" disabled={busy} onClick={onConfirm} className="hud-button hud-button-danger">
            Erase
          </button>
          <button type="button" onClick={() => setPending(undefined)} className="hud-button">
            Cancel
          </button>
        </div>
      </div>
    );
  }

  return (
    <article aria-label="Relations" className="page hud-frame text-ink">
      <p aria-hidden="true" className="hud-label page-kicker">
        Relations <span className="text-accent">//</span> fix a misheard name
      </p>
      {problem && (
        <p role="alert" className="m-0 mb-4 break-words text-danger">
          {problem}
        </p>
      )}
      {relations !== undefined &&
        (relations.length === 0 ? (
          <p className="m-0 text-muted">No Relations yet. The assistant adds one when you name someone.</p>
        ) : (
          <ul aria-label="All Relations" className="m-0 list-none space-y-3 p-0">
            {relations.map((relation) => (
              <li key={relation.relationId} aria-label={relation.name} className="record">
                {pending?.kind === "rename" && pending.relationId === relation.relationId ? (
                  <form aria-label={`Rename ${relation.name}`} onSubmit={(event) => onRenameSubmit(event, relation.relationId, pending.name)} className="flex flex-wrap items-center gap-2">
                    <input
                      aria-label="New name"
                      value={pending.name}
                      onChange={(event) => setPending({ ...pending, name: event.target.value })}
                      className="hud-input min-w-0 flex-1"
                      autoComplete="off"
                    />
                    <button type="submit" disabled={busy} className="hud-button">
                      Save
                    </button>
                    <button type="button" onClick={() => setPending(undefined)} className="hud-button">
                      Cancel
                    </button>
                  </form>
                ) : (
                  <span className="break-words">
                    {relation.name}
                    <span className="block font-mono text-xs text-muted">{factCount(relation.facts)}</span>
                  </span>
                )}
                {relation.links.length > 0 && (
                  <ul aria-label={`Links of ${relation.name}`} className="m-0 mt-2 list-none space-y-1 p-0 text-sm text-muted">
                    {relation.links.map((link) => (
                      <li key={link.factId}>
                        <span>Same person as {link.name}</span>{" "}
                        {pending?.kind === "unlink" && pending.relationId === relation.relationId && pending.factId === link.factId ? (
                          confirmGroup(confirmUnlink(relation.name, link.name), () => void run(onUnlink(link.factId), (current) => afterUnlink(current, link.factId)))
                        ) : (
                          <button type="button" onClick={() => setPending({ kind: "unlink", relationId: relation.relationId, factId: link.factId })} className="hud-button">
                            Undo link
                          </button>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
                {pending?.kind === "erase" && pending.relationId === relation.relationId ? (
                  confirmGroup(confirmEraseRelation(relation), () => void run(onErase(relation.relationId), (current) => afterEraseRelation(current, relation.relationId)))
                ) : (
                  <div className="mt-2 flex flex-wrap gap-2">
                    <button type="button" onClick={() => setPending({ kind: "rename", relationId: relation.relationId, name: relation.name })} className="hud-button">
                      Rename
                    </button>
                    <button type="button" onClick={() => setPending({ kind: "erase", relationId: relation.relationId })} className="hud-button hud-button-danger">
                      Erase {relation.name}
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        ))}
    </article>
  );
}
