import { defineConfig } from "@playwright/test";

// Runs the whole stack: Vite proxying to the Rust backend, which calls a stub model server.
// The stub speaks the OpenAI chat API, so it stands in for oMLX and llama-server alike.
export default defineConfig({
  testDir: "e2e-real",
  use: { baseURL: "http://localhost:5198" },
  webServer: [
    { command: "node e2e-real/stub-model.mjs", port: 18000, reuseExistingServer: false },
    // Google's token endpoint and the Gmail API, for the Gmail Connector (ADR 0022). Invented mail only.
    { command: "node e2e-real/fake-gmail.mjs", port: 18081, reuseExistingServer: false },
    {
      // PA_CONFIG names the example file so a local config.toml cannot change the run.
      command: "rm -f target/e2e.sqlite* && cargo build --bin connector-gmail && cargo run --bin personal-assistant",
      cwd: "..",
      env: {
        PA_CONFIG: "config.example.toml",
        PA_PORT: "18080",
        PA_DB_PATH: "target/e2e.sqlite",
        PA_ENGINE: "llama-cpp",
        PA_MODEL_URL: "http://127.0.0.1:18000",
        PA_EMBEDDING_URL: "http://127.0.0.1:18000",
        NOTEBOOK_PATH: "",
        CALENDAR_ICS_URL: "",
        PA_GMAIL_ENABLED: "true",
        GMAIL_CLIENT_ID: "fake-client-id",
        GMAIL_CLIENT_SECRET: "fake-client-secret",
        GMAIL_REFRESH_TOKEN: "fake-refresh-token",
        GMAIL_API_BASE_URL: "http://127.0.0.1:18081",
        GMAIL_OAUTH_BASE_URL: "http://127.0.0.1:18081",
      },
      port: 18080,
      timeout: 600_000,
      reuseExistingServer: false,
    },
    {
      command: "npx vite --port 5198 --strictPort",
      env: { BACKEND_URL: "http://127.0.0.1:18080" },
      url: "http://localhost:5198",
      reuseExistingServer: false,
    },
  ],
});
