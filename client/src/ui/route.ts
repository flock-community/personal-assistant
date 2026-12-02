/**
 * The client's two addresses: a mail in the Mail tab and a task in the Tasks tab. They live in the hash, so a link is
 * an ordinary address that also works on reload. Every other view has no address.
 */

import type { Link } from "../capture/port";

export type Route = { mail: string } | { task: string };

export function parseRoute(hash: string): Route | undefined {
  const [start, kind, encoded, ...rest] = hash.split("/");
  if (start !== "#" || !encoded || rest.length > 0) return undefined;
  let id: string;
  try {
    id = decodeURIComponent(encoded);
  } catch {
    return undefined;
  }
  if (kind === "mail") return { mail: id };
  if (kind === "tasks") return { task: id };
  return undefined;
}

export function mailHref(mailId: string): string {
  return `#/mail/${encodeURIComponent(mailId)}`;
}

export function taskHref(taskId: string): string {
  return `#/tasks/${encodeURIComponent(taskId)}`;
}

export function linkHref(link: Link): string {
  return link.kind === "MAIL" ? mailHref(link.id) : taskHref(link.id);
}
