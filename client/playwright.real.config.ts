import { defineConfig } from "@playwright/test";

// Runs the whole stack: Vite proxying to the Kotlin backend, which calls a stub model server.
// The stub speaks the OpenAI chat API, so it stands in for oMLX and llama-server alike.
export default defineConfig({
  testDir: "e2e-real",
  use: { baseURL: "http://localhost:5198" },
  webServer: [
    { command: "node e2e-real/stub-model.mjs", port: 18000, reuseExistingServer: false },
    // Google's token endpoint and the Gmail API, for the Gmail Connector (ADR 0022). Invented mail only.
    { command: "node e2e-real/fake-gmail.mjs", port: 18081, reuseExistingServer: false },
    {
      command:
        "rm -f build/e2e.sqlite* && ./gradlew bootRun --args='--server.port=18080 --omlx.base-url=http://127.0.0.1:18000 --omlx.model=stub --llama-cpp.base-url=http://127.0.0.1:18000 --personal-assistant.db-path=build/e2e.sqlite --connectors.gmail.enabled=true --connectors.gmail.client-id=fake-client-id --connectors.gmail.client-secret=fake-client-secret --connectors.gmail.refresh-token=fake-refresh-token --connectors.gmail.api-url=http://127.0.0.1:18081 --connectors.gmail.oauth-url=http://127.0.0.1:18081'",
      cwd: "../server",
      port: 18080,
      timeout: 180_000,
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
