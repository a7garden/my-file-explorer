import { expect, test } from '@playwright/test';
import { findFaint } from './faint';
import { findLongTexts, findLoose, findProblems } from './overlaps';
import { NOW, sample } from './sample';
import { SCENES } from './scenes';
import { connect, resize } from './shim';

const WIDTHS = [720, 800, 900, 1000, 1080, 1200, 1280, 1440, 1600, 1920];
/** 이보다 넓으면 한 줄에 들어갈 것이 다 들어간다. */
const WIDE = 1280;
const SCALES = [1, 2];

for (const scale of SCALES) {
  for (const [name, { boot, answers, act }] of Object.entries(SCENES)) {
    test(`${name} · 글자 ${scale * 100}%`, async ({ page }) => {
      const errors: string[] = [];
      page.on('pageerror', (error) => errors.push(String(error)));
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.clock.setFixedTime(NOW);
      await connect(page, sample({ ...boot, textScale: scale }, answers));
      await page.goto('/');
      await page.waitForSelector('.shell');
      await act?.(page);
      const found: string[] = [];
      for (const width of WIDTHS) {
        await resize(page, width, 760);
        found.push(...(await page.evaluate(findProblems)).map((problem) => `${width}px ${problem}`));
        // 글자를 크게 해 둔 사람에게는 줄이 바뀌어도 다 보이는 것이 낫다.
        if (scale === 1) found.push(...(await page.evaluate(findLongTexts)).map((problem) => `${width}px ${problem}`));
        if (scale === 1 && width >= WIDE) found.push(...(await page.evaluate(findLoose)).map((problem) => `${width}px ${problem}`));
      }
      if (scale === 1) found.push(...(await findFaint(page)));
      expect([...errors, ...found]).toEqual([]);
    });
  }
}
