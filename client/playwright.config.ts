import { defineConfig } from "@playwright/test";

// Runs against the Vite dev server, so /messages and /sessions hit the fake backend.
export default defineConfig({
  testDir: "e2e",
  // The fake backend's asleep flag is one per server: tests must not interleave.
  workers: 1,
  use: { baseURL: "http://localhost:5199" },
  webServer: {
    command: "npx vite --port 5199 --strictPort",
    url: "http://localhost:5199",
    env: { FAKE_BACKEND: "1" },
    reuseExistingServer: false,
  },
});
