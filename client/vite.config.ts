import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fakeBackend } from "./dev/fake-backend";

export default defineConfig({
  plugins: [react(), fakeBackend()],
});
