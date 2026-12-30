/** 이름과 거기에 딸린 것은 한 줄에 붙어 있고, 남는 자리는 한쪽에 모인다. 겹치거나 줄이 나뉘는 것은 layout.spec.ts가 화면마다 본다. */

import { expect, test, type Page } from '@playwright/test';
import type { TableInfo } from '../src/bindings/core';
import { pick } from './menus';
import { CONNECTIONS, HOME, LONG, LONGS, NOW, PHOTOS } from './sample';
import { resize, settled } from './shim';
import { at, open, row } from './windows';

const DESKTOP = `${HOME}\\Desktop`;
const recents = (names: string[]) => ({
  recent_files: () => names.map((name, i) => ({ path: `${DESKTOP}\\${name}`, name, folder: DESKTOP, time: NOW - i * 60_000, size: 2048 })),
});
/** 이 글들이 놓인 왼쪽과 오른쪽 끝. 칸이 아니라 글자의 자리다. */
const inks = (page: Page, parts: string) => page.locator(parts).evaluateAll((all) => all.map((one) => {
  const range = document.createRange();
  range.selectNodeContents(one);
  const { left, right } = range.getBoundingClientRect();
  return [Math.round(left), Math.round(right)] as const;
}));

test('홈의 최근 파일은 시각과 폴더를 이름 바로 옆에 붙이고, 창이 넓어져도 벌어지지 않는다', async ({ page }) => {
  await open(page, {}, recents(['메모.txt', '2026년 하반기 고객 설문 결과와 부서별 의견 정리본.xlsx', '제주 일정.hwp']));
  const places = () => page.locator('.recent').evaluateAll((rows) => rows.map((row) => {
    const name = document.createRange();
    name.selectNodeContents(row.querySelector('.name')!);
    return { end: Math.round(name.getBoundingClientRect().right), rest: [...row.querySelectorAll('small')].map((one) => Math.round(one.getBoundingClientRect().left)) };
  }));
  await resize(page, 1280);
  const near = await places();
  expect(new Set(near.map(({ rest }) => `${rest}`)).size, '줄마다 시각과 폴더의 자리').toBe(1);
  const longest = Math.max(...near.map(({ end }) => end));
  expect(near[0]!.rest[0]! - longest, '가장 긴 이름과 시각 사이').toBeLessThan(100);
  expect(near[0]!.rest[0]! - longest).toBeGreaterThan(0);
  await resize(page, 1920);
  expect(await places()).toEqual(near);
});

test('홈의 최근 파일은 창이 높으면 더 보이고, 낮아도 열두 개는 보인다', async ({ page }) => {
  await open(page, {}, recents(Array.from({ length: 80 }, (_, i) => `보고서 ${i + 1}.docx`)));
  const rows = page.locator('.recent');
  const more = page.getByRole('button', { name: '더 보기', exact: true });
  await resize(page, 1280, 1300);
  await expect.poll(() => rows.count()).toBeGreaterThan(20);
  const [list, button] = await Promise.all([page.locator('.home').locator('..').boundingBox(), more.boundingBox()]);
  const left = list!.y + list!.height - button!.y - button!.height;
  expect(left, '‘더 보기’ 아래에 남은 자리').toBeGreaterThanOrEqual(0);
  expect(left).toBeLessThan(130);
  await more.click();
  await expect(rows).toHaveCount(80);

  await page.setViewportSize({ width: 1280, height: 420 });
  await page.reload();
  await expect(rows).toHaveCount(12);
});

test('자주 가는 폴더는 한 줄에 넷, 둘, 하나로만 놓여 하나만 따로 떨어지지 않는다', async ({ page }) => {
  await open(page, {});
  await expect(page.locator('.folder-card')).toHaveCount(4);
  const seen: number[] = [];
  for (const width of [720, 800, 900, 1000, 1080, 1200, 1280, 1440, 1600, 1920]) {
    await resize(page, width);
    seen.push(await page.locator('.cards').evaluate((cards) => getComputedStyle(cards).gridTemplateColumns.split(' ').length));
  }
  expect(seen.filter((columns) => ![1, 2, 4].includes(columns)), `너비마다 한 줄에 놓인 수: ${seen}`).toEqual([]);
  expect(seen.at(-1)).toBe(4);
});

test('디스크 정리는 갈래마다 한 줄이고, 칸이 좁을 때만 까닭이 아랫줄로 간다. 패널이 나와도 줄의 높이는 그대로다', async ({ page }) => {
  await open(page, at('C:\\'));
  await page.getByRole('button', { name: '더보기' }).first().click();
  await pick(page, '정리와 용량', '디스크 정리');
  const kind = (name: string) => page.getByRole('treeitem', { name, exact: true });
  const line = kind('브라우저 캐시');
  /** 이름, 크기, 까닭의 한가운데 높이 */
  const middles = () => line.locator('b, .clean-size, .clean-note').evaluateAll((all) => all.map((one) => {
    const { top, height } = one.getBoundingClientRect();
    return Math.round(top + height / 2);
  }));
  const spread = async () => {
    const all = await middles();
    return Math.max(...all) - Math.min(...all);
  };
  const height = async () => (await line.boundingBox())!.height;
  await resize(page, 1080);
  expect(await spread(), '넓으면 한 줄').toBeLessThanOrEqual(2);
  const wide = await height();

  // 내 파일을 하나 고르면 오른쪽 패널이 나와 목록이 좁아진다.
  await kind('똑같은 파일').click();
  await page.locator('.clean-line[aria-level="2"]').first().locator('.clean-note').click();
  await expect(page.locator('.shell')).toHaveAttribute('data-panel');
  await settled(page);
  expect(await height(), '패널이 나온 다음').toBe(wide);
  expect(await spread()).toBeLessThanOrEqual(2);

  await resize(page, 720);
  expect(await height(), '좁은 창').toBeGreaterThan(wide);
  expect(await spread()).toBeGreaterThan(10);
});

test('폴더 정리는 지금 이름과 새 이름, 까닭을 붙여 놓고, 창이 넓어져도 벌어지지 않는다', async ({ page }) => {
  await open(page, at(`${HOME}\\Downloads`));
  await page.getByRole('button', { name: '더보기' }).first().click();
  await pick(page, '정리와 용량', '폴더 정리');
  const line = page.locator('.tidy-row').filter({ has: page.locator('.tidy-from [data-tip="IMG_20261001_101500.jpg"]') });
  await expect(line).toBeVisible();
  /** 지금 이름의 끝, 화살표, 새 이름의 앞과 끝, 까닭 */
  const places = () => line.evaluate((row) => {
    const box = (part: string) => row.querySelector(part)!.getBoundingClientRect();
    const ink = (part: string) => {
      const range = document.createRange();
      range.selectNodeContents(row.querySelector(part)!);
      return range.getBoundingClientRect();
    };
    return [ink('.tidy-from > .name').right, box('.tidy-arrow').left, ink('.tidy-to > .name').left, ink('.tidy-to > .name').right, box('.tidy-note').left].map(Math.round);
  });
  /** 상자와 맨 아래 버튼의 오른쪽 끝 */
  const ends = () => page.locator('.tidy-card, .tidy-foot > button').evaluateAll((all) => all.map((one) => Math.round(one.getBoundingClientRect().right)));
  await resize(page, 1440);
  const [near, end] = [await places(), await ends()];
  const gaps = near.slice(1).map((at, i) => at - near[i]!);
  expect(gaps[0], `이름과 화살표 사이: ${near}`).toBeLessThan(130);
  expect(gaps[3], `새 이름과 까닭 사이: ${near}`).toBeLessThan(130);
  expect(new Set(end).size, `상자와 버튼의 오른쪽 끝: ${end}`).toBe(1);
  await resize(page, 1920);
  expect(await places()).toEqual(near);
  expect(await ends()).toEqual(end);
});

/** 고른 것을 크게 본다. */
const enlarge = async (page: Page, name: string) => {
  await row(page, name).click();
  await page.keyboard.press('Space');
  await expect(page.locator('.preview .take[data-on]:not([data-wait])').first()).toBeVisible();
};

test('압축 파일의 미리보기는 날짜와 크기를 이름 바로 옆에 붙이고, 안으로 들여도 줄마다 같은 자리에 놓는다', async ({ page }) => {
  await open(page, at(LONGS));
  await enlarge(page, `${LONG}.zip`);
  const places = async () => ({ names: await inks(page, '.zip-row:not(:first-child) .name'), rest: await inks(page, '.zip-when:not(:empty), .zip-size:not(:empty)'), button: await inks(page, '.facts > *') });
  await resize(page, 1440);
  const near = await places();
  const days = near.rest.filter((_, i) => i % 2 === 0).map(([left]) => left);
  expect(new Set(days).size, `줄마다 날짜의 자리: ${days}`).toBe(1);
  expect(days[0]! - Math.max(...near.names.map(([, right]) => right)), '가장 긴 이름과 날짜 사이').toBeLessThan(120);
  expect(near.button[1]![0] - near.button[0]![1], '적힌 말과 ‘압축 풀기’ 사이').toBeLessThan(40);
  await resize(page, 1920);
  expect(await places()).toEqual(near);
});

test('표의 미리보기는 열을 적힌 글에 맞추고, 남는 자리로 칸 사이를 벌리지 않는다', async ({ page }) => {
  const cells = [['김하나', '서울', '1200'], ['이두리', '제주', '800']];
  const info: TableInfo = { encoding: 'utf8', delimiter: 'comma', header: true, rows: cells.length, columns: ['이름', '사는 곳', '금액'].map((title, i) => ({ title, numeric: i === 2 })) };
  await open(page, at(LONGS), { open_table: () => info, table_rows: () => cells.map((row, i) => ({ number: i + 2, cells: row })) });
  await enlarge(page, `${LONG}.csv`);
  await resize(page, 1920);
  const [first] = await page.locator('.sheet-row').evaluateAll((rows) => rows.map((one) => [...one.querySelectorAll('.sheet-cell')].map((cell) => Math.round(cell.getBoundingClientRect().width))));
  expect(Math.max(...first!), `칸의 너비: ${first}`).toBeLessThan(140);
  // 끌어서 바꾼 너비는 그대로 쓴다.
  const edge = (await page.locator('.sheet-size').first().boundingBox())!;
  await page.mouse.move(edge.x + 4, edge.y + 10);
  await page.mouse.down();
  await page.mouse.move(edge.x + 104, edge.y + 10, { steps: 4 });
  await page.mouse.up();
  expect((await page.locator('.sheet-row .sheet-cell').first().boundingBox())!.width).toBeCloseTo(first![0]! + 100, 0);
});

test('보던 중에 연결이 끊기면, ‘다시 연결’은 알리는 말의 바로 옆에 있다', async ({ page }) => {
  await open(page, { ...at(PHOTOS), connections: CONNECTIONS.map((item) => ({ ...item, broken: item.id === 1 })) });
  await resize(page, 1920);
  const notice = page.locator('.notice');
  await expect(notice).toBeVisible();
  const [[, end]] = await inks(page, '.notice > .cut') as [readonly [number, number]];
  const [button, whole] = [(await notice.getByRole('button').boundingBox())!, (await notice.boundingBox())!];
  expect(button.x - end, '말과 버튼 사이').toBeLessThan(40);
  expect(whole.x + whole.width - button.x - button.width, '버튼의 오른쪽에 남은 자리').toBeLessThan(10);
});

test('오른쪽 패널의 위치는 길어도 한 줄이고, 지금 폴더의 이름은 끝까지 보인다', async ({ page }) => {
  await open(page, at(LONGS));
  await row(page, `${LONG}.txt`).click();
  const place = page.locator('.panel .path-name');
  await expect(place).toHaveText(LONGS);
  const seen = await place.evaluate((one) => {
    const text = one.firstElementChild!.firstChild!;
    const box = one.getBoundingClientRect();
    const edge = (at: number) => {
      const range = document.createRange();
      range.setStart(text, at);
      range.setEnd(text, at + 1);
      const { left, right } = range.getBoundingClientRect();
      return left > box.left - 1 && right < box.right + 1;
    };
    return { lines: Math.round(box.height / Number.parseFloat(getComputedStyle(one).lineHeight)), first: edge(0), last: edge(text.textContent!.length - 1) };
  });
  expect(seen).toEqual({ lines: 1, first: false, last: true });
});
