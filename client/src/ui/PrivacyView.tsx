import type { Disclosure, FeatureView, StandingApproval } from "../capture/port";
import { useCallback, useEffect, useRef, useState } from "react";
import { DisclosureEntry, LABEL_TOOL } from "./DisclosureList";
import type { FeatureListOutcome } from "./FeaturesView";

/** What has left the machine, and the "always" Approvals that let the next call go without asking. */
export function PrivacyView({
  disclosures,
  standing,
  error,
  onRevoke,
  onErase,
  onOpenErase,
  onListFeatures,
}: {
  disclosures: Disclosure[];
  standing: StandingApproval[];
  error?: string;
  onRevoke: (standingId: string) => void;
  onErase: (disclosureId: string) => void;
  /** The Erase view, which holds Erase everything. */
  onOpenErase: () => void;
  /** The Features, read once, to list the ones turned on that can send data off this machine. */
  onListFeatures?: () => Promise<FeatureListOutcome>;
}) {
  const [confirming, setConfirming] = useState<string | undefined>(undefined);
  /** Undefined while the Features are read, and when they could not be read (`sendingError`). */
  const [sending, setSending] = useState<FeatureView[] | undefined>(onListFeatures ? undefined : []);
  const [sendingError, setSendingError] = useState(false);
  const live = useRef(true);
  const readSending = useCallback(() => {
    if (!onListFeatures) return;
    setSendingError(false);
    setSending(undefined);
    void onListFeatures().then(
      (outcome) => {
        if (!live.current) return;
        if (outcome.ok) setSending(outcome.value.filter((view) => view.on && view.crosses));
        else setSendingError(true);
      },
      () => live.current && setSendingError(true),
    );
  }, [onListFeatures]);
  useEffect(() => {
    live.current = true;
    readSending();
    return () => {
      live.current = false;
    };
    // Read when the view opens, and again on Retry; the list does not change while it shows.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <article aria-labelledby="view-title-privacy" className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-privacy" className="page-heading page-heading-repeat">
          Privacy
        </h2>
      </div>
      <p className="hud-label record-strip">Record · this machine</p>
      {error && (
        <p role="alert" className="m-0 mb-4 break-words text-danger">
          {error}
        </p>
      )}
      {sendingError ? (
        <section aria-label="Can send data off this machine" className="mb-6">
          <h3 className="hud-label m-0 mb-2 text-accent">Can send data off this machine</h3>
          <div className="flex flex-col items-start gap-3">
            <p role="alert" className="m-0 text-sm text-danger">
              Couldn't check which Features can send data.
            </p>
            <button type="button" onClick={readSending} className="hud-button">
              Retry
            </button>
          </div>
        </section>
      ) : sending === undefined ? (
        <section aria-label="Can send data off this machine" aria-busy="true" className="mb-6">
          <h3 className="hud-label m-0 mb-2 text-accent">Can send data off this machine</h3>
          <span className="skeleton h-4 w-2/3" />
        </section>
      ) : (
        sending.length > 0 && (
          <section aria-label="Can send data off this machine" className="mb-6">
            <h3 className="hud-label m-0 mb-2 text-accent">Can send data off this machine</h3>
            <ul className="m-0 list-none space-y-3 p-0">
              {sending.map((view) => (
                <li key={view.id} className="text-sm leading-relaxed text-muted">
                  <span className="hud-chip mr-2">{view.name}</span>
                  {/* What it reaches, in the Feature's own words: they say what goes where, and when it is asked first. */}
                  {view.reach.length === 0
                    ? view.summary
                    : view.reach.map((reach) => (
                        <span key={reach.kind} className="mt-1 block">
                          <span className="text-ink">{reach.kind}:</span> {reach.text}
                        </span>
                      ))}
                </li>
              ))}
            </ul>
          </section>
        )
      )}
      <h3 className="hud-label m-0 mb-2 text-accent">What left this machine</h3>
      {disclosures.length === 0 ? (
        <p className="m-0 mb-6 text-sm text-muted">Nothing has left this machine. When a Connector sends something, it is listed here.</p>
      ) : (
        <ul aria-label="All Disclosures" className="m-0 mb-6 list-none space-y-3 p-0 text-sm text-muted">
          {disclosures.map((disclosure) => (
            <li key={disclosure.disclosureId} className="record">
              <DisclosureEntry disclosure={disclosure} />
              {confirming === disclosure.disclosureId ? (
                <div role="group" aria-label="Confirm erase" className="danger-zone mt-2 flex flex-wrap items-center gap-2 text-ink">
                  <span>Erase this Disclosure? The Connector still holds what it received.</span>
                  <button type="button" onClick={() => { setConfirming(undefined); onErase(disclosure.disclosureId); }} className="hud-button hud-button-danger">
                    Erase
                  </button>
                  <button type="button" onClick={() => setConfirming(undefined)} className="hud-button">
                    Cancel
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() => setConfirming(disclosure.disclosureId)}
                  className="hud-button hud-button-danger mt-2"
                >
                  Erase Disclosure
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      <h3 className="hud-label m-0 mb-2 text-accent">Always allowed</h3>
      {standing.length === 0 ? (
        <p className="m-0 text-sm text-muted">No tool is allowed without asking. Choose Always allow on an Approval to add one here.</p>
      ) : (
        <ul aria-label="Always allowed" className="m-0 list-none space-y-2 p-0">
          {standing.map((approval) => {
            const [holder, holderForRevoke] =
              approval.origin !== "BUTTON"
                ? ["Assistant", "the assistant"]
                : approval.tool === LABEL_TOOL
                  ? ["Mail inbox run", "the Mail inbox run"]
                  : ["Mail tab button", "the Mail tab button"];
            return (
              <li key={approval.standingId} className="record flex flex-wrap items-center gap-3">
                <span className="min-w-0 flex-1 break-words">
                  {approval.connector} · {approval.tool} · {holder}
                  <span className="block font-mono text-xs text-muted">Granted {approval.grantedAt.slice(0, 10)}. Applies to any arguments.</span>
                </span>
                <button
                  type="button"
                  onClick={() => onRevoke(approval.standingId)}
                  aria-label={`Revoke ${approval.connector} ${approval.tool} for ${holderForRevoke}`}
                  className="hud-button hud-button-warn"
                >
                  Revoke
                </button>
              </li>
            );
          })}
        </ul>
      )}
      <p className="m-0 mt-6 text-sm leading-normal text-muted">
        To erase Facts, people, or everything the assistant holds, open{" "}
        <button type="button" onClick={onOpenErase} className="hud-link cursor-pointer border-0 bg-transparent p-0 font-[inherit]">
          Erase
        </button>
        .
      </p>
    </article>
  );
}
