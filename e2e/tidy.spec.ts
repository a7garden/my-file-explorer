import { readdirSync, rmSync, utimesSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { expect, search, test, type App } from './app';
import { docx } from './documents';
import { pick } from './menus';
import { HOME, NOW, untidyOf } from './sample';
import { settled } from './shim';
import { at, calls, open, row as fileRow } from './windows';

// 바뀌는 이름이 스크롤하지 않고도 다 보이게 함
test.use({ viewport: { width: 1280, height: 1100 } });

/** 어질러진 폴더. 이름은 모두 지어낸 것 */
const MESS: Record<string, string | number | Uint8Array> = {
  '카페 하루 메뉴판.hwp': 3100, '카페하루_견적서 20261103.xlsx': 3200, '카페 하루 계약서 - 복사본.pdf': 3300, '카페 하루 로고.png': 'logo', '카페 하루 로고 (1).png': 'logo',
  '회의록 최종.docx': 3400, '회의록 진짜최종.docx': 3500, '2026.11.10 회의록.docx': 3600,
  'IMG_20261018_142233.jpg': 3700, 'KakaoTalk_20261120_093312345.jpg': 3800, 'ChromeSetup.exe': 3900,
  '문서1.docx': docx([{ heading: '신메뉴 시장 조사' }, '3분기 자료']),
  '새 폴더 (2)/': '', '제주도/항공권.pdf': 4000, '제주도/숙소 예약.pdf': 4100, '바로 가기.lnk': 10,
};

/** 고친 날은 적은 차례대로 이틀씩 늦음 */
function mess(app: App, dir = '다운로드', files = MESS) {
  app.files(Object.fromEntries(Object.entries(files).map(([name, content]) => [`${dir}/${name}`, content])));
  Object.keys(files).filter((name) => !name.endsWith('/')).forEach((name, i) => {
    const at = new Date(2026, 9, 1 + i * 2, 10, 0).getTime() / 1000;
    utimesSync(app.path(dir, name), at, at);
  });
}

/** 폴더 안의 모든 것 */
const inside = (app: App, dir = '다운로드') => (readdirSync(app.path(dir), { recursive: true }) as string[]).sort();

/** 폴더를 열고 메뉴에서 정리를 고름 */
async function choose(app: App, dir: string) {
  await app.go(app.path(dir));
  await app.page.getByRole('button', { name: '더보기' }).click();
  await app.pick('정리와 용량', '폴더 정리');
}

/** 정리를 고르고, 파일을 다 읽을 때까지 기다림 */
async function tidy(app: App, dir = '다운로드') {
  await choose(app, dir);
  await expect(app.page.locator('.tidy-foot button')).toBeEnabled();
}

const DOWNLOADS = `${HOME}\\Downloads`;
/** 파일과 폴더가 이것뿐인 폴더를 둘러본 것 */
function lookOf(names: string[], folders: string[] = []) {
  const all = ['', ...folders];
  const files = names.map((path, i) => {
    const cut = path.lastIndexOf('/');
    return { folder: all.indexOf(path.slice(0, Math.max(cut, 0))), name: path.slice(cut + 1), size: 1000 + i, modified: NOW - 8.64e7, hidden: false };
  });
  return untidyOf({ folders: all.map((path, i) => ({ path, kept: null, items: files.filter(({ folder }) => folder === i).length + (i ? 0 : folders.length) })), files });
}

/** 핵심 없이 ‘다운로드’의 정리 열기 */
async function tidyOf(page: Page, answers: Record<string, unknown>) {
  const opened = await open(page, at(DOWNLOADS), answers);
  await openTidy(page);
  return opened;
}
async function openTidy(page: Page) {
  await page.getByRole('button', { name: '더보기' }).first().click();
  await pick(page, '정리와 용량', '폴더 정리');
  await expect(page.locator('.tidy-foot button')).toBeEnabled({ timeout: 30_000 });
}

/** 정리한 뒤의 이름이 `name`인 줄 */
const row = (page: Page, name: string) => page.locator('.tidy-row').filter({ has: page.locator(`.tidy-to > .name[data-tip="${name}"]`) });
/** 지금 이름이 `name`인 줄 */
const rowNow = (page: Page, name: string) => page.locator('.tidy-row').filter({ has: page.locator(`.tidy-from > .name[data-tip="${name}"]`) });
/** 한 폴더에 들어갈 것들 */
const section = (page: Page, title: string) => page.locator('.tidy-list section').filter({ has: page.getByRole('heading', { name: title, exact: true }) });
/** 묶음마다, 지금 이름과 정리한 뒤의 이름. 접혀 있으면 비어 있음 */
const shown = (page: Page) => page.locator('.tidy-list section').evaluateAll((sections) => Object.fromEntries(sections.map((one) => [
  one.querySelector('h4')!.textContent, [...one.querySelectorAll('.tidy-row')].map((line) => {
    const name = (side: string) => line.querySelector(`${side} > :is(.name, .cut:not(small))`)!.getAttribute('data-tip');
    return `${name('.tidy-from')} → ${name('.tidy-to')}`;
  }),
])));
/** 한 폴더에 들어갈 것들의 새 이름 */
const names = (page: Page, title: string) => section(page, title).locator('.tidy-to > .name').evaluateAll((all) => all.map((one) => one.getAttribute('data-tip')));

const PLAN = {
  사진: ['IMG_20261018_142233.jpg → 2026-10-18 142233.jpg', 'KakaoTalk_20261120_093312345.jpg → 2026-11-20 093312 카톡.jpg'],
  '카페 하루': [
    '카페하루_견적서 20261103.xlsx → 2026-11-03 카페 하루 견적서.xlsx', '카페 하루 계약서 - 복사본.pdf → 카페 하루 계약서.pdf', '카페 하루 로고.png → 카페 하루 로고.png',
    '카페 하루 메뉴판.hwp → 카페 하루 메뉴판.hwp',
  ],
  회의록: ['2026.11.10 회의록.docx → 2026-11-10 회의록.docx', '회의록 최종.docx → 회의록 v1.docx', '회의록 진짜최종.docx → 회의록 v2.docx'],
  다운로드: ['문서1.docx → 신메뉴 시장 조사.docx'],
  '바뀌는 폴더': ['새 폴더 (2) → 비어 있어서 없앰'], 휴지통으로: ['카페 하루 로고 (1).png → ‘카페 하루 로고.png’와 똑같음'], '그대로 두는 것': [],
};
/** `PLAN`대로 정리한 뒤의 폴더 */
const TIDIED = [
  'ChromeSetup.exe', '바로 가기.lnk', '사진', '사진/2026-10-18 142233.jpg', '사진/2026-11-20 093312 카톡.jpg', '신메뉴 시장 조사.docx',
  '제주도', '제주도/숙소 예약.pdf', '제주도/항공권.pdf',
  '카페 하루', '카페 하루/2026-11-03 카페 하루 견적서.xlsx', '카페 하루/카페 하루 계약서.pdf', '카페 하루/카페 하루 로고.png', '카페 하루/카페 하루 메뉴판.hwp',
  '회의록', '회의록/2026-11-10 회의록.docx', '회의록/회의록 v1.docx', '회의록/회의록 v2.docx',
].sort();

test('어떤 파일이 어느 폴더로 가서 무슨 이름이 되는지 보여 주고, 누르면 그대로 바꾸고, 되돌리면 처음과 똑같다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  const before = inside(app);
  await tidy(app);

  // 새로 생길 폴더부터 나오고, 폴더마다 까닭과 개수가 적혀 있음
  const plan = await shown(page);
  expect(plan).toEqual(PLAN);
  expect(Object.keys(plan)).toEqual(Object.keys(PLAN));
  await expect(section(page, '카페 하루').locator('.tidy-title')).toHaveText('이름에 ‘카페 하루’카페 하루새 폴더4개');
  await expect(section(page, '사진').locator('.tidy-title')).toHaveText('사진과 그림사진새 폴더2개');
  await expect(section(page, '다운로드').locator('.tidy-title')).toHaveText('이름만 맞춤다운로드1개');
  await expect(row(page, '회의록 v2.docx').locator('small')).toHaveText('버전 번호로');
  await expect(page.locator('.tidy-foot p')).toHaveText('파일 9개 이동 · 이름 8개 변경');
  await page.getByRole('button', { name: '그대로 두는 것', exact: true }).click();
  await expect(rowNow(page, 'ChromeSetup.exe').locator('.tidy-to')).toHaveText('이미 가지런함');
  expect((await shown(page))['그대로 두는 것']).toEqual(['바로 가기.lnk → 바로 가기', 'ChromeSetup.exe → 이미 가지런함']);
  // 보는 동안에는 아무것도 바뀌지 않음
  expect(inside(app)).toEqual(before);

  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect(app.toast()).toContainText('‘다운로드’ 폴더를 정리했습니다');
  await expect(app.row('카페 하루')).toBeVisible();
  expect(inside(app)).toEqual(TIDIED);

  // 다시 열면 할 일이 없음
  await tidy(app);
  await expect(page.locator('.tidy-foot p')).toHaveText('이미 가지런합니다');
  await page.locator('.tidy-foot').getByRole('button', { name: '목록으로' }).click();
  await expect(app.row('카페 하루')).toBeVisible();

  await page.keyboard.press('Control+z');
  await expect(app.row('회의록 최종.docx')).toBeVisible();
  await expect.poll(() => inside(app)).toEqual(before);
  expect(app.read('다운로드/카페 하루 로고 (1).png')).toBe('logo');
  expect(await app.selected()).toEqual([]);
  await page.keyboard.press('Control+y');
  await expect.poll(() => inside(app)).toEqual(TIDIED);
});

test('말로 적으면 알아들은 뜻을 보여 주고, Enter를 누르면 바뀌고, 하나씩 거두거나 되돌린다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  const say = page.getByLabel('말로 고치기');
  const heard = page.locator('.tidy-heard');
  const [undo, redo] = [page.getByRole('button', { name: '고친 것 되돌리기' }), page.getByRole('button', { name: '되돌린 것 다시 하기' })];
  await expect(undo).toBeDisabled();

  // 무엇을 적을지 모르면 예를 고름
  await say.click();
  await expect(heard).toContainText('이렇게 적어 보세요');
  await heard.getByRole('button', { name: '회의를 미팅으로 바꿔 줘' }).click();
  await expect(say).toHaveValue('회의를 미팅으로 바꿔 줘');
  await expect(heard).toHaveText('‘회의’를 ‘미팅’으로 파일 3개');
  await say.fill('월별로 나눠 줘');
  await expect(heard).toHaveText('월별로 나누기');
  await say.press('Enter');
  await expect(say).toHaveValue('');
  await expect(page.getByRole('button', { name: '정리법, 월별' })).toBeVisible();
  await expect(section(page, '2026-10')).toBeVisible();

  // 알아듣지 못하면 바꾸지 않고, 적은 것도 지우지 않음
  await say.fill('오늘 날씨 어때');
  await expect(heard).toContainText('알아듣지 못했습니다');
  await say.press('Enter');
  await expect(say).toHaveValue('오늘 날씨 어때');
  await say.fill('계약서는 장부 폴더로 모으고 회의를 미팅으로 바꿔 줘');
  await expect(heard.getByRole('status').locator('> span')).toHaveText(['‘계약서’는 ‘장부’ 폴더로 파일 1개', '‘회의’를 ‘미팅’으로 파일 3개']);
  await heard.getByRole('button').click();
  await expect(heard).toHaveCount(0);
  await expect.poll(() => names(page, '장부')).toEqual(['카페 하루 계약서.pdf']);
  await expect(row(page, '미팅록 v2.docx')).toBeVisible();

  // 부탁한 것은 줄로 남아 하나씩 거둘 수 있고, 고친 것은 차례로 되돌아감
  const asks = page.getByRole('group', { name: '부탁한 것' }).getByRole('button');
  await expect(asks).toHaveText(['‘계약서’는 ‘장부’ 폴더로', '‘회의’를 ‘미팅’으로']);
  await page.getByRole('button', { name: /‘미팅’으로.*거두기$/ }).click();
  await expect(asks).toHaveText(['‘계약서’는 ‘장부’ 폴더로']);
  await expect(row(page, '회의록 v2.docx')).toBeVisible();
  await page.locator('.tidy-list').click({ position: { x: 200, y: 4 } });
  await page.keyboard.press('Control+z');
  await expect(row(page, '미팅록 v2.docx')).toBeVisible();
  await undo.click();
  await undo.click();
  await expect(page.getByRole('button', { name: '정리법, 알아서' })).toBeVisible();
  await expect(undo).toBeDisabled();
  expect(await shown(page)).toEqual(PLAN);
  await redo.click();
  await page.keyboard.press('Control+y');
  await expect(row(page, '미팅록 v2.docx')).toBeVisible();
});

test('펼친 이름 규칙과 말로 고치는 칸의 보기는 다른 곳을 누르면 닫힌다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  const rules = page.getByRole('dialog', { name: '이름 규칙' });
  const heard = page.locator('.tidy-heard');
  const edge = (await page.locator('.edge[data-side="left"]').boundingBox())!;
  // 경계선은 누름을 혼자 쓰고, 상자는 끌려고 듣고, 탭 줄은 아무것도 하지 않음
  const spots = [{ x: edge.x + 4, y: edge.y + 700 }, { x: 1100, y: 640 }, { x: 700, y: 20 }];
  for (const spot of spots) {
    await page.getByRole('button', { name: '이름 규칙' }).click();
    await expect(rules).toBeVisible();
    await page.mouse.click(spot.x, spot.y);
    await expect(rules).toHaveCount(0);
    await page.getByLabel('말로 고치기').click();
    await expect(heard).toBeVisible();
    await page.mouse.click(spot.x, spot.y);
    await expect(heard).toHaveCount(0);
  }
});

test('이름 규칙과 정리법은 한 줄에 하나씩 놓이고, 고르면 닫지 않아도 뒤에서 바로 바뀐다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  /** 고를 것이 두 줄로 접히면 그 줄만 높아짐 */
  const heights = (picks: Locator) => picks.evaluateAll((all) => all.map((one) => (one as HTMLElement).offsetHeight));
  const rule = page.getByRole('button', { name: /^이름 규칙, / });
  const rules = page.getByRole('dialog', { name: '이름 규칙' });
  await expect(rule).toHaveText('이름 규칙쓰던 모양으로');
  await rule.click();
  await expect(rules.getByRole('radio')).toHaveText(['쓰던 모양으로', '20261203_제목', '2026-12-03 제목', '제목_20261203', '그대로 두기']);
  expect(Math.max(...await heights(rules.getByRole('radio')))).toBeLessThan(40);
  await rules.getByRole('radio', { name: '그대로 두기' }).click();
  await expect.poll(() => names(page, '회의록')).toEqual(['2026.11.10 회의록.docx', '회의록 진짜최종.docx', '회의록 최종.docx']);
  await expect(page.locator('.tidy-foot p')).toHaveText('파일 9개 이동');
  await rules.getByRole('radio', { name: '제목_20261203' }).click();
  await expect.poll(() => names(page, '카페 하루')).toEqual(['카페 하루 견적서_20261103.xlsx', '카페 하루 계약서.pdf', '카페 하루 로고.png', '카페 하루 메뉴판.hwp']);
  const stamp = rules.getByRole('checkbox', { name: '날짜가 없으면 고친 날 붙이기' });
  await stamp.click();
  await expect.poll(() => names(page, '카페 하루')).toEqual(['카페 하루 견적서_20261103.xlsx', '카페 하루 계약서_20261005.pdf', '카페 하루 로고_20261007.png', '카페 하루 메뉴판_20261001.hwp']);
  await stamp.click();
  await page.keyboard.press('Escape');
  await expect(rules).toHaveCount(0);
  await expect(rule).toHaveText('이름 규칙제목_20261203');

  // 세세한 것은 말로 부탁하고, 부탁한 것은 하나씩 거둠
  for (const text of ['낱말 사이는 밑줄로', '최종을 v1로 바꾸지 마']) {
    await page.getByLabel('말로 고치기').fill(text);
    await page.keyboard.press('Enter');
  }
  const asks = page.getByRole('group', { name: '부탁한 것' }).getByRole('button');
  await expect(asks).toHaveText(['낱말 사이는 밑줄(_)로', '‘최종과 수정본’ 그대로 두기']);
  await expect.poll(() => names(page, '회의록')).toEqual(['회의록_20261110.docx', '회의록_진짜최종.docx', '회의록_최종.docx']);
  await asks.last().click();
  await expect(row(page, '회의록_v2.docx')).toBeVisible();

  const way = page.getByRole('button', { name: /^정리법, / });
  const ways = page.getByRole('dialog', { name: '정리법' });
  await way.click();
  expect(new Set(await heights(ways.getByRole('radio'))).size).toBe(1);
  await ways.getByRole('radio', { name: /^파일 형식별/ }).click();
  await expect(section(page, '한글')).toBeVisible();
  await expect(section(page, '카페 하루')).toHaveCount(0);
  await ways.getByRole('radio', { name: /^이름만 맞추기/ }).click();
  await expect(section(page, '한글')).toHaveCount(0);
  await ways.getByRole('radio', { name: /^파일 형식별/ }).click();
  await page.keyboard.press('Escape');
  await expect(way).toHaveText('정리법파일 형식별');
  // 하위 폴더에 든 것까지 꺼내서 나눔
  await page.getByRole('button', { name: /^어디까지 정리할지/ }).click();
  await app.menu('하위 폴더에 든 것도 꺼내서 다시 나누기').click();
  await expect.poll(() => names(page, 'PDF')).toContain('항공권.pdf');
  await page.keyboard.press('Control+Enter');
  await expect(app.row('PDF')).toBeVisible();
  await expect.poll(() => inside(app)).toContain('PDF/항공권.pdf');
  expect(inside(app)).toContain('엑셀/카페_하루_견적서_20261103.xlsx');
});

test('어떤 폴더가 생길지 셈하는 동안 정리법을 열면, 다 셈했을 때 그 자리에서 알려 준다', async ({ page }) => {
  await open(page, at(`${HOME}\\Downloads`));
  // 바쁜 컴퓨터에서는 쉬는 틈이 한참 뒤에 남. 놓아줄 때까지 쉬는 틈이 없는 것처럼 함
  await page.evaluate(() => {
    const [idle, cancel] = [window.requestIdleCallback.bind(window), window.cancelIdleCallback.bind(window)];
    const held = new Map<number, IdleRequestCallback>();
    let last = 0;
    window.requestIdleCallback = (run) => (held.set((last -= 1), run), last);
    window.cancelIdleCallback = (id) => void (held.delete(id) || cancel(id));
    Object.assign(window, { rest: () => {
      window.requestIdleCallback = idle;
      for (const run of held.values()) idle(run);
      held.clear();
    } });
  });
  await page.getByRole('button', { name: '더보기' }).first().click();
  await pick(page, '정리와 용량', '폴더 정리');
  await expect(page.locator('.tidy-foot button')).toBeEnabled();
  await page.getByRole('button', { name: /^정리법, / }).click();
  const [ways, month] = [page.getByRole('radio'), page.getByRole('radio', { name: /^월별/ })];
  await expect(month).toHaveText('월별2026-11, 2026-12처럼');
  await settled(page);
  const spots = () => ways.evaluateAll((all) => all.map((one) => [one.getBoundingClientRect().top, one.querySelector('small')!.getBoundingClientRect().left]));
  const before = await spots();
  await page.evaluate(() => (window as never as { rest: () => void }).rest());
  await expect(month).toHaveText('월별2026-10, 2026-11, 2026-12');
  expect(await spots()).toEqual(before);
});

test('짝이 있는 파일은 하나만 고치거나 빼거나 옮겨도 함께 바뀐다', async ({ page }) => {
  const names = ['강의 (1).mp4', '강의 (1).srt', '자료.zip.001', '자료.zip.002', '가을 메모 (1).txt', '겨울 메모 (1).txt'];
  await tidyOf(page, { tidy_look: () => lookOf(names) });
  const lines = async (part: string) => Object.entries(await shown(page)).flatMap(([title, all]) => all.filter((line) => line.includes(part)).map((line) => `${title}: ${line}`));

  await rowNow(page, '강의 (1).srt').dblclick();
  await page.locator('.tidy-field input').fill('첫 강의');
  await page.keyboard.press('Enter');
  expect(await lines('강의')).toEqual(['다운로드: 강의 (1).mp4 → 첫 강의.mp4', '다운로드: 강의 (1).srt → 첫 강의.srt']);

  await rowNow(page, '강의 (1).mp4').click();
  await page.keyboard.press('Delete');
  await page.getByRole('button', { name: '그대로 두는 것', exact: true }).click();
  expect(await lines('강의')).toEqual(['그대로 두는 것: 강의 (1).mp4 → 빼 둠', '그대로 두는 것: 강의 (1).srt → 빼 둠']);

  await rowNow(page, '자료.zip.002').click({ button: 'right' });
  await pick(page, '다른 폴더로', '새 폴더');
  await page.locator('.tidy-field input').fill('받은 자료');
  await page.keyboard.press('Enter');
  expect(await lines('자료')).toEqual(['받은 자료: 자료.zip.001 → 자료.zip.001', '받은 자료: 자료.zip.002 → 자료.zip.002']);
});

test('고른 것만 정리하다가 되돌려도, 고르지 않은 것까지 정리하지 않는다', async ({ page }) => {
  const names = ['강의 1편.mp4', '강의 2편.mp4', '글꼴 모음.zip', '매장 정면.jpg', '작업대.jpg', '진열장.jpg', '설치 안내.pdf'];
  await tidyOf(page, { tidy_look: () => lookOf([...names, '옛 사진/IMG_20261103_101010.jpg'], ['옛 사진']) });
  // 폴더를 통째로 정리하면서 하나를 빼 봄
  await rowNow(page, '작업대.jpg').click();
  await page.keyboard.press('Delete');
  const undo = page.getByRole('button', { name: '고친 것 되돌리기' });
  await expect(undo).toBeEnabled();
  await page.keyboard.press('Alt+ArrowLeft');

  await fileRow(page, '강의 1편.mp4').click();
  await fileRow(page, '강의 2편.mp4').click({ modifiers: ['Control'] });
  await fileRow(page, '강의 2편.mp4').click({ button: 'right' });
  await pick(page, '고른 것만 정리');
  const chip = page.getByRole('button', { name: '‘고른 2개만’을 거두기' });
  await expect(chip).toBeVisible();
  await expect(undo).toBeDisabled();
  await page.keyboard.press('Control+z');
  await expect(chip).toBeVisible();
  await expect(rowNow(page, '매장 정면.jpg')).toHaveCount(0);
});

test('다시 둘러보는 동안 범위를 바꿔도 새로 생긴 파일이 빠지지 않는다', async ({ page }) => {
  let names = ['가을 메모 (1).txt', '모음/겨울 메모 (1).txt'];
  const held: (() => void)[] = [];
  let holds = false;
  const { core } = await tidyOf(page, {
    tidy_look: async () => {
      if (holds) await new Promise<void>((go) => held.push(go));
      return lookOf(names, ['모음']);
    },
  });
  [names, holds] = [[...names, '봄 메모 (1).txt'], true];
  core.emit({ type: 'dirs', data: [DOWNLOADS] });
  await expect.poll(() => held.length).toBe(1);
  await page.getByRole('button', { name: /^어디까지 정리할지/ }).click();
  await pick(page, '하위 폴더에 든 파일의 이름까지');
  holds = false;
  held.forEach((go) => go());
  await expect(rowNow(page, '봄 메모 (1).txt')).toBeVisible();
  await expect(rowNow(page, '겨울 메모 (1).txt')).toBeVisible();
});

test('느린 컴퓨터에서도, 읽는 동안 다시 그리느라 화면이 멈춰 있지 않는다', async ({ page }) => {
  test.slow();
  const names = Array.from({ length: 1500 }, (_, i) => `IMG_${1000 + i}.JPG`);
  await open(page, at(DOWNLOADS), {
    tidy_look: () => lookOf(names),
    tidy_details: async ({ paths }: { paths: string[] }) => {
      await new Promise((go) => setTimeout(go, 60));
      return paths.map((_, i) => ({ taken: `2026-1${i % 3}-0${1 + (i % 9)}T10:0${i % 10}:00`, filmed: null, title: null, lead: null }));
    },
  });
  await (await page.context().newCDPSession(page)).send('Emulation.setCPUThrottlingRate', { rate: 6 });
  await page.evaluate(() => {
    const seen = new Set<string>();
    Object.assign(window, { seen });
    new MutationObserver(() => seen.add(document.querySelector('.tidy-foot button')?.textContent ?? '')).observe(document.body, { subtree: true, childList: true, characterData: true });
  });
  await openTidy(page);
  const drawn = (await page.evaluate(() => [...(window as never as { seen: Set<string> }).seen])).filter((text) => text.startsWith('읽는 중'));
  // 읽어 온 것이 있을 때마다 그리면 열 번을 넘음
  expect(drawn.length, drawn.join(', ')).toBeLessThan(6);
});

test('정리하기를 잇달아 눌러도 한 번만 정리한다', async ({ page }) => {
  const held: (() => void)[] = [];
  await tidyOf(page, { tidy_look: () => lookOf(['가을 메모 (1).txt', '겨울 메모 (1).txt']), tidy: () => new Promise<void>((go) => held.push(go)) });
  await page.getByRole('button', { name: '이대로 정리하기' }).dblclick();
  await page.keyboard.press('Control+Enter');
  expect(await calls(page, 'tidy')).toHaveLength(1);
  held.forEach((go) => go());
  await expect(page.locator('.tidy')).toHaveCount(0);
});

test('하던 대로 정리하면 나눠 온 방법을 이어 가고, 그 정리법을 적어 둔다', async ({ page }) => {
  await tidyOf(page, { tidy_look: () => lookOf(['임대 계약서.pdf', '주간 회의록.hwp', '하늘상사 영수증.pdf'], ['계약서', '회의록']), tidy: () => null });
  await page.getByRole('button', { name: '정리법, 알아서' }).click();
  await page.getByRole('radio', { name: /^하던 대로/ }).click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: '정리법, 하던 대로' })).toBeVisible();
  await expect.poll(() => names(page, '영수증')).toEqual(['하늘상사 영수증.pdf']);
  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect.poll(async () => (await calls(page, 'set_tidy_wish')).map((args) => JSON.parse((args as { wish: string }).wish).split)).toEqual(['use']);
});

test('바뀔 이름을 손으로 고치고, 뺄 것은 빼고, 마음이 바뀌면 처음 제안으로 돌아간다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  const field = page.getByLabel('바뀔 이름', { exact: true }).and(page.locator('input'));

  // F2로 고치고, Tab으로 다음 이름으로 넘어감. 확장자를 빼고 적어도 남음
  await row(page, '2026-11-10 회의록.docx').click();
  await page.keyboard.press('F2');
  await expect(field).toHaveValue('2026-11-10 회의록.docx');
  await expect.poll(() => page.evaluate(() => getSelection()!.toString())).toBe('2026-11-10 회의록');
  await page.keyboard.type('첫 회의');
  await page.keyboard.press('Tab');
  await expect(row(page, '첫 회의.docx').locator('small')).toHaveText('직접 고침');
  await expect(row(page, '첫 회의.docx')).toHaveCount(1);
  await expect(rowNow(page, '2026.11.10 회의록.docx').locator('.tidy-to > .name')).toHaveText('첫 회의.docx');
  await expect(field).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(field).toHaveCount(0);

  // 쓸 수 없는 이름은 까닭을 알려 주고, 고치기 시작하면 그 글은 사라짐
  await row(page, '회의록 v2.docx').dblclick();
  await field.fill('회의: 결론.docx');
  await page.keyboard.press('Enter');
  await expect(page.locator('.tidy-field').getByRole('alert')).toContainText('문자는 쓸 수 없습니다');
  // 안내는 아랫줄에 가리지 않음
  await field.dblclick();
  const says = (await page.locator('.tidy-field').getByRole('alert').boundingBox())!;
  expect(await page.evaluate(([x, y]) => document.elementFromPoint(x!, y!)?.getAttribute('role'), [says.x + says.width / 2, says.y + says.height / 2])).toBe('alert');
  await field.fill('CON');
  await expect(page.locator('.tidy-field').getByRole('alert')).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect(page.locator('.tidy-field').getByRole('alert')).toContainText('Windows가 쓰는 이름');
  await page.keyboard.press('Escape');
  await expect(row(page, '회의록 v2.docx')).toBeVisible();

  // 겹치면 번호가 붙고, 지우고 Enter를 누르면 처음 제안으로 돌아감
  await row(page, '회의록 v2.docx').dblclick();
  await field.fill('첫 회의');
  await page.keyboard.press('Enter');
  await expect(row(page, '첫 회의 2.docx')).toBeVisible();
  await page.keyboard.press('F2');
  await field.fill('');
  await page.keyboard.press('Enter');
  await expect(row(page, '회의록 v2.docx')).toBeVisible();
  await row(page, '첫 회의.docx').click({ button: 'right' });
  await app.menu('처음 제안으로').click();
  await expect(row(page, '2026-11-10 회의록.docx')).toBeVisible();

  // 여러 개를 골라 원래 이름으로 두거나 빼고, ‘그대로 두는 것’에서 다시 넣음
  await row(page, '회의록 v1.docx').click();
  await row(page, '회의록 v2.docx').click({ modifiers: ['Control'] });
  await row(page, '회의록 v2.docx').click({ button: 'right' });
  await app.menu('원래 이름 그대로').click();
  await expect.poll(() => names(page, '회의록')).toEqual(['2026-11-10 회의록.docx', '회의록 진짜최종.docx', '회의록 최종.docx']);
  await page.keyboard.press('Delete');
  await expect.poll(() => shown(page).then((all) => all['회의록'])).toBeUndefined();
  await page.getByRole('button', { name: '그대로 두는 것', exact: true }).click();
  const last = rowNow(page, '회의록 진짜최종.docx');
  await expect(last.locator('.tidy-to')).toHaveText('빼 둠');
  await last.hover();
  await last.getByRole('button', { name: '다시 정리에 넣기' }).click();
  await expect(last.locator('.tidy-to')).not.toHaveText('빼 둠');

  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect(app.toast()).toContainText('정리했습니다');
  expect(app.has('다운로드/회의록 최종.docx')).toBe(true);
});

test('끌거나 메뉴로 다른 폴더에 보내고, 새 폴더의 이름을 짓고, 합치고, 만들지 않는다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  await expect(section(page, '회의록')).toBeVisible();
  await app.settled();

  // 폴더 상자의 어디에 놓아도 됨
  await app.drag(row(page, '신메뉴 시장 조사.docx'), row(page, '회의록 v1.docx'), { before: () => expect(section(page, '회의록')).toHaveAttribute('data-over', '') });
  await expect.poll(() => names(page, '회의록')).toContain('신메뉴 시장 조사.docx');
  await app.settled();
  await app.drag(row(page, '카페 하루 메뉴판.hwp'), section(page, '사진').locator('.tidy-title'));
  await expect.poll(() => names(page, '사진')).toContain('카페 하루 메뉴판.hwp');
  await page.keyboard.press('Control+z');
  await expect.poll(() => names(page, '카페 하루')).toContain('카페 하루 메뉴판.hwp');

  // 새 폴더로 보내면 바로 이름을 지음
  const field = page.getByRole('textbox', { name: '폴더 이름' });
  await row(page, '카페 하루 계약서.pdf').click();
  await row(page, '2026-11-03 카페 하루 견적서.xlsx').click({ modifiers: ['Shift'] });
  await row(page, '카페 하루 계약서.pdf').click({ button: 'right' });
  await app.menu('다른 폴더로').hover();
  await app.menu('새 폴더').click();
  await expect(field).toHaveValue('새 폴더');
  await page.keyboard.type('돈 관계');
  await page.keyboard.press('Enter');
  await expect.poll(() => names(page, '돈 관계')).toEqual(['2026-11-03 카페 하루 견적서.xlsx', '카페 하루 계약서.pdf']);
  await expect(section(page, '돈 관계').locator('.tidy-place')).toHaveText('돈 관계새 폴더2개');

  // 폴더 상자의 메뉴
  const more = async (name: string) => {
    await app.settled();
    await section(page, name).locator('.tidy-title').hover();
    await section(page, name).getByRole('button', { name: '폴더 바꾸기' }).click();
  };
  await more('사진');
  await app.menu('이름 바꾸기').click();
  await page.keyboard.type('우리 사진');
  await page.keyboard.press('Enter');
  await expect(section(page, '우리 사진')).toBeVisible();
  await more('회의록');
  await app.menu('다른 폴더에 합치기').hover();
  await app.menu('카페 하루').click();
  await expect(section(page, '회의록')).toHaveCount(0);
  await expect.poll(() => names(page, '카페 하루')).toContain('회의록 v2.docx');
  await more('돈 관계');
  await app.menu('이 폴더 만들지 않기').click();
  await expect(section(page, '돈 관계')).toHaveCount(0);

  // 있던 폴더끼리는 이름이 같을 수 없음. 이름을 바꿀 수 있는 것은 그대로 바뀜
  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect(app.toast()).toContainText('정리했습니다');
  expect(inside(app)).toEqual(expect.arrayContaining(['우리 사진/2026-10-18 142233.jpg', '카페 하루/회의록 v2.docx', '카페 하루/신메뉴 시장 조사.docx', '카페 하루 계약서.pdf']));
});

test('프로그램과 Windows가 쓰는 폴더는 까닭을 알려 주고 정리하지 않는다', async ({ app }) => {
  app.files({ '앱/package.json': '{ "name": "app" }', '앱/src/main.ts': 'x', '앱/src/사진 1.png': 'x' });
  await app.start();
  const { page } = app;
  const alert = page.locator('.tidy').getByRole('alert');
  for (const dir of ['앱', '앱/src']) {
    await choose(app, dir);
    await expect(alert).toContainText('프로젝트에 든 폴더라 정리하지 않습니다');
  }
  await choose(app, '');
  await expect(alert).toContainText('Windows의 폴더가 모인 곳이라 정리하지 않습니다');
  await expect(page.locator('.tidy-ask, .tidy-foot')).toHaveCount(0);
  await alert.getByRole('button', { name: '목록으로' }).click();
  await expect(app.row('앱')).toBeVisible();
  // 정리하는 사이에 사라진 폴더
  await tidy(app, 'Documents').catch(() => {});
  rmSync(app.path('Documents'), { recursive: true });
  await expect(page.locator('.tidy')).toContainText('폴더');
});

test('보는 사이에 폴더가 바뀌면 다시 읽고, 손으로 고친 것은 남는다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  await row(page, '회의록 v2.docx').dblclick();
  await page.locator('.tidy-field input').fill('결론');
  await page.keyboard.press('Enter');
  await expect(row(page, '결론.docx')).toBeVisible();
  app.files({ '다운로드/회의록 12월.docx': 3700 });
  await expect.poll(() => names(page, '회의록')).toEqual(['2026-11-10 회의록.docx', '2026-12 회의록.docx', '결론.docx', '회의록 최종.docx']);
  rmSync(app.path('다운로드/회의록 최종.docx'));
  await expect.poll(() => names(page, '회의록')).toEqual(['2026-11-10 회의록.docx', '2026-12 회의록.docx', '결론.docx']);
  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect(app.toast()).toContainText('정리했습니다');
  expect(readdirSync(app.path('다운로드/회의록')).sort()).toEqual(['2026-11-10 회의록.docx', '2026-12 회의록.docx', '결론.docx']);
});

test('다른 곳에 다녀와도 고치던 것이 남고, 그만두면 목록으로 돌아간다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  await page.getByLabel('말로 고치기').fill('월별로 나눠 줘');
  await page.keyboard.press('Enter');
  const monthly = page.getByRole('button', { name: '정리법, 월별' });
  await expect(monthly).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(app.row('회의록 최종.docx')).toBeVisible();
  await page.keyboard.press('Alt+ArrowRight');
  await expect(monthly).toBeVisible();
  await expect(section(page, '2026-10')).toBeVisible();
  await page.getByRole('button', { name: '폴더 정리 그만두기' }).click();
  await expect(app.row('회의록 최종.docx')).toBeVisible();
  await expect(page.locator('.tidy')).toHaveCount(0);
});

test('찾고, 키보드로 고르고, 크게 미리 보고, 폴더에 든 것을 한꺼번에 고른다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  const chosen = () => page.locator('.tidy-row[aria-selected="true"] .tidy-from > :is(.name, .cut:not(small))').evaluateAll((all) => all.map((one) => one.getAttribute('data-tip')));
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await expect.poll(chosen).toEqual(['KakaoTalk_20261120_093312345.jpg', '카페하루_견적서 20261103.xlsx']);
  await page.keyboard.press('Escape');
  await expect.poll(chosen).toEqual([]);

  // 옛 이름으로도, 새 이름으로도 찾음
  await search(page, 'kakao');
  await expect.poll(() => page.locator('.tidy-row').count()).toBe(1);
  await search(page, '카톡');
  await expect(row(page, '2026-11-20 093312 카톡.jpg')).toBeVisible();
  await search(page, '없는 이름');
  await expect(page.locator('.tidy')).toContainText('일치하는 항목이 없습니다');
  await page.locator('.tidy').getByRole('button', { name: '검색 지우기' }).click();
  await expect.poll(() => shown(page)).toEqual(PLAN);

  // 폴더의 메뉴에서 든 것을 모두 고름
  await section(page, '회의록').locator('.tidy-title').click({ button: 'right', position: { x: 500, y: 12 } });
  await app.menu('바뀌는 3개 모두 고르기').click();
  await expect.poll(chosen).toEqual(['2026.11.10 회의록.docx', '회의록 최종.docx', '회의록 진짜최종.docx']);
  await rowNow(page, 'IMG_20261018_142233.jpg').click();
  await expect.poll(chosen).toEqual(['IMG_20261018_142233.jpg']);
  await page.keyboard.press('Space');
  await expect(page.locator('.preview')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('.preview')).toHaveCount(0);
  await page.keyboard.press('Control+a');
  await expect.poll(async () => (await chosen()).length).toBe(12);
});

test('폴더를 접어 두면 나뉘는 폴더만 한눈에 보이고, 찾는 동안에는 모두 펼친다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  const turn = (name: string) => section(page, name).locator('.tidy-place > button').first();
  await turn('사진').click();
  await expect(turn('사진')).toHaveAttribute('aria-expanded', 'false');
  await expect(section(page, '사진').locator('.tidy-row')).toHaveCount(0);
  await expect(section(page, '카페 하루').locator('.tidy-row')).toHaveCount(4);
  await turn('사진').click();
  await expect(section(page, '사진').locator('.tidy-row')).toHaveCount(2);

  await page.getByRole('button', { name: '모두 접기' }).click();
  await expect(page.locator('.tidy-row')).toHaveCount(0);
  expect(Object.keys(await shown(page))).toEqual(Object.keys(PLAN));
  await search(page, '회의');
  await expect(page.locator('.tidy-row')).toHaveCount(3);
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Delete');
  await expect(page.locator('.tidy-row')).toHaveCount(0);
  await page.getByRole('button', { name: '모두 펼치기' }).click();
  await expect.poll(() => shown(page)).toEqual(PLAN);
});

test('정리법을 바꾸면 파일이 있던 자리에서 새 자리로 흘러간다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await tidy(app);
  await app.settled();
  const top = () => rowNow(page, '문서1.docx').evaluate((line) => line.getBoundingClientRect().top);
  const before = await top();
  await page.getByRole('button', { name: /^정리법, / }).click();
  await expect(page.getByRole('radio', { name: /^연도별/ })).toBeVisible();
  await app.settled();
  // 바뀐 바로 그 장면에서는 아직 있던 자리에 있음
  const first = await page.evaluate(() => new Promise<number>((done) => {
    const line = () => [...document.querySelectorAll('.tidy-row')].find((one) => one.querySelector('.tidy-from [data-tip="문서1.docx"]'))!;
    new MutationObserver((_, watcher) => {
      if (!document.querySelector('.tidy-title [data-tip="2026"]')) return;
      watcher.disconnect();
      requestAnimationFrame(() => done(line().getBoundingClientRect().top));
    }).observe(document.querySelector('.tidy')!, { subtree: true, childList: true });
    [...document.querySelectorAll<HTMLElement>('[role="radio"]')].find((one) => one.textContent!.startsWith('연도별'))!.click();
  }));
  await app.settled();
  const far = Math.abs((await top()) - before);
  expect(far).toBeGreaterThan(80);
  expect(Math.abs(first - before)).toBeLessThan(far / 2);
  await expect(page.locator('.tidy-ghosts')).toHaveCount(0);
});

const WORK = [
  'AI_기획안.hwp', '견적서_AI 20261103.xlsx', 'AI 계약서 - 복사본.pdf', 'AI_보고서 최종.docx', 'AI_보고서 진짜최종.docx', 'AI_회의록 20261120.hwp', 'AI_회의록 2026.12.01.hwp',
  '교육_커리큘럼.hwp', '교육 강의안 v1.pptx', '교육_출석부 20261102.xlsx', '컨설팅_제안서.pptx', '컨설팅 계약서.pdf', '컨설팅_회의록 20261105.hwp', '세금계산서 2026-11.pdf',
];

test('프로젝트별로 나누면 폴더와 이름을 한꺼번에 맞추고, 다음에도 그대로 쓴다', async ({ app }) => {
  mess(app, '업무', Object.fromEntries(WORK.map((name, i) => [name, 3000 + i])));
  await app.start();
  const { page } = app;
  await tidy(app, '업무');
  const way = page.getByRole('button', { name: /^정리법, / });
  await expect(way).toHaveText('정리법알아서');
  await way.click();
  const ways = page.getByRole('dialog', { name: '정리법' });
  await expect(ways.getByRole('radio', { name: /^알아서/ })).toBeChecked();
  // 고르기 전에도 어느 폴더로 가는지 적혀 있고, 닫지 않고 견주어 봄
  await expect(ways.getByRole('radio', { name: /^프로젝트별/ })).toHaveText('프로젝트별AI, 교육, 컨설팅');
  await ways.getByRole('radio', { name: /^월별/ }).click();
  await expect(section(page, '2026-10')).toBeVisible();
  await ways.getByRole('radio', { name: /^프로젝트별/ }).click();
  await expect(section(page, '2026-10')).toHaveCount(0);
  await expect(section(page, 'AI')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect(app.toast()).toContainText('정리했습니다');
  expect(inside(app, '업무').filter((name) => /\.\w+$/.test(name))).toEqual([
    'AI/AI_견적서_20261103.xlsx', 'AI/AI_계약서.pdf', 'AI/AI_기획안.hwp', 'AI/AI_보고서 v1.docx', 'AI/AI_보고서 v2.docx', 'AI/AI_회의록_20261120.hwp', 'AI/AI_회의록_20261201.hwp',
    '교육/교육_강의안 v1.pptx', '교육/교육_출석부_20261102.xlsx', '교육/교육_커리큘럼.hwp', '세금계산서_202611.pdf',
    '컨설팅/컨설팅_계약서.pdf', '컨설팅/컨설팅_제안서.pptx', '컨설팅/컨설팅_회의록_20261105.hwp',
  ]);

  // 다음에는 지난번에 고른 대로 시작하고, 거두면 처음으로 돌아감
  await tidy(app, '업무');
  await expect(way).toHaveText('정리법프로젝트별');
  await expect(page.locator('.tidy-foot p')).toHaveText('이미 가지런합니다');
  await page.getByRole('button', { name: '‘지난번처럼’을 거두기' }).click();
  await expect(page.getByRole('button', { name: /지난번처럼/ })).toHaveCount(0);
  await expect(way).toHaveText('정리법알아서');
});

test('고른 것만 정리하고, 나머지는 건드리지 않는다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await app.go(app.path('다운로드'));
  await app.row('회의록 최종.docx').click();
  await app.row('2026.11.10 회의록.docx').click({ modifiers: ['Control'] });
  await app.row('회의록 진짜최종.docx').click({ modifiers: ['Control'] });
  await app.row('회의록 최종.docx').click({ button: 'right' });
  await app.menu('고른 것만 정리').click();
  await expect(page.locator('.tidy-foot button')).toBeEnabled();
  const chip = page.getByRole('button', { name: '‘고른 3개만’을 거두기' });
  await expect(chip).toBeVisible();
  expect(Object.values(await shown(page)).flat().map((line) => line.split(' → ')[0]).sort()).toEqual(['2026.11.10 회의록.docx', '회의록 진짜최종.docx', '회의록 최종.docx']);
  await page.getByRole('button', { name: '이대로 정리하기' }).click();
  await expect(app.toast()).toContainText('정리했습니다');
  expect(app.has('다운로드/문서1.docx')).toBe(true);
  expect(app.has('다운로드/카페하루_견적서 20261103.xlsx')).toBe(true);
  expect(app.has('다운로드/회의록 진짜최종.docx')).toBe(false);
});

test('좁으면 지금 이름의 아랫줄에 새 이름을 적고, 넓어지면 나란히 놓는다', async ({ app }) => {
  mess(app);
  await app.start();
  const { page } = app;
  await page.setViewportSize({ width: 720, height: 760 });
  await tidy(app);
  await app.settled();
  const line = row(page, '2026-10-18 142233.jpg');
  const spots = async () => [(await line.locator('.tidy-from > .name').boundingBox())!, (await line.locator('.tidy-to > .name').boundingBox())!] as const;
  await expect(page.locator('.tidy-heads')).toHaveCount(0);
  let [now, after] = await spots();
  expect(after.y).toBeGreaterThanOrEqual(now.y + now.height);
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(page.locator('.tidy-heads')).toHaveText('지금정리한 뒤');
  [now, after] = await spots();
  expect(after.y).toBe(now.y);
  expect(after.x).toBeGreaterThan(now.x + now.width);
});
