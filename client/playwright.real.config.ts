import { defineConfig } from "@playwright/test";

// Runs the whole stack: Vite proxying to the Kotlin backend, which calls a stub model server.
// The stub speaks the OpenAI chat API, so it stands in for oMLX and llama-server alike.
export default defineConfig({
  testDir: "e2e-real",
  use: { baseURL: "http://localhost:5198" },
  webServer: [
    { command: "node e2e-real/stub-model.mjs", port: 18000, reuseExistingServer: false },
    {
      command:
        "rm -f build/e2e.sqlite* && ./gradlew bootRun --args='--server.port=18080 --omlx.base-url=http://127.0.0.1:18000 --omlx.model=stub --personal-assistant.models.running=stub --personal-assistant.models.choice-file=build/e2e.model --llama-cpp.base-url=http://127.0.0.1:18000 --personal-assistant.db-path=build/e2e.sqlite'",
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
