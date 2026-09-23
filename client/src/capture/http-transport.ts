/**
 * The adapter over the generated Wirespec client. Maps generated wire types
 * to the port's types (port.ts) at this boundary; nothing above this file
 * knows the wire shape.
 *
 * Foundation. Outlives this client slice (ADR 0009), same as port.ts.
 */

import type { Wirespec } from "../generated/Wirespec";
import { client as wirespecClient } from "../generated/client";
import type {
  AssistantMessage,
  Message as WireMessage,
  UserMessage,
} from "../generated/model/index";
import {
  Unreachable,
  type Batch,
  type Receipt,
  type SessionId,
  type SessionView,
  type Message,
  type Transport,
} from "./port";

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

const serialization: Wirespec.Serialization = {
  // The generated client reuses this for both the request body (an object,
  // wants JSON.stringify) and path parameters (a bare SessionId string).
  // JSON.stringify on a string adds quotes, so GET /sessions/{id} was
  // requesting /sessions/%22s-1%22 and 404ing against every real session.
  serialize: (value) => (typeof value === "string" ? value : JSON.stringify(value)),
  deserialize: (raw) => (raw === undefined ? undefined : JSON.parse(raw)) as never,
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
      }
    : {
        messageId: message.messageId,
        authoredAt: message.authoredAt,
        text: message.text,
        role: "user",
      };
}

function toUserMessage(message: Batch["messages"][number]): UserMessage {
  return {
    role: "USER",
    messageId: message.messageId,
    authoredAt: message.authoredAt,
    text: message.text,
  };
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
  const body = await response.text();
  return { status: response.status, headers: {}, body };
}

const api = wirespecClient(serialization, send);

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

    async getSession(id: SessionId): Promise<SessionView> {
      const response = await api.GetSession({ id });
      if (response.status === 200) {
        return {
          sessionId: response.body.sessionId,
          openedAt: response.body.openedAt,
          messages: response.body.messages.map(toMessage),
        };
      }
      throw new BackendRejected(response.body.code, response.body.description);
    },
  };
}
