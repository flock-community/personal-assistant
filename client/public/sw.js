// Caches the app shell so the installed app opens while the laptop sleeps.
// Stale-while-revalidate, for the shell only: the page, the built assets, fonts, icons and the manifest.
// Everything else passes through uncached. API responses hold Personal Data, so they never reach Cache Storage, where
// they would outlive an Erase and come back one response behind; the Capture Buffer (ADR 0010) owns offline writes.
const CACHE = "shell-v2";
const SHELL = ["/assets/", "/fonts/", "/icons/", "/manifest.webmanifest"];

self.addEventListener("install", () => self.skipWaiting());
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
