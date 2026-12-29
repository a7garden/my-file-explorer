import { mkdirSync } from 'node:fs';
import { expect, showAs, test } from './app';
import { pick } from './menus';

test('경로를 적어 열고, 이어질 폴더를 알려 주고, 없는 곳은 알린다', async ({ app }) => {
  app.files({ 'Work/자료실/깊은/': '', 'Work/자료/': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('Work'));
  await page.keyboard.press('Control+l');
  const input = page.getByLabel('경로 입력');
  await input.fill(app.path('Work/자'));
  await expect(page.locator('.suggest button')).toHaveCount(2);
  await input.press('ArrowDown');
  await input.press('ArrowDown');
  await input.press('Enter');
  await expect(app.row('깊은')).toBeVisible();

  await page.keyboard.press('Alt+d');
  await input.fill(app.path('없는 곳'));
  await input.press('Enter');
  await expect(page.locator('.suggest [role="alert"]')).toBeVisible();
  await input.press('Escape');
  await expect(app.row('깊은')).toBeVisible();

  await page.locator('.crumbs button', { hasText: 'Work' }).click();
  await expect(app.row('자료실')).toBeVisible();
});

test('뒤로 버튼을 길게 누르거나 우클릭하면 다녀온 곳이 나오고, 고르면 바로 간다', async ({ app }) => {
  app.files({ 'A/안/': '', 'B/안/': '', 'B/안/더 안/': '' });
  await app.start();
  const { page } = app;
  for (const path of ['A', 'A/안', 'B', 'B/안', 'B/안/더 안']) await app.go(app.path(path));
  const back = page.getByRole('button', { name: '뒤로' });
  const lines = async () => (await page.locator('.menu-item').allInnerTexts()).map((line) => line.replace(/\s+/g, ' ').trim());
  await back.click({ button: 'right' });
  // 가까운 곳부터 나오고, 이름이 같으면 어느 폴더에 든 것인지 함께 적힌다.
  await expect.poll(lines).toEqual(['안 B', 'B', '안 A', 'A', '홈']);
  await page.locator('.menu-item').nth(3).click();
  await expect(app.row('안')).toBeVisible();
  await expect(page.locator('.menu')).toHaveCount(0);

  const forward = page.getByRole('button', { name: '앞으로' });
  const box = (await forward.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect(page.locator('.menu')).toBeVisible();
  await page.mouse.up();
  // 손을 떼도 한 칸 가지 않고 목록이 남아 있다.
  await expect.poll(lines).toEqual(['안 A', 'B', '안 B', '더 안']);
  await pick(page, '더 안');
  await expect(forward).toBeDisabled();
  await back.click();
  await expect(app.row('더 안')).toBeVisible();
});

test('찾기는 치는 즉시 거르고, Enter를 누르면 하위 폴더까지 찾는다', async ({ app }) => {
  app.files({
    '가/보고서.txt': '', '가/사진.png': '', '가/속/작년 보고서.txt': '', '가/속/더/보고서 원본.txt': '',
    // macOS에서 온 풀어쓴 이름
    [`가/${'한글 문서.txt'.normalize('NFD')}`]: '',
  });
  await app.start();
  const { page } = app;
  await app.go(app.path('가'));
  await page.keyboard.press('Control+f');
  const input = page.locator('.search input');
  await input.fill('한글');
  await expect.poll(() => app.names()).toEqual(['한글 문서.txt']);
  await input.fill('보고');
  await expect.poll(() => app.names()).toEqual(['보고서.txt']);
  // 아래로 가면 첫 결과가 골라지고, 다시 와서 이어 찾을 수 있다.
  await input.press('ArrowDown');
  expect(await app.selected()).toEqual(['보고서.txt']);
  await expect(input).not.toBeFocused();
  await page.keyboard.press('Control+f');
  await input.press('Enter');
  await expect.poll(async () => (await app.names()).sort()).toEqual(['보고서 원본.txt', '보고서.txt', '작년 보고서.txt'].sort());
  await expect(page.locator('.status')).toContainText('3개 찾음');

  await input.fill('zzz');
  await expect(page.locator('.empty')).toContainText('일치하는 항목이 없습니다');
  await page.locator('.empty').getByRole('button', { name: '검색 지우기' }).click();
  await expect.poll(async () => (await app.names()).length).toBe(4);
});

test('종류와 크기, 날짜로 거르고, 고른 조건은 찾기 칸에 글로 적힌다', async ({ app }) => {
  app.files({ '가/바다.jpg': 'x'.repeat(3000), '가/바다 메모.txt': '짧은 글', '가/산.png': '', '가/속/바다 원본.jpg': 'x'.repeat(2 << 20), '가/속/바다.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('가'));
  await page.keyboard.press('Control+f');
  const input = page.locator('.search input');
  await input.fill('바다');
  await expect.poll(async () => (await app.names()).sort()).toEqual(['바다 메모.txt', '바다.jpg']);
  await page.getByRole('button', { name: '찾기 조건' }).click();
  await app.pick('종류', '사진');
  await expect(input).toHaveValue('바다 종류:사진');
  await expect.poll(() => app.names()).toEqual(['바다.jpg']);
  // 하위 폴더까지 찾은 뒤에 조건을 더하면 바로 다시 찾는다.
  await page.keyboard.press('Control+f');
  await input.press('Enter');
  await expect.poll(async () => (await app.names()).sort()).toEqual(['바다 원본.jpg', '바다.jpg']);
  await page.getByRole('button', { name: '찾기 조건' }).click();
  await app.pick('크기', '1MB보다 큰 것');
  await expect(input).toHaveValue('바다 종류:사진 크기:>1MB');
  await expect.poll(() => app.names()).toEqual(['바다 원본.jpg']);
  await page.getByRole('button', { name: '찾기 조건' }).click();
  await app.pick('종류', '모든 종류');
  await expect(input).toHaveValue('바다 크기:>1MB');
  // 원래 탐색기에서 쓰던 말도 통하고, 모르는 조건은 거르지 않고 알린다.
  await input.fill('kind:document datemodified:today');
  await expect.poll(() => app.names()).toEqual(['바다 메모.txt']);
  await input.fill('크기:많이');
  await expect(page.locator('.status')).toContainText('모르는 조건 ‘크기:많이’');
  await expect.poll(async () => (await app.names()).length).toBe(4);
});

test('문서 안의 글자로 찾는다', async ({ app }) => {
  app.files({ '가/메모.txt': '내일 회의에서 계약 조건을 정한다', '가/계약 조건.txt': '빈 글', '가/속/기록.md': '# 계약\n조건은 그대로' });
  await app.start();
  const { page } = app;
  await app.go(app.path('가'));
  await page.keyboard.press('Control+f');
  const input = page.locator('.search input');
  await input.fill('계약 조건');
  await input.press('Enter');
  await expect.poll(() => app.names()).toEqual(['계약 조건.txt']);
  await page.getByRole('button', { name: '찾기 조건' }).click();
  await app.menu('문서 안의 글자로 찾기').click();
  await expect(input).toHaveValue('내용:"계약 조건"');
  await expect.poll(async () => (await app.names()).sort()).toEqual(['기록.md', '메모.txt']);
  // 적기 전이면 이어 적을 자리를 마련한다.
  await page.getByRole('button', { name: '검색 지우기' }).click();
  await page.getByRole('button', { name: '찾기 조건' }).click();
  await app.menu('문서 안의 글자로 찾기').click();
  await expect(input).toBeFocused();
  await page.keyboard.type('그대로');
  await expect(input).toHaveValue('내용:그대로');
  await expect(page.locator('.status')).toContainText('Enter를 누르면 문서 안에서 찾습니다');
  await page.keyboard.press('Enter');
  await expect.poll(() => app.names()).toEqual(['기록.md']);
});

test('컴퓨터 전체에서 찾고, 찾는 동안에도 먼저 나온 것을 연다', async ({ app }) => {
  app.files({ '가/속/아주 드문 이름 7319.txt': '', '나/아주 드문 이름 7319 둘.txt': '', '다/다른 것.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('다'));
  await page.keyboard.press('Control+f');
  const input = page.locator('.search input');
  await input.fill('아주 드문 이름 7319');
  await input.press('Enter');
  await expect(page.locator('.empty')).toContainText('일치하는 항목이 없습니다');
  await page.locator('.empty').getByRole('button', { name: '컴퓨터 전체에서 찾기' }).click();
  await expect(app.row('아주 드문 이름 7319.txt')).toBeVisible();
  await expect(app.row('아주 드문 이름 7319 둘.txt')).toBeVisible();
  await expect(page.locator('.status')).toContainText('컴퓨터 전체에서');
  const stop = page.getByRole('button', { name: '그만 찾기' });
  if (await stop.isVisible()) await stop.click().catch(() => {});
  await expect(app.row('아주 드문 이름 7319.txt')).toBeVisible();
});

test('NumLock을 끈 숫자판의 화살표와 Home, End로도 목록을 오간다', async ({ app }) => {
  app.files({ 'A/가/속.txt': '', 'A/나.txt': '', 'A/다.txt': '', 'A/라.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await app.row('가').click();
  for (const [key, name] of [['Numpad2', '나.txt'], ['Numpad1', '라.txt'], ['Numpad8', '다.txt'], ['Numpad7', '가']] as const) {
    await page.keyboard.press(key);
    await expect.poll(() => app.selected()).toEqual([name]);
  }
  await page.keyboard.press('NumpadEnter');
  await expect(app.row('속.txt')).toBeVisible();
});

test('Alt+스페이스바는 창 메뉴를 여는 Windows에 맡긴다', async ({ app }) => {
  app.files({ 'A/가.txt': '첫째' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await app.row('가.txt').click();
  await page.evaluate(() => addEventListener('keydown', ({ code, defaultPrevented }) => (document.body.dataset[code] = String(defaultPrevented))));
  await page.keyboard.press('Alt+Space');
  await expect(page.locator('body')).toHaveAttribute('data--space', 'false');
  await expect(page.locator('.preview')).toHaveCount(0);
  await page.keyboard.press('Space');
  await expect(page.locator('.preview')).toBeVisible();
  await expect(page.locator('body')).toHaveAttribute('data--space', 'true');
});

test('보기, 정렬, 묶기, 열은 폴더마다 기억한다', async ({ app }) => {
  app.files({ 'A/큰.txt': 5000, 'A/작은.txt': 10, 'A/중간.png': 900, 'A/폴더/': '', 'B/나.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  // 크기와 날짜는 처음 누르면 큰 것과 최근 것이 먼저다. 폴더도 앞에 세우지 않고, 크기를 세지 않았으므로 가장 작은 것으로 친다.
  await page.locator('.columns').getByRole('button', { name: '크기' }).click();
  await expect.poll(() => app.names()).toEqual(['큰.txt', '중간.png', '작은.txt', '폴더']);
  await page.locator('.columns').getByRole('button', { name: '크기' }).click();
  await expect.poll(() => app.names()).toEqual(['폴더', '작은.txt', '중간.png', '큰.txt']);

  await page.locator('.scroller').click({ button: 'right', position: { x: 300, y: 500 } });
  await app.menu('묶어 보기').hover();
  await page.locator('.menu').last().locator('.menu-item', { hasText: '종류' }).click();
  await expect(page.locator('.group').first()).toBeVisible();
  await expect.poll(async () => (await page.locator('.group').allTextContents()).length).toBeGreaterThan(2);

  await page.keyboard.press('Control+Shift+2');
  await expect(page.locator('.list')).toHaveAttribute('data-mode', 'large');
  await app.go(app.path('B'));
  await expect(page.locator('.list')).toHaveAttribute('data-mode', 'details');
  await app.restart();
  await app.go(app.path('A'));
  await expect(app.page.locator('.list')).toHaveAttribute('data-mode', 'large');
});

test('같은 폴더도 탭마다 다르게 정렬해 보고, 다시 켜도 그대로다', async ({ app }) => {
  app.files({ 'A/가.txt': 10, 'A/나.txt': 3000, 'B/다.txt': '' });
  await app.start();
  const { page } = app;
  const bySize = () => page.locator('.columns').getByRole('button', { name: '크기' }).click();
  await app.go(app.path('A'));
  await page.keyboard.press('Control+t');
  await app.go(app.path('A'));
  await bySize();
  await expect.poll(() => app.names()).toEqual(['나.txt', '가.txt']);
  await page.keyboard.press('Control+1');
  await expect.poll(() => app.names()).toEqual(['가.txt', '나.txt']);
  await app.restart();
  await expect.poll(() => app.names()).toEqual(['가.txt', '나.txt']);
  await app.page.keyboard.press('Control+2');
  await expect.poll(() => app.names()).toEqual(['나.txt', '가.txt']);

  // 새로 열면 마지막에 정한 순서다. 모든 폴더에 같은 보기를 쓰면 탭에 적어 둔 것도 바뀐다.
  await app.page.keyboard.press('Control+t');
  await app.go(app.path('A'));
  await expect.poll(() => app.names()).toEqual(['나.txt', '가.txt']);
  await app.page.locator('.scroller').click({ button: 'right', position: { x: 300, y: 500 } });
  await app.menu('보기').hover();
  await app.menu('모든 폴더에 이 보기 쓰기').click();
  await app.page.keyboard.press('Control+1');
  await expect.poll(() => app.names()).toEqual(['나.txt', '가.txt']);
});

test('열 사이의 경계를 끌면 포인터를 따라가고, 놓아도 되돌아가지 않는다', async ({ app }) => {
  app.files({ 'A/가.txt': '', 'B/나.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  const left = async (title: string) => Math.round((await page.locator('.column', { hasText: title }).boundingBox())!.x);
  const all = async () => [await left('수정한 날짜'), await left('종류'), await left('크기')];
  const [day, kind, size] = (await all()) as [number, number, number];
  const y = (await page.locator('.columns').boundingBox())!.y + 24;
  const pull = async (from: number, by: number) => {
    await page.mouse.move(from - 4, y);
    await page.mouse.down();
    await page.mouse.move(from - 4 + by, y, { steps: 5 });
    const during = await all();
    await page.mouse.up();
    await expect.poll(all, '놓은 자리 그대로다').toEqual(during);
  };
  // 왼쪽 열이 바뀌고, 오른쪽 열은 너비 그대로 따라온다.
  await pull(kind, -60);
  expect(await all()).toEqual([day, kind - 60, size - 60]);
  await pull(day, 100);
  expect(await all()).toEqual([day + 100, kind + 40, size + 40]);
  await app.go(app.path('B'));
  await app.go(app.path('A'));
  await expect.poll(all, '이 폴더에 다시 와도 그대로다').toEqual([day + 100, kind + 40, size + 40]);
  // 두 번 누르면 처음 너비로 돌아간다.
  await page.mouse.dblclick(day + 96, y);
  await expect.poll(all).toEqual([day, kind - 60, size - 60]);
  await page.mouse.dblclick(kind - 64, y);
  await expect.poll(all).toEqual([day, kind, size]);

  await page.locator('.columns').click({ button: 'right' });
  await app.menu('만든 날짜').click();
  await expect(page.locator('.column', { hasText: '만든 날짜' })).toBeVisible();
});

test('열 제목이나 경계를 두 번 눌러도 골라 둔 것이 열리지 않는다', async ({ app }) => {
  app.files({ 'A/안/가.txt': '', 'A/나.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await app.row('안').click();
  await page.locator('.column', { hasText: '종류' }).getByRole('button').dblclick();
  const day = (await page.locator('.column', { hasText: '수정한 날짜' }).boundingBox())!;
  await page.mouse.dblclick(day.x - 4, day.y + 14);
  await page.waitForTimeout(300);
  expect((await app.names()).sort()).toEqual(['나.txt', '안']);
});

test('이름 바로 옆에 날짜가 붙고, 긴 이름이 있는 만큼만 벌어진다', async ({ app }) => {
  const long = `${'분기별 고객 만족도 조사 결과 '.repeat(2)}정리본.xlsx`;
  app.files({ '짧은 이름/가.txt': '', '긴 이름/가.txt': '', [`긴 이름/${long}`]: '', '아주 긴 이름/가.txt': '', [`아주 긴 이름/${'가나다라마바사아자차'.repeat(8)}.txt`]: '' });
  await app.start();
  const { page } = app;
  await page.setViewportSize({ width: 1900, height: 900 });
  const gap = async (folder: string, name: string) => {
    await app.go(app.path(folder));
    const row = app.row(name);
    const [text, day] = [(await row.locator('.grip').boundingBox())!, (await row.locator('.values').boundingBox())!];
    return Math.round(day.x - text.x - text.width);
  };
  expect(await gap('짧은 이름', '가.txt')).toBeLessThan(300);
  // 가장 긴 이름까지 다 보이고, 그 옆에 바로 날짜가 온다.
  const beside = await gap('긴 이름', long);
  expect(beside).toBeGreaterThanOrEqual(12);
  expect(beside).toBeLessThan(100);
  expect(await app.row(long).locator('.name-head').evaluate((head) => head.scrollWidth - head.clientWidth)).toBeLessThanOrEqual(1);
  // 유난히 긴 이름 하나 때문에 다른 줄까지 벌어지지는 않는다.
  expect(await gap('아주 긴 이름', '가.txt')).toBeLessThan(620);
});

test('숨긴 항목과 확장자, 확인란을 켜고 끈다', async ({ app }) => {
  app.files({ 'A/.숨김': '', 'A/가.txt': '', 'A/나.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await expect.poll(() => app.names()).toEqual(['가.txt', '나.txt']);
  await app.settings();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('checkbox', { name: '숨긴 항목 보기' }).click();
  await expect.poll(async () => (await app.names()).length).toBe(3);
  await dialog.getByRole('checkbox', { name: '파일 확장자 보기' }).click();
  await expect.poll(async () => (await app.names()).slice(-2)).toEqual(['가', '나']);
  await dialog.getByRole('checkbox', { name: '선택 확인란' }).click();
  // 갈래는 화살표로도 옮긴다.
  await dialog.getByRole('tab', { name: '보기' }).press('ArrowDown');
  await expect(dialog.getByRole('tab', { name: '열기' })).toBeFocused();
  await dialog.getByRole('checkbox', { name: '한 번 눌러 열기' }).click();
  await dialog.getByRole('button', { name: '닫기' }).click();
  await app.row('가').locator('[data-check]').click();
  await app.row('나').locator('[data-check]').click();
  await expect.poll(() => app.selected()).toEqual(['가', '나']);

  await app.settings('열기');
  await dialog.getByRole('button', { name: '기본값으로 되돌리기' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '되돌리기', exact: true }).click();
  await expect.poll(() => app.names()).toEqual(['가.txt', '나.txt']);
  // 묻고 나면 보던 갈래로 돌아온다.
  await expect(dialog.getByRole('checkbox', { name: '한 번 눌러 열기' })).not.toBeChecked();
});

test('사이드바에서 폴더를 펼쳐 내려간다', async ({ app }) => {
  app.files({ 'Documents/회사/계약/올해/': '', 'Documents/개인/': '' });
  await app.start();
  await app.side('문서').hover();
  await app.side('문서').getByRole('button', { name: '펼치기' }).click();
  await expect(app.side('회사')).toBeVisible();
  await app.side('회사').hover();
  await app.side('회사').getByRole('button', { name: '펼치기' }).click();
  await app.side('계약').click();
  await expect(app.row('올해')).toBeVisible();
  await expect(app.side('계약')).toHaveAttribute('aria-current', 'page');
  mkdirSync(app.path('Documents/회사/새로 생김'));
  await expect(app.side('새로 생김')).toBeVisible();
});

test('오른쪽 패널은 고른 것이 있을 때만 나오고, 저장 공간은 버튼을 누를 때만 보인다', async ({ app }) => {
  app.files({ 'A/가.txt': '가', 'A/나.txt': '나', 'A/다.txt': '다' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  const open = page.locator('.shell[data-panel]');
  const title = page.locator('.panel h2');
  const shown = page.locator('.panel h3');
  const button = page.getByRole('button', { name: '오른쪽 패널', exact: true });
  await expect(open).toHaveCount(0);
  await app.row('가.txt').click();
  await expect(open).toHaveCount(1);
  await expect(shown).toHaveText('가.txt');
  // 여러 개를 고르는 동안에는 자리를 지킨다.
  await app.row('나.txt').click({ modifiers: ['Control'] });
  await expect(shown).toHaveText('나.txt');
  await page.keyboard.press('Escape');
  await expect(open).toHaveCount(0);

  await button.click();
  await expect(open).toHaveCount(1);
  await expect(title).toHaveText('저장 공간');
  await app.row('다.txt').click();
  await expect(shown).toHaveText('다.txt');
  await page.keyboard.press('Escape');
  await expect(open).toHaveCount(0);

  // 고른 채로 접으면 다음에 고를 때도 나오지 않는다. 다시 켜도 그렇다.
  await app.row('가.txt').click();
  await expect(open).toHaveCount(1);
  await button.click();
  await expect(open).toHaveCount(0);
  await app.restart();
  const again = app.page;
  await app.row('나.txt').click();
  await again.waitForTimeout(700);
  await expect(again.locator('.shell[data-panel]')).toHaveCount(0);
  await again.getByRole('button', { name: '오른쪽 패널', exact: true }).click();
  await expect(again.locator('.shell[data-panel] .panel h3')).toHaveText('나.txt');
});

test('옆 메뉴를 옮겨 다녀도 비는 틈이 없고, 메뉴가 떠 있는 동안에는 패널이 움직이지 않는다', async ({ app }) => {
  app.files({ 'A/가.txt': '가', 'A/나.txt': '나' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  const menus = page.locator('.menu');
  const box = (await page.locator('.pane-body').boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, { button: 'right' });
  await app.menu('보기').hover();
  await expect(menus).toHaveCount(2);
  await page.evaluate(() => {
    const seen: number[] = ((window as unknown as { __menus: number[] }).__menus = []);
    const look = () => {
      seen.push(document.querySelectorAll('.menu').length);
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
  for (const [name, inside] of [['정렬', '가나다 거꾸로'], ['묶어 보기', '묶지 않음'], ['보기', '간단히 보기']] as const) {
    await app.menu(name).hover();
    await expect(menus.last()).toContainText(inside);
  }
  const seen = await page.evaluate(() => (window as unknown as { __menus: number[] }).__menus);
  expect(Math.min(...seen), '옆 메뉴가 없는 장면이 없어야 한다').toBe(2);

  // 옆 메뉴의 아래쪽으로 비스듬히 가는 동안에는 다른 항목을 지나도 바뀌지 않고, 가다가 멈추면 멈춘 데의 것이 나온다.
  const at = async (name: string) => (await app.menu(name).boundingBox())!;
  const [start, over, end] = [await at('보기'), await at('정렬'), await at('모든 폴더에 이 보기 쓰기')];
  const from = { x: start.x + start.width - 60, y: start.y + start.height - 4 };
  const to = { x: end.x + 30, y: end.y + end.height / 2 };
  const slide = async (share: number) => {
    await page.mouse.move(from.x, from.y);
    await expect(menus.last()).toContainText('간단히 보기');
    for (let step = share / 12; step <= share; step += share / 12) await page.mouse.move(from.x + (to.x - from.x) * step, from.y + (to.y - from.y) * step);
  };
  await slide(1);
  await page.waitForTimeout(400);
  await expect(menus.last()).toContainText('간단히 보기');
  // `정렬` 위에서 멈춘다.
  await slide((over.y + over.height / 2 - from.y) / (to.y - from.y));
  await expect(menus.last()).toContainText('가나다 거꾸로');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(menus).toHaveCount(0);

  const panel = page.locator('.shell[data-panel]');
  await app.row('가.txt').click({ button: 'right' });
  await expect(menus.first()).toBeVisible();
  await page.waitForTimeout(700);
  await expect(panel).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(panel).toHaveCount(1);
});

test('두 번 누르는 사이에 패널이 나와 자리가 바뀌어도 처음 누른 것을 연다', async ({ app }) => {
  app.files(Object.fromEntries(Array.from({ length: 24 }, (_, i) => [`A/${String(i).padStart(2, '0')}/속.txt`, ''])));
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await showAs(page, '아이콘');
  await app.settled();
  // 넓은 창의 오른쪽 끝에 있어서, 패널이 나오면 다음 줄로 밀려나는 것
  const [index, x, y] = await page.locator('.row').evaluateAll((rows) => {
    const top = rows[0]!.getBoundingClientRect().top;
    const line = rows.filter((row) => row.getBoundingClientRect().top === top);
    const box = line.at(-1)!.getBoundingClientRect();
    return [line.length - 1, box.x + box.width / 2, box.y + 40] as const;
  });
  await page.mouse.click(x, y);
  await expect(page.locator('.shell[data-panel]')).toHaveCount(1);
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
  await expect(page.locator('.tab')).toHaveText(String(index).padStart(2, '0'));
});

test('Windows의 애니메이션 설정이 꺼져 있어도 움직이고, 앱의 설정에서 끌 수 있다', async ({ app }) => {
  app.files({ 'A/가.txt': '가', 'B/': '' });
  await app.start();
  const { page } = app;
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await app.go(app.path('A'));
  const menu = page.locator('.menu');
  await app.row('가.txt').click({ button: 'right' });
  await expect(menu).toHaveCSS('animation-duration', '0.2s');
  await page.keyboard.press('Escape');
  await expect(page.locator('.stage')).toHaveCount(1);

  await app.settings();
  await page.getByRole('checkbox', { name: '부드럽게 움직이기' }).click();
  await expect(page.locator('html[data-still]')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await app.restart();
  const again = app.page;
  await app.row('가.txt').click({ button: 'right' });
  await expect(again.locator('.menu')).toHaveCSS('animation-duration', '0s');
  await again.keyboard.press('Escape');
  await expect(again.locator('.menu')).toHaveCount(0);
  await app.go(app.path('B'));
  await again.locator('.side-section > button').first().click();
  await expect(app.side('다운로드')).toHaveCount(0);
  expect(await again.evaluate(() => document.getAnimations().filter((animation) => Number(animation.effect!.getComputedTiming().duration) > 0).length)).toBe(0);
  await expect(again.locator('.stage')).toHaveCount(0);
});

test('폴더 크기는 누를 때만 계산한다', async ({ app }) => {
  app.files({ 'A/사진/1.bin': 3 << 20, 'A/사진/속/2.bin': 2 << 20 });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await app.row('사진').click();
  const panel = page.locator('.panel');
  await expect(panel).toContainText('사진');
  await panel.getByRole('button', { name: '크기 계산' }).click();
  await expect(panel).toContainText('5MB');
});

test('홈에서 최근 파일을 보고, 기록을 뺀다', async ({ app }) => {
  app.files({ 'Documents/보고서.docx': '1', 'Documents/사진.png': '1', 'Downloads/노래.mp3': '1' });
  await app.start();
  const { page } = app;
  const recent = page.locator('.recent');
  await expect(recent).toHaveCount(3);
  await page.getByRole('button', { name: '이미지' }).click();
  await expect(recent).toHaveCount(1);
  await expect(recent).toContainText('사진.png');
  await page.getByRole('button', { name: '전체', exact: true }).click();
  await recent.filter({ hasText: '노래.mp3' }).click({ button: 'right' });
  await app.menu('최근 파일에서 빼기').click();
  await expect(recent).toHaveCount(2);
  expect(app.has('Downloads/노래.mp3')).toBe(true);
});
