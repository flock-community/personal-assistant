/**
 * A new build of the client is in the service worker's cache (public/sw.js): the page on screen is the build before
 * it. The service worker shows the cached client first and fetches the new one behind it, so without this the user
 * would see each new build only at the second open after it.
 */

let ready = false;
const listeners = new Set<() => void>();

/** The service worker said a new build is cached. */
export function announceClientUpdate() {
  if (ready) return;
  ready = true;
  for (const listener of [...listeners]) listener();
}

export function clientUpdateReady(): boolean {
  return ready;
}

export function subscribeClientUpdate(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export interface Moment {
  /** A new build is cached. */
  ready: boolean;
  /** The composer holds text the user has not sent. */
  composerHasText: boolean;
  /** The user has typed in a field outside the composer since the page loaded: a form, a rename, a reason. */
  edited: boolean;
  /** The assistant is replying, or a capture waits to be sent. */
  busy: boolean;
  /** The page is not on screen. */
  hidden: boolean;
  /** The user has touched or typed in this page since it loaded. */
  interacted: boolean;
}

/**
 * Whether to load the new build now. Never while it would cost the user something: text in the composer or another
 * field, a reply on its way. And only when the user does not see it happen: the page is not on screen, or it was only just opened and
 * not yet used.
 */
export function shouldLoadUpdate(moment: Moment): boolean {
  if (!moment.ready || moment.composerHasText || moment.edited || moment.busy) return false;
  return moment.hidden || !moment.interacted;
}
