import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { apiPrefixes } from "./dev/api-prefixes.ts";
import { fakeBackend } from "./dev/fake-backend.ts";

// Throwaway: the dev server and `vite preview` both proxy to the backend, so the phone only ever reaches this port.
// The phone gets the built client through `vite preview`: one bundle loads over a slow Tailscale relay, the dev
// server's hundreds of modules do not.
// FAKE_BACKEND=1 swaps the backend for the in-process fake (e2e/ uses it to put the backend to sleep).
const fake = process.env.FAKE_BACKEND === "1";
// 127.0.0.1: the backend listens on IPv4 loopback only, and `localhost` may resolve to ::1 first.
const backend = process.env.BACKEND_URL ?? "http://127.0.0.1:8090";
// DESKTOP_URL: the desktop app's control endpoint (ADR 0035), set when the app runs `vite preview`.
const desktop = process.env.DESKTOP_URL;
// ws: the reply stream is a WebSocket at /sessions/{id}/stream (docs/spec/streaming.md).
const proxy = fake
  ? undefined
  : {
      ...Object.fromEntries(apiPrefixes.map((prefix) => [prefix, prefix === "/sessions" ? { target: backend, ws: true } : backend])),
      ...(desktop ? { "/desktop": desktop } : {}),
    };
// .ts.net: `tailscale serve` fronts the server with HTTPS under the tailnet's MagicDNS name.
const allowedHosts = [".ts.net"];

export default defineConfig({
  plugins: [tailwindcss(), react(), fake && fakeBackend()],
  // 127.0.0.1, not localhost: `localhost` binds only ::1 on macOS, and `tailscale serve` proxies to 127.0.0.1.
  server: { host: "127.0.0.1", allowedHosts, proxy },
  preview: { host: "127.0.0.1", allowedHosts, proxy },
});
