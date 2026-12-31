import { defineConfig } from '@playwright/test';
import base from './playwright.config';

/** 설치한 앱은 하나뿐이라 하나씩 실행. 리눅스도 GitHub의 Windows 화면(1024×768)에 맞춤 */
export default defineConfig({
  ...base,
  use: { ...base.use, viewport: { width: 1008, height: 720 } },
  testMatch: 'installed.spec.ts',
  testIgnore: undefined,
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  timeout: 180_000,
  expect: { timeout: 10_000 },
  webServer: process.platform === 'win32' ? undefined : base.webServer,
});
