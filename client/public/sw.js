// Caches the app shell so the installed app opens while the laptop sleeps.
// Stale-while-revalidate: serve the cached copy, refresh it from the network in the background.
// API calls pass through uncached; the Capture Buffer (ADR 0010) owns offline writes.
// The live architecture page and its stream are the backend's: a navigation to it must not get the shell.
const CACHE = "shell";
const API = ["/messages", "/sessions", "/telemetry", "/live.html"];

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || url.origin !== location.origin) return;
  if (API.some((path) => url.pathname.startsWith(path))) return;

  const key = event.request.mode === "navigate" ? "/" : event.request;
  event.respondWith(
    caches.open(CACHE).then(async (cache) => {
      const cached = await cache.match(key);
      const fresh = fetch(event.request).then((response) => {
        if (response.ok) cache.put(key, response.clone());
        return response;
      });
      if (!cached) return fresh;
      event.waitUntil(fresh.catch(() => {}));
      return cached;
    }),
  );
});
