/**
 * The seam between the capture buffer and whatever carries a batch to the
 * backend. The buffer knows this interface and nothing about HTTP; the
 * adapter over the generated Wirespec types satisfies it.
 *
 * Foundation. The buffer's behaviour outlives the client (ADR-0009).
 */

export type MessageId = string;
export type SessionId = string;
export type ClientGroupRef = string;

/** An utterance the backend has not yet acknowledged. */
export interface Capture {
  messageId: MessageId;
  /** When the user produced it on the device, not when it was sent. */
  authoredAt: string;
  text: string;
  sessionId?: SessionId;
  clientGroupRef?: ClientGroupRef;
}

export interface Batch {
  sessionId?: SessionId;
  clientGroupRef?: ClientGroupRef;
  messages: { messageId: MessageId; authoredAt: string; text: string }[];
}

export interface Receipt {
  sessionId: SessionId;
  accepted: MessageId[];
}

export interface Message {
  messageId: MessageId;
  authoredAt: string;
  text: string;
  role: "user" | "assistant";
  /** Present on an assistant message: the user messages it answers. */
  answers?: MessageId[];
  /** Present on an assistant message: the earlier Facts the reply was given. */
  recalled?: RecalledFact[];
}

export interface RecalledFact {
  /** When the Fact became true. */
  validFrom: string;
  statement: string;
}

export interface SessionView {
  sessionId: SessionId;
  openedAt: string;
  closedAt?: string;
  /** The Thread the backend assigned, once it has read a message. */
  thread?: string;
  /** The name the first Extraction gave the Session. */
  title?: string;
  messages: Message[];
}

/** A Session as the Sessions panel lists it. */
export interface SessionSummary {
  sessionId: SessionId;
  openedAt: string;
  closedAt?: string;
  title?: string;
  thread?: string;
}

/** One page of the Audit Export. Other pages link to it as `[[title]]`. */
export interface AuditPage {
  path: string;
  title: string;
  markdown: string;
}

export type ModelFit = "PERFECT" | "GOOD" | "MARGINAL" | "TOO_TIGHT";

/** One catalog model in the form the backend serves. */
export interface ModelOption {
  rank: number;
  name: string;
  /** The name `make serve` takes. */
  serveName: string;
  license: string;
  sizeBytes: number;
  /** What must fit in the GPU budget. */
  neededBytes: number;
  fit: ModelFit;
  /** The experts of a mixture-of-experts model sit in system RAM and are not counted in neededBytes. */
  expertsOnCpu: boolean;
  recommended: boolean;
  onDisk: boolean;
  running: boolean;
}

/** The machine the model server runs on, and which catalog models fit it. */
export interface ModelsOverview {
  machine: { description: string; memoryBytes: number; gpuBudgetBytes: number };
  contextTokens: number;
  /** The model `make serve` was started with, also when it is not in the catalog. */
  running?: string;
  /** The backend can switch the running model itself (the Mac's oMLX), so the Models page offers Use. */
  switchable: boolean;
  models: ModelOption[];
}

/** The meters of one reply (docs/spec/streaming.md). */
export interface ReplyStats {
  /** The model input: the backend's estimate until the model reports its own count at "done". */
  promptTokens: number;
  completionTokens: number;
  /** The context window Context Assembly fills. */
  window: number;
  /** Counted from the first token: a cold model loading does not count against the speed. */
  tokensPerSecond: number;
}

/**
 * One event of a reply the model is writing. "snapshot": the reply so far, on (re)connecting mid-reply. "delta": the
 * next piece, to append. "done": the stored reply, whole. "failed": the reply failed and what streamed of it is void.
 */
export interface ReplyUpdate {
  kind: "snapshot" | "delta" | "done" | "failed";
  /** The user messages the reply answers. */
  answers: MessageId[];
  text: string;
  stats: ReplyStats;
}

/**
 * Thrown when the backend could not be reached. The client knows the request
 * failed, never why: a sleeping laptop, Tailscale down and airplane mode are
 * indistinguishable from here, and the surface must not claim otherwise.
 */
export class Unreachable extends Error {}

/**
 * The backend answered, but rejected the request (400/404 with a Problem
 * body). Distinct from Unreachable: the backend was there and had something
 * to say.
 */
export class BackendRejected extends Error {
  constructor(
    readonly code: string,
    description?: string,
  ) {
    super(description ?? code);
  }
}

export interface Transport {
  postMessages(batch: Batch): Promise<Receipt>;
  /** The user opens a Session (ADR 0011). An Onboarding Session starts with the assistant's opening Message. */
  openSession(onboarding: boolean): Promise<SessionView>;
  /** Every Session the user said something in, open and closed, newest first. */
  listSessions(): Promise<SessionSummary[]>;
  getSession(id: SessionId): Promise<SessionView>;
  closeSession(id: SessionId): Promise<SessionView>;
  /** The Notebook's Session log, as markdown. */
  getNotebook(): Promise<string>;
  /** Every page of the Audit Export. The first is the index. */
  getAudit(): Promise<[AuditPage, ...AuditPage[]]>;
  /** The machine's memory and how well each catalog model fits it. */
  getModels(): Promise<ModelsOverview>;
  /** Make the backend serve this model. Rejected with the backend's reason when it cannot. */
  chooseModel(serveName: string): Promise<ModelsOverview>;
}
