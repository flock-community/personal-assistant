import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fakeBackend } from "./dev/fake-backend.ts";

// Throwaway: the dev server proxies to the backend. How a built client reaches it over Tailscale is not decided.
// FAKE_BACKEND=1 swaps the Kotlin backend for the in-process fake (e2e/ uses it to put the backend to sleep).
const fake = process.env.FAKE_BACKEND === "1";
const backend = process.env.BACKEND_URL ?? "http://localhost:8080";

export default defineConfig({
  plugins: [tailwindcss(), react(), fake && fakeBackend()],
  server: { proxy: fake ? undefined : { "/messages": backend, "/sessions": backend, "/audit": backend, "/notebook": backend } },
});
