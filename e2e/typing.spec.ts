/** 목록에서 이름을 쳐서 찾아가기 */

import type { Page } from '@playwright/test';
import { expect, test } from './app';

/** 한글 입력기가 보내는 차례대로 친다. 쓰던 중에 다른 키를 누르면 이름을 가린 그 키, 굳은 글자, 제 이름을 되찾은 같은 키가 차례로 온다. */
async function korean(page: Page) {
  const cdp = await page.context().newCDPSession(page);
  const write = (text: string) => cdp.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  const settle = (text: string) => cdp.send('Input.insertText', { text });
  const down = (code: string, modifiers = 0, key = 'Process', windowsVirtualKeyCode = 229) =>
    cdp.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', code, key, windowsVirtualKeyCode, modifiers });
  return {
    write, settle,
    async type(text: string) {
      for (const letter of text) {
        await write(letter);
        await settle(letter);
      }
    },
    /** 쓰던 글자를 백스페이스로 `left`까지 지운다. */
    async erase(left: string) {
      await down('Backspace');
      await write(left);
    },
    async press(text: string, code: string, number: number, modifiers = 0, key = code) {
      await write(text);
      await down(code, modifiers);
      await settle(text);
      await down(code, modifiers, key, number);
    },
  };
}

test('이름을 치다가 다른 것을 고르면 치던 글자를 잊고, 스페이스바는 기다리지 않아도 미리 본다', async ({ app }) => {
  app.files({ 'A/감자.txt': '감자 이야기', 'A/나무 그늘.txt': '나무 이야기', 'A/다리.txt': '다리 이야기' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await expect(app.row('감자.txt')).toBeVisible();
  const { type } = await korean(page);
  const preview = page.locator('.preview');
  const close = async () => {
    await page.keyboard.press('Escape');
    await expect(preview).toHaveCount(0);
  };
  // 빈칸이 든 이름을 치는 중이면 스페이스바는 이름의 일부다.
  await type('나무');
  await page.keyboard.press('Space');
  await type('그');
  expect(await app.selected()).toEqual(['나무 그늘.txt']);
  expect(await page.locator('.typed').inputValue()).toBe('나무 그');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Space');
  await expect(preview).toContainText('다리 이야기');
  await close();
  // 그런 이름이 없으면 찾아간 것을 바로 본다.
  await type('감');
  await page.keyboard.press('Space');
  await expect(preview).toContainText('감자 이야기');
  await close();
  await type('나');
  await app.row('다리.txt').click();
  await type('감');
  await expect.poll(() => app.selected()).toEqual(['감자.txt']);
});

test('쓰던 한글이 굳으면서 한 번 더 들어와도 건너뛰거나 다른 칸에 들어가지 않는다', async ({ app }) => {
  app.files({ 'A/회의/회의록.txt': '', 'A/가지.txt': '', 'A/감자.txt': '감자 이야기', 'A/고구마.txt': '', 'A/도라지.txt': '' });
  await app.start();
  const { page } = app;
  await app.go(app.path('A'));
  await expect(app.row('가지.txt')).toBeVisible();
  const { write, settle, press, erase } = await korean(page);
  const chosen = (name: string) => expect.poll(() => app.selected()).toEqual([name]);
  const home = async () => {
    await expect(page.locator('.typed')).toBeFocused();
    await page.keyboard.press('Home');
    await chosen('회의');
  };

  // 같은 글자를 거듭 치면 하나씩 넘어간다.
  await write('ㄱ');
  await chosen('가지.txt');
  await settle('ㄱ');
  await write('ㄱ');
  await chosen('감자.txt');
  await settle('ㄱ');
  await home();
  await press('ㄱ', 'ArrowDown', 40);
  await chosen('감자.txt');
  await home();
  await press('ㄱ', 'Numpad2', 40, 0, 'ArrowDown');
  await chosen('감자.txt');
  await home();
  await press('감', 'Space', 32);
  await expect(page.locator('.preview')).toContainText('감자 이야기');
  await page.keyboard.press('Escape');
  await expect(page.locator('.preview')).toHaveCount(0);

  await press('ㄷ', 'F2', 113);
  await expect(page.locator('.rename')).toHaveValue('도라지.txt');
  await page.keyboard.press('Escape');
  await home();
  await press('ㄷ', 'KeyF', 70, 2);
  await expect(page.getByRole('textbox', { name: '이 폴더에서 찾기' })).toBeFocused();
  await expect(page.getByRole('textbox', { name: '이 폴더에서 찾기' })).toHaveValue('');
  await page.keyboard.press('Escape');

  await home();
  await press('ㄷ', 'F10', 121, 8);
  await expect(page.locator('.menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await home();

  // 잘못 친 글자를 지워도 이전 폴더로 나가지 않고, 고르던 것을 지킨다.
  await write('감');
  await chosen('감자.txt');
  await erase('가');
  await erase('ㄱ');
  await write('고');
  await chosen('고구마.txt');
  await settle('고');
  await page.keyboard.press('Backspace');
  await write('도');
  await chosen('도라지.txt');
  await settle('도');

  // 마우스로 다른 것을 고르거나 1초를 쉬어 끊긴 글자도 뒤늦게 들어올 수 있다.
  await home();
  await write('ㄱ');
  await app.row('도라지.txt').click();
  await settle('ㄱ');
  await page.waitForTimeout(100);
  await chosen('도라지.txt');
  await press('ㅎ', 'Enter', 13);
  await expect(app.row('회의록.txt')).toBeVisible();
  await page.waitForTimeout(100);
  expect(await app.selected()).toEqual([]);
});
