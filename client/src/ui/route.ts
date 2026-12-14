/**
 * The client's addresses: a mail or a Gmail search in the Mail tab, a task in the Tasks tab and a page of the Notebook
 * view (ADR 0072), and the views in ROUTED_VIEWS by name. They live in the hash, so a link is an ordinary address that
 * also works on reload. Mail and the Notebook also have one by name alone, for the view with no mail or page open.
 */

import type { Link } from "../capture/port";

/** The views whose address is their name alone (#/tasks, #/calendar, ...): the address says which one is open. */
export const ROUTED_VIEWS = [
  "mail",
  "notebook",
  "tasks",
  "calendar",
  "scheduled",
  "settings",
  "features",
  "audit",
  "privacy",
  "erase",
] as const;
export type RoutedView = (typeof ROUTED_VIEWS)[number];

/** `kind` tells a Thread page from a Relation page with the same title. */
export type Route =
  | { mail: string }
  | { task: string }
  | { search: string }
  | { page: string; kind?: PageKind }
  | { view: RoutedView };

const PAGE_KINDS = ["about", "thread", "lexicon", "relation"] as const;
export type PageKind = (typeof PAGE_KINDS)[number];

const SEARCH = "#/mail?q=";

function decoded(text: string): string | undefined {
  try {
    return decodeURIComponent(text);
  } catch {
    return undefined;
  }
}

export function parseRoute(hash: string): Route | undefined {
  if (hash.startsWith(SEARCH)) {
    const encoded = hash.slice(SEARCH.length);
    // One encoded value and nothing after it: & and # would start another parameter or another address.
    if (/[&#?]/.test(encoded)) return undefined;
    const search = decoded(encoded);
    return search?.trim() ? { search } : undefined;
  }
  const [start, kind, ...segments] = hash.split("/");
  const view = segments.length === 0 && start === "#" ? ROUTED_VIEWS.find((v) => v === kind) : undefined;
  if (view) return { view };
  // #/notebook/<kind>/<title>: the one address with two segments.
  const pageKind = kind === "notebook" && segments.length === 2 ? PAGE_KINDS.find((k) => k === segments[0]) : undefined;
  const [encoded, ...rest] = pageKind ? segments.slice(1) : segments;
  if (start !== "#" || !encoded || rest.length > 0) return undefined;
  let id: string;
  try {
    id = decodeURIComponent(encoded);
  } catch {
    return undefined;
  }
  if (kind === "mail") return { mail: id };
  if (kind === "tasks") return { task: id };
  if (kind === "notebook") return pageKind ? { page: id, kind: pageKind } : { page: id };
  return undefined;
}

/** The Mail tab on a Gmail search, shown in its search field. */
export function mailSearchHref(query: string): string {
  return SEARCH + encodeURIComponent(query);
}

/** The Notebook view at the page with this title, of this kind when given (a kind the backend sends, see PAGE_KINDS). */
export function pageHref(title: string, kind?: string): string {
  return `#/notebook/${kind ? `${kind}/` : ""}${encodeURIComponent(title)}`;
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

export function viewHref(view: RoutedView): string {
  return `#/${view}`;
}
