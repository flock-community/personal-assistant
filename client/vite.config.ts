import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fakeBackend } from "./dev/fake-backend";

export default defineConfig({
  plugins: [tailwindcss(), react(), fakeBackend()],
});
