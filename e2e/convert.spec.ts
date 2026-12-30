/** 사진 변환, PDF로 묶기, PDF 쪽 빼내기. 파일은 모두 진짜로 만든다. */

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { expect, look, test, type App } from './app';
import { pdf, png, sealed } from './made';
import { expectMenu, SENDS } from './menus';
import { LONG, LONGS, PDFS, PICTURES } from './sample';
import { job } from './scenes';
import { Raw } from './shim';
import { at, calls, open, row } from './windows';

const dialog = (app: App) => app.page.getByRole('dialog');
const field = (app: App, name: string) => dialog(app).getByLabel(name, { exact: true });
const isJpg = (app: App, path: string) => readFileSync(app.path(path)).subarray(0, 3).toString('hex') === 'ffd8ff';
const sizeOf = (app: App, path: string) => [16, 20].map((at) => readFileSync(app.path(path)).readUInt32BE(at));
/** 합칠 차례대로 적힌 이름 */
const order = (app: App) => dialog(app).locator('.order .name').evaluateAll((names) => names.map((name) => name.textContent));

/** 이름들을 골라 마지막 것을 우클릭한다. */
async function menuOf(app: App, ...names: string[]) {
  const spot = { position: { x: 60, y: 12 } };
  await app.row(names[0]!).click(spot);
  for (const name of names.slice(1)) await app.row(name).click({ ...spot, modifiers: ['ControlOrMeta'] });
  await app.row(names.at(-1)!).click({ ...spot, button: 'right' });
}

test('사진과 PDF에만 바꾸고 합치는 일이 나온다', async ({ app }) => {
  app.files({
    'A/가.png': png(80, 40), 'A/나.jpg': '', 'A/움직임.gif': '', 'A/하나.pdf': pdf(['하나']), 'A/둘.pdf': pdf(['둘']), 'A/메모.txt': '글', 'A/폴더.png/': '',
  });
  await app.start();
  await app.go(app.path('A'));
  const one = ['잘라내기', '복사', '이름 변경', '휴지통으로 이동'];
  const many = ['잘라내기', '복사', '이름 한꺼번에 변경', '휴지통으로 이동'];
  const sends: [string, string[]] = ['다른 폴더로', ['이동', '복사', '모아 두기']];
  await menuOf(app, '가.png');
  await expectMenu(app.page, ['열기', '미리보기', SENDS, '사진 변환', 'PDF로 만들기', '압축하기', '경로 복사'], one);
  await menuOf(app, '움직임.gif');
  await expectMenu(app.page, ['열기', '미리보기', SENDS, '압축하기', '경로 복사'], one);
  await menuOf(app, '하나.pdf');
  await expectMenu(app.page, ['열기', '미리보기', SENDS, 'PDF 쪽 빼내기', '압축하기', '경로 복사'], one);
  await menuOf(app, '가.png', '나.jpg');
  await expectMenu(app.page, ['모두 열기', '고른 것으로 새 폴더', '고른 것만 정리', sends, '사진 변환', 'PDF로 묶기', '압축하기', '경로 복사'], many);
  await menuOf(app, '하나.pdf', '둘.pdf');
  await expectMenu(app.page, ['모두 열기', '고른 것으로 새 폴더', '고른 것만 정리', sends, 'PDF 합치기', '압축하기', '경로 복사'], many);
  await menuOf(app, '하나.pdf', '가.png');
  await expectMenu(app.page, ['모두 열기', '고른 것으로 새 폴더', '고른 것만 정리', sends, 'PDF로 묶기', '압축하기', '경로 복사'], many);
  for (const mixed of [['가.png', '메모.txt'], ['하나.pdf', '메모.txt'], ['가.png', '폴더.png']]) {
    await menuOf(app, ...mixed);
    await expectMenu(app.page, ['모두 열기', '고른 것으로 새 폴더', '고른 것만 정리', sends, '압축하기', '경로 복사'], many);
  }
});

test('사진 한 장은 옆에, 여러 장은 새 폴더에 바꿔 담는다', async ({ app }) => {
  app.files({ 'A/가.png': png(80, 40), 'A/나.png': png(3000, 1500), 'A/다.png': png(60, 60) });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  const before = readFileSync(app.path('A/가.png'));
  await menuOf(app, '가.png');
  await app.pick('사진 변환');
  await expect(dialog(app)).toContainText('‘가.png’ 변환');
  await expect(dialog(app)).toContainText('원본은 그대로 두고 옆에 새로 만듭니다');
  await page.keyboard.press('Enter');
  await expect(app.toast()).toContainText('‘가.jpg’로 변환했습니다');
  await expect.poll(() => app.selected()).toEqual(['가.jpg']);
  expect(isJpg(app, 'A/가.jpg')).toBe(true);
  expect(readFileSync(app.path('A/가.png'))).toEqual(before);
  await app.toast().getByRole('button', { name: '실행 취소' }).click();
  await expect(app.row('가.jpg')).toHaveCount(0);

  await menuOf(app, '가.png', '나.png', '다.png');
  await app.pick('사진 변환');
  await expect(dialog(app)).toContainText('사진 3장 변환');
  await dialog(app).getByRole('button', { name: 'PNG' }).click();
  await dialog(app).getByRole('button', { name: '1280' }).click();
  await dialog(app).getByRole('button', { name: '변환', exact: true }).click();
  await expect(app.toast()).toContainText('사진 3장을 변환했습니다');
  await expect.poll(() => app.selected()).toEqual(['변환한 사진']);
  // 작은 사진은 늘리지 않고, 줄일 것만 줄인다.
  expect([sizeOf(app, 'A/변환한 사진/가.png'), sizeOf(app, 'A/변환한 사진/나.png'), sizeOf(app, 'A/변환한 사진/다.png')]).toEqual([[80, 40], [1280, 640], [60, 60]]);
});

test('JPG만 골랐으면 줄이는 것부터 권한다', async ({ app }) => {
  app.files({ 'A/가.jpg': '', 'A/나.JPEG': '', 'A/다.png': png(8, 8) });
  await app.start();
  await app.go(app.path('A'));
  const pressed = () => dialog(app).getByRole('group', { name: '크기' }).locator('[aria-pressed="true"]');
  await menuOf(app, '가.jpg', '나.JPEG');
  await app.pick('사진 변환');
  await expect(pressed()).toHaveText('1920');
  await app.page.keyboard.press('Escape');
  await menuOf(app, '가.jpg', '다.png');
  await app.pick('사진 변환');
  await expect(pressed()).toHaveText('원래 크기');
});

test('보기 전용으로 연결한 곳의 사진은 둘 폴더를 묻는다', async ({ app }) => {
  app.files({ 'shares/nas/자료/가.png': png(80, 40) });
  await app.start();
  const { page } = app;
  await page.getByRole('button', { name: '주소 연결', exact: true }).click();
  await page.getByLabel('주소', { exact: true }).fill(app.path('shares/nas/자료'));
  await page.keyboard.press('Enter');
  await menuOf(app, '가.png');
  await app.pick('사진 변환');
  await expect(dialog(app)).toContainText('원본은 그대로 두고 둘 폴더는 다음에 고릅니다');
  await page.keyboard.press('Enter');
  await expect(dialog(app)).toContainText('이 폴더에는 쓸 수 없습니다');
  await field(app, '폴더').fill(app.path('Documents'));
  await dialog(app).getByRole('button', { name: '변환', exact: true }).click();
  await expect(app.toast()).toContainText('‘가.jpg’로 변환했습니다');
  expect(isJpg(app, 'Documents/가.jpg')).toBe(true);
  expect(app.has('shares/nas/자료/가.jpg')).toBe(false);
});

test('바꾸지 못한 사진만 알리고, 고친 다음 이어서 한다', async ({ app }) => {
  app.files({ 'A/가.png': png(80, 40), 'A/나.png': '깨진 것', 'A/다.png': png(60, 60) });
  await app.start();
  await app.go(app.path('A'));
  await menuOf(app, '가.png', '나.png', '다.png');
  await app.pick('사진 변환');
  await app.page.keyboard.press('Enter');
  await expect(dialog(app)).toContainText('1개를 변환하지 못했습니다');
  await expect(dialog(app)).toContainText('2개는 끝났습니다');
  await expect(dialog(app)).toContainText('나.png');
  writeFileSync(app.path('A/나.png'), png(20, 20));
  await dialog(app).getByRole('button', { name: '다시 시도' }).click();
  await expect.poll(() => existsSync(app.path('A/변환한 사진/나.jpg'))).toBe(true);
  expect(['가', '나', '다'].every((name) => isJpg(app, `A/변환한 사진/${name}.jpg`))).toBe(true);
});

test('PDF를 정한 차례대로 합치고 되돌린다', async ({ app }) => {
  app.files({
    '계약/1 계약서.pdf': pdf(['첫 쪽', '둘째 쪽'], { outline: [['총칙', 0], ['부칙', 1]] }), '계약/2 별첨.pdf': pdf(['별첨']), '계약/3 도면.pdf': pdf(['도면']),
  });
  await app.start();
  const { page } = app;
  await app.go(app.path('계약'));
  await menuOf(app, '1 계약서.pdf', '2 별첨.pdf', '3 도면.pdf');
  await app.pick('PDF 합치기');
  await expect(dialog(app)).toContainText('PDF 3개 합치기');
  await expect(field(app, '이름')).toHaveValue('계약.pdf');
  expect(await order(app)).toEqual(['1 계약서.pdf', '2 별첨.pdf', '3 도면.pdf']);

  // 끌어서 맨 앞으로, 버튼으로 하나 아래로
  const rows = dialog(app).locator('.order > li');
  await rows.nth(2).hover();
  await page.mouse.down();
  const top = (await rows.nth(0).boundingBox())!;
  await page.mouse.move(top.x + 80, top.y + top.height / 2, { steps: 6 });
  expect(await order(app)).toEqual(['3 도면.pdf', '1 계약서.pdf', '2 별첨.pdf']);
  await page.mouse.up();
  const down = rows.nth(0).getByRole('button', { name: '아래로' });
  await down.click();
  expect(await order(app)).toEqual(['1 계약서.pdf', '3 도면.pdf', '2 별첨.pdf']);
  // 누른 버튼이 옮긴 줄을 따라가서, 이어서 누를 수 있다.
  await expect(rows.nth(1).getByRole('button', { name: '아래로' })).toBeFocused();
  await page.keyboard.press('Space');
  expect(await order(app)).toEqual(['1 계약서.pdf', '2 별첨.pdf', '3 도면.pdf']);
  await page.keyboard.press('Space');
  expect(await order(app)).toEqual(['1 계약서.pdf', '2 별첨.pdf', '3 도면.pdf']);
  await rows.nth(1).getByRole('button', { name: '위로' }).click();

  await dialog(app).getByRole('button', { name: '합치기' }).click();
  await expect(app.toast()).toContainText('‘계약.pdf’를 만들었습니다');
  await expect.poll(() => app.selected()).toEqual(['계약.pdf']);
  await look(app, '계약.pdf');
  const pages = ['별첨', '첫 쪽', '둘째 쪽', '도면'];
  for (const [i, text] of pages.entries()) {
    if (i) await page.getByRole('button', { name: '다음 쪽' }).click();
    await expect(page.locator(`.paper[aria-label="${i + 1}쪽"] .textLayer`)).toContainText(text);
  }
  await expect(page.getByRole('button', { name: '다음 쪽' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  await expect(app.row('계약.pdf')).toHaveCount(0);
  await expect(app.row('1 계약서.pdf')).toBeVisible();
});

test('하나라도 합칠 수 없으면 만들지 않고 어느 것인지 알린다', async ({ app }) => {
  app.files({ 'A/가.pdf': pdf(['가']), 'A/나.pdf': pdf(['나'], { locked: true }), 'A/다.pdf': pdf(['다']).subarray(0, 200), 'A/합침.pdf': '전에 만든 것', 'B/': '' });
  await app.start();
  await app.go(app.path('A'));
  await menuOf(app, '가.pdf', '나.pdf', '다.pdf');
  await app.pick('PDF 합치기');
  await field(app, '이름').fill('합침');
  await app.page.keyboard.press('Enter');
  await expect(dialog(app).getByRole('alert').filter({ hasText: '같은 이름이 이미 있습니다' })).toBeVisible();
  // 고른 폴더와 바꾼 이름은 만들 곳을 고르고 와도 그대로다.
  await dialog(app).getByRole('button', { name: '바꾸기' }).click();
  await dialog(app).getByRole('button', { name: '취소' }).click();
  await expect(field(app, '이름')).toHaveValue('합침');
  await field(app, '이름').fill('새것');
  await app.page.keyboard.press('Enter');
  await expect(dialog(app)).toContainText('PDF를 만들지 못했습니다');
  await expect(dialog(app)).toContainText('넣을 수 없는 파일이 있어 만들지 않았습니다');
  await expect(dialog(app).locator('.failure')).toHaveCount(2);
  await expect(dialog(app).locator('.failure').first()).toContainText('암호가 걸려 있어 합칠 수 없습니다');
  await dialog(app).getByRole('button', { name: '닫기' }).click();
  expect(existsSync(app.path('A/새것.pdf'))).toBe(false);
  expect(readFileSync(app.path('A/합침.pdf'), 'utf8')).toBe('전에 만든 것');
});

test('창이 닫히기도 전에 실패해도 까닭을 보여 준다', async ({ page }) => {
  const [first, second] = [`${LONG}.pdf`, `${LONG}.pdf 사본.pdf`];
  const failed = job({ kind: 'merge', phase: 'done', count: 2, firstName: first, dest: PDFS, failures: [
    { path: `${PDFS}\\${first}`, name: first, error: { code: 'unsupported', message: '암호가 걸려 있어 합칠 수 없습니다', path: null, program: null } },
  ] });
  const { core } = await open(page, at(PDFS), {
    merge_pdfs: async () => {
      core.emit({ type: 'jobs', data: [failed] });
      await new Promise((done) => setTimeout(done, 300));
    },
  });
  await row(page, first).click();
  await row(page, second).click({ modifiers: ['ControlOrMeta'] });
  await row(page, second).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'PDF 합치기' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '합치기' }).click();
  await expect(page.getByRole('dialog')).toContainText('PDF를 만들지 못했습니다');
  await expect(page.locator('.failure')).toContainText('암호가 걸려 있어 합칠 수 없습니다');
});

test('서류 사진을 돌리고 차례를 바꿔 PDF 하나로 묶는다', async ({ app }) => {
  app.files({ '서류/10.png': png(700, 500), '서류/2.png': png(500, 700), '서류/3 별첨.pdf': pdf(['별첨 첫 쪽', '별첨 둘째 쪽']) });
  await app.start();
  const { page } = app;
  await app.go(app.path('서류'));
  await menuOf(app, '10.png', '3 별첨.pdf', '2.png');
  await app.pick('PDF로 묶기');
  await expect(dialog(app)).toContainText('파일 3개 PDF로 묶기');
  // 고른 차례가 아니라 이름 차례로 놓는다.
  expect(await order(app)).toEqual(['2.png', '3 별첨.pdf', '10.png']);
  const rows = dialog(app).locator('.order > li');
  await expect(rows.nth(1).getByRole('button', { name: '오른쪽으로 돌리기' })).toHaveCount(0);
  await rows.nth(0).getByRole('button', { name: '오른쪽으로 돌리기' }).click();
  await dialog(app).getByRole('button', { name: '묶기', exact: true }).click();
  await expect(app.toast()).toContainText('‘서류.pdf’를 만들었습니다');
  await expect.poll(() => app.selected()).toEqual(['서류.pdf']);
  await look(app, '서류.pdf');
  await expect(page.locator('.pill')).toContainText('/ 4');
  // 세운 사진을 눕혔으므로 첫 쪽은 눕힌 A4다. 종이보다 작은 사진은 눕혀도 커지지 않아서 세운 채로 둔다.
  const shape = async (at: number) => {
    const box = (await page.locator(`.paper[aria-label="${at}쪽"]`).boundingBox())!;
    return box.width / box.height;
  };
  expect(await shape(1)).toBeCloseTo(842 / 595, 1);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  await expect(app.row('서류.pdf')).toHaveCount(0);
  expect(app.has('서류/2.png')).toBe(true);
});

test('사진이 아닌 것이 섞여 있으면 만들지 않는다', async ({ app }) => {
  app.files({ 'A/가.png': png(20, 20), 'A/나.png': '사진이 아니다' });
  await app.start();
  await app.go(app.path('A'));
  await menuOf(app, '가.png', '나.png');
  await app.pick('PDF로 묶기');
  await dialog(app).getByRole('button', { name: '4장' }).click();
  await dialog(app).getByRole('button', { name: '묶기', exact: true }).click();
  await expect(dialog(app)).toContainText('PDF를 만들지 못했습니다');
  await expect(dialog(app).locator('.failure')).toHaveCount(1);
  await expect(dialog(app).locator('.failure')).toContainText('나.png');
  await dialog(app).getByRole('button', { name: '닫기' }).click();
  expect(app.has('A/A.pdf')).toBe(false);
});

test('묶을 사진을 돌리고 옮긴 것이 그대로 간다', async ({ page }) => {
  const { errors } = await open(page, at(PICTURES), { merge_pdfs: () => null });
  const [first, second, third] = ['고양이.jpg', '노을.jpg', '바다.jpg'].map((name) => `${PICTURES}\\${name}`);
  // Edge는 사진 위에서 Ctrl을 두 번 누르면 그 사진을 크게 띄우므로, 누른 채로 고른다.
  await page.keyboard.down('Control');
  for (const name of ['바다.jpg', '고양이.jpg', '노을.jpg']) await row(page, name).click();
  await page.keyboard.up('Control');
  await row(page, '노을.jpg').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'PDF로 묶기' }).click();
  const box = page.getByRole('dialog');
  await expect(box).toContainText('사진 3장 PDF로 묶기');
  const rows = box.locator('.order > li');
  await expect(rows.locator('.miniature')).toHaveCount(3);
  // 네 번 돌리면 제자리다. 돌아가는 방향은 늘 같다.
  const turn = rows.nth(0).getByRole('button', { name: '오른쪽으로 돌리기' });
  for (let i = 1; i <= 4; i++) {
    await turn.click();
    await expect(rows.nth(0).locator('.turned')).toHaveCSS('rotate', `${i * 90}deg`);
  }
  await rows.nth(1).getByRole('button', { name: '오른쪽으로 돌리기' }).click();
  // 돌린 것은 차례를 바꾸어도 그 사진을 따라간다.
  await rows.nth(1).getByRole('button', { name: '위로' }).click();
  await box.getByRole('button', { name: '2장' }).click();
  await box.getByLabel('이름', { exact: true }).fill('나들이');
  await box.getByRole('button', { name: '묶기', exact: true }).click();
  await expect(box).toHaveCount(0);
  expect(await calls(page, 'merge_pdfs')).toEqual([{ paths: [second, first, third], turns: [1, 0, 0], per: 2, dest: PICTURES, name: '나들이.pdf' }]);
  expect(errors).toEqual([]);
});

/** 쪽을 고르는 창을 띄운다. */
async function openPages(page: Parameters<typeof open>[0], answers = {}) {
  const opened = await open(page, at(LONGS), answers);
  await row(page, `${LONG}.pdf`).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'PDF 쪽 빼내기' }).click();
  return opened;
}

test('그림을 누른 것과 적은 쪽이 늘 같다', async ({ page }) => {
  const { errors } = await openPages(page, { extract_pages: () => null });
  const box = page.getByRole('dialog');
  const text = box.getByLabel('쪽', { exact: true });
  const leaf = (at: number) => box.getByRole('checkbox', { name: `${at}쪽`, exact: true });
  await expect(text).toBeFocused();
  await expect(box).toContainText('모두 128쪽');
  // 아무것도 고르지 않고 누르면 무엇을 해야 하는지 알린다.
  await page.keyboard.press('Enter');
  await expect(box.getByRole('alert')).toContainText('빼낼 쪽을 골라 주세요');

  await leaf(2).click();
  await leaf(5).click({ modifiers: ['Shift'] });
  await leaf(3).click();
  await expect(text).toHaveValue('2, 4-5');
  await expect(box).toContainText('128쪽 가운데 3쪽');
  await expect(box.getByLabel('이름', { exact: true })).toHaveValue(`${LONG} 2, 4-5쪽.pdf`);

  // 적으면 그 쪽이 보이게 굴러가고, 그림에도 표시된다.
  await text.fill('2, 4~5, 120');
  await expect(leaf(120)).toBeInViewport();
  await expect(leaf(120)).toHaveAttribute('aria-checked', 'true');
  await expect(leaf(119)).toHaveAttribute('aria-checked', 'false');
  await expect(leaf(120).locator('canvas')).toBeVisible();
  await text.fill('130');
  await expect(box.getByRole('alert')).toContainText('128쪽까지 있습니다');
  await page.keyboard.press('Enter');
  expect(await calls(page, 'extract_pages')).toEqual([]);

  // 화살표로 다니고, 스페이스로 고르고, Enter로 끝낸다.
  await text.fill('');
  await leaf(120).click();
  await page.keyboard.press('ArrowLeft');
  await expect(leaf(119)).toBeFocused();
  await page.keyboard.press('Space');
  await page.keyboard.press('Home');
  await expect(leaf(1)).toBeFocused();
  await page.keyboard.press('Shift+ArrowRight');
  await expect(text).toHaveValue('1-2, 119-120');
  await page.keyboard.press('Enter');
  await expect(box).toHaveCount(0);
  expect(await calls(page, 'extract_pages')).toEqual([
    { path: `${LONGS}\\${LONG}.pdf`, pages: [1, 2, 119, 120], dest: LONGS, name: `${LONG} 1-2, 119-120쪽.pdf`, auto: true },
  ]);
  expect(errors).toEqual([]);
});

test('이름을 고쳐 적으면 쪽을 더 골라도 그대로고, 만들 곳을 고르고 와도 남아 있다', async ({ page }) => {
  await openPages(page, { extract_pages: () => Promise.reject({ code: 'alreadyExists', message: '같은 이름이 이미 있습니다', path: null, program: null }) });
  const box = page.getByRole('dialog');
  const name = box.getByLabel('이름', { exact: true });
  await box.getByLabel('쪽', { exact: true }).fill('3');
  // 칸에 들어가면 확장자 앞까지만 골라지므로, 바로 치면 확장자는 남는다.
  await name.fill('뽑은 것');
  await expect(name).toHaveValue('뽑은 것.pdf');
  await box.getByRole('checkbox', { name: '1쪽', exact: true }).click();
  await expect(name).toHaveValue('뽑은 것.pdf');
  await box.getByRole('button', { name: '바꾸기' }).click();
  await box.getByRole('button', { name: '취소' }).click();
  await expect(box.getByLabel('쪽', { exact: true })).toHaveValue('1, 3');
  await expect(name).toHaveValue('뽑은 것.pdf');
  await name.press('Enter');
  await expect(box.getByRole('alert')).toContainText('같은 이름이 이미 있습니다');
  await expect(name).toBeFocused();
  expect((await calls(page, 'extract_pages') as { auto: boolean }[])[0]!.auto).toBe(false);
});

test('쪽을 읽는 동안 적고 Enter를 누르면, 다 읽은 다음에 이어서 만든다', async ({ page }) => {
  const bytes = pdf(['첫 쪽', '둘째 쪽', '셋째 쪽']).toString('base64');
  let read!: () => void;
  const ready = new Promise<void>((done) => (read = done));
  await openPages(page, { extract_pages: () => null, preview_bytes: () => ready.then(() => new Raw(bytes)) });
  const box = page.getByRole('dialog');
  const text = box.getByLabel('쪽', { exact: true });
  await text.fill('2-3');
  await text.press('Enter');
  await expect(box.getByRole('button', { name: '빼내기' })).toBeDisabled();
  // 고쳐 적으면 누른 것은 없던 일이 된다.
  await text.fill('2-9');
  await expect(box.getByRole('button', { name: '빼내기' })).toBeEnabled();
  await text.press('Enter');
  read();
  await expect(box.getByRole('alert')).toContainText('3쪽까지 있습니다');
  expect(await calls(page, 'extract_pages')).toEqual([]);
  await text.fill('2-3');
  await text.press('Enter');
  await expect(box).toHaveCount(0);
  expect((await calls(page, 'extract_pages') as { pages: number[] }[]).map(({ pages }) => pages)).toEqual([[2, 3]]);
});

for (const [title, made, why] of [
  ['암호가 걸린', () => pdf(['잠긴 글'], { locked: true }), '암호가 걸려 있어 쪽을 빼낼 수 없습니다'],
  ['고치지 못하게 막아 둔', sealed, '고치지 못하게 막아 둔 문서라 쪽을 빼낼 수 없습니다'],
] as const) {
  test(`${title} PDF면 쪽을 고르기 전에 까닭을 알린다`, async ({ page }) => {
    const bytes = made().toString('base64');
    await openPages(page, { preview_bytes: () => new Raw(bytes) });
    // 보통은 창을 띄우지 않고 알린다. 컴퓨터가 바빠 여는 데 오래 걸렸으면 먼저 뜬 창에 적는다.
    await expect(page.locator('.toast, .leaves')).toContainText(why);
  });
}

test('고른 쪽만 새 PDF로 만들고, 같은 이름이 있으면 번호를 붙인다', async ({ app }) => {
  app.files({ 'A/계약서.pdf': pdf(['첫 쪽', '둘째 쪽', '셋째 쪽', '넷째 쪽'], { outline: [['총칙', 0], ['부칙', 3]] }) });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  for (const name of ['계약서 2, 4쪽.pdf', '계약서 2, 4쪽 (2).pdf']) {
    await menuOf(app, '계약서.pdf');
    await app.pick('PDF 쪽 빼내기');
    await dialog(app).getByLabel('쪽', { exact: true }).fill('4, 2');
    await page.keyboard.press('Enter');
    await expect(app.toast()).toContainText(`‘${name}’를 만들었습니다`);
    await expect.poll(() => app.selected()).toEqual([name]);
  }
  await look(app, '계약서 2, 4쪽.pdf');
  await expect(page.locator('.pill')).toContainText('/ 2');
  await expect(page.locator('.paper[aria-label="1쪽"] .textLayer')).toContainText('둘째 쪽');
  await page.getByRole('button', { name: '다음 쪽' }).click();
  await expect(page.locator('.paper[aria-label="2쪽"] .textLayer')).toContainText('넷째 쪽');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  await expect(app.row('계약서 2, 4쪽 (2).pdf')).toHaveCount(0);
  await expect(app.row('계약서 2, 4쪽.pdf')).toBeVisible();
});
