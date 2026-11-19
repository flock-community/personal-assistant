// Caches the app shell so the installed app opens while the laptop sleeps.
// Stale-while-revalidate, for the shell only: the page, the built assets, fonts, icons and the manifest.
// Everything else passes through uncached. API responses hold Personal Data, so they never reach Cache Storage, where
// they would outlive an Erase and come back one response behind; the Capture Buffer (ADR 0010) owns offline writes.
const CACHE = "shell-v2";
const SHELL = ["/assets/", "/fonts/", "/icons/", "/manifest.webmanifest"];
// ignoreVary: the server marks the shell Vary: Origin, and the page asks for its bundles with an Origin (crossorigin)
// where the precache did not. The shell is the same whatever the Origin.
const ANY_ORIGIN = { ignoreVary: true };

// Caches what the page [html] needs and the cache does not hold yet. index.html names only what the first paint needs;
// the build's list (vite.config.ts) adds the lazy views' chunks and the fonts the CSS asks for, so every view opens
// offline. Rejects when one of them cannot be fetched.
async function precache(cache, html) {
  const named = [...html.matchAll(/(?:src|href)="(\/(?:assets|fonts)\/[^"]+)"/g)].map((match) => match[1]);
  const listed = await fetch("/assets/shell.json").then((response) => (response.ok ? response.json() : []), () => []);
  const missing = [];
  for (const path of new Set([...named, ...listed])) {
    if (!(await cache.match(path, ANY_ORIGIN))) missing.push(path);
  }
  await cache.addAll(missing);
}

// Takes a page the server just gave, when it is not the page the cache holds: a new build of the client. The page goes
// into the cache only after its bundles did, so the cache never holds a page whose bundles are missing, and the app
// still opens when the laptop goes out of reach halfway. Then the open windows are told, so they can load the new
// client (src/ui/update.ts).
async function takePage(cache, response, before) {
  const html = await response.clone().text();
  if (html === before) return;
  await precache(cache, html);
  await cache.put("/", response);
  if (before === undefined) return;
  const windows = await self.clients.matchAll({ type: "window" });
  for (const client of windows) client.postMessage({ type: "shell-updated" });
}

// The first visit loads the page and its bundles before this worker controls it, so they are cached here: without
// them, the app opened once and then away from the laptop would have no shell to open.
self.addEventListener("install", (event) =>
  event.waitUntil(
    caches
      .open(CACHE)
      .then(async (cache) => {
        const page = await fetch("/");
        if (page.ok) await takePage(cache, page, undefined);
      })
      // Offline at install: the shell is cached as it is fetched instead.
      .catch(() => {})
      .then(() => self.skipWaiting()),
  ),
);
self.addEventListener("activate", (event) =>
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(names.filter((name) => name !== CACHE).map((name) => caches.delete(name))))
      .then(() => self.clients.claim()),
  ),
);

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || url.origin !== location.origin) return;
  const navigation = event.request.mode === "navigate";
  if (!navigation && !SHELL.some((path) => url.pathname.startsWith(path))) return;

  event.respondWith(
    caches.open(CACHE).then(async (cache) => {
      if (navigation) {
        const cached = await cache.match("/", ANY_ORIGIN);
        // Read before the page takes the cached response and its body with it.
        const before = cached ? await cached.clone().text() : undefined;
        const fresh = fetch(event.request).then((response) => {
          // Only a page is the shell: a file or JSON opened in the window is not the app to open offline.
          const page = response.headers.get("content-type")?.includes("text/html");
          if (response.ok && page) event.waitUntil(takePage(cache, response.clone(), before).catch(() => {}));
          return response;
        });
        if (!cached) return fresh;
        event.waitUntil(fresh.catch(() => {}));
        return cached;
      }
      const cached = await cache.match(event.request, ANY_ORIGIN);
      const fresh = fetch(event.request).then((response) => {
        if (response.ok) cache.put(event.request, response.clone());
        return response;
      });
      if (!cached) return fresh;
      event.waitUntil(fresh.catch(() => {}));
      return cached;
    }),
  );
});
