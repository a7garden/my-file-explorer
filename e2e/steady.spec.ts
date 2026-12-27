/** 움직이는 동안 되돌아가거나 옆으로 밀리는 장면이 없다. 한 장면만 어긋나도 버벅이는 것으로 보이는데, 다 움직인 모양만 보아서는 모른다. */

import type { Page } from '@playwright/test';
import { expect, test } from './app';

/** `act`를 한 뒤 다 움직일 때까지, 그려지는 장면마다 `part`의 높이와 `ends`의 오른쪽 끝을 적는다. */
async function film(page: Page, part: string, ends: string, act: () => Promise<void>) {
  await page.evaluate(([part, ends]) => {
    const heights: number[] = [];
    const rights = new Set<number>();
    const from = performance.now();
    (window as unknown as { film: Promise<unknown> }).film = new Promise((done) => {
      const each = () => {
        heights.push(Math.round(document.querySelector(part)!.getBoundingClientRect().height));
        for (const one of document.querySelectorAll(ends)) rights.add(Math.round(one.getBoundingClientRect().right));
        if (performance.now() - from < 900) requestAnimationFrame(each);
        else done({ heights, rights: [...rights] });
      };
      each();
    });
  }, [part, ends] as const);
  await act();
  return page.evaluate(() => (window as unknown as { film: Promise<{ heights: number[]; rights: number[] }> }).film);
}

/** 안에 든 것이 `over`만큼 넘쳐서 막대가 생기도록 창의 높이를 맞춘다. 음수면 그만큼 남는다. */
async function fit(page: Page, scroller: string, width: number, over: number) {
  await page.setViewportSize({ width, height: 420 });
  const { rest, all } = await page.locator(scroller).evaluate((one) => ({ rest: innerHeight - one.clientHeight, all: one.scrollHeight }));
  await page.setViewportSize({ width, height: rest + all - over });
}
const barred = (page: Page, scroller: string) => page.locator(scroller).evaluate((one) => one.scrollHeight > one.clientHeight);

test('왼쪽 구역을 접고 펴는 동안 높이가 되돌아가지 않고, 막대가 없어지고 생겨도 옆으로 밀리지 않는다', async ({ app }) => {
  await app.start();
  const { page } = app;
  await fit(page, '.side-list', 1200, 40);
  const title = page.locator('.side-section > button').first();
  const press = () => film(page, '.side-list > :first-child', '.side-section', () => title.click());
  expect(await barred(page, '.side-list'), '다 펴 두면 막대가 있다').toBe(true);

  const shut = await press();
  expect(await barred(page, '.side-list'), '하나를 접으면 막대가 없다').toBe(false);
  expect(shut.heights.filter((height, i) => height > shut.heights[i - 1]!), `접는 동안의 높이: ${shut.heights.join()}`).toEqual([]);
  expect(shut.heights.at(-1)).toBeLessThan(shut.heights[0]! / 2);
  expect(shut.rights, '접는 동안의 오른쪽 끝').toHaveLength(1);

  const open = await press();
  expect(await barred(page, '.side-list')).toBe(true);
  expect(open.heights.filter((height, i) => height < open.heights[i - 1]!), `펴는 동안의 높이: ${open.heights.join()}`).toEqual([]);
  expect(open.heights.at(-1)).toBe(shut.heights[0]);
  expect(open.rights, '펴는 동안의 오른쪽 끝').toEqual(shut.rights);
});

test('목록이 길어져 막대가 생기거나 짧아져 없어져도 날짜와 크기는 옆으로 밀리지 않는다', async ({ app }) => {
  app.files(Object.fromEntries(Array.from({ length: 24 }, (_, i) => [i < 4 ? `자료/폴더/안 ${i}.txt` : `자료/파일 ${i}.txt`, '가'])));
  await app.start();
  const { page } = app;
  await app.go(app.path('자료'));
  await app.row('폴더').waitFor();
  await page.keyboard.press('Control+Shift+Digit9');
  await expect(page.locator('.list[data-mode="tree"]')).toBeVisible();
  // 고른 것의 패널이 나와서 목록이 좁아지지 않는 너비
  await fit(page, '.pane .scroller', 940, -40);
  await app.row('폴더').click();
  await app.settled();
  const press = (key: string) => film(page, '.pane .scroller', '.pane .values, .pane .columns', () => page.keyboard.press(key));
  expect(await barred(page, '.pane .scroller'), '접혀 있으면 막대가 없다').toBe(false);
  const open = await press('ArrowRight');
  await expect(app.row('안 0.txt')).toBeVisible();
  expect(await barred(page, '.pane .scroller'), '펼치면 막대가 생긴다').toBe(true);
  const shut = await press('ArrowLeft');
  expect(await barred(page, '.pane .scroller')).toBe(false);
  expect([open.rights.length, shut.rights.length], `오른쪽 끝: ${open.rights.join()} / ${shut.rights.join()}`).toEqual([1, 1]);
});
