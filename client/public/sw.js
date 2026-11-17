// Caches the app shell so the installed app opens while the laptop sleeps.
// Stale-while-revalidate, for the shell only: the page, the built assets, fonts, icons and the manifest.
// Everything else passes through uncached. API responses hold Personal Data, so they never reach Cache Storage, where
// they would outlive an Erase and come back one response behind; the Capture Buffer (ADR 0010) owns offline writes.
const CACHE = "shell-v2";
const SHELL = ["/assets/", "/fonts/", "/icons/", "/manifest.webmanifest"];

// The first visit loads the page and its bundles before this worker controls it, so they are cached here: without
// them, the app opened once and then away from the laptop would have no shell to open.
self.addEventListener("install", (event) =>
  event.waitUntil(
    caches
      .open(CACHE)
      .then(async (cache) => {
        const page = await fetch("/");
        if (!page.ok) return;
        const html = await page.clone().text();
        const shell = [...new Set([...html.matchAll(/(?:src|href)="(\/(?:assets|fonts)\/[^"]+)"/g)].map((match) => match[1]))];
        // index.html names only what the first paint needs; the build's list (vite.config.ts) adds the lazy views'
        // chunks and the fonts the CSS asks for, so every view opens offline.
        const listed = await fetch("/assets/shell.json").then((response) => (response.ok ? response.json() : []), () => []);
        await cache.addAll([...new Set([...shell, ...listed])]);
        await cache.put("/", page);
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

  const key = navigation ? "/" : event.request;
  event.respondWith(
    caches.open(CACHE).then(async (cache) => {
      // ignoreVary: the server marks the shell Vary: Origin, and the page asks for its bundles with an Origin (crossorigin)
      // where the precache above did not. The shell is the same whatever the Origin.
      const cached = await cache.match(key, { ignoreVary: true });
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
