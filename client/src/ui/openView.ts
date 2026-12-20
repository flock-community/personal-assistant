import type { AuditPage, Disclosure, HarnessView, NotebookReading, StandingApproval } from "../capture/port";

export type OpenView =
  | { kind: "mail" }
  | { kind: "tasks" }
  | { kind: "calendar" }
  | { kind: "scheduled" }
  | { kind: "features"; shown?: string }
  | { kind: "settings"; view?: HarnessView; error?: string }
  | { kind: "privacy"; disclosures: Disclosure[]; standing: StandingApproval[]; error?: string }
  | { kind: "erase"; key: number; request: string }
  | { kind: "audit"; data: [AuditPage, ...AuditPage[]] }
  | { kind: "notebook"; data: NotebookReading };
