// Real-backend E2E: sl-server (fresh seeded database) + the production UI, through the browser.
// Run with `pnpm -C ui e2e:real` (builds the UI and the binaries first). Setup and outputs: docs/04-plan/dev-environment.md §2a.
import { defineConfig } from '@playwright/test';
import { E2E_BASE_URL, RUN_DIR } from './e2e-real/config';

export default defineConfig({
  testDir: './e2e-real/specs',
  // One worker: every spec shares one database, in file order. Tests create unique rows; they never
  // depend on rows another test has not created itself (except the seed).
  workers: 1,
  fullyParallel: false,
  // No retries: a flaky test must show up, not be hidden. Failures keep a trace and a screenshot.
  retries: 0,
  forbidOnly: !!process.env.CI,
  timeout: 60_000,
  expect: { timeout: 10_000 },
  outputDir: `${RUN_DIR}/results`,
  reporter: [
    ['list'],
    ['html', { open: 'never', outputFolder: `${RUN_DIR}/report` }],
    ['junit', { outputFile: `${RUN_DIR}/junit.xml` }],
  ],
  globalSetup: './e2e-real/global-setup.ts',
  globalTeardown: './e2e-real/global-teardown.ts',
  use: {
    baseURL: E2E_BASE_URL,
    // Same size as the mock suite (playwright.config.ts) and the plan's 1366-wide counter layout.
    viewport: { width: 1366, height: 728 },
    locale: 'en-US',
    timezoneId: 'Asia/Colombo',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    video: 'off',
  },
  projects: [{ name: 'chromium-real', use: { browserName: 'chromium' } }],
});
