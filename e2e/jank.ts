/**
 * 움직임 하나를 장면마다 재어 튀는 것을 찾는다.
 *
 * - 번쩍: 한두 장면만 다른 곳이나 다른 크기, 다른 진하기로 있다가 돌아온 것
 * - 뜀: 남아 있는 것이 한 장면에 6px 넘게 옮겨 간 것. 부드럽게 옮겨 가면 여러 장면에 나뉜다
 *
 * 다른 시험과 함께 돌리면 장면이 빠져 없는 것도 뛴 것으로 보인다. 잴 때는 `--workers 1`로 이것만 돌린다.
 */

import type { Page } from '@playwright/test';

interface Seen {
  /** 튄 것. 언제, 몇 개가, 무엇이 튀었는지 */
  out: string[];
  /** 장면 사이가 가장 길었던 때(밀리초) */
  gap: number;
  frames: number;
}
type Watched = Window & { seen: Promise<Seen> };

/** `act`에서 처음 누른 때부터 `time` 동안 본다. */
export async function watch(page: Page, act: () => Promise<void>, time = 700): Promise<Seen> {
  await page.evaluate((time) => {
    const ids = new Map<Element, number>();
    const frames: { t: number; seen: Map<number, number[]> }[] = [];
    const names = new Map<number, string>();
    const nameOf = (one: Element) => {
      const own = one.getAttribute('data-tip') ?? one.getAttribute('aria-label') ?? one.textContent?.trim().slice(0, 18) ?? '';
      const up = one.parentElement?.closest('[class]');
      return `${one.tagName.toLowerCase()}${typeof one.className === 'string' && one.className ? `.${one.className.split(' ')[0]}` : ''}${up ? `<${up.getAttribute('class')!.split(' ')[0]}` : ''} “${own.slice(0, 18)}”`;
    };
    const shot = () => {
      const seen = new Map<number, number[]>();
      const walk = (one: Element, dim: number, clip: DOMRect) => {
        const style = getComputedStyle(one);
        if (style.display === 'none') return;
        const o = dim * Number(style.opacity);
        const box = one.getBoundingClientRect();
        let room = clip;
        if (style.overflowX !== 'visible' || style.overflowY !== 'visible') {
          const [l, t, r, b] = [Math.max(clip.left, box.left), Math.max(clip.top, box.top), Math.min(clip.right, box.right), Math.min(clip.bottom, box.bottom)];
          room = new DOMRect(l, t, Math.max(r - l, 0), Math.max(b - t, 0));
        }
        const inside = box.width > 0 && box.height > 0 && box.right > clip.left + 1 && box.left < clip.right - 1 && box.bottom > clip.top + 1 && box.top < clip.bottom - 1;
        // 글자나 그림을 가진 것만 본다. 상자는 안의 것으로 드러난다.
        const own = one.tagName === 'svg' || one.tagName === 'INPUT' || one.tagName === 'CANVAS' || one.tagName === 'IMG' || [...one.childNodes].some((node) => node.nodeType === 3 && node.textContent!.trim());
        if (own && inside && style.visibility !== 'hidden' && o > 0.02) {
          if (!ids.has(one)) { ids.set(one, ids.size); names.set(ids.get(one)!, nameOf(one)); }
          seen.set(ids.get(one)!, [box.left, box.top, box.width, box.height, o]);
        }
        if (one.tagName !== 'svg') for (const child of one.children) walk(child, o, room);
      };
      walk(document.body, 1, new DOMRect(0, 0, innerWidth, innerHeight));
      return seen;
    };
    let from = 0;
    const start = () => { from ||= performance.now(); };
    for (const type of ['pointerdown', 'keydown']) addEventListener(type, start, { capture: true, once: true });
    (window as unknown as Watched).seen = new Promise((done) => {
      const look = (now: number) => {
        frames.push({ t: from ? now - from : -1, seen: shot() });
        if (!from) { if (frames.length > 2) frames.shift(); }
        if (!from || performance.now() - from < time) return void requestAnimationFrame(look);
        const out: string[] = [];
        const near = (a?: number[], b?: number[]) => !!a && !!b && Math.abs(a[0]! - b[0]!) < 3 && Math.abs(a[1]! - b[1]!) < 3 && Math.abs(a[2]! - b[2]!) < 3 && Math.abs(a[3]! - b[3]!) < 3 && Math.abs(a[4]! - b[4]!) < 0.15;
        const flash = new Map<string, string[]>();
        const add = (key: string, what: string) => flash.set(key, [...(flash.get(key) ?? []), what]);
        for (const id of names.keys()) {
          const line = frames.map((frame) => frame.seen.get(id));
          for (let i = 1; i < line.length - 1; i++) {
            for (const wide of [1, 2]) {
              const after = line[i + wide];
              if (i + wide >= line.length) continue;
              const before = line[i - 1];
              const same = near(before, after) || (!before && !after);
              if (!same || near(line[i], before) || (!line[i] && !before)) continue;
              const what = !before ? '잠깐 보임' : !line[i] ? '잠깐 없음' : [before, line[i]!, after!].map((one) => `${one.slice(0, 2).map(Math.round).join(',')}/${one[4]!.toFixed(2)}`).join('→');
              add(`번쩍 ${Math.round(frames[i]!.t)}ms ${wide}장면`, `${names.get(id)} ${what}`);
              break;
            }
            const [a, b] = [line[i - 1], line[i]];
            if (a && b) {
              const [dx, dr] = [b[0]! - a[0]!, b[0]! + b[2]! - a[0]! - a[2]!];
              const [px, nx] = [line[i - 2] ? a[0]! - line[i - 2]![0]! : 0, line[i + 1] ? line[i + 1]![0]! - b[0]! : 0];
              if (Math.abs(dx) > 6 && Math.abs(dr) > 6 && Math.abs(px) < Math.abs(dx) / 4 && Math.abs(nx) < Math.abs(dx) / 4) add(`옆으로 뜀 ${Math.round(frames[i]!.t)}ms`, `${names.get(id)} ${dx > 0 ? '+' : ''}${dx.toFixed(0)}`);
              const dy = b[1]! - a[1]!;
              const [py, ny] = [line[i - 2] ? a[1]! - line[i - 2]![1]! : 0, line[i + 1] ? line[i + 1]![1]! - b[1]! : 0];
              if (Math.abs(dy) > 6 && Math.abs(py) < Math.abs(dy) / 4 && Math.abs(ny) < Math.abs(dy) / 4) add(`위아래로 뜀 ${Math.round(frames[i]!.t)}ms`, `${names.get(id)} ${dy > 0 ? '+' : ''}${dy.toFixed(0)}`);
            }
          }
        }
        const times = frames.map((frame) => frame.t);
        const gap = Math.max(...times.slice(1).map((t, i) => t - times[i]!));
        for (const [key, list] of flash) out.push(`${key}: ${list.length}개 — ${list.slice(0, 5).join(' | ')}`);
        done({ out, gap: Math.round(gap), frames: frames.length });
      };
      requestAnimationFrame(look);
    });
  }, time);
  await page.waitForTimeout(60);
  await act();
  return page.evaluate(() => (window as unknown as Watched).seen);
}
