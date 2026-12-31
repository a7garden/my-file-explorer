/** 미끄러져 가기와, 끄는 동안 저절로 넘어가기. 미끄러지는 중에 또 넘기면 가려던 곳에서부터 셈 */

import { still } from './motion';

/** 가고 있는 곳. 다 갔거나 사용자가 휠과 마우스로 직접 움직이면 지움 */
const going = new WeakMap<HTMLElement, number>();
const watched = new WeakSet<HTMLElement>();

export const stopGlide = (scroller: HTMLElement) => void going.delete(scroller);

/** 가고 있는 곳. 멈추어 있으면 지금 자리 */
export const heading = (scroller: HTMLElement) => going.get(scroller) ?? scroller.scrollTop;

const inside = (value: number, most: number) => Math.min(Math.max(Math.round(value), 0), Math.max(most, 0));

export function glide(scroller: HTMLElement, to: number) {
  if (!watched.has(scroller)) {
    watched.add(scroller);
    for (const type of ['scrollend', 'wheel', 'pointerdown']) scroller.addEventListener(type, () => stopGlide(scroller), { passive: true });
  }
  const { scrollTop, scrollHeight, clientHeight } = scroller;
  const top = inside(to, scrollHeight - clientHeight);
  const far = Math.abs(top - scrollTop);
  // 멀리 있는 곳까지 지나가는 모습을 다 보여 줄 필요는 없음
  const smooth = far >= 1 && far <= clientHeight * 4 && !still();
  if (smooth) going.set(scroller, top);
  else stopGlide(scroller);
  scroller.scrollTo({ top, behavior: smooth ? 'smooth' : 'instant' });
}

/**
 * 끝을 넘어 끄는 동안 저절로 스크롤함. 넘어간 만큼(`dx`, `dy`) 빨리 감
 * 1px이 되지 않는 움직임은 스크롤한 자리에 남지 않아 모아 두었다가 옮김
 */
export function drift() {
  let [at, x, y] = [0, 0, 0];
  return (now: number, dx: number, dy: number, list: Element | null | undefined, line = list) => {
    const share = Math.min(Math.max(now - at, 0), 50) / 16.7 / 4;
    at = now;
    [x, y] = [x + dx * share, y + dy * share];
    const [across, down] = [Math.trunc(x), Math.trunc(y)];
    [x, y] = [x - across, y - down];
    if (across && line) line.scrollLeft += across;
    if (down && list) list.scrollTop += down;
  };
}

/**
 * 크기가 바뀐 뒤에 보던 것이 제자리에 오도록 `left`, `top`으로 옮김. 가던 중이었으면 이어서 감
 * 같은 자리를 다시 정하기만 해도 미끄러지던 것이 멈추므로, 이미 그 자리면 손대지 않음
 */
export function keepAt(scroller: HTMLElement, left: number, top: number) {
  const { scrollLeft, scrollTop } = scroller;
  const to = { left: inside(left, scroller.scrollWidth - scroller.clientWidth), top: inside(top, scroller.scrollHeight - scroller.clientHeight) };
  if (Math.abs(to.left - scrollLeft) < 1 && Math.abs(to.top - scrollTop) < 1) return;
  const end = going.get(scroller);
  scroller.scrollTo({ ...to, behavior: 'instant' });
  if (end !== undefined) glide(scroller, end + to.top - scrollTop);
}
