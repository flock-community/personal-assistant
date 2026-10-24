import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./ui/App";
import { VaultGate } from "./vault/VaultGate";
import "./ui/app.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <VaultGate>
      <App />
    </VaultGate>
  </StrictMode>,
);

// Production only: in dev the cached shell would hide edits.
if (import.meta.env.PROD && "serviceWorker" in navigator) navigator.serviceWorker.register("/sw.js");
