import type { AuditPage, Disclosure, HarnessView, NotebookReading, StandingApproval } from "../capture/port";

export type OpenView =
  | { kind: "mail" }
  | { kind: "tasks" }
  | { kind: "calendar" }
  | { kind: "scheduled" }
  | { kind: "agents" }
  | { kind: "decisions" }
  | { kind: "features"; shown?: string }
  | { kind: "settings"; view?: HarnessView; error?: string }
  // loadError: the read behind the view failed; without it and without data the view is still loading.
  | { kind: "privacy"; disclosures?: Disclosure[]; standing?: StandingApproval[]; error?: string; loadError?: string }
  | { kind: "erase"; key: number; request: string }
  | { kind: "audit"; data?: [AuditPage, ...AuditPage[]]; loadError?: string }
  | { kind: "notebook"; data?: NotebookReading; loadError?: string };
