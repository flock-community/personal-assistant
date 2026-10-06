import type { Disclosure, StandingApproval } from "../capture/port";
import { DisclosureEntry } from "./DisclosureList";

/** What has left the machine, and the "always" Approvals that let the next call go without asking. */
export function PrivacyView({
  disclosures,
  standing,
  error,
  onRevoke,
}: {
  disclosures: Disclosure[];
  standing: StandingApproval[];
  error?: string;
  onRevoke: (standingId: string) => void;
}) {
  return (
    <article aria-label="Privacy Status" className="mx-auto w-full max-w-[70ch] p-4 text-ink">
      <h2 className="m-0 mb-2 text-lg font-semibold">Always allowed</h2>
      {standing.length === 0 ? (
        <p className="m-0 mb-6 text-muted">No tool is allowed without asking.</p>
      ) : (
        <ul aria-label="Always allowed" className="m-0 mb-6 list-none space-y-2 p-0">
          {standing.map((approval) => (
            <li key={approval.standingId} className="flex flex-wrap items-center gap-3 rounded-sm border border-line p-3">
              <span className="min-w-0 flex-1 break-words">
                {approval.connector} · {approval.tool}
                <span className="block text-sm text-muted">Granted {approval.grantedAt.slice(0, 10)}. Applies to any arguments.</span>
              </span>
              <button
                type="button"
                onClick={() => onRevoke(approval.standingId)}
                aria-label={`Revoke ${approval.connector} ${approval.tool}`}
                className="cursor-pointer rounded-md border border-line bg-page px-3 py-2 text-ink hover:bg-crust"
              >
                Revoke
              </button>
            </li>
          ))}
        </ul>
      )}
      {error && (
        <p role="alert" className="m-0 mb-4 break-words">
          {error}
        </p>
      )}
      <h2 className="m-0 mb-2 text-lg font-semibold">Sent to Connectors</h2>
      {disclosures.length === 0 ? (
        <p className="m-0 text-muted">Nothing has left this machine.</p>
      ) : (
        <ul aria-label="Disclosures" className="m-0 list-none space-y-3 p-0 text-sm text-muted">
          {disclosures.map((disclosure) => (
            <li key={disclosure.disclosureId} className="rounded-sm border border-line p-3">
              <DisclosureEntry disclosure={disclosure} />
            </li>
          ))}
        </ul>
      )}
    </article>
  );
}
