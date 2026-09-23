import type { Plugin } from "vite";

/**
 * Throwaway. Stands in for the Kotlin backend so the client slice has a
 * feedback loop. Replaced wholesale when the real backend lands.
 */
export function fakeBackend(): Plugin {
  return {
    name: "fake-backend",
    configureServer() {
      // Builder A implements both endpoints and the asleep toggle here.
    },
  };
}
