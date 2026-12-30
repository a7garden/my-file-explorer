/** 움직이는 동안 되돌아가거나 옆으로 밀리는 장면이 없다. 한 장면만 어긋나도 버벅이는 것으로 보이는데, 다 움직인 모양만 보아서는 모른다. */

import type { JSHandle, Page } from '@playwright/test';
import { expect, look, shown, test } from './app';
import { docx } from './documents';
import { pick } from './menus';
import { cleanOf, HOME, LONG, LONGS, sample, SITE } from './sample';
import { job } from './scenes';
import { connect, settled } from './shim';
import { row } from './windows';

/** 본보기 자료로 이 폴더나 홈을 연다. 시계를 멈추면 한 장면만 번쩍이는 것을 놓치므로 그대로 둔다. */
async function open(page: Page, folder?: string, answers: Parameters<typeof sample>[1] = {}) {
  const core = sample(folder === undefined ? {} : { tabs: { folder } }, answers);
  await connect(page, core);
  await page.goto('/');
  await page.waitForSelector('.shell');
  return core;
}

/** 움직임이 모두 끝나고, 조금 더 기다려도 새로 시작한 것이 없을 때까지 */
async function calm(page: Page) {
  do {
    await settled(page);
    await page.waitForTimeout(150);
  } while (await page.evaluate(() => document.getAnimations().some(({ playState, effect }) => playState === 'running' && effect!.getComputedTiming().endTime !== Infinity)));
}

/** 움직임만 이만큼 느리게 한다. 함께 도는 시험 때문에 장면이 빠져도, 부드럽게 가는 것과 한 번에 뛰는 것이 갈린다. */
const SLOW = 3;
async function slowly(page: Page) {
  // 움직이는 중에 바꾸면 그 움직임은 시작한 때가 어긋나 한참 서 있는다.
  await calm(page);
  const devtools = await page.context().newCDPSession(page);
  await devtools.send('Animation.enable');
  await devtools.send('Animation.setPlaybackRate', { playbackRate: 1 / SLOW });
}

interface Frame<T> {
  /** 움직임이 쓰는 시계로 잰 때(밀리초). 장면이 늦게 그려져도 그만큼 나아가 있다. */
  t: number;
  seen: T;
}
/** `act`를 하기 전부터 다 움직일 때까지, 그려지는 장면마다 `eye`가 화면에서 본 것을 적는다. */
async function film<T>(page: Page, eye: () => T, act: () => Promise<unknown>): Promise<Frame<T>[]> {
  const reel = await page.evaluateHandle((eye) => {
    const reel = { on: true, frames: [] as Frame<T>[] };
    const each = () => {
      reel.frames.push({ t: Number(document.timeline.currentTime), seen: eye() });
      if (reel.on) requestAnimationFrame(each);
    };
    each();
    return reel;
  }, (await page.evaluateHandle(`(${eye})`)) as JSHandle<() => T>);
  await act();
  await calm(page);
  return reel.evaluate((reel) => {
    reel.on = false;
    return reel.frames;
  });
}

/** 무엇이 어디에 있는지. 보이지 않으면 null */
type Spot = { what: string; x: number; y: number } | null;
/** 한 장면에 6px 넘게 뛴 곳. 떠 있는 것은 1밀리초에 1.2px(`fastest`)보다 빨리 미끄러지지 않으므로, 장면이 빠졌으면 그만큼은 뺀다. */
const jumps = (frames: Frame<Spot[]>[], fastest = 1.2) => frames.flatMap(({ t, seen }, i) => seen.flatMap((now) => {
  const [before, gap] = [frames[i - 1]?.seen.find((one) => one && one.what === now?.what), t - (frames[i - 1]?.t ?? 0)];
  if (!before || !now) return [];
  const [x, y] = [now.x - before.x, now.y - before.y].map(Math.round) as [number, number];
  return Math.max(Math.abs(x), Math.abs(y)) > 6 + gap * fastest ? [`${now.what}: ${Math.round(gap)}ms 사이에 옆으로 ${x}, 아래로 ${y}`] : [];
}));

/** 안에 든 것이 `over`만큼 넘쳐서 막대가 생기도록 창의 높이를 맞춘다. 음수면 그만큼 남는다. */
async function fit(page: Page, scroller: string, width: number, over: number) {
  await page.setViewportSize({ width, height: 420 });
  const { rest, all } = await page.locator(scroller).evaluate((one) => ({ rest: innerHeight - one.clientHeight, all: one.scrollHeight }));
  await page.setViewportSize({ width, height: rest + all - over });
}
const barred = (page: Page, scroller: string) => page.locator(scroller).evaluate((one) => one.scrollHeight > one.clientHeight);
/** 장면마다 달라진 것만 */
const kinds = <T>(all: T[]) => [...new Set(all)];

test('왼쪽 구역을 접고 펴는 동안 높이가 되돌아가지 않고, 막대가 없어지고 생겨도 옆으로 밀리지 않는다', async ({ app }) => {
  await app.start();
  const { page } = app;
  await fit(page, '.side-list', 1200, 40);
  const title = page.locator('.side-section > button').first();
  const press = async () => {
    const seen = await film(page, () => ({
      height: Math.round(document.querySelector('.side-list > :first-child')!.getBoundingClientRect().height),
      rights: [...document.querySelectorAll('.side-section')].map((one) => Math.round(one.getBoundingClientRect().right)),
    }), () => title.click());
    return { heights: seen.map(({ seen }) => seen.height), rights: kinds(seen.flatMap(({ seen }) => seen.rights)) };
  };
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
  // 줄마다 적힌 날짜와, 그 위의 제목
  const press = async (key: string) => kinds((await film(
    page, () => [...document.querySelectorAll('.pane :is(.values, .columns > :nth-child(2))')].map((one) => Math.round(one.getBoundingClientRect().left)),
    () => page.keyboard.press(key),
  )).flatMap(({ seen }) => seen));
  expect(await barred(page, '.pane .scroller'), '접혀 있으면 막대가 없다').toBe(false);
  const open = await press('ArrowRight');
  await expect(app.row('안 0.txt')).toBeVisible();
  expect(await barred(page, '.pane .scroller'), '펼치면 막대가 생긴다').toBe(true);
  const shut = await press('ArrowLeft');
  expect(await barred(page, '.pane .scroller')).toBe(false);
  expect([open.length, shut.length], `왼쪽 끝: ${open.join()} / ${shut.join()}`).toEqual([1, 1]);
});

test('큰 미리보기를 여닫는 동안, 떠 있는 진행 막대와 알림은 한 번에 뛰지 않는다', async ({ page }) => {
  const core = await open(page, LONGS);
  // 넓은 창에서는 고른 것의 패널이 나온다. 크게 열면 패널이 들어가고 닫으면 다시 나와서, 아래에 뜬 것도 함께 옮겨 간다.
  await row(page, `${LONG}.pdf`).click();
  const [enter, back] = [async () => {
    await page.keyboard.press('Space');
    await expect(page.getByRole('toolbar', { name: '쪽과 배율' })).toBeVisible({ timeout: 15_000 });
  }, () => page.keyboard.press('Escape')];
  // 문서를 그리는 엔진을 처음 켤 때는 장면이 많이 빠진다.
  await enter();
  await expect(shown(page)).toBeVisible();
  await back();
  await slowly(page);
  const spots = () => ['.jobs', '.toast'].map((part): Spot => {
    const one = document.querySelector(`.dock ${part}`);
    if (!one) return null;
    const { x, y } = one.getBoundingClientRect();
    return { what: one.textContent, x, y };
  });
  for (const [what, act] of [['열기', enter], ['닫기', back]] as const) {
    for (const phase of ['running', 'done'] as const) core.emit({ type: 'jobs', data: [job({ id: 1 }), job({ id: 2, kind: 'trash', phase, results: ['가'] })] });
    await expect(page.locator('.toast')).toBeVisible();
    await calm(page);
    const seen = await film(page, spots, act);
    expect(jumps(seen), what).toEqual([]);
  }
});

test('다음 문서로 넘기는 동안에도 진행 막대는 한 번에 뛰지 않는다', async ({ page }) => {
  const core = await open(page, LONGS);
  await row(page, `${LONG}.pdf`).click();
  await page.keyboard.press('Space');
  await expect(shown(page)).toBeVisible({ timeout: 15_000 });
  core.emit({ type: 'jobs', data: [job({})] });
  await expect(page.locator('.jobs')).toBeVisible();
  await calm(page);
  await slowly(page);
  const spot = (): Spot[] => {
    const { x, y } = document.querySelector('.dock .jobs')!.getBoundingClientRect();
    return [{ what: '진행 막대', x, y }];
  };
  const seen = await film(page, spot, async () => {
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('toolbar', { name: '슬라이드와 배율' })).toBeVisible({ timeout: 15_000 });
  });
  expect(jumps(seen)).toEqual([]);
});

test('진행 막대는 진행률과 남은 시간이 바뀌어도 너비가 그대로다', async ({ page }) => {
  const core = await open(page, SITE);
  const places = new Set<string>();
  for (const [progress, etaSecs] of [[0, null], [0.09, 3], [0.11, 3], [0.19, 3540], [1, 86_340]] as const) {
    core.emit({ type: 'jobs', data: [job({ progress, etaSecs })] });
    await expect(page.locator('.job > small')).toContainText(`${Math.round(progress * 100)}%`);
    await calm(page);
    places.add(await page.locator('.jobs, .jobs button').evaluateAll((all) => all.map((one) => `${Math.round(one.getBoundingClientRect().left)}~${Math.round(one.getBoundingClientRect().right)}`).join(' ')));
  }
  expect([...places], '막대와 버튼의 왼쪽과 오른쪽 끝').toHaveLength(1);
});

test('다른 작업이 접혀 있어도 공간이 부족하다는 말은 잘리지 않는다', async ({ page }) => {
  const core = await open(page, SITE);
  core.emit({ type: 'jobs', data: [job({ phase: 'diskFull' }), job({ id: 2, phase: 'waiting' })] });
  const what = page.locator('.job-text > .cut').last();
  await expect(what).toHaveText('공간이 부족해 멈췄습니다');
  // 글꼴이 늦게 오거나 막대가 아직 넓어지는 중이면 너비가 다르다.
  await page.evaluate(() => document.fonts.ready.then(() => {}));
  await calm(page);
  expect(await what.evaluate((one) => one.scrollWidth - one.clientWidth), '가려진 글자의 너비').toBeLessThanOrEqual(0);
});

test('탭이 늘어 좁아질 때, 앞 탭의 닫기 버튼이 옆으로 밀리며 흐려지지 않는다', async ({ page }) => {
  await open(page, LONGS);
  const width = async () => (await page.locator('.tab').first().boundingBox())!.width;
  const wide = await width();
  for (let i = 0; i < 3; i++) await page.keyboard.press('Control+t');
  await calm(page);
  expect(await width(), '네 개까지는 제 너비다').toBe(wide);
  await slowly(page);
  const spots = () => [...document.querySelectorAll('.tab .icon-button')].map((one, i): Spot => {
    const { x, y } = one.getBoundingClientRect();
    return Number(getComputedStyle(one).opacity) > 0.05 ? { what: `${i + 1}번째 탭의 닫기`, x, y } : null;
  });
  const seen = await film(page, spots, () => page.keyboard.press('Control+t'));
  expect(await width(), '다섯 개부터 좁아진다').toBeLessThan(wide);
  expect(jumps(seen)).toEqual([]);
});

test('길이가 제각각인 긴 글을 크게 열어도, 줄 번호는 첫 장면부터 제 줄의 옆에 있다', async ({ app }) => {
  app.files({ '글/회의록.txt': Array.from({ length: 3000 }, (_, i) => `${i + 1}번째 줄 ${'가나다라 마바사 '.repeat(i % 7 === 3 ? 60 : i % 5)}`).join('\n') });
  await app.start();
  const { page } = app;
  await app.go(app.path('글'));
  await app.row('회의록.txt').click();
  await calm(page);
  const seen = await film(page, () => {
    const editor = document.querySelector('.preview .cm-editor');
    if (!editor?.checkVisibility({ visibilityProperty: true })) return null;
    const tops = (part: string) => [...editor.querySelectorAll(part)].map((one) => one.getBoundingClientRect()).filter(({ height }) => height > 0).map(({ top }) => top);
    const numbers = tops('.cm-lineNumbers > .cm-gutterElement');
    return Math.round(Math.max(...tops('.cm-line').map((top, i) => Math.abs(top - numbers[i]!))));
  }, () => look(app, '회의록.txt'));
  const off = seen.flatMap(({ seen }) => seen ?? []);
  expect(off.length, '글이 나온 장면의 수').toBeGreaterThan(5);
  expect(Math.max(...off), '줄 번호가 어긋난 거리').toBeLessThan(4);
});

test('다음 워드 문서로 넘길 때, 아직 그리지 않은 빈 종이가 먼저 나왔다가 사라지지 않는다', async ({ app }) => {
  const long = (name: string) => docx([{ heading: name }, ...Array.from({ length: 80 }, (_, i) => `${name}의 ${i + 1}번째 문단입니다. ${'가나다라 마바사 '.repeat(5)}`)]);
  app.files({ '문서/1 계획.docx': long('계획'), '문서/2 결과.docx': long('결과') });
  await app.start();
  const { page } = app;
  await app.go(app.path('문서'));
  await look(app, '1 계획.docx');
  await calm(page);
  const seen = await film(page, () => [...document.querySelectorAll('.preview .take[data-wait] .paper')].some((one) => one.checkVisibility({ visibilityProperty: true })), async () => {
    await page.keyboard.press('ArrowDown');
    await expect(page.locator('.preview .crumbs h1')).toHaveText('2 결과.docx');
    await expect(page.locator('.preview .take')).toHaveCount(1);
    await expect(shown(page)).toBeVisible({ timeout: 15_000 });
  });
  expect(seen.filter(({ seen }) => seen), '빈 종이가 보인 장면').toHaveLength(0);
});

/** 더보기에서 디스크 정리나 폴더 정리를 연다. */
async function arrange(page: Page, what: '디스크 정리' | '폴더 정리') {
  await page.getByRole('button', { name: '더보기' }).first().click();
  await pick(page, '정리와 용량', what);
  await expect(page.locator(what === '디스크 정리' ? '.clean-over' : '.tidy-row').first()).toBeVisible();
}
const clean = (page: Page) => arrange(page, '디스크 정리');

test('디스크 정리에 들어가고 나와도 찾는 칸은 제자리에 있다', async ({ page }) => {
  await open(page, 'C:\\');
  const search = page.getByRole('search');
  const place = await search.boundingBox();
  await clean(page);
  expect(await search.boundingBox()).toEqual(place);
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(page.locator('.clean-over')).toHaveCount(0);
  expect(await search.boundingBox()).toEqual(place);
});

test('디스크 정리에서 고르고 빼도 남은 자리와 목록이 밀리지 않는다', async ({ page }) => {
  await open(page, 'C:\\');
  await clean(page);
  const check = page.getByRole('treeitem', { name: '똑같은 파일', exact: true }).locator('[data-check]');
  const own = page.locator('.clean-legend').getByText('휴지통으로 옮길 자리');
  const places = () => Promise.all([page.locator('.clean-legend > :last-child'), check].map((one) => one.boundingBox()));
  // 좁으면 까닭이 아랫줄로 간다.
  for (const width of [1280, 720]) {
    await page.setViewportSize({ width, height: 800 });
    await check.scrollIntoViewIfNeeded();
    await calm(page);
    const before = await places();
    await check.click();
    await expect(own).toBeVisible();
    expect(await places(), `창 ${width}에서 고른 다음의 ‘남은 자리’와 누른 줄`).toEqual(before);
    await check.click();
    await expect(own).toBeHidden();
    expect(await places(), `창 ${width}에서 도로 뺀 다음`).toEqual(before);
  }
});

/** 고르면 오른쪽 패널이 나오고, 풀면 들어간다. 그동안 화면에 보이는 `parts`가 한 번에 뛴 곳을 모은다. 패널의 너비만큼 옮겨 가는 것은 1밀리초에 2.4px까지 간다. */
async function hops(page: Page, parts: string, choose: () => Promise<unknown>, free = () => page.keyboard.press('Escape')) {
  await slowly(page);
  const panel = page.locator('.shell[data-panel]');
  // 목록이 짧아지면 덜 그리므로, 몇 번째인지가 아니라 어느 줄의 몇 번째 칸인지로 알아본다.
  const eye = `() => [...document.querySelectorAll('${parts}')].map((one) => {
    const { x, y, bottom } = one.getBoundingClientRect();
    const line = one.parentElement;
    return bottom > 0 && y < innerHeight ? { what: line.textContent + ' ' + [...line.children].indexOf(one), x, y } : null;
  })` as never as () => Spot[];
  const out = await film(page, eye, async () => {
    await choose();
    await expect(panel).toHaveCount(1);
  });
  const back = await film(page, eye, async () => {
    await free();
    await expect(panel).toHaveCount(0);
  });
  expect(Math.min(out.length, back.length), '본 장면의 수').toBeGreaterThan(5);
  return [...jumps(out, 2.4), ...jumps(back, 2.4)];
}

test('홈에서 최근 파일을 고르고 푸는 동안, 이름 옆의 시각과 폴더는 한 번에 뛰지 않는다', async ({ page }) => {
  await open(page);
  expect(await hops(page, '.home-head > *, .recent > small', () => page.locator('.recent').first().click())).toEqual([]);
});

test('디스크 정리에서 내 파일을 고르고 푸는 동안, 이름 옆의 크기와 까닭은 한 번에 뛰지 않는다', async ({ page }) => {
  await open(page, 'C:\\');
  await clean(page);
  await page.getByRole('treeitem', { name: '똑같은 파일', exact: true }).click();
  const note = page.locator('.clean-line[aria-level="2"] > .clean-note').first();
  await expect(note).toBeVisible();
  expect(await hops(page, '.clean-over > button, .clean-legend > li, .clean-size, .clean-note', () => note.click())).toEqual([]);
});

test('디스크 정리에서 누르자마자 없는 갈래를 치우느라 줄이 올라오지 않는다', async ({ page }) => {
  // 하나만 없으면 그대로 두므로 둘을 비운다.
  await open(page, 'C:\\', { clean_look: ({ since }: { since: number }) => cleanOf(since, since ? {} : { items: cleanOf().items.filter(({ kind }) => kind !== 'app') }) });
  await clean(page);
  const none = page.getByRole('treeitem', { name: '오류 보고', exact: true });
  const [x, y] = await page.getByRole('treeitem', { name: '똑같은 파일', exact: true }).evaluate((one) => {
    const { left, top } = one.getBoundingClientRect();
    return [left + 200, top + 10] as const;
  });
  await page.mouse.move(x, y);
  await expect(none).toBeVisible();
  // 줄 위에서 가만히 있은 지 2.5초가 되면 치운다. 그 바로 앞에 누르면 그때부터 다시 기다린다.
  await page.waitForTimeout(2200);
  await page.mouse.down();
  await page.mouse.up();
  await page.waitForTimeout(1000);
  await expect(none).toBeVisible({ timeout: 1 });
  await expect(none).toHaveCount(0);
});

test('폴더 정리에서 오른쪽 패널을 여닫는 동안, 화살표와 새 이름, 까닭은 한 번에 뛰지 않는다', async ({ page }) => {
  await open(page, `${HOME}\\Downloads`);
  // 패널이 나오면 ‘지금’ 칸까지 좁아지는 너비
  await page.setViewportSize({ width: 1160, height: 800 });
  await arrange(page, '폴더 정리');
  const button = page.getByRole('button', { name: '오른쪽 패널', exact: true });
  expect(await hops(page, '.tidy-tools > *, .tidy-heads > *, .tidy-arrow, .tidy-place, .tidy-to, .tidy-note', () => button.click(), () => button.click())).toEqual([]);
});

test('이름으로 가기에서 결과가 줄어 막대가 없어져도 오른쪽 글자는 밀리지 않는다', async ({ page }) => {
  await open(page, `${HOME}\\Documents`);
  await page.keyboard.press('Control+k');
  const note = page.locator('.jump-row').filter({ has: page.getByText('사진', { exact: true }) }).locator('small').last();
  await expect(note).toBeVisible();
  await calm(page);
  const end = () => note.evaluate((one) => Math.round(one.getBoundingClientRect().right));
  expect(await barred(page, '.jump-list'), '처음에는 막대가 있다').toBe(true);
  const before = await end();
  await page.keyboard.type('사진');
  await expect.poll(() => barred(page, '.jump-list'), '몇 개만 남으면 막대가 없다').toBe(false);
  await calm(page);
  expect(await end()).toBe(before);
});
