/** 압축 파일을 폴더처럼 열어 보고 꺼내기. 파일은 모두 진짜로 만들고 꺼낸다. */

import { readFileSync } from 'node:fs';
import { copied, expect, look, search, shown, showAs, test, type App } from './app';
import { PACKED, png, zip } from './made';
import { expectMenu } from './menus';
import { INSIDE_ZIP, KINDS } from './sample';
import { at, open, row } from './windows';

const dialog = (app: App) => app.page.getByRole('dialog');
const spot = { position: { x: 60, y: 12 } };
const here = (app: App) => app.page.locator('.crumbs [aria-current="page"]');
const NO_CHANGE = '압축 파일 안은 바꿀 수 없습니다';

/** 목록에서 이름들을 고른다. */
async function pickRows(app: App, ...names: string[]) {
  await app.row(names[0]!).click(spot);
  for (const name of names.slice(1)) await app.row(name).click({ ...spot, modifiers: ['ControlOrMeta'] });
}

/** 골라서 우클릭하고, 메뉴에서 고른다. */
async function choose(app: App, names: string[], ...labels: string[]) {
  await pickRows(app, ...names);
  await app.row(names.at(-1)!).click({ ...spot, button: 'right' });
  await app.pick(...labels);
}

/** 압축 파일을 두 번 눌러 들어간다. */
async function enter(app: App, ...names: string[]) {
  for (const name of names) {
    await app.row(name).dblclick(spot);
    await expect(here(app)).toHaveText(name);
  }
}

const TREE = { '사진/바다.png': png(4, 4), '사진/안/산.txt': '산', '글.txt': '안녕', '설치.exe': 'MZ', '사진/글.txt': '사진 이야기' };

test('두 번 누르면 폴더처럼 열리고, 고른 것만 꺼낸다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE), 'A/메모.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  expect(await app.names()).toEqual(['사진', '글.txt', '설치.exe']);
  await enter(app, '사진');
  expect(await app.names()).toEqual(['안', '글.txt', '바다.png']);

  await pickRows(app, '안', '글.txt');
  await app.row('글.txt').click({ ...spot, button: 'right' });
  await app.pick('꺼내기', 'A');
  await expect(app.toast()).toContainText('2개 항목을 꺼냈습니다');
  expect([app.read('A/안/산.txt'), app.read('A/글.txt'), app.has('A/바다.png')]).toEqual(['산', '사진 이야기', false]);
  // 압축 파일 안에 있는 것은 그대로다.
  expect(await app.names()).toEqual(['안', '글.txt', '바다.png']);
  await app.toast().getByRole('button', { name: '폴더에서 보기' }).click();
  await expect.poll(() => app.selected()).toEqual(['안', '글.txt']);

  // 이미 있는 이름이면 번호를 붙인다.
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(here(app)).toHaveText('사진');
  await choose(app, ['글.txt'], '꺼내기', 'A');
  await expect(app.toast()).toContainText('‘글.txt’ 항목을 꺼냈습니다');
  expect(app.read('A/글 (2).txt')).toBe('사진 이야기');
  // 상위 폴더로 나오면 방금 나온 압축 파일이 골라져 있다.
  await page.keyboard.press('Alt+ArrowUp');
  await expect(here(app)).toHaveText('자료.zip');
  await page.keyboard.press('Alt+ArrowUp');
  await expect.poll(() => app.selected()).toEqual(['자료.zip']);
  await page.keyboard.press('Control+z');
  await expect.poll(() => app.has('A/글 (2).txt')).toBe(false);
});

test('다른 폴더를 골라 꺼내거나, 열어 둔 채 통째로 푼다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE), 'B/': '' });
  await app.start();
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  await choose(app, ['글.txt'], '꺼내기', '다른 폴더 고르기');
  await expect(dialog(app)).toContainText('어디에 꺼낼까요?');
  await expect(dialog(app).getByLabel('폴더', { exact: true })).toHaveValue(app.path('A'));
  await dialog(app).getByLabel('폴더', { exact: true }).fill(app.path('B'));
  await dialog(app).getByRole('button', { name: '꺼내기' }).click();
  await expect.poll(() => app.read('B/글.txt')).toBe('안녕');

  await app.page.locator('.status').getByRole('button', { name: '압축 풀기' }).click();
  await expect(app.toast()).toContainText('‘자료.zip’의 압축을 풀었습니다');
  expect(app.read('A/자료/사진/글.txt')).toBe('사진 이야기');
  await app.toast().getByRole('button', { name: '폴더에서 보기' }).click();
  await expect.poll(() => app.selected()).toEqual(['자료']);
});

test('메뉴와 아래의 버튼에는 압축 파일 안에서 할 수 있는 일만 있다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip({ ...TREE, '속.zip': zip({ '글.txt': '속' }) }), '밖.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.home);
  await pickRows(app, '밖.txt');
  await page.keyboard.press('Control+c');
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  const menuOf = async (name: string, items: Parameters<typeof expectMenu>[1]) => {
    await app.row(name).click({ ...spot, button: 'right' });
    await expectMenu(page, items);
  };
  await menuOf('글.txt', ['열기', '미리보기', '복사', '꺼내기', '경로 복사']);
  await menuOf('속.zip', ['열기', '압축 풀기', '미리보기', '복사', '꺼내기', '경로 복사']);
  await menuOf('사진', ['열기', '새 탭에서 열기', ['다른 방법으로 열기', ['새 창에서 열기', '나란히 열기']], '복사', '꺼내기', '크기 계산', '경로 복사']);
  // 빈 곳의 메뉴에는 새로 만들거나 붙여넣는 일이 없다.
  await page.keyboard.press('Escape');
  await page.locator('.list').click({ button: 'right', position: { x: 300, y: 400 } });
  await expectMenu(page, ['압축 풀기', '실행 취소', '새로 고침', '보기', '정렬', '묶어 보기']);

  await pickRows(app, '글.txt', '사진');
  await expect(page.locator('[data-tools] button')).toHaveText(['꺼내기', '복사', '']);
  await expect(page.locator('.path .star')).toHaveCount(0);
  await page.locator('[data-tools]').getByRole('button', { name: '꺼내기' }).click();
  await app.pick('문서');
  await expect.poll(() => app.read('Documents/글.txt')).toBe('안녕');
  expect(app.read('Documents/사진/안/산.txt')).toBe('산');
});

test('바꾸려고 하면 바꾸지 않고 까닭을 알린다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE), '밖.txt': '밖' });
  await app.start();
  const { page } = app;
  await app.go(app.home);
  await pickRows(app, '밖.txt');
  await page.keyboard.press('Control+c');
  const before = readFileSync(app.path('A/자료.zip'));
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  await pickRows(app, '글.txt');
  for (const [key, text] of [
    ['F2', NO_CHANGE], ['Delete', NO_CHANGE], ['Shift+Delete', NO_CHANGE], ['Control+v', NO_CHANGE], ['Control+Shift+n', NO_CHANGE], ['Control+g', NO_CHANGE],
    ['Control+x', NO_CHANGE], ['Control+b', '압축을 푼 다음에 할 수 있습니다'],
  ] as const) {
    // 앞의 알림이 남아 있으면 이번 것인지 알 수 없어, 그 사이에 다른 말이 나오게 한다.
    await page.keyboard.press('Control+Shift+c');
    await expect(app.toast(), key).toHaveText('경로를 복사했습니다');
    await page.keyboard.press(key);
    await expect(app.toast(), key).toHaveText(text);
    await expect(dialog(app), key).toHaveCount(0);
  }
  expect(readFileSync(app.path('A/자료.zip')).equals(before)).toBe(true);
  expect(await app.names()).toEqual(['사진', '글.txt', '설치.exe']);
});

test('끌어서 꺼내고, 압축 파일 안에는 놓지 못한다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE), 'A/메모.txt': '메모', 'Documents/폴더/': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  await pickRows(app, '글.txt', '사진');
  await app.drag(app.row('글.txt'), app.side('문서'), {
    before: async () => {
      await expect(page.locator('.drag-label')).toContainText('2개 꺼내기 · 문서');
      await expect(page.locator('.shelf-zone')).toHaveCount(0);
    },
  });
  await expect.poll(() => app.read('Documents/글.txt')).toBe('안녕');
  expect(app.read('Documents/사진/글.txt')).toBe('사진 이야기');

  // 안의 폴더로도, 휴지통으로도 옮기지 못한다.
  await page.keyboard.press('Escape');
  for (const to of [app.row('사진'), app.side('휴지통')]) {
    await app.drag(app.row('글.txt'), to, { before: () => expect(page.locator('.drag-label')).toHaveText('글.txt') });
  }
  await expect(app.toast()).not.toContainText('옮겼습니다');
  expect(await app.names()).toEqual(['사진', '글.txt', '설치.exe']);
});

test('복사해서 다른 폴더에 붙여넣는다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE), 'B/': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  await pickRows(app, '사진', '글.txt');
  await page.keyboard.press('Control+c');
  await app.go(app.path('B'));
  await page.keyboard.press('Control+v');
  await expect.poll(() => app.names()).toEqual(['사진', '글.txt']);
  expect([app.read('B/글.txt'), app.read('B/사진/안/산.txt')]).toEqual(['안녕', '산']);
  // 붙여넣은 것은 여느 파일처럼 고칠 수 있다.
  await pickRows(app, '글.txt');
  await page.keyboard.press('Delete');
  await expect.poll(() => app.names()).toEqual(['사진']);
});

test('zip이 아닌 압축 파일도 풀고, 미리 보고, 폴더처럼 연다', async ({ app }) => {
  app.files(Object.fromEntries(PACKED.map(([ext, bytes]) => [`A/자료.${ext}`, bytes])));
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  for (const [ext] of PACKED) {
    const name = `자료.${ext}`;
    await enter(app, name, '사진');
    await choose(app, ['바다.txt'], '꺼내기', 'A');
    await expect.poll(() => app.read('A/바다.txt'), ext).toBe('바다 이야기');
    await page.keyboard.press('Control+z');
    await expect.poll(() => app.has('A/바다.txt'), ext).toBe(false);
    await page.keyboard.press('Alt+ArrowUp');
    await page.keyboard.press('Alt+ArrowUp');

    await look(app, name);
    await expect(shown(page).locator('.zip-row')).toHaveCount(3);
    await page.keyboard.press('Escape');
    await choose(app, [name], '압축 풀기');
    await expect.poll(() => app.read('A/자료/사진/바다.txt'), ext).toBe('바다 이야기');
    expect(app.read('A/자료/글.txt'), ext).toBe('안녕');
    await page.keyboard.press('Control+z');
    await expect.poll(() => app.has('A/자료'), ext).toBe(false);
  }
});

test('안에 든 파일을 미리 보고, 이름으로 찾고, 다른 모양으로 본다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE) });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await enter(app, '자료.zip');
  await look(app, '글.txt');
  await expect(shown(page)).toContainText('안녕');
  await page.keyboard.press('Escape');

  await search(page, '글');
  await expect.poll(() => app.names()).toEqual(['글.txt']);
  await page.keyboard.press('Enter');
  await expect(page.locator('.status')).toContainText('2개 찾음');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+Shift+h');
  await expect.poll(async () => (await app.names()).sort()).toEqual(['글.txt', '글.txt', '바다.png', '산.txt', '설치.exe'].sort());
  await page.keyboard.press('Control+Shift+h');

  await showAs(page, '트리');
  await app.row('사진').click(spot);
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => app.names()).toEqual(['사진', '안', '글.txt', '바다.png', '글.txt', '설치.exe']);
  await showAs(page, '단');
  await app.row('사진').first().click(spot);
  await expect(page.locator('.row').filter({ hasText: '바다.png' })).toBeVisible();
});

test('이름만 압축 파일인 폴더는 여느 폴더와 같다', async ({ app }) => {
  app.files({ 'A/자료.zip/글.txt': '글', 'A/자료.zip/속.zip': zip({ '글.txt': '속' }) });
  await app.start();
  const { page } = app;
  // 목록에서 보지 않고 바로 열어도 안다.
  await app.go(app.path('A/자료.zip'));
  await expect(app.row('글.txt')).toBeVisible();
  await page.keyboard.press('Control+Shift+n');
  await expect(page.locator('.row input')).toBeFocused();
  await page.keyboard.type('새것');
  await page.keyboard.press('Enter');
  await expect.poll(() => app.has('A/자료.zip/새것')).toBe(true);
  await expect(page.locator('.status').getByRole('button', { name: '압축 풀기' })).toHaveCount(0);
  await enter(app, '속.zip');
  await choose(app, ['글.txt'], '꺼내기', '자료.zip');
  await expect.poll(() => app.read('A/자료.zip/글 (2).txt')).toBe('속');
});

test('압축 파일 안의 압축 파일도 연다', async ({ app }) => {
  app.files({ 'A/겉.zip': zip({ '안/속.zip': zip({ '글.txt': '깊은 글', '둘.txt': '둘' }) }) });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await enter(app, '겉.zip', '안', '속.zip');
  expect(await app.names()).toEqual(['글.txt', '둘.txt']);
  await choose(app, ['글.txt'], '꺼내기', 'A');
  await expect.poll(() => app.read('A/글.txt')).toBe('깊은 글');
  await page.keyboard.press('Alt+ArrowUp');
  // 옆에 풀 자리가 없어 어디에 풀지 묻는다.
  await choose(app, ['속.zip'], '압축 풀기');
  await expect(dialog(app)).toContainText('어디에 풀까요?');
  await dialog(app).getByRole('button', { name: '압축 풀기' }).click();
  await expect.poll(() => app.read('A/속/글.txt')).toBe('깊은 글');
  // 경로를 적어 바로 갈 수도 있다. 여느 압축 파일처럼, 들어 있는 폴더에서 골라 준다.
  await app.go(app.path('A/겉.zip/안/속.zip'));
  await expect.poll(() => app.selected()).toEqual(['속.zip']);
  await expect(here(app)).toHaveText('안');
});

test('잠긴 것은 처음 필요할 때 한 번만 묻고, 그만두면 다시 물을 수 있다', async ({ app }) => {
  app.files({ 'A/비밀/글.txt': '비밀 글', 'A/비밀/둘.txt': '둘' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await choose(app, ['비밀'], '압축하기');
  await dialog(app).getByRole('checkbox', { name: '비밀번호 걸기' }).click();
  await dialog(app).getByLabel('비밀번호', { exact: true }).fill('abc');
  await page.keyboard.press('Enter');
  await expect(app.toast()).toContainText('‘비밀.zip’으로 압축했습니다');

  // zip은 이름까지 잠그지 않으므로 묻지 않고 열린다.
  await enter(app, '비밀.zip', '비밀');
  await expect(app.row('글.txt')).toBeVisible();
  await expect(dialog(app)).toHaveCount(0);
  await app.row('글.txt').click(spot);
  await page.keyboard.press('Space');
  await expect(dialog(app)).toContainText('비밀번호가 필요합니다');
  await page.keyboard.type('아님');
  await page.keyboard.press('Enter');
  await expect(dialog(app).getByRole('alert')).toHaveText('비밀번호가 맞지 않습니다');
  await dialog(app).getByLabel('비밀번호', { exact: true }).fill('abc');
  await dialog(app).getByRole('button', { name: '잠금 풀기' }).click();
  await expect(shown(page)).toContainText('비밀 글');
  await page.keyboard.press('Escape');
  await choose(app, ['둘.txt'], '꺼내기', 'A');
  await expect.poll(() => app.read('A/둘.txt')).toBe('둘');
  await expect(dialog(app)).toHaveCount(0);
});

test('열 수 없는 압축 파일은 까닭을 알린다', async ({ app }) => {
  app.files({ 'A/가짜.zip': 'PK가 아니다', 'A/빈 것.zip': zip({}) });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await app.row('가짜.zip').dblclick(spot);
  await expect(page.locator('.empty')).toContainText('압축 파일이 손상되었거나 이 앱이 모르는 형식이라 열 수 없습니다');
  await page.getByRole('button', { name: '상위 폴더', exact: true }).last().click();
  await expect.poll(() => app.selected()).toEqual(['가짜.zip']);
  await app.row('빈 것.zip').dblclick(spot);
  await expect(page.locator('.empty')).toHaveText('비어 있는 압축 파일입니다');
});

test('경로를 복사하면 압축 파일의 이름을 폴더처럼 이어 적는다', async ({ app }) => {
  app.files({ 'A/자료.zip': zip(TREE) });
  await app.start();
  await app.go(app.path('A'));
  await enter(app, '자료.zip', '사진');
  await pickRows(app, '글.txt');
  expect(await copied(app.page, ['Control+Shift+c'])).toBe(app.path('A/자료.zip/사진/글.txt'));
});

test('Windows에서도 안에 든 것의 메뉴에는 할 수 있는 일만 있다', async ({ page }) => {
  await open(page, at(INSIDE_ZIP), {});
  const others: [string, string[]] = ['다른 프로그램', ['메모장으로 열기', 'Visual Studio Code로 열기', '다른 프로그램 고르기', '기본 프로그램 바꾸기']];
  await row(page, '읽어보기.txt').click({ button: 'right' });
  await expectMenu(page, ['메모장으로 열기', '미리보기', others, '복사', '꺼내기', '경로 복사']);
  await row(page, '설치.exe').click({ button: 'right' });
  await expectMenu(page, ['열기', '복사', '꺼내기', '경로 복사']);
  await page.locator('.list').click({ button: 'right', position: { x: 300, y: 420 } });
  await expectMenu(page, ['압축 풀기', '실행 취소', '새로 고침', '보기', '정렬', '묶어 보기', '속성']);
  expect(INSIDE_ZIP.startsWith(KINDS)).toBe(true);
});

test('풀 수 없는 것이 든 압축 파일은 열 때와 미리 볼 때 그렇다고 알린다', async ({ page }) => {
  const { core } = await open(page, at(KINDS), { list_archive: () => ({ entries: [], files: 3, size: 2048, locked: false, partial: true }) });
  await row(page, '자료 모음.zip').click();
  await page.keyboard.press(' ');
  await expect(page.locator('.preview')).toContainText('파일 3개 · 풀면 2KB · 풀 수 없는 것이 있습니다');
  core.emit({ type: 'partial' });
  await expect(page.locator('.toast')).toHaveText('이 압축 파일에는 풀 수 없는 것이 있습니다');
});
