/**
 * The adapter over the generated Wirespec client. Maps generated wire types
 * to the port's types (port.ts) at this boundary; nothing above this file
 * knows the wire shape.
 *
 * Foundation. Outlives this client slice (ADR 0009), same as port.ts.
 */

import type { Wirespec } from "../generated/Wirespec";
import { client as wirespecClient } from "../generated/client";
import { toShortfall } from "./reply-stream";
import type {
  AssistantMessage,
  Attachment as WireAttachment,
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
  UserMessage,
  VaultSetting,
} from "../generated/model/index";
import {
  BackendRejected,
  FeatureQuestionAsked,
  type FeatureFieldInput,
  type FeatureView,
  type MailAssist,
  type MailDraft,
  type MailVerdict,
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
  type CalendarListing,
  type Disclosure,
  type ErasableFact,
  type ErasedEverything,
  type HarnessValues,
  type HarnessView,
  type MailLabelListing,
  type MailListing,
  type MailMessage,
  type MessageId,
  type ModeCatalog,
  type ModelHealth,
  type ModelList,
  type Project,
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

const serialization: Wirespec.Serialization = {
  // The generated client reuses this for both the request body (an object,
  // wants JSON.stringify) and path parameters (a bare SessionId string).
  // JSON.stringify on a string adds quotes, so GET /sessions/{id} was
  // requesting /sessions/%22s-1%22 and 404ing against every real session.
  serialize: (value) => (typeof value === "string" ? value : JSON.stringify(value)),
  // A 204 has an empty body.
  deserialize: (raw) => (raw === undefined || raw === "" ? undefined : JSON.parse(raw)) as never,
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
      }
    : {
        messageId: message.messageId,
        authoredAt: message.authoredAt,
        text: message.text,
        role: "user",
        mode: message.mode ?? undefined,
        ...(message.attachments?.length ? { attachments: message.attachments.map(toAttachmentInfo) } : {}),
      };
}

// The backend sends an absent optional field as null, where the wire types say undefined.
function toSessionSummary(session: WireSessionSummary): SessionSummary {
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

function toUserMessage(message: Batch["messages"][number]): UserMessage {
  return {
    role: "USER",
    messageId: message.messageId,
    authoredAt: message.authoredAt,
    text: message.text,
    mode: message.mode,
    // Only the id is read: the backend lists what it stored.
    attachments: message.attachments?.map((a) => ({
      attachmentId: a.attachmentId,
      name: a.name,
      mediaType: a.mediaType,
      size: a.size,
      kind: "FILE",
    })),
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
  const query = new URLSearchParams(request.queries).toString();
  const url = `/${request.path.join("/")}${query ? `?${query}` : ""}`;
  let response: Response;
  try {
    response = await fetch(url, {
      method: request.method,
      headers: request.headers,
      body: request.body,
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
  if (response.status >= 500 && response.status !== 503) throw new Unreachable();
  let body: string;
  try {
    body = await response.text();
  } catch {
    // The answer was cut off: we cannot tell what the backend did.
    throw new Unreachable();
  }
  // The one 5xx the contract declares: the mail assist endpoints' 503 model-unavailable, which the backend itself
  // answers. Any other 503 is still Unreachable.
  if (response.status === 503 && problemCode(body) !== "model-unavailable") throw new Unreachable();
  return { status: response.status, headers: {}, body };
}

const api = wirespecClient(serialization, send);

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
      const response = await api.PostMessages({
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
      const response = await api.OpenSession({ body: { onboarding } });
      return toSessionView(response.body);
    },

    async listSessions(): Promise<SessionSummary[]> {
      return (await answered(() => api.ListSessions())).body.map(toSessionSummary);
    },

    async getSession(id: SessionId): Promise<SessionView> {
      const response = await api.GetSession({ id });
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async closeSession(id: SessionId): Promise<SessionView> {
      const response = await api.CloseSession({ id });
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getNotebook(): Promise<string> {
      const response = await answered(() => api.GetNotebook());
      return response.body.markdown;
    },

    async getAudit(): Promise<[AuditPage, ...AuditPage[]]> {
      const [index, ...rest] = (await answered(() => api.GetAudit())).body.pages;
      if (!index) throw new Error("The Audit Export has no index page");
      return [index, ...rest];
    },

    async listPendingApprovals(): Promise<ApprovalRequest[]> {
      return (await answered(() => api.ListPendingApprovals())).body;
    },

    async answerApproval(id: ApprovalId, choice: ApprovalChoice, reason?: string): Promise<AnswerResult> {
      const response = await answered(() => api.AnswerApproval({ id, body: { choice, reason } }));
      if (response.status === 200) return { decision: toDecision(response.body), alreadyRecorded: false };
      if (response.status === 409) return { decision: toDecision(response.body), alreadyRecorded: true };
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listStandingApprovals(): Promise<StandingApproval[]> {
      return (await answered(() => api.ListStandingApprovals())).body;
    },

    async revokeStandingApproval(id: ApprovalId): Promise<void> {
      const response = await answered(() => api.RevokeStandingApproval({ id }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async listDisclosures(): Promise<Disclosure[]> {
      return (await answered(() => api.ListDisclosures())).body;
    },

    async eraseDisclosure(id: string): Promise<void> {
      const response = await answered(() => api.EraseDisclosure({ id }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async findFacts(request: string): Promise<ErasableFact[]> {
      const { body } = await answered(() => api.FindFacts({ body: { request } }));
      return body.map((fact) => ({ ...fact, validTo: fact.validTo ?? undefined }));
    },

    async eraseFacts(factIds: string[]): Promise<string[]> {
      const response = await answered(() => api.EraseFacts({ body: { factIds } }));
      if (response.status === 200) return response.body.erased;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async eraseEverything(confirmation: string, vaultNotes = false): Promise<ErasedEverything> {
      const response = await answered(() => api.EraseEverything({ body: { confirmation, vaultNotes } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listRelations(): Promise<RelationSummary[]> {
      return (await answered(() => api.ListRelations())).body;
    },

    async relationFacts(relationId: string): Promise<ErasableFact[]> {
      const response = await answered(() => api.RelationFacts({ id: relationId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      return response.body.map((fact) => ({ ...fact, validTo: fact.validTo ?? undefined }));
    },

    async eraseRelation(relationId: string, factIds: string[]): Promise<string[]> {
      const response = await answered(() => api.EraseRelation({ id: relationId, body: { factIds } }));
      if (response.status === 200) return response.body.erased;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async renameRelation(relationId: string, name: string): Promise<void> {
      const response = await answered(() => api.RenameRelation({ id: relationId, body: { name } }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async listProjects(): Promise<Project[]> {
      return (await answered(() => api.ListProjects())).body;
    },

    async createProject(title: string, description: string): Promise<Project> {
      const response = await answered(() => api.CreateProject({ body: { title, description } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editProject(projectId: string, title: string, description: string): Promise<Project> {
      const response = await answered(() => api.EditProject({ id: projectId, body: { title, description } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteProject(projectId: string): Promise<void> {
      const response = await answered(() => api.DeleteProject({ id: projectId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async moveProject(projectId: string, position: number): Promise<Project[]> {
      const response = await answered(() => api.MoveProject({ id: projectId, body: { position } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listTasks(): Promise<Task[]> {
      return (await answered(() => api.ListTasks())).body;
    },

    async createTask(projectId: string | undefined, title: string, description: string, due?: string): Promise<Task> {
      const response = await answered(() => api.CreateTask({ body: { title, description, projectId, due } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async moveTask(taskId: string, position: number): Promise<Task[]> {
      const response = await answered(() => api.MoveTask({ id: taskId, body: { position } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async assignTask(taskId: string, projectId: string | undefined): Promise<Task> {
      const response = await answered(() => api.AssignTask({ id: taskId, body: { projectId } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editTask(taskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Task> {
      const response = await answered(() => api.EditTask({ id: taskId, body: { title, description, due, base: base && { ...base, due: base.due } } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteTask(taskId: string): Promise<void> {
      const response = await answered(() => api.DeleteTask({ id: taskId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async setTaskDone(taskId: string, done: boolean): Promise<Task> {
      const response = await answered(() => api.SetTaskDone({ id: taskId, body: { done } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listArchivedTasks(): Promise<Task[]> {
      return (await answered(() => api.ListArchivedTasks())).body;
    },

    async archiveProject(projectId: string, archived: boolean): Promise<Project> {
      const response = await answered(() => api.ArchiveProject({ id: projectId, body: { archived } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listSubtasks(): Promise<Subtask[]> {
      return (await answered(() => api.ListSubtasks())).body;
    },

    async createSubtask(taskId: string, title: string, description: string, due?: string): Promise<Subtask> {
      const response = await answered(() => api.CreateSubtask({ id: taskId, body: { title, description, due, base: undefined } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async editSubtask(subtaskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Subtask> {
      const response = await answered(() => api.EditSubtask({ id: subtaskId, body: { title, description, due, base: base && { ...base, due: base.due } } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async dismissReplacedTask(taskId: string): Promise<Task> {
      const response = await answered(() => api.DismissReplaced({ id: taskId }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async dismissReplacedSubtask(subtaskId: string): Promise<Subtask> {
      const response = await answered(() => api.DismissReplacedSubtask({ id: subtaskId }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async setSubtaskDone(subtaskId: string, done: boolean): Promise<Subtask> {
      const response = await answered(() => api.SetSubtaskDone({ id: subtaskId, body: { done } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async moveSubtask(subtaskId: string, position: number): Promise<Subtask[]> {
      const response = await answered(() => api.MoveSubtask({ id: subtaskId, body: { position } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteSubtask(subtaskId: string): Promise<void> {
      const response = await answered(() => api.DeleteSubtask({ id: subtaskId }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
    },

    async getAssistantName(): Promise<string> {
      return (await answered(() => api.GetAssistant())).body.name;
    },

    async renameAssistant(name: string): Promise<string> {
      const response = await answered(() => api.RenameAssistant({ body: { name } }));
      if (response.status === 200) return response.body.name;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listModels(): Promise<ModelList> {
      const response = await answered(() => api.ListModels());
      if (response.status === 200) return toModelList(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async switchModel(name: string): Promise<ModelList> {
      const response = await answered(() => api.SwitchModel({ body: { name } }));
      if (response.status === 200) return toModelList(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getModelHealth(): Promise<ModelHealth> {
      const { body } = await answered(() => api.GetModelHealth());
      return { shortfall: body.shortfall ? toShortfall(body.shortfall) : undefined, waiting: body.waiting };
    },

    async retryReply(sessionId: SessionId, answers: MessageId[]): Promise<MessageId[]> {
      const response = await answered(() => api.RetryReply({ id: sessionId, body: { answers } }));
      if (response.status === 200) return response.body.accepted;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getCalendar(from?: string, to?: string): Promise<CalendarListing> {
      const response = await answered(() => api.GetCalendar({ from, to }));
      if (response.status !== 200) throw new BackendRejected(response.body.code, response.body.description);
      const { body } = response;
      return {
        configured: body.configured,
        events: body.events?.map((event) => ({ ...event, location: event.location ?? undefined })) ?? undefined,
      };
    },

    async listMail(query: string, after?: string): Promise<MailListing> {
      const { body } = await answered(() => api.ListMail({ q: query.trim() === "" ? undefined : query, after }));
      return { configured: body.configured, messages: body.messages, next: body.next ?? undefined, capped: body.capped };
    },

    async listMailLabels(): Promise<MailLabelListing> {
      const { body } = await answered(() => api.ListMailLabels());
      return body;
    },

    async getMail(id: string): Promise<MailMessage | undefined> {
      const response = await answered(() => api.GetMail({ id: encodeURIComponent(id) }));
      return response.status === 200 ? response.body : undefined;
    },

    async getMailAssist(id: string): Promise<MailAssist> {
      const { body } = await answered(() => api.GetMailAssist({ id: encodeURIComponent(id) }));
      return { summary: body.summary ?? undefined, verdict: body.verdict ? toVerdict(body.verdict) : undefined, draft: body.draft ?? undefined };
    },

    async summarizeMail(id: string): Promise<string> {
      const response = await answered(() => api.SummarizeMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return response.body.summary;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async checkMail(id: string): Promise<MailVerdict> {
      const response = await answered(() => api.CheckMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return toVerdict(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async reviseMailDraft(id: string, current?: string, instruction?: string): Promise<string> {
      const response = await answered(() => api.ReviseMailDraft({ id: encodeURIComponent(id), body: { current, instruction } }));
      if (response.status === 200) return response.body.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async saveMailDraft(id: string, body: string): Promise<MailDraft> {
      const response = await answered(() => api.SaveMailDraft({ id: encodeURIComponent(id), body: { body } }));
      if (response.status === 200) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async deleteMailDraft(id: string): Promise<void> {
      await answered(() => api.DeleteMailDraft({ id: encodeURIComponent(id) }));
    },

    async discussMail(id: string): Promise<SessionView> {
      const response = await answered(() => api.DiscussMail({ id: encodeURIComponent(id) }));
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeSessionMail(id: SessionId): Promise<SessionView> {
      const response = await answered(() => api.RemoveSessionMail({ id }));
      if (response.status === 200) return toSessionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getModes(): Promise<ModeCatalog> {
      return toModeCatalog((await answered(() => api.GetModes())).body);
    },

    async saveModes(catalog: ModeCatalog): Promise<ModeCatalog> {
      const body = {
        ...catalog,
        modes: catalog.modes.map(({ builtIn: _builtIn, ...mode }) => ({ ...mode, builtIn: undefined })),
      };
      const response = await answered(() => api.SaveModes({ body }));
      if (response.status === 200) return toModeCatalog(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getHarness(): Promise<HarnessView> {
      return toHarnessView((await answered(() => api.GetHarness())).body);
    },

    async saveHarness(values: HarnessValues): Promise<HarnessView> {
      const response = await answered(() => api.SaveHarness({ body: nestHarness(values) }));
      if (response.status === 200) return toHarnessView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async resetHarness(): Promise<HarnessView> {
      return toHarnessView((await answered(() => api.ResetHarness())).body);
    },

    async getVault(): Promise<VaultView> {
      return toVaultView((await answered(() => api.GetVault())).body);
    },

    async chooseVault(path: string, writableFolder?: string): Promise<VaultView> {
      const response = await answered(() => api.ChooseVault({ body: { path, writableFolder } }));
      if (response.status === 200) return toVaultView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async forgetVault(): Promise<VaultView> {
      return toVaultView((await answered(() => api.ForgetVault())).body);
    },

    transcribe: transcribeSpeech,

    async getTranscription(): Promise<TranscriptionView> {
      return toTranscriptionView((await answered(() => api.GetTranscription())).body);
    },

    async installTranscription(): Promise<TranscriptionView> {
      const response = await answered(() => api.InstallTranscription());
      if (response.status === 202) return toTranscriptionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description ?? undefined);
    },

    async removeSpeechModel(name: string): Promise<TranscriptionView> {
      const response = await answered(() => api.RemoveSpeechModel({ name }));
      if (response.status === 200) return toTranscriptionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description ?? undefined);
    },

    async listFeatures(): Promise<FeatureView[]> {
      return (await answered(() => api.GetFeatures())).body.map(toFeatureView);
    },

    async switchFeature(id: string, on: boolean, confirmed: boolean): Promise<FeatureView> {
      const response = await answered(() => api.SwitchFeature({ id, body: { on, confirmed } }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async saveFeatureSettings(id: string, values: FeatureFieldInput[]): Promise<FeatureView> {
      const body = { values: values.map((input) => ({ key: input.key, value: input.value, values: input.values ?? [] })) };
      const response = await answered(() => api.SaveFeatureSettings({ id, body }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async setFeatureSecret(id: string, key: string, value: string): Promise<FeatureView> {
      const response = await answered(() => api.SetFeatureSecret({ id, key, body: { value } }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async removeFeatureSecret(id: string, key: string): Promise<FeatureView> {
      const response = await answered(() => api.RemoveFeatureSecret({ id, key }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async runFeatureAction(id: string, action: string, argument?: string): Promise<FeatureView> {
      const response = await answered(() => api.RunFeatureAction({ id, action, body: { argument } }));
      if (response.status === 200) return toFeatureView(response.body);
      return featureRefused(response.body);
    },

    async listSyncs(): Promise<SyncView[]> {
      return (await answered(() => api.GetSyncs())).body.map(toSyncView);
    },

    async connectSync(extension: string): Promise<SyncView> {
      const response = await answered(() => api.ConnectSync({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async disconnectSync(extension: string): Promise<SyncView> {
      const response = await answered(() => api.DisconnectSync({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async saveSync(extension: string, settings: SyncSettings): Promise<SyncView> {
      const response = await answered(() => api.SaveSyncSettings({ extension, body: { ...settings, unkept: settings.unkept } }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async runSync(extension: string): Promise<SyncView> {
      const response = await answered(() => api.RunSync({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async setSyncToken(extension: string, token: string): Promise<SyncView> {
      const response = await answered(() => api.SetSyncToken({ extension, body: { token } }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeSyncToken(extension: string): Promise<SyncView> {
      const response = await answered(() => api.RemoveSyncToken({ extension }));
      if (response.status === 200) return toSyncView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getRounds(): Promise<RoundStatus> {
      const { body } = await answered(() => api.GetRounds());
      return {
        enabled: body.enabled,
        last: body.last ? toRoundSummary(body.last) : undefined,
        nextDueAt: body.nextDueAt ?? undefined,
        quiet: body.quiet,
        brief: body.brief ? { writtenAt: body.brief.writtenAt, text: body.brief.text, fromMail: body.brief.fromMail, current: body.brief.current } : undefined,
      };
    },

    async runRound(): Promise<RoundRunResult> {
      const { body } = await answered(() => api.RunRound());
      return body.ran && body.round ? { ran: true, round: toRoundSummary(body.round) } : { ran: false, skipped: body.skipped ?? "unknown" };
    },
  };
}
