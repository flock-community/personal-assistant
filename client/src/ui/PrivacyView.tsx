import type { Disclosure, ErasedEverything, StandingApproval } from "../capture/port";
import { useState } from "react";
import { DisclosureEntry, LABEL_TOOL } from "./DisclosureList";
import { EraseEverything } from "./EraseEverything";
import type { Outcome } from "./EraseView";

/** What has left the machine, and the "always" Approvals that let the next call go without asking. */
export function PrivacyView({
  disclosures,
  standing,
  error,
  onRevoke,
  onErase,
  onEraseEverything,
}: {
  disclosures: Disclosure[];
  standing: StandingApproval[];
  error?: string;
  onRevoke: (standingId: string) => void;
  onErase: (disclosureId: string) => void;
  onEraseEverything: (confirmation: string, vaultNotes: boolean) => Promise<Outcome<ErasedEverything>>;
}) {
  const [confirming, setConfirming] = useState<string | undefined>(undefined);
  return (
    <article aria-label="Privacy Status" className="page hud-frame text-ink">
      <p aria-hidden="true" className="hud-label page-kicker">
        Privacy status <span className="text-accent">//</span> egress control
      </p>
      <h2 className="page-heading">Always allowed</h2>
      {standing.length === 0 ? (
        <p className="m-0 mb-6 text-muted">No tool is allowed without asking.</p>
      ) : (
        <ul aria-label="Always allowed" className="m-0 mb-6 list-none space-y-2 p-0">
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
      {error && (
        <p role="alert" className="m-0 mb-4 break-words text-danger">
          {error}
        </p>
      )}
      <h2 className="page-heading">Disclosures</h2>
      {disclosures.length === 0 ? (
        <p className="m-0 text-muted">Nothing has left this machine.</p>
      ) : (
        <ul aria-label="All Disclosures" className="m-0 list-none space-y-3 p-0 text-sm text-muted">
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
      <EraseEverything onErase={onEraseEverything} />
    </article>
  );
}
