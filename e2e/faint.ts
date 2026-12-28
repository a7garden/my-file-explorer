/** 어두운 화면에서 바탕에 묻히는 글자와, 밝은 채로 남은 바탕을 찾는다. */

import type { Page } from '@playwright/test';
import { settled } from './shim';

type Rgba = [number, number, number, number];
interface Seen {
  /** 글자마다 바탕과 얼마나 차이 나는지 */
  texts: Record<string, number>;
  /** 넓고 밝은 바탕 */
  bright: string[];
}

/** 어두운 화면에서도 밝아야 하는 것. 문서의 종이다. */
const PAPER = '.paper, .thumb-paper, .shot-paper, .shot-book, .cells';

/** 페이지 안에서 돈다. */
function look(paper: string): Seen {
  const read = (text: string): Rgba => {
    const [r = 0, g = 0, b = 0, a = 1] = (text.match(/-?[\d.]+(e-?\d+)?/g) ?? []).map(Number);
    return text.startsWith('color(') ? [r * 255, g * 255, b * 255, a] : [r, g, b, a];
  };
  const over = ([r, g, b, a]: Rgba, under: Rgba): Rgba =>
    [r * a + under[0] * (1 - a), g * a + under[1] * (1 - a), b * a + under[2] * (1 - a), 1];
  const light = ([r, g, b]: Rgba) => {
    const [x, y, z] = [r, g, b].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)) as [number, number, number];
    return 0.2126 * x + 0.7152 * y + 0.0722 * z;
  };
  const shows = (element: Element) => {
    const { width, height, right, bottom } = element.getBoundingClientRect();
    return width > 1 && height > 1 && right > 0 && bottom > 0 && element.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  };
  const nameOf = (element: Element) =>
    `<${element.tagName.toLowerCase()}${typeof element.className === 'string' && element.className ? `.${element.className.trim().split(/\s+/).join('.')}` : ''}>`;

  const seen: Seen = { texts: {}, bright: [] };
  for (const element of document.querySelectorAll('body *')) {
    if (!(element instanceof HTMLElement) || element.closest(paper) || !shows(element)) continue;
    const style = getComputedStyle(element);
    const own = read(style.backgroundColor);
    const { width, height } = element.getBoundingClientRect();
    if (own[3] > 0.5 && light(own) > 0.35 && width > 20 && height > 20) seen.bright.push(nameOf(element));

    const text = element instanceof HTMLInputElement ? element.value : [...element.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE).map((node) => node.textContent).join('').trim();
    if (!text) continue;
    const ink = read(style.color);
    if (ink[3] < 0.05) continue;
    const layers: Rgba[] = [];
    let fade = 1;
    let base: Rgba = [255, 255, 255, 1];
    for (let at: Element | null = element; at; at = at.parentElement) {
      const styles = getComputedStyle(at);
      const back = read(styles.backgroundColor);
      if (back[3] > 0.99) {
        base = back;
        break;
      }
      if (back[3] > 0) layers.push(back);
      fade *= Number(styles.opacity);
    }
    const under = layers.reduceRight<Rgba>((below, layer) => over(layer, below), base);
    const [a, b] = [light(over([ink[0], ink[1], ink[2], ink[3] * fade], under)), light(under)];
    seen.texts[`${nameOf(element)} “${text.slice(0, 24)}”`] = Math.round(((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)) * 100) / 100;
  }
  return seen;
}

async function inTheme(page: Page, colorScheme: 'light' | 'dark'): Promise<Seen> {
  await page.emulateMedia({ colorScheme });
  await page.waitForFunction((dark) => document.documentElement.hasAttribute('data-dark') === dark, colorScheme === 'dark');
  await settled(page);
  return page.evaluate(look, PAPER);
}

/** 같은 화면을 밝게도 어둡게도 보고, 어두울 때만 읽기 어려운 것을 알린다. */
export async function findFaint(page: Page): Promise<string[]> {
  const day = await inTheme(page, 'light');
  const night = await inTheme(page, 'dark');
  const faint = Object.entries(night.texts).filter(([name, contrast]) => contrast < Math.min(3, day.texts[name] ?? 3));
  return [
    ...faint.map(([name, contrast]) => `어두운 화면에서 흐림: ${name} · ${contrast}:1`),
    ...[...new Set(night.bright)].map((name) => `어두운 화면에 밝은 바탕: ${name}`),
  ];
}
