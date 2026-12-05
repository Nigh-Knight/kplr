import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests/browser',
  timeout: 120_000,
  expect: { timeout: 15_000 },
  fullyParallel: false,
  workers: 1,
  reporter: 'list',
  use: {
    baseURL: 'http://127.0.0.1:14173',
    headless: true,
    launchOptions: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH
      ? { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH } : {},
    // Never record traces: they could capture credentials in a non-test run.
    trace: 'off',
    screenshot: 'only-on-failure',
  },
  webServer: {
    command: 'python3 scripts/serve-web.py --port 14173',
    url: 'http://127.0.0.1:14173',
    reuseExistingServer: false,
  },
});
