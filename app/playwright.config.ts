// Browser tests (M2 redesign step 2 acceptance). Needs `npm i -D @playwright/test`
// and `npx playwright install chromium` (not installed yet; see TESTLOG).
// Runs the dev bridge (Rust command layer over HTTP) and Vite, then drives the
// app in Chromium. Files are named *.e2e.ts so Vitest does not pick them up.

import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  testMatch: "**/*.e2e.ts",
  timeout: 120_000,
  use: { baseURL: "http://localhost:5173", viewport: { width: 1280, height: 800 } },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 800 } } }],
  webServer: [
    { command: "npm run bridge", url: "http://127.0.0.1:5174/api/stonesender_profiles", timeout: 300_000, reuseExistingServer: true },
    { command: "npm run dev", url: "http://localhost:5173", reuseExistingServer: true },
  ],
});
