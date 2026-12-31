import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  outputDir: '../node_modules/.e2e',
  fullyParallel: true,
  workers: 4,
  // GitHub의 컴퓨터는 속도가 들쭉날쭉해 넉넉히 기다리고, 늦어서 실패하면 다시 해 봄
  retries: process.env.CI ? 2 : 0,
  testIgnore: ['installed.spec.ts', ...(process.env.CI ? ['speed.spec.ts'] : [])],
  timeout: process.env.CI ? 60_000 : 20_000,
  expect: { timeout: process.env.CI ? 15_000 : 4_000 },
  reporter: 'list',
  use: {
    baseURL: 'http://localhost:1420',
    viewport: { width: 1280, height: 800 },
    locale: 'ko-KR',
    timezoneId: 'Asia/Seoul',
    // 앱처럼 스크롤 막대가 자리를 차지하게 함. 감추면 막대 때문에 밀리는 것을 모름
    launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] },
  },
  // 처음 빌드할 때는 앱에 담을 사용 조건을 모으느라 Windows용 부품까지 내려받음
  webServer: { command: 'npx vite build && npx vite preview --port 1420 --strictPort', cwd: '..', url: 'http://localhost:1420', reuseExistingServer: true, timeout: 240_000 },
});
