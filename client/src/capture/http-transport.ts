/**
 * The adapter over the generated Wirespec client. Maps generated wire types
 * to the port's types (port.ts) at this boundary; nothing above this file
 * knows the wire shape.
 *
 * Foundation. Outlives this client slice (ADR 0009), same as port.ts.
 */

import { wirespecFetchIr } from "@flock/wirespec/fetch";
import { wirespecSerialization } from "@flock/wirespec/serialization";
import type { Wirespec } from "../generated/Wirespec";
import { client as wirespecClient } from "../generated/Client";
import type {
  AssistantMessage,
  HarnessSettings as WireHarnessSettings,
  HarnessView as WireHarnessView,
  Message as WireMessage,
  Problem,
  Session as WireSession,
  FeatureProblem as WireFeatureProblem,
  TranscriptionView as WireTranscriptionView,
  UserMessageInput,
} from "../generated/model/index";
import {
  BackendRejected,
  FeatureQuestionAsked,
  type FeatureFieldInput,
  type FeatureView,
  type MailAssist,
  type MailAccount,
  type MailActOutcome,
  type MailProposal,
  type MailDraft,
  type MailVerdict,
  ServerFailed,
  Unreachable,
  type AnswerResult,
  type AttachmentInfo,
  type PendingAttachment,
  type ApprovalChoice,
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
  type Delegation,
  type DelegationProgress,
  type Delegations,
  type DownloadableModels,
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
  type Matter,
  type MatterAnswer,
  type MatterList,
  type MatterSweepResult,
  type RoundRunResult,
  type RoundStatus,
  type Transport,
  type VaultView,
  type SpeechInstall,
  type TranscriptionView,
  type TaskBase,
} from "./port";

/** Wirespec's JSON, but for a Bytes body, which it would write as JSON too: that one is sent as the bytes it is. */
export const serialization: Wirespec.Serialization = {
  ...wirespecSerialization,
  serializeBody: (value, type) => (value instanceof Uint8Array ? value : wirespecSerialization.serializeBody(value, type)),
};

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
        mode: message.mode,
        ...(message.attachments?.length ? { attachments: message.attachments } : {}),
        ...(message.interrupted ? { interrupted: true } : {}),
      };
}

function toSessionView(session: WireSession): SessionView {
  return { ...session, messages: session.messages.map(toMessage) };
}

const snake = (name: string) => name.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`);
const camel = (name: string) => name.replace(/_([a-z0-9])/g, (_, letter: string) => letter.toUpperCase());

/** The contract nests the settings as config.toml does, in camelCase; the client keys them as config.toml does. */
export function flattenHarness(settings: WireHarnessSettings): HarnessValues {
  const values: HarnessValues = {};
  const walk = (node: object, prefix: string) => {
    for (const [name, value] of Object.entries(node)) {
      const key = prefix ? `${prefix}.${snake(name)}` : snake(name);
      if (typeof value === "object") walk(value, key);
      else if (value !== undefined) values[key] = value as boolean | number | string;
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
  return { ...view, install: installState };
}

/** A refusal of a Feature: a question to answer, or a Problem. */
function featureRefused(problem: WireFeatureProblem | Problem): never {
  if (problem.code === "question" && "question" in problem && problem.question) throw new FeatureQuestionAsked(problem.question);
  throw new BackendRejected(problem.code, problem.description);
}

function toHarnessView(view: WireHarnessView): HarnessView {
  return { ...view, settings: flattenHarness(view.settings), defaults: flattenHarness(view.defaults) };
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

async function upload(attachment: PendingAttachment): Promise<AttachmentInfo> {
  const body = new Uint8Array(await attachment.blob.arrayBuffer());
  return ok(() =>
    api.uploadAttachment({
      id: attachment.attachmentId,
      attachmentName: encodeURIComponent(attachment.name),
      contentType: attachment.mediaType || "application/octet-stream",
      body,
    }),
  );
}

/** Speech recorded in a conversation, transcribed by Whisper on the laptop (ADR 0061). */
async function transcribeSpeech(wav: Blob): Promise<string> {
  const body = new Uint8Array(await wav.arrayBuffer());
  return (await ok(() => api.postTranscription({ contentType: "audio/wav", body }))).text;
}

function isProblem(body: Uint8Array | undefined): boolean {
  try {
    return typeof serialization.deserializeBody<Problem>(body!, "Problem").code === "string";
  } catch {
    return false;
  }
}

/** Wirespec's fetch, with what a failure to answer means to the user. */
async function transport(request: Wirespec.RawRequest): Promise<Wirespec.RawResponse> {
  let response: Wirespec.RawResponse;
  try {
    response = await wirespecFetchIr(request);
  } catch {
    // A dead socket, DNS failure, CORS rejection, a client-side abort or an answer that was cut off all throw here.
    // None of them tell us anything the backend said, so all of them are Unreachable.
    throw new Unreachable();
  }
  // A 5xx without a Problem says the request failed, not what the backend
  // thinks of it: a proxy in front of a sleeping laptop answers 502.
  const { statusCode, body } = response;
  if (statusCode < 500 || isProblem(body)) return response;
  throw statusCode === 500 && body ? new ServerFailed() : new Unreachable();
}

const api = wirespecClient(serialization, { transport });

const answerListeners = new Set<() => void>();

/** Calls `listener` after each request the backend answered as the contract says; returns how to stop. */
export function onBackendAnswer(listener: () => void): () => void {
  answerListeners.add(listener);
  return () => void answerListeners.delete(listener);
}

/**
 * The generated client throws a plain Error on a status the contract does not
 * declare, and JSON.parse throws on a body that is not JSON. Both mean the
 * backend answered, but not with this endpoint: a build from before it
 * existed, or a dev server that does not proxy the route.
 */
async function answered<T>(call: () => Promise<T>): Promise<T> {
  try {
    const response = await call();
    answerListeners.forEach((listener) => listener());
    return response;
  } catch (error) {
    if (error instanceof Unreachable || error instanceof BackendRejected) throw error;
    throw new BackendRejected("unexpected-response", error instanceof Error ? error.message : String(error));
  }
}

async function ok<R extends { status: number; body: unknown }>(
  call: () => Promise<R>
): Promise<Extract<R, { status: 200 }>["body"]> {
  const response = await answered(call);
  if (response.status === 200) return (response as Extract<R, { status: 200 }>).body;
  const problem = response.body as Problem;
  throw new BackendRejected(problem.code, problem.description);
}

export function httpTransport(): Transport {
  return {
    async postMessages(batch: Batch): Promise<Receipt> {
      return ok(() =>
        api.postMessages({
          body: {
            sessionId: batch.sessionId,
            clientGroupRef: batch.clientGroupRef,
            messages: batch.messages.map(toUserMessage),
          },
        }),
      );
    },

    uploadAttachment: upload,

    async openSession(onboarding: boolean): Promise<SessionView> {
      return toSessionView(await ok(() => api.openSession({ body: { onboarding } })));
    },

    async listSessions(): Promise<SessionSummary[]> {
      return (await answered(() => api.listSessions())).body;
    },

    async getSession(id: SessionId): Promise<SessionView> {
      return toSessionView(await ok(() => api.getSession({ id })));
    },

    async closeSession(id: SessionId): Promise<SessionView> {
      return toSessionView(await ok(() => api.closeSession({ id })));
    },

    async getNotebook(): Promise<NotebookReading> {
      return (await answered(() => api.getNotebook())).body;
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
      if (response.status === 200) return { decision: response.body, alreadyRecorded: false };
      if (response.status === 409) return { decision: response.body, alreadyRecorded: true };
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async listStandingApprovals(): Promise<StandingApproval[]> {
      return (await answered(() => api.listStandingApprovals())).body;
    },

    async revokeStandingApproval(id: ApprovalId): Promise<void> {
      await ok(() => api.revokeStandingApproval({ id }));
    },

    async listDisclosures(): Promise<Disclosure[]> {
      return (await answered(() => api.listDisclosures())).body;
    },

    async eraseDisclosure(id: string): Promise<void> {
      await ok(() => api.eraseDisclosure({ id }));
    },

    async findFacts(request: string): Promise<ErasableFact[]> {
      return ok(() => api.findFacts({ body: { request } }));
    },

    async eraseFacts(factIds: string[]): Promise<string[]> {
      return (await ok(() => api.eraseFacts({ body: { factIds } }))).erased;
    },

    async eraseEverything(confirmation: string, vaultNotes = false): Promise<ErasedEverything> {
      return ok(() => api.eraseEverything({ body: { confirmation, vaultNotes } }));
    },

    async listRelations(): Promise<RelationSummary[]> {
      return (await answered(() => api.listRelations())).body;
    },

    async relationFacts(relationId: string): Promise<ErasableFact[]> {
      return ok(() => api.relationFacts({ id: relationId }));
    },

    async eraseRelation(relationId: string, factIds: string[]): Promise<string[]> {
      return (await ok(() => api.eraseRelation({ id: relationId, body: { factIds } }))).erased;
    },

    async renameRelation(relationId: string, name: string): Promise<void> {
      await ok(() => api.renameRelation({ id: relationId, body: { name } }));
    },

    async addRelationAddress(relationId: string, address: string): Promise<RelationSummary> {
      return ok(() => api.addRelationAddress({ id: relationId, address }));
    },

    async removeRelationAddress(relationId: string, address: string): Promise<RelationSummary> {
      return ok(() => api.removeRelationAddress({ id: relationId, address }));
    },

    async listProjects(): Promise<Project[]> {
      return (await answered(() => api.listProjects())).body;
    },

    async createProject(title: string, description: string): Promise<Project> {
      return ok(() => api.createProject({ body: { title, description } }));
    },

    async editProject(projectId: string, title: string, description: string): Promise<Project> {
      return ok(() => api.editProject({ id: projectId, body: { title, description } }));
    },

    async deleteProject(projectId: string): Promise<void> {
      await ok(() => api.deleteProject({ id: projectId }));
    },

    async moveProject(projectId: string, position: number): Promise<Project[]> {
      return ok(() => api.moveProject({ id: projectId, body: { position } }));
    },

    async listTasks(): Promise<Task[]> {
      return (await answered(() => api.listTasks())).body;
    },

    async createTask(projectId: string | undefined, title: string, description: string, due?: string): Promise<Task> {
      return ok(() => api.createTask({ body: { title, description, projectId, due } }));
    },

    async moveTask(taskId: string, position: number): Promise<Task[]> {
      return ok(() => api.moveTask({ id: taskId, body: { position } }));
    },

    async assignTask(taskId: string, projectId: string | undefined): Promise<Task> {
      return ok(() => api.assignTask({ id: taskId, body: { projectId } }));
    },

    async editTask(taskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Task> {
      return ok(() => api.editTask({ id: taskId, body: { title, description, due, base: base && { ...base, due: base.due } } }));
    },

    async deleteTask(taskId: string): Promise<void> {
      await ok(() => api.deleteTask({ id: taskId }));
    },

    async setTaskDone(taskId: string, done: boolean): Promise<Task> {
      return ok(() => api.setTaskDone({ id: taskId, body: { done } }));
    },

    async listArchivedTasks(): Promise<Task[]> {
      return (await answered(() => api.listArchivedTasks())).body;
    },

    async archiveProject(projectId: string, archived: boolean): Promise<Project> {
      return ok(() => api.archiveProject({ id: projectId, body: { archived } }));
    },

    async listSubtasks(): Promise<Subtask[]> {
      return (await answered(() => api.listSubtasks())).body;
    },

    async createSubtask(taskId: string, title: string, description: string, due?: string): Promise<Subtask> {
      return ok(() => api.createSubtask({ id: taskId, body: { title, description, due, base: undefined } }));
    },

    async editSubtask(subtaskId: string, title: string, description: string, due?: string, base?: TaskBase): Promise<Subtask> {
      return ok(() => api.editSubtask({ id: subtaskId, body: { title, description, due, base: base && { ...base, due: base.due } } }));
    },

    async dismissReplacedTask(taskId: string): Promise<Task> {
      return ok(() => api.dismissReplaced({ id: taskId }));
    },

    async dismissReplacedSubtask(subtaskId: string): Promise<Subtask> {
      return ok(() => api.dismissReplacedSubtask({ id: subtaskId }));
    },

    async setSubtaskDone(subtaskId: string, done: boolean): Promise<Subtask> {
      return ok(() => api.setSubtaskDone({ id: subtaskId, body: { done } }));
    },

    async moveSubtask(subtaskId: string, position: number): Promise<Subtask[]> {
      return ok(() => api.moveSubtask({ id: subtaskId, body: { position } }));
    },

    async deleteSubtask(subtaskId: string): Promise<void> {
      await ok(() => api.deleteSubtask({ id: subtaskId }));
    },

    async getAssistantName(): Promise<string> {
      return (await answered(() => api.getAssistant())).body.name;
    },

    async renameAssistant(name: string): Promise<string> {
      return (await ok(() => api.renameAssistant({ body: { name } }))).name;
    },

    async listModels(): Promise<ModelList> {
      return ok(() => api.listModels());
    },

    async switchModel(name: string): Promise<ModelList> {
      return ok(() => api.switchModel({ body: { name } }));
    },

    async listDownloadableModels(): Promise<DownloadableModels> {
      return ok(() => api.listDownloadableModels());
    },

    async downloadModel(name: string): Promise<DownloadableModels> {
      const response = await answered(() => api.startModelDownload({ body: { name } }));
      if (response.status === 202) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async startHubLogin(): Promise<DownloadableModels> {
      return (await answered(() => api.startHubLogin())).body;
    },

    async getModelHealth(): Promise<ModelHealth> {
      return (await answered(() => api.getModelHealth())).body;
    },

    async retryReply(sessionId: SessionId, answers: MessageId[]): Promise<MessageId[]> {
      return (await ok(() => api.retryReply({ id: sessionId, body: { answers } }))).accepted;
    },

    async cancelReply(sessionId: SessionId): Promise<void> {
      await answered(() => api.cancelReply({ id: sessionId }));
    },

    async getCalendar(from?: string, to?: string): Promise<CalendarListing> {
      return ok(() => api.getCalendar({ from, to }));
    },

    async listCalendars(): Promise<CalendarInfo[]> {
      return (await answered(() => api.listCalendars())).body;
    },

    async createCalendar(draft: CalendarDraft): Promise<CalendarInfo> {
      return ok(() => api.createCalendar({ body: { ...draft, colour: draft.colour, assistantReads: draft.assistantReads } }));
    },

    async editCalendar(id: string, draft: CalendarDraft): Promise<CalendarInfo> {
      return ok(() => api.editCalendar({ id, body: { ...draft, colour: draft.colour, assistantReads: draft.assistantReads } }));
    },

    async deleteCalendar(id: string): Promise<void> {
      await ok(() => api.deleteCalendar({ id }));
    },

    async createEvent(draft: EventDraft): Promise<CalendarEvent> {
      return ok(() => api.createEvent({ body: { ...draft, location: draft.location, notes: draft.notes } }));
    },

    async editEvent(id: string, draft: EventDraft): Promise<CalendarEvent> {
      return ok(() => api.editEvent({ id, body: { ...draft, location: draft.location, notes: draft.notes } }));
    },

    async deleteEvent(id: string): Promise<void> {
      await ok(() => api.deleteEvent({ id }));
    },

    async listIcsCalendars(): Promise<IcsCalendar[]> {
      return (await answered(() => api.listIcsCalendars())).body;
    },

    async addIcsCalendar(name: string, address: string): Promise<IcsCalendar> {
      return ok(() => api.addIcsCalendar({ body: { name, address } }));
    },

    async removeIcsCalendar(id: string): Promise<void> {
      await ok(() => api.removeIcsCalendar({ id }));
    },

    async listMailAccounts(): Promise<MailAccount[]> {
      return (await answered(() => api.listMailAccounts())).body;
    },

    async listMail(query: string, after?: string, account?: string): Promise<MailListing> {
      return ok(() => api.listMail({ q: query.trim() === "" ? undefined : query, after, account }));
    },

    async listMailDrafts(after?: string): Promise<MailListing> {
      return (await answered(() => api.listMailDrafts({ after }))).body;
    },

    async listMailLabels(): Promise<MailLabelListing> {
      return ok(() => api.listMailLabels());
    },

    async getMail(id: string): Promise<MailMessage | undefined> {
      const response = await answered(() => api.getMail({ id }));
      if (response.status === 200) return response.body;
      if (response.status === 404) return undefined;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async relatedPages(id: string): Promise<RelatedPages> {
      return ok(() => api.relatedMailPages({ id }));
    },

    async getMailAssist(id: string): Promise<MailAssist> {
      return (await answered(() => api.getMailAssist({ id }))).body;
    },

    async summarizeMail(id: string): Promise<string> {
      return (await ok(() => api.summarizeMail({ id }))).summary;
    },

    async checkMail(id: string): Promise<MailVerdict> {
      return ok(() => api.checkMail({ id }));
    },

    async reviseMailDraft(id: string, current?: string, instruction?: string): Promise<string> {
      return (await ok(() => api.reviseMailDraft({ id, body: { current, instruction } }))).body;
    },

    async saveMailDraft(id: string, body: string): Promise<MailDraft> {
      return ok(() => api.saveMailDraft({ id, body: { body } }));
    },

    async deleteMailDraft(id: string): Promise<void> {
      await answered(() => api.deleteMailDraft({ id }));
    },

    async discussMail(id: string): Promise<SessionView> {
      return toSessionView(await ok(() => api.discussMail({ id })));
    },

    async proposeMailAct(id: string): Promise<MailProposal> {
      return ok(() => api.proposeMailAct({ id }));
    },

    async archiveMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      return ok(() => api.archiveMail({ id, body: { choice } }));
    },

    async unarchiveMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      return ok(() => api.unarchiveMail({ id, body: { choice } }));
    },

    async reportSpamMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      return ok(() => api.reportSpam({ id, body: { choice } }));
    },

    async unreportSpamMail(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      return ok(() => api.unreportSpam({ id, body: { choice } }));
    },

    async runMailInbox(): Promise<MailRunReport> {
      const response = await answered(() => api.runMailInbox());
      if (response.status === 202) return response.body;
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async getMailRun(): Promise<MailRunReport | undefined> {
      const response = await answered(() => api.getMailRun());
      if (response.status === 200) return response.body;
      return undefined; // 404 mail-run-not-found: no run yet
    },

    async closeMailRunRow(id: string, closed: "KEPT" | "SKIPPED"): Promise<MailRunReport> {
      return ok(() => api.closeMailRunRow({ id, body: { closed } }));
    },

    async applyMailRunRow(id: string, tasks: MailRunTask[]): Promise<MailRunReport> {
      return ok(() => api.applyMailRunRow({ id, body: { tasks: tasks.map((task) => ({ ...task, due: task.due })) } }));
    },

    async undoMailRunRow(id: string): Promise<MailRunReport> {
      return ok(() => api.undoMailRunRow({ id }));
    },

    async informMailRunRow(id: string, note: string, text: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      return ok(() => api.informMailRunRow({ id, body: { note, text, choice } }));
    },

    async undoInformMailRunRow(id: string, choice?: ApprovalChoice): Promise<MailActOutcome> {
      return ok(() => api.undoInformMailRunRow({ id, body: { choice } }));
    },

    async removeSessionMail(id: SessionId): Promise<SessionView> {
      return toSessionView(await ok(() => api.removeSessionMail({ id })));
    },

    async getModes(): Promise<ModeCatalog> {
      return (await answered(() => api.getModes())).body;
    },

    async saveModes(catalog: ModeCatalog): Promise<ModeCatalog> {
      const { promptLimit: _promptLimit, ...input } = catalog;
      const body = {
        ...input,
        modes: input.modes.map(({ builtIn: _builtIn, ...mode }) => mode),
      };
      return ok(() => api.saveModes({ body }));
    },

    async getHarness(): Promise<HarnessView> {
      return toHarnessView((await answered(() => api.getHarness())).body);
    },

    async saveHarness(values: HarnessValues): Promise<HarnessView> {
      return toHarnessView(await ok(() => api.saveHarness({ body: nestHarness(values) })));
    },

    async resetHarness(): Promise<HarnessView> {
      return toHarnessView((await answered(() => api.resetHarness())).body);
    },

    async getVault(): Promise<VaultView> {
      return (await answered(() => api.getVault())).body;
    },

    async chooseVault(path: string, writableFolder?: string): Promise<VaultView> {
      return ok(() => api.chooseVault({ body: { path, writableFolder } }));
    },

    async forgetVault(): Promise<VaultView> {
      return (await answered(() => api.forgetVault())).body;
    },

    transcribe: transcribeSpeech,

    async getTranscription(): Promise<TranscriptionView> {
      return toTranscriptionView((await answered(() => api.getTranscription())).body);
    },

    async installTranscription(): Promise<TranscriptionView> {
      const response = await answered(() => api.installTranscription());
      if (response.status === 202) return toTranscriptionView(response.body);
      throw new BackendRejected(response.body.code, response.body.description);
    },

    async removeSpeechModel(name: string): Promise<TranscriptionView> {
      return toTranscriptionView(await ok(() => api.removeSpeechModel({ name })));
    },

    async listFeatures(): Promise<FeatureView[]> {
      return (await answered(() => api.getFeatures())).body;
    },

    async switchFeature(id: string, on: boolean, confirmed: boolean): Promise<FeatureView> {
      const response = await answered(() => api.switchFeature({ id, body: { on, confirmed } }));
      if (response.status === 200) return response.body;
      return featureRefused(response.body);
    },

    async saveFeatureSettings(id: string, values: FeatureFieldInput[]): Promise<FeatureView> {
      const body = { values: values.map((input) => ({ key: input.key, value: input.value, values: input.values ?? [] })) };
      const response = await answered(() => api.saveFeatureSettings({ id, body }));
      if (response.status === 200) return response.body;
      return featureRefused(response.body);
    },

    async setFeatureSecret(id: string, key: string, value: string): Promise<FeatureView> {
      const response = await answered(() => api.setFeatureSecret({ id, key, body: { value } }));
      if (response.status === 200) return response.body;
      return featureRefused(response.body);
    },

    async removeFeatureSecret(id: string, key: string): Promise<FeatureView> {
      const response = await answered(() => api.removeFeatureSecret({ id, key }));
      if (response.status === 200) return response.body;
      return featureRefused(response.body);
    },

    async runFeatureAction(id: string, action: string, argument?: string): Promise<FeatureView> {
      const response = await answered(() => api.runFeatureAction({ id, action, body: { argument } }));
      if (response.status === 200) return response.body;
      return featureRefused(response.body);
    },

    async listSyncs(): Promise<SyncView[]> {
      return (await answered(() => api.getSyncs())).body;
    },

    async connectSync(extension: string): Promise<SyncView> {
      return ok(() => api.connectSync({ extension }));
    },

    async disconnectSync(extension: string): Promise<SyncView> {
      return ok(() => api.disconnectSync({ extension }));
    },

    async saveSync(extension: string, settings: SyncSettings): Promise<SyncView> {
      return ok(() => api.saveSyncSettings({ extension, body: { ...settings, unkept: settings.unkept } }));
    },

    async runSync(extension: string): Promise<SyncView> {
      return ok(() => api.runSync({ extension }));
    },

    async setSyncToken(extension: string, token: string): Promise<SyncView> {
      return ok(() => api.setSyncToken({ extension, body: { token } }));
    },

    async removeSyncToken(extension: string): Promise<SyncView> {
      return ok(() => api.removeSyncToken({ extension }));
    },

    async listDelegations(): Promise<Delegations> {
      return (await answered(() => api.listDelegations())).body;
    },

    async getDelegationProgress(id: string): Promise<DelegationProgress> {
      return ok(() => api.getDelegationProgress({ id }));
    },

    async draftDelegation(brief: string): Promise<Delegation> {
      return ok(() => api.draftDelegation({ body: { brief } }));
    },

    async startDelegation(id: string, work: { agent: string; folder: string; brief: string }): Promise<Delegation> {
      return ok(() => api.startDelegation({ id, body: work }));
    },

    async stopDelegation(id: string): Promise<Delegation> {
      return ok(() => api.stopDelegation({ id }));
    },

    async deleteDelegation(id: string): Promise<void> {
      const response = await answered(() => api.deleteDelegation({ id }));
      if (response.status !== 204) throw new BackendRejected(response.body.code, response.body.description);
    },

    async getRounds(): Promise<RoundStatus> {
      return (await answered(() => api.getRounds())).body;
    },

    async listMatters(): Promise<MatterList> {
      return (await answered(() => api.listMatters())).body;
    },

    async answerMatter(id: string, answer: MatterAnswer): Promise<Matter> {
      return ok(() => api.answerMatter({ id, body: { option: answer.option, text: answer.text, message: answer.message, event: answer.event } }));
    },

    async writeMatterMessage(id: string, option: number, text?: string): Promise<string> {
      return (await ok(() => api.writeMatterMessage({ id, body: { option, text } }))).text;
    },

    async dismissMatter(id: string): Promise<Matter> {
      return ok(() => api.dismissMatter({ id }));
    },

    async reopenMatter(id: string): Promise<Matter> {
      return ok(() => api.reopenMatter({ id }));
    },

    async sweepMatters(): Promise<MatterSweepResult> {
      const { body } = await answered(() => api.sweepMatters());
      return body.ran && body.sweep ? { ran: true, sweep: body.sweep } : { ran: false, skipped: body.skipped ?? "unknown" };
    },

    async runRound(): Promise<RoundRunResult> {
      const { body } = await answered(() => api.runRound());
      return body.ran && body.round ? { ran: true, round: body.round } : { ran: false, skipped: body.skipped ?? "unknown" };
    },
  };
}
