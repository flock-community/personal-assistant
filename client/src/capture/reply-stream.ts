/**
 * The ReplyStream channel over the WebSocket that OpenReplyStream opens (docs/spec/streaming.md). Wirespec generates
 * the handshake's path, the event type and the Listener; the socket and its reconnect are transport, written here.
 * Maps the wire event to the port's ReplyUpdate at this boundary, like http-transport.ts.
 *
 * The stream is a view. The stored reply still arrives through GetSession, so a socket that never opens (an older
 * backend, a proxy without WebSocket support) costs the live text and the meters, nothing else.
 */

import type { ReplyStream } from "../generated/channel/ReplyStream";
import { OpenReplyStream } from "../generated/endpoint/OpenReplyStream";
import type { MemoryShortfall as WireShortfall, ReplyEvent } from "../generated/model/index";
import { serialization } from "./http-transport";
import type { MemoryShortfall, ReplyUpdate, SessionId } from "./port";

const RETRY_MS = [1_000, 2_000, 5_000, 15_000];
const encoder = new TextEncoder();

// The backend sends an absent optional field as null or leaves it out, where the wire types say undefined.
export function toShortfall(shortfall: WireShortfall): MemoryShortfall {
  return {
    model: shortfall.model,
    modelGb: shortfall.modelGb ?? undefined,
    ceilingGb: shortfall.ceilingGb ?? undefined,
    fits: shortfall.fits ?? [],
    sizeUnknown: shortfall.sizeUnknown ?? [],
    at: shortfall.at,
  };
}

export function toReplyUpdate(event: ReplyEvent): ReplyUpdate {
  return {
    kind: event.kind.toLowerCase() as ReplyUpdate["kind"],
    answers: event.answers,
    text: event.text,
    stats: event.stats,
    approval: event.approval ?? undefined,
    failure: event.failure ?? undefined,
    shortfall: event.shortfall ? toShortfall(event.shortfall) : undefined,
  };
}

/** The generated Listener over one socket: each text frame is one ReplyEvent. */
function listener(socket: WebSocket): ReplyStream.Listener {
  return {
    replyStream(handler: (event: ReplyEvent) => void) {
      socket.addEventListener("message", (message) => {
        if (typeof message.data !== "string") return;
        handler(serialization.deserializeBody<ReplyEvent>(encoder.encode(message.data), "ReplyEvent"));
      });
    },
  };
}

/** A browser's WebSocket does not show a refused handshake, so OpenReplyStream's 404 is only a close here. */
export function streamUrl(sessionId: SessionId, location: Pick<Location, "protocol" | "host">): string {
  const scheme = location.protocol === "https:" ? "wss:" : "ws:";
  const { path } = OpenReplyStream.toRawRequest(serialization, OpenReplyStream.request({ id: sessionId }));
  return `${scheme}//${location.host}/${path.map(encodeURIComponent).join("/")}`;
}

/**
 * Follows the replies of one Session until the returned function is called. A dropped socket reconnects with a
 * backoff. [onConnect] runs on each (re)connect, before any event: the backend then sends a snapshot of a reply still
 * being written, and nothing when there is none, so a draft from before the drop that gets no snapshot is over.
 */
export function followReplies(
  sessionId: SessionId,
  onUpdate: (update: ReplyUpdate) => void,
  onConnect: () => void = () => {},
  open: (url: string) => WebSocket = (url) => new WebSocket(url),
  location: Pick<Location, "protocol" | "host"> = window.location,
): () => void {
  let stopped = false;
  let attempt = 0;
  let socket: WebSocket | undefined;
  let retry: ReturnType<typeof setTimeout> | undefined;

  const connect = () => {
    socket = open(streamUrl(sessionId, location));
    socket.addEventListener("open", () => {
      attempt = 0;
      onConnect();
    });
    socket.addEventListener("close", () => {
      if (stopped) return;
      retry = setTimeout(connect, RETRY_MS[Math.min(attempt++, RETRY_MS.length - 1)]);
    });
    listener(socket).replyStream((event) => {
      if (event.sessionId === sessionId) onUpdate(toReplyUpdate(event));
    });
  };
  connect();

  return () => {
    stopped = true;
    clearTimeout(retry);
    socket?.close();
  };
}
