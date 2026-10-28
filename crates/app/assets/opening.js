// After a correct passphrase the unlock page's server hands the port to the backend, which needs a moment to start.
(async function poll() {
  try {
    const response = await fetch("/vault/status", { cache: "no-store" });
    if (response.ok && (await response.json()).state === "unlocked") return location.replace("/");
  } catch {}
  setTimeout(poll, 500);
})();
