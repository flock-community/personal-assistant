import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fakeBackend } from "./dev/fake-backend.ts";

// Throwaway: the dev server and `vite preview` both proxy to the backend, so the phone only ever reaches this port.
// The phone gets the built client through `vite preview`: one bundle loads over a slow Tailscale relay, the dev
// server's hundreds of modules do not.
// FAKE_BACKEND=1 swaps the backend for the in-process fake (e2e/ uses it to put the backend to sleep).
const fake = process.env.FAKE_BACKEND === "1";
// 127.0.0.1: the backend listens on IPv4 loopback only, and `localhost` may resolve to ::1 first.
const backend = process.env.BACKEND_URL ?? "http://127.0.0.1:8090";
// ws: the reply stream is a WebSocket at /sessions/{id}/stream (docs/spec/streaming.md).
const proxy = fake
  ? undefined
  : { "/messages": backend, "/voice-notes": backend, "/sessions": { target: backend, ws: true }, "/audit": backend, "/notebook": backend, "/approvals": backend, "/disclosures": backend, "/facts": backend, "/models": backend, "/calendar": backend };
// .ts.net: `tailscale serve` fronts the server with HTTPS under the tailnet's MagicDNS name.
const allowedHosts = [".ts.net"];

export default defineConfig({
  plugins: [tailwindcss(), react(), fake && fakeBackend()],
  // 127.0.0.1, not localhost: `localhost` binds only ::1 on macOS, and `tailscale serve` proxies to 127.0.0.1.
  server: { host: "127.0.0.1", allowedHosts, proxy },
  preview: { host: "127.0.0.1", allowedHosts, proxy },
});
