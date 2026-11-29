import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Tauri expects a fixed port. In a plain browser, /api is proxied to the dev
// bridge (`npm run bridge`), which runs the same Rust command layer.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    proxy: { "/api": "http://127.0.0.1:5174" },
    // Lets browser-mode tests load fixtures from stonepath-core/tests.
    fs: { allow: [".."] },
  },
  build: { target: "es2022", chunkSizeWarningLimit: 1000 },
  test: { environment: "node" },
});
