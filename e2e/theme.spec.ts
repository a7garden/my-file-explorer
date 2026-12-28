/** 밝은 화면과 어두운 화면. 글자가 묻히지 않는지는 layout.spec.ts가 모든 장면에서 본다. */

import type { Page } from '@playwright/test';
import { expect, look, shown, test } from './app';
import { docx, xlsx } from './documents';
import { pdf } from './made';

const LIGHT = 'rgb(247, 247, 248)';
const DARK = 'rgb(23, 23, 26)';
const WHITE = 'rgb(255, 255, 255)';

const background = (page: Page) => page.locator('body');

test('처음에는 Windows를 따르고, 켜 둔 채로 바꿔도 바로 따라간다', async ({ app }) => {
  await app.start();
  await expect(background(app.page)).toHaveCSS('background-color', LIGHT);
  await app.page.emulateMedia({ colorScheme: 'dark' });
  await expect(background(app.page)).toHaveCSS('background-color', DARK);
  await app.page.emulateMedia({ colorScheme: 'light' });
  await expect(background(app.page)).toHaveCSS('background-color', LIGHT);
});

test('설정에서 고르면 Windows와 상관없이 모든 창이 바뀌고, 다시 켜도 그대로다', async ({ app }) => {
  await app.start();
  const { page } = app;
  await page.keyboard.press('Control+n');
  const second = await app.open(2);
  await page.bringToFront();
  await app.settings();
  const choices = page.getByRole('group', { name: '화면 색' });
  await expect(choices.getByRole('button', { pressed: true })).toHaveText('시스템');
  await choices.getByRole('button', { name: '어둡게' }).click();
  await expect(background(page)).toHaveCSS('background-color', DARK);
  await expect(background(second)).toHaveCSS('background-color', DARK);

  await app.restart();
  await expect(background(app.page)).toHaveCSS('background-color', DARK);
  await app.settings();
  await app.page.getByRole('group', { name: '화면 색' }).getByRole('button', { name: '밝게' }).click();
  await app.page.emulateMedia({ colorScheme: 'dark' });
  await expect(background(app.page)).toHaveCSS('background-color', LIGHT);
  await app.page.getByRole('button', { name: '기본값으로 되돌리기' }).click();
  await app.page.getByRole('button', { name: '되돌리기', exact: true }).click();
  await expect(background(app.page)).toHaveCSS('background-color', DARK);
});

test('문서의 종이와 엑셀의 칸은 어두운 화면에서도 희다', async ({ app }) => {
  app.files({
    'A/가.pdf': pdf(['한 쪽']), 'A/나.docx': docx(['글']), 'A/다.xlsx': xlsx({ 표: { rows: [['값', 1]] } }), 'A/라.txt': '글',
  });
  await app.start();
  const { page } = app;
  await page.emulateMedia({ colorScheme: 'dark' });
  await app.go(app.path('A'));
  for (const name of ['가.pdf', '나.docx']) {
    await look(app, name);
    await expect(shown(page).locator('.paper').first()).toHaveCSS('background-color', WHITE);
    await expect(shown(page).locator('.paper-room')).not.toHaveCSS('background-color', WHITE);
    await page.keyboard.press('Escape');
  }
  await look(app, '다.xlsx');
  /** 칸 사이의 빈 곳. 엔진이 그린 그림에서 바로 읽는다. */
  const cell = () => shown(page).locator('.cells canvas').first().evaluate((canvas: HTMLCanvasElement) => {
    const copy = new OffscreenCanvas(canvas.width, canvas.height).getContext('2d')!;
    copy.drawImage(canvas, 0, 0);
    return [...copy.getImageData(canvas.width - 30, canvas.height - 30, 1, 1).data];
  });
  await expect.poll(cell).toEqual([255, 255, 255, 255]);
  await page.keyboard.press('Escape');
  await look(app, '라.txt');
  await expect(page.locator('.preview')).toHaveCSS('background-color', 'rgb(31, 31, 35)');
});
