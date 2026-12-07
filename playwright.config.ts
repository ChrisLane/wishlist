import { defineConfig, devices } from "@playwright/test";

const port = process.env.PLAYWRIGHT_PORT ?? "3100";
const baseURL = process.env.PLAYWRIGHT_BASE_URL ?? `http://localhost:${port}`;

// Browser tests create accounts and claims. Refuse to run against anything that
// is not clearly a disposable database (the isolated E2E database listens on
// 55432; CI uses a throwaway service database named in DATABASE_URL).
const databaseUrl = process.env.DATABASE_URL ?? "";
const disposableDatabase = /:55432\/|wishlist-test|e2e-only|[/_-](test|e2e)\b/i.test(databaseUrl);
if (!disposableDatabase && !process.env.ALLOW_NON_DISPOSABLE_DATABASE) {
  throw new Error(
    "Playwright tests need a disposable DATABASE_URL (use `npm run test:e2e:local`). " +
      "Set ALLOW_NON_DISPOSABLE_DATABASE=1 only if you are certain the database can be wiped.",
  );
}

export default defineConfig({
  testDir: "./tests/e2e",
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? "github" : "list",
  timeout: 45_000,
  expect: { timeout: 8_000 },
  use: {
    baseURL,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [{
    name: "chromium",
    use: { ...devices["Desktop Chrome"] },
  }],
  webServer: process.env.PLAYWRIGHT_BASE_URL ? undefined : {
    command: "cargo run",
    url: `${baseURL}/health/ready`,
    reuseExistingServer: false,
    timeout: 120_000,
    env: {
      ...process.env,
      PORT: port,
      RP_ID: "localhost",
      RP_ORIGIN: baseURL,
    },
  },
});
