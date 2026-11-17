import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./ui/App";
import "./ui/app.css";
import { announceClientUpdate } from "./ui/update";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);

// Production only: in dev the cached shell would hide edits. Not in the desktop app (ADR 0029): its backend runs on the
// same machine, and a cached shell would open an Update on the build before it.
const desktop = "isTauri" in window;
if (import.meta.env.PROD && !desktop && "serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js");
  // The service worker cached a new build of the client behind the one on screen (ui/update.ts).
  navigator.serviceWorker.addEventListener("message", (event) => {
    if ((event.data as { type?: string } | null)?.type === "shell-updated") announceClientUpdate();
  });
}
