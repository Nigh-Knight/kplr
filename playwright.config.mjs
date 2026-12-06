import { defineConfig } from '@playwright/test';

const port = Number(process.env.KPLR_TEST_PORT || 14173);
if (!Number.isInteger(port) || port < 1024 || port > 65535) throw new Error('Invalid KPLR_TEST_PORT');
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: './tests/browser',
  timeout: 120_000,
  expect: { timeout: 15_000 },
  fullyParallel: false,
  workers: 1,
  reporter: 'list',
  use: {
    baseURL,
    headless: true,
    launchOptions: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH
      ? { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH } : {},
    // Never record traces: they could capture credentials in a non-test run.
    trace: 'off',
    screenshot: 'only-on-failure',
  },
  webServer: {
    command: `python3 scripts/serve-web.py --port ${port}`,
    url: baseURL,
    reuseExistingServer: false,
  },
});
