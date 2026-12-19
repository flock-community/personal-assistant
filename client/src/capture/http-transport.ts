/**
 * The adapter over the generated Wirespec client. Maps generated wire types
 * to the port's types (port.ts) at this boundary; nothing above this file
 * knows the wire shape.
 *
 * Foundation. Outlives this client slice (ADR 0009), same as port.ts.
 */

import type { Wirespec } from "../generated/Wirespec";
import { client as wirespecClient } from "../generated/Client";
import { toShortfall } from "./reply-stream";
import type {
  AssistantMessage,
  Attachment as WireAttachment,
  CalendarEvent as WireCalendarEvent,
  CalendarInfo as WireCalendarInfo,
  HarnessSettings as WireHarnessSettings,
  HarnessView as WireHarnessView,
  MailVerdictView as WireMailVerdict,
  Message as WireMessage,
  ModeCatalog as WireModeCatalog,
  ModelList as WireModelList,
  Session as WireSession,
  SessionSummary as WireSessionSummary,
  Round as WireRound,
  SyncView as WireSyncView,
  FeatureView as WireFeatureView,
  FeatureProblem as WireFeatureProblem,
  TranscriptionView as WireTranscriptionView,
  UserMessageInput,
  VaultSetting,
} from "../generated/model/index";
import {
  BackendRejected,
  FeatureQuestionAsked,
  type FeatureFieldInput,
  type FeatureView,
  type MailAssist,
  type MailActOutcome,
  type MailProposal,
  type MailDraft,
  type MailVerdict,
  ServerFailed,
  Unreachable,
  attachmentUrl,
  type AnswerResult,
  type AttachmentInfo,
  type PendingAttachment,
  type ApprovalChoice,
  type ApprovalDecision,
  type ApprovalId,
  type ApprovalRequest,
  type AuditPage,
  type Batch,
  type CalendarDraft,
  type CalendarEvent,
  type CalendarInfo,
  type CalendarListing,
  type EventDraft,
  type IcsCalendar,
  type Disclosure,
  type ErasableFact,
  type ErasedEverything,
  type HarnessValues,
  type HarnessView,
  type MailLabelListing,
  type MailListing,
  type MailMessage,
  type MailRunReport,
  type MailRunTask,
  type MessageId,
  type ModeCatalog,
  type ModelHealth,
  type ModelList,
  type Project,
  type NotebookReading,
  type RelatedPages,
  type RelationSummary,
  type StandingApproval,
  type Receipt,
  type SessionId,
  type SessionSummary,
  type SessionView,
  type SyncSettings,
  type SyncView,
  type Message,
  type Subtask,
  type Task,
  type RoundRunResult,
  type RoundStatus,
  type RoundSummary,
  type Transport,
  type VaultView,
  type SpeechInstall,
  type SpeechServer,
  type TranscriptionView,
  type TaskBase,
} from "./port";

const encoder = new TextEncoder();
const decoder = new TextDecoder();

// Path and query values are bare text: JSON.stringify on a string adds quotes, so GET /sessions/{id} would request
// /sessions/%22s-1%22.
const toText = (value: unknown): string => (typeof value === "string" ? value : JSON.stringify(value));
const fromText = (raw: string): never => {
  try {
    return JSON.parse(raw) as never;
  } catch {
    return raw as never;
  }
};

const serialization: Wirespec.Serialization = {
  serializeBody: (value, type) => (type === "Uint8Array" ? (value as Uint8Array) : encoder.encode(JSON.stringify(value))),
  // A 204 has an empty body.
  deserializeBody: (raw) => (raw.length === 0 ? undefined : JSON.parse(decoder.decode(raw))) as never,
  serializePath: toText,
  deserializePath: (raw, type) => (type === "string" ? raw : fromText(raw)) as never,
  serializeParam: (value) => [toText(value)],
  deserializeParam: (values, type) => (type === "string" ? values[0] : fromText(values[0] ?? "")) as never,
};

function toAttachmentInfo(attachment: WireAttachment): AttachmentInfo {
  return {
    attachmentId: attachment.attachmentId,
    name: attachment.name,
    mediaType: attachment.mediaType,
    size: attachment.size,
    kind: attachment.kind,
  };
}

// The wire sends an absent optional field as null.
function toCalendarEvent(event: WireCalendarEvent): CalendarEvent {
  return { ...event, location: event.location ?? undefined, notes: event.notes ?? undefined, attendees: event.attendees ?? undefined };
}

function toCalendarInfo(info: WireCalendarInfo): CalendarInfo {
  return { ...info, colour: info.colour ?? undefined, extension: info.extension ?? undefined };
}

function isAssistantMessage(message: WireMessage): message is AssistantMessage {
  return message.role === "ASSISTANT";
}

function toMessage(message: WireMessage): Message {
  return isAssistantMessage(message)
    ? {
        messageId: message.messageId,
        authoredAt: message.authoredAt,
        text: message.text,
        role: "assistant",
        answers: message.answers,
        recalled: message.recalled,
        links: message.links,
      }
    : {
        messageId: message.messageId,
        authoredAt: message.authoredAt,
        text: message.text,
        role: "user",
        mode: message.mode ?? undefined,
        ...(message.attachments?.length ? { attachments: message.attachments.map(toAttachmentInfo) } : {}),
        ...(message.interrupted ? { interrupted: true } : {}),
      };
}

// The backend sends an absent optional field as null, where the wire types say undefined.
function toSessionSummary(session: WireSession | WireSessionSummary): Omit<SessionSummary, "lastActivityAt"> {
  return {
    sessionId: session.sessionId,
    openedAt: session.openedAt,
    closedAt: session.closedAt ?? undefined,
    thread: session.thread ?? undefined,
    title: session.title ?? undefined,
  };
}

function toSessionView(session: WireSession): SessionView {
  return {
    ...toSessionSummary(session),
    messages: session.messages.map(toMessage),
    mail: session.mail ? { mailId: session.mail.mailId ?? undefined } : undefined,
  };
}

function toModelList(list: WireModelList): ModelList {
  return { current: list.current ?? undefined, available: list.available };
}

const snake = (name: string) => name.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`);
const camel = (name: string) => name.replace(/_([a-z0-9])/g, (_, letter: string) => letter.toUpperCase());

/** The contract nests the settings as config.toml does, in camelCase; the client keys them as config.toml does. */
export function flattenHarness(settings: WireHarnessSettings): HarnessValues {
  const values: HarnessValues = {};
  const walk = (node: object, prefix: string) => {
    for (const [name, value] of Object.entries(node)) {
      const key = prefix ? `${prefix}.${snake(name)}` : snake(name);
      if (value !== null && typeof value === "object") walk(value, key);
      else if (value !== null && value !== undefined) values[key] = value as boolean | number | string;
    }
  };
  walk(settings, "");
  return values;
}

export function nestHarness(values: HarnessValues): WireHarnessSettings {
  const root: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(values)) {
    const path = key.split(".").map(camel);
    let node = root;
    for (const part of path.slice(0, -1)) node = (node[part] ??= {}) as Record<string, unknown>;
    node[path[path.length - 1]!] = value;
  }
  return root as WireHarnessSettings;
}

// The backend sends an absent authDomain as null.
function toVerdict(verdict: WireMailVerdict): MailVerdict {
  return { ...verdict, authDomain: verdict.authDomain ?? undefined };
}

function toRoundSummary(r: WireRound): RoundSummary {
  return { outcome: r.outcome, endedAt: r.endedAt, notes: r.notes, tasks: r.tasks, events: r.events, mails: r.mails };
}

function toVaultView(setting: VaultSetting): VaultView {
  return {
    path: setting.path ?? undefined,
    writableFolder: setting.writableFolder,
    source: setting.source,
    available: setting.available,
  };
}

function toTranscriptionView(view: WireTranscriptionView): TranscriptionView {
  const install = view.install;
  const installState: SpeechInstall =
    install.state === "program"
      ? { state: "program" }
      : install.state === "model"
        ? { state: "model", model: install.model ?? "", doneBytes: install.doneBytes ?? 0, totalBytes: install.totalBytes ?? 0 }
        : install.state === "failed"
          ? { state: "failed", problem: install.problem ?? "The install stopped." }
          : { state: "idle" };
  return {
    enabled: view.enabled,
    model: view.model,
    idleMinutes: view.idleMinutes,
    program: view.program ?? undefined,
    installer: view.installer ?? undefined,
    models: view.models,
    server: view.server as SpeechServer,
    serverModel: view.serverModel ?? undefined,
    install: installState,
  };
}

/** The backend sends an absent value as null; the client's types leave it out. */
function withoutNulls<T>(value: T): T {
  if (value === null) return undefined as T;
  if (Array.isArray(value)) return value.map(withoutNulls) as T;
  if (typeof value === "object") {
    return Object.fromEntries(Object.entries(value as object).map(([key, item]) => [key, withoutNulls(item)])) as T;
  }
  return value;
}

function toFeatureView(view: WireFeatureView): FeatureView {
  return withoutNulls(view) as FeatureView;
}

/** A refusal of a Feature: a question to answer, or a Problem. */
function featureRefused(body: WireFeatureProblem | { code: string; description?: string | null }): never {
  const problem = withoutNulls(body) as { code: string; description?: string; question?: FeatureQuestionAsked["question"] };
  if (problem.code === "question" && problem.question) throw new FeatureQuestionAsked(problem.question);
  throw new BackendRejected(problem.code, problem.description);
}

function toSyncView(view: WireSyncView): SyncView {
  return { ...view, syncedAt: view.syncedAt ?? undefined, problem: view.problem ?? undefined };
}

function toHarnessView(view: WireHarnessView): HarnessView {
  return {
    settings: flattenHarness(view.settings),
    defaults: flattenHarness(view.defaults),
    overridden: view.overridden,
    atRestart: view.atRestart,
    restartPending: view.restartPending,
    fixed: view.fixed.map((fixed) => ({ key: fixed.key, value: fixed.value ?? undefined })),
    secrets: view.secrets.map(({ name, source, set }) => ({ name, source, set })),
    unreachable: view.unreachable,
  };
}

// The backend sends an absent builtIn as null.
function toModeCatalog(catalog: WireModeCatalog): ModeCatalog {
  return { ...catalog, modes: catalog.modes.map((mode) => ({ ...mode, builtIn: mode.builtIn ?? undefined })) };
}

function toUserMessage(message: Batch["messages"][number]): UserMessageInput {
  return {
    messageId: message.messageId,
    authoredAt: message.authoredAt,
    text: message.text,
    mode: message.mode,
    attachments: message.attachments?.map((a) => ({ attachmentId: a.attachmentId })),
  };
}

/** The generated client sends a body as text, so the upload is a plain fetch with the file as its body. */
async function upload(attachment: PendingAttachment): Promise<AttachmentInfo> {
  let response: Response;
  try {
    response = await fetch(attachmentUrl(attachment.attachmentId), {
      method: "PUT",
      headers: {
        "Content-Type": attachment.mediaType || "application/octet-stream",
        "Attachment-Name": encodeURIComponent(attachment.name),
      },
      body: attachment.blob,
    });
  } catch {
    throw new Unreachable();
  }
  if (response.status >= 500) throw new Unreachable();
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    throw response.ok ? new Unreachable() : new BackendRejected(`http-${response.status}`);
  }
  if (response.ok) return toAttachmentInfo(body as WireAttachment);
  const problem = body as { code?: string; description?: string | null };
  throw new BackendRejected(problem.code ?? `http-${response.status}`, problem.description ?? undefined);
}

/**
 * Speech recorded in a conversation, transcribed by Whisper on the laptop (ADR 0061). A plain fetch, as for an upload.
 * A 503 is a Problem the user reads (switched off, or the server did not answer), not an unreachable backend.
 */
async function transcribeSpeech(wav: Blob): Promise<string> {
  let response: Response;
  try {
    response = await fetch("/transcriptions", { method: "POST", headers: { "Content-Type": "audio/wav" }, body: wav });
  } catch {
    throw new Unreachable();
  }
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    throw response.ok || response.status >= 502 ? new Unreachable() : new BackendRejected(`http-${response.status}`);
  }
  if (response.ok) return (body as { text: string }).text;
  const problem = body as { code?: string; description?: string | null };
  throw new BackendRejected(problem.code ?? `http-${response.status}`, problem.description ?? undefined);
}

function problemCode(body: string): unknown {
  try {
    return (JSON.parse(body) as { code?: unknown }).code;
  } catch {
    return undefined;
  }
}

async function send(request: Wirespec.RawRequest): Promise<Wirespec.RawResponse> {
  const query = new URLSearchParams(
    Object.entries(request.queries).flatMap(([name, values]) => values.map((value) => [name, value])),
  ).toString();
  const url = `/${request.path.join("/")}${query ? `?${query}` : ""}`;
  let response: Response;
  try {
    response = await fetch(url, {
      method: request.method,
      headers: Object.fromEntries(Object.entries(request.headers).map(([name, values]) => [name, values.join(", ")])),
      body: request.body && decoder.decode(request.body),
    });
  } catch {
    // A dead socket, DNS failure, CORS rejection or a client-side abort all
    // throw here. None of them tell us anything the backend said, so all of
    // them are Unreachable.
    throw new Unreachable();
  }
  // A 5xx says the request failed, not what the backend thinks of it: a
  // proxy in front of a sleeping laptop answers 502. The contract declares
  // no other 5xx, so the generated client would throw a plain Error on one.
  let body: string;
  try {
    body = await response.text();
  } catch {
    // The answer was cut off: we cannot tell what the backend did.
    throw new Unreachable();
  }
  if (response.status === 500 && body !== "") throw new ServerFailed();
  if (response.status >= 500 && response.status !== 503) throw new Unreachable();
  // The one 5xx the contract declares: the mail assist endpoints' 503 model-unavailable, which the backend itself
  // answers. Any other 503 is still Unreachable.
  if (response.status === 503 && problemCode(body) !== "model-unavailable") throw new Unreachable();
  return { statusCode: response.status, headers: {}, body: encoder.encode(body) };
}

const api = wirespecClient(serialization, { transport: send });

/** The backend writes an absent mailQuery as null. */
function toRelation(relation: RelationSummary): RelationSummary {
  return { ...relation, mailQuery: relation.mailQuery ?? undefined };
}

/**
 * The generated client throws a plain Error on a status the contract does not
 * declare, and JSON.parse throws on a body that is not JSON. Both mean the
 * backend answered, but not with this endpoint: a build from before it
 * existed, or a dev server that does not proxy the route.
 */
async function answered<T>(call: () => Promise<T>): Promise<T> {
  try {
    return await call();
  } catch (error) {
    if (error instanceof Unreachable || error instanceof BackendRejected) throw error;
    throw new BackendRejected("unexpected-response", error instanceof Error ? error.message : String(error));
  }
}

function toDecision(decision: { approvalId: ApprovalId; status: ApprovalDecision["status"]; choice?: ApprovalChoice | null; reason?: string | null }): ApprovalDecision {
  return { approvalId: decision.approvalId, status: decision.status, choice: decision.choice ?? undefined, reason: decision.reason ?? undefined };
}

export function httpTransport(): Transport {
  return {
    async postMessages(batch: Batch): Promise<Receipt> {
      const response = await api.postMessages({
        body: {
          sessionId: batch.sessionId,
          clientGroupRef: batch.clientGroupRef,
          messages: batch.messages.map(toUserMessage),
        },
      });
      if (response.status === 200) {
        return response.body;
      }
      throw new BackendRejected(response.body.code, response.body.description);
    },

    uploadAttachment: upload,

    async openSession(onboarding: boolean): Promise<SessionView> {
      const response = await api.openSession({ body: { onboarding } });
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listSessions(): Promise<SessionSummary[]> {
      return (await answered(() => api.listSessions())).body.map((session) => ({
        ...toSessionSummary(session),
        lastActivityAt: session.lastActivityAt,
      }));
    },

    async getSession(id: SessionId): Promise<SessionView> {
      const response = await api.getSession({ id });
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async closeSession(id: SessionId): Promise<SessionView> {
      const response = await api.closeSession({ id });
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getNotebook(): Promise<NotebookReading> {
      const { markdown, pages } = (await answered(() => api.getNotebook())).body;
      return { markdown, pages: pages.map((page) => ({ ...page, mailQuery: page.mailQuery ?? undefined })) };
    },

    async getAudit(): Promise<[AuditPage, ...AuditPage[]]> {
      const [index, ...rest] = (await answered(() => api.getAudit())).body.pages;
      if (!index) throw new Error("The Audit Export has no index page");
      return [index, ...rest];
    },

    async listPendingApprovals(): Promise<ApprovalRequest[]> {
      return (await answered(() => api.listPendingApprovals())).body;
    },

    async answerApproval(id: ApprovalId, choice: ApprovalChoice, reason?: string): Promise<AnswerResult> {
      const response = await answered(() => api.answerApproval({ id, body: { choice, reason } }));
      if (response.status === 200) return { decision: toDecision(response.body), alreadyRecorded: false };
      if (response.status === 409) return { decision: toDecision(response.body), alreadyRecorded: true };
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listStandingApprovals(): Promise<StandingApproval[]> {
      return (await answered(() => api.listStandingApprovals())).body;
    },

    async revokeStandingApproval(id: ApprovalId): Promise<void> {
      const response = await answered(() => api.revokeStandingApproval({ id }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async listDisclosures(): Promise<Disclosure[]> {
      return (await answered(() => api.listDisclosures())).body;
    },

    async eraseDisclosure(id: string): Promise<void> {
      const response = await answered(() => api.eraseDisclosure({ id }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async findFacts(request: string): Promise<ErasableFact[]> {
      const response = await answered(() => api.findFacts({ body: { request } }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      return response.body.map((fact) => ({ ...fact, validTo: fact.validTo ?? undefined }));
    },

    async eraseFacts(factIds: string[]): Promise<string[]> {
      const response = await answered(() => api.eraseFacts({ body: { factIds } }));
      if (response.status === 200) return response.body.erased;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async eraseEverything(confirmation: string, vaultNotes = false): Promise<ErasedEverything> {
      const response = await answered(() => api.eraseEverything({ body: { confirmation, vaultNotes } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listRelations(): Promise<RelationSummary[]> {
      return (await answered(() => api.listRelations())).body.map(toRelation);
    },

    async relationFacts(relationId: string): Promise<ErasableFact[]> {
      const response = await answered(() => api.relationFacts({ id: relationId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      return response.body.map((fact) => ({ ...fact, validTo: fact.validTo ?? undefined }));
    },

    async eraseRelation(relationId: string, factIds: string[]): Promise<string[]> {
      const response = await answered(() => api.eraseRelation({ id: relationId, body: { factIds } }));
      if (response.status === 200) return response.body.erased;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async renameRelation(relationId: string, name: string): Promise<void> {
      const response = await answered(() => api.renameRelation({ id: relationId, body: { name } }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async addRelationAddress(relationId: string, address: string): Promise<RelationSummary> {
      const response = await answered(() => api.addRelationAddress({ id: relationId, address: encodeURIComponent(address) }));
      if (response.status === 200) return toRelation(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeRelationAddress(relationId: string, address: string): Promise<RelationSummary> {
      const response = await answered(() => api.removeRelationAddress({ id: relationId, address: encodeURIComponent(address) }));
      if (response.status === 200) return toRelation(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listProjects(): Promise<Project[]> {
      return (await answered(() => api.listProjects())).body;
    },

    async createProject(title: string, description: string): Promise<Project> {
      const response = await answered(() => api.createProject({ body: { title, description } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editProject(projectId: string, title: string, description: string): Promise<Project> {
      const response = await answered(() => api.editProject({ id: projectId, body: { title, description } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteProject(projectId: string): Promise<void> {
      const response = await answered(() => api.deleteProject({ id: projectId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async moveProject(projectId: string, position: number): Promise<Project[]> {
      const response = await answered(() => api.moveProject({ id: projectId, body: { position } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listTasks(): Promise<Task[]> {
      return (await answered(() => api.listTasks())).body;
    },

    async createTask(projectId: string | undefined, title: string, description: string, due?: string): Promise<Task> {
      const response = await answered(() => api.createTask({ body: { title, description, projectId, due } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async moveTask(taskId: string, position: number): Promise<Task[]> {
      const response = await answered(() => api.moveTask({ id: taskId, body: { position } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async assignTask(taskId: string, projectId: string | undefined): Promise<Task> {
      const response = await answered(() => api.assignTask({ id: taskId, body: { projectId } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editTask(taskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Task> {
      const response = await answered(() => api.editTask({ id: taskId, body: { title, description, due, base: base && { ...base, due: base.due } } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteTask(taskId: string): Promise<void> {
      const response = await answered(() => api.deleteTask({ id: taskId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async setTaskDone(taskId: string, done: boolean): Promise<Task> {
      const response = await answered(() => api.setTaskDone({ id: taskId, body: { done } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listArchivedTasks(): Promise<Task[]> {
      return (await answered(() => api.listArchivedTasks())).body;
    },

    async archiveProject(projectId: string, archived: boolean): Promise<Project> {
      const response = await answered(() => api.archiveProject({ id: projectId, body: { archived } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listSubtasks(): Promise<Subtask[]> {
      return (await answered(() => api.listSubtasks())).body;
    },

    async createSubtask(taskId: string, title: string, description: string, due?: string): Promise<Subtask> {
      const response = await answered(() => api.createSubtask({ id: taskId, body: { title, description, due, base: undefined } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editSubtask(subtaskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Subtask> {
      const response = await answered(() => api.editSubtask({ id: subtaskId, body: { title, description, due, base: base && { ...base, due: base.due } } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async dismissReplacedTask(taskId: string): Promise<Task> {
      const response = await answered(() => api.dismissReplaced({ id: taskId }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async dismissReplacedSubtask(subtaskId: string): Promise<Subtask> {
      const response = await answered(() => api.dismissReplacedSubtask({ id: subtaskId }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async setSubtaskDone(subtaskId: string, done: boolean): Promise<Subtask> {
      const response = await answered(() => api.setSubtaskDone({ id: subtaskId, body: { done } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async moveSubtask(subtaskId: string, position: number): Promise<Subtask[]> {
      const response = await answered(() => api.moveSubtask({ id: subtaskId, body: { position } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteSubtask(subtaskId: string): Promise<void> {
      const response = await answered(() => api.deleteSubtask({ id: subtaskId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async getAssistantName(): Promise<string> {
      return (await answered(() => api.getAssistant())).body.name;
    },

    async renameAssistant(name: string): Promise<string> {
      const response = await answered(() => api.renameAssistant({ body: { name } }));
      if (response.status === 200) return response.body.name;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listModels(): Promise<ModelList> {
      const response = await answered(() => api.listModels());
      if (response.status === 200) return toModelList(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async switchModel(name: string): Promise<ModelList> {
      const response = await answered(() => api.switchModel({ body: { name } }));
      if (response.status === 200) return toModelList(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getModelHealth(): Promise<ModelHealth> {
      const { body } = await answered(() => api.getModelHealth());
      return { shortfall: body.shortfall ? toShortfall(body.shortfall) : undefined, waiting: body.waiting };
    },

    async retryReply(sessionId: SessionId, answers: MessageId[]): Promise<MessageId[]> {
      const response = await answered(() => api.retryReply({ id: sessionId, body: { answers } }));
      if (response.status === 200) return response.body.accepted;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async cancelReply(sessionId: SessionId): Promise<void> {
      await answered(() => api.cancelReply({ id: sessionId }));
    },

    async getCalendar(from?: string, to?: string): Promise<CalendarListing> {
      const response = await answered(() => api.getCalendar({ from, to }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      const { body } = response;
      return {
        configured: body.configured,
        events: body.events?.map(toCalendarEvent) ?? undefined,
      };
    },

    async listCalendars(): Promise<CalendarInfo[]> {
      return (await answered(() => api.listCalendars())).body.map(toCalendarInfo);
    },

    async createCalendar(draft: CalendarDraft): Promise<CalendarInfo> {
      const response = await answered(() => api.createCalendar({ body: { ...draft, colour: draft.colour, assistantReads: draft.assistantReads } }));
      if (response.status === 200) return toCalendarInfo(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editCalendar(id: string, draft: CalendarDraft): Promise<CalendarInfo> {
      const response = await answered(() => api.editCalendar({ id: encodeURIComponent(id), body: { ...draft, colour: draft.colour, assistantReads: draft.assistantReads } }));
      if (response.status === 200) return toCalendarInfo(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteCalendar(id: string): Promise<void> {
      const response = await answered(() => api.deleteCalendar({ id: encodeURIComponent(id) }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async createEvent(draft: EventDraft): Promise<CalendarEvent> {
      const response = await answered(() => api.createEvent({ body: { ...draft, location: draft.location, notes: draft.notes } }));
      if (response.status === 200) return toCalendarEvent(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editEvent(id: string, draft: EventDraft): Promise<CalendarEvent> {
      const response = await answered(() => api.editEvent({ id: encodeURIComponent(id), body: { ...draft, location: draft.location, notes: draft.notes } }));
      if (response.status === 200) return toCalendarEvent(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteEvent(id: string): Promise<void> {
      const response = await answered(() => api.deleteEvent({ id: encodeURIComponent(id) }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async listIcsCalendars(): Promise<IcsCalendar[]> {
      return (await answered(() => api.listIcsCalendars())).body;
    },

    async addIcsCalendar(name: string, address: string): Promise<IcsCalendar> {
      const response = await answered(() => api.addIcsCalendar({ body: { name, address } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeIcsCalendar(id: string): Promise<void> {
      const response = await answered(() => api.removeIcsCalendar({ id: encodeURIComponent(id) }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async listMail(query: string, after?: string): Promise<MailListing> {
      const response = await answered(() => api.listMail({ q: query.trim() === "" ? undefined : query, after }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      const { body } = response;
      return { configured: body.configured, messages: body.messages, next: body.next ?? undefined, capped: body.capped };
    },

    async listMailDrafts(after?: string): Promise<MailListing> {
      const { body } = await answered(() => api.listMailDrafts({ after }));
      return { configured: body.configured, messages: body.messages, next: body.next ?? undefined, capped: body.capped };
    },

    async listMailLabels(): Promise<MailLabelListing> {
      const response = await answered(() => api.listMailLabels());
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      return response.body;
    },

    async getMail(id: string): Promise<MailMessage | undefined> {
      const response = await answered(() => api.getMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return response.body;
      if (response.status === 404) return undefined;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async relatedPages(id: string): Promise<RelatedPages> {
      const response = await answered(() => api.relatedMailPages({ id: encodeURIComponent(id) }));
      if (response.status === 200) {
        const { address, relationId, name, unconfirmed } = response.body.sender;
        return {
          pages: response.body.pages,
          sender: { address: address ?? undefined, relationId: relationId ?? undefined, name: name ?? undefined, unconfirmed },
        };
      }
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getMailAssist(id: string): Promise<MailAssist> {
      const { body } = await answered(() => api.getMailAssist({ id: encodeURIComponent(id) }));
      return {
        summary: body.summary ?? undefined,
        verdict: body.verdict ? toVerdict(body.verdict) : undefined,
        draft: body.draft ?? undefined,
        proposal: body.proposal ?? undefined,
        summaryFailure: body.summaryFailure ?? undefined,
        verdictFailure: body.verdictFailure ?? undefined,
      };
    },

    async summarizeMail(id: string): Promise<string> {
      const response = await answered(() => api.summarizeMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return response.body.summary;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async checkMail(id: string): Promise<MailVerdict> {
      const response = await answered(() => api.checkMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return toVerdict(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async reviseMailDraft(id: string, current?: string, instruction?: string): Promise<string> {
      const response = await answered(() => api.reviseMailDraft({ id: encodeURIComponent(id), body: { current, instruction } }));
      if (response.status === 200) return response.body.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async saveMailDraft(id: string, body: string): Promise<MailDraft> {
      const response = await answered(() => api.saveMailDraft({ id: encodeURIComponent(id), body: { body } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteMailDraft(id: string): Promise<void> {
      await answered(() => api.deleteMailDraft({ id: encodeURIComponent(id) }));
    },

    async discussMail(id: string): Promise<SessionView> {
      const response = await answered(() => api.discussMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async proposeMailAct(id: string): Promise<MailProposal> {
      const response = await answered(() => api.proposeMailAct({ id: encodeURIComponent(id) }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async archiveMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      const response = await answered(() => api.archiveMail({ id: encodeURIComponent(id), body: { choice } }));
      if (response.status === 200) return withoutNulls(response.body) as MailActOutcome;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async unarchiveMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      const response = await answered(() => api.unarchiveMail({ id: encodeURIComponent(id), body: { choice } }));
      if (response.status === 200) return withoutNulls(response.body) as MailActOutcome;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async reportSpamMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      const response = await answered(() => api.reportSpam({ id: encodeURIComponent(id), body: { choice } }));
      if (response.status === 200) return withoutNulls(response.body) as MailActOutcome;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async unreportSpamMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      const response = await answered(() => api.unreportSpam({ id: encodeURIComponent(id), body: { choice } }));
      if (response.status === 200) return withoutNulls(response.body) as MailActOutcome;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async runMailInbox(): Promise<MailRunReport> {
      const response = await answered(() => api.runMailInbox());
      if (response.status === 202) return withoutNulls(response.body) as MailRunReport;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getMailRun(): Promise<MailRunReport | undefined> {
      const response = await answered(() => api.getMailRun());
      if (response.status === 200) return withoutNulls(response.body) as MailRunReport;
      return undefined; // 404 mail-run-not-found: no run yet
    },

    async closeMailRunRow(id: string, closed: "KEPT" | "SKIPPED"): Promise<MailRunReport> {
      const response = await answered(() => api.closeMailRunRow({ id: encodeURIComponent(id), body: { closed } }));
      if (response.status === 200) return withoutNulls(response.body) as MailRunReport;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async applyMailRunRow(id: string, tasks: MailRunTask[]): Promise<MailRunReport> {
      const response = await answered(() => api.applyMailRunRow({ id: encodeURIComponent(id), body: { tasks: tasks.map((task) => ({ ...task, due: task.due })) } }));
      if (response.status === 200) return withoutNulls(response.body) as MailRunReport;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async undoMailRunRow(id: string): Promise<MailRunReport> {
      const response = await answered(() => api.undoMailRunRow({ id: encodeURIComponent(id) }));
      if (response.status === 200) return withoutNulls(response.body) as MailRunReport;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async informMailRunRow(id: string, note: string, text: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      const response = await answered(() => api.informMailRunRow({ id: encodeURIComponent(id), body: { note, text, choice } }));
      if (response.status === 200) return withoutNulls(response.body) as MailActOutcome;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async undoInformMailRunRow(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      const response = await answered(() => api.undoInformMailRunRow({ id: encodeURIComponent(id), body: { choice } }));
      if (response.status === 200) return withoutNulls(response.body) as MailActOutcome;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeSessionMail(id: SessionId): Promise<SessionView> {
      const response = await answered(() => api.removeSessionMail({ id }));
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getModes(): Promise<ModeCatalog> {
      return toModeCatalog((await answered(() => api.getModes())).body);
    },

    async saveModes(catalog: ModeCatalog): Promise<ModeCatalog> {
      const { promptLimit: _promptLimit, ...input } = catalog;
      const body = {
        ...input,
        modes: input.modes.map(({ builtIn: _builtIn, ...mode }) => mode),
      };
      const response = await answered(() => api.saveModes({ body }));
      if (response.status === 200) return toModeCatalog(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getHarness(): Promise<HarnessView> {
      return toHarnessView((await answered(() => api.getHarness())).body);
    },

    async saveHarness(values: HarnessValues): Promise<HarnessView> {
      const response = await answered(() => api.saveHarness({ body: nestHarness(values) }));
      if (response.status === 200) return toHarnessView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async resetHarness(): Promise<HarnessView> {
      return toHarnessView((await answered(() => api.resetHarness())).body);
    },

    async getVault(): Promise<VaultView> {
      return toVaultView((await answered(() => api.getVault())).body);
    },

    async chooseVault(path: string, writableFolder?: string): Promise<VaultView> {
      const response = await answered(() => api.chooseVault({ body: { path, writableFolder } }));
      if (response.status === 200) return toVaultView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async forgetVault(): Promise<VaultView> {
      return toVaultView((await answered(() => api.forgetVault())).body);
    },

    transcribe: transcribeSpeech,

    async getTranscription(): Promise<TranscriptionView> {
      return toTranscriptionView((await answered(() => api.getTranscription())).body);
    },

    async installTranscription(): Promise<TranscriptionView> {
      const response = await answered(() => api.installTranscription());
      if (response.status === 202) return toTranscriptionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description ?? undefined);
    },

    async removeSpeechModel(name: string): Promise<TranscriptionView> {
      const response = await answered(() => api.removeSpeechModel({ name }));
      if (response.status === 200) return toTranscriptionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description ?? undefined);
    },

    async listFeatures(): Promise<FeatureView[]> {
      return (await answered(() => api.getFeatures())).body.map(toFeatureView);
    },

    async switchFeature(id: string, on: boolean, confirmed: boolean): Promise<FeatureView> {
      const response = await answered(() => api.switchFeature({ id, body: { on, confirmed } }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async saveFeatureSettings(id: string, values: FeatureFieldInput[]): Promise<FeatureView> {
      const body = { values: values.map((input) => ({ key: input.key, value: input.value, values: input.values ?? [] })) };
      const response = await answered(() => api.saveFeatureSettings({ id, body }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async setFeatureSecret(id: string, key: string, value: string): Promise<FeatureView> {
      const response = await answered(() => api.setFeatureSecret({ id, key, body: { value } }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async removeFeatureSecret(id: string, key: string): Promise<FeatureView> {
      const response = await answered(() => api.removeFeatureSecret({ id, key }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async runFeatureAction(id: string, action: string, argument?: string): Promise<FeatureView> {
      const response = await answered(() => api.runFeatureAction({ id, action, body: { argument } }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async listSyncs(): Promise<SyncView[]> {
      return (await answered(() => api.getSyncs())).body.map(toSyncView);
    },

    async connectSync(extension: string): Promise<SyncView> {
      const response = await answered(() => api.connectSync({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async disconnectSync(extension: string): Promise<SyncView> {
      const response = await answered(() => api.disconnectSync({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async saveSync(extension: string, settings: SyncSettings): Promise<SyncView> {
      const response = await answered(() => api.saveSyncSettings({ extension, body: { ...settings, unkept: settings.unkept } }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async runSync(extension: string): Promise<SyncView> {
      const response = await answered(() => api.runSync({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async setSyncToken(extension: string, token: string): Promise<SyncView> {
      const response = await answered(() => api.setSyncToken({ extension, body: { token } }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeSyncToken(extension: string): Promise<SyncView> {
      const response = await answered(() => api.removeSyncToken({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getRounds(): Promise<RoundStatus> {
      const { body } = await answered(() => api.getRounds());
      return {
        enabled: body.enabled,
        last: body.last ? toRoundSummary(body.last) : undefined,
        nextDueAt: body.nextDueAt ?? undefined,
        quiet: body.quiet,
        brief: body.brief ? { writtenAt: body.brief.writtenAt, text: body.brief.text, fromMail: body.brief.fromMail, current: body.brief.current } : undefined,
      };
    },

    async runRound(): Promise<RoundRunResult> {
      const { body } = await answered(() => api.runRound());
      return body.ran && body.round ? { ran: true, round: toRoundSummary(body.round) } : { ran: false, skipped: body.skipped ?? "unknown" };
    },
  };
}
