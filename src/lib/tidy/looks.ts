/** 이름의 모양. 날짜를 어디에 두고 무엇으로 이을지 하나만 고르면 함께 정해진다. */

import { writeName, type Style } from './names';
import type { Wish } from './plan';
import { isStill, NAMING } from './rename';

export type Look = 'own' | 'under' | 'apart' | 'behind' | 'still';

/** 고르는 곳에 놓는 차례대로. 날짜의 모양을 정하는 것은 그렇게 지은 이름을 그대로 적는다. */
export const LOOKS: Record<Look, { label: string; style: Partial<Style> }> = {
  own: { label: '쓰던 모양으로', style: {} },
  under: { label: '20261203_제목', style: { shape: 'plain', place: 'front', gap: '_' } },
  apart: { label: '2026-12-03 제목', style: { shape: 'dash', place: 'front', gap: ' ' } },
  behind: { label: '제목_20261203', style: { shape: 'plain', place: 'back', gap: '_' } },
  still: { label: '그대로 두기', style: {} },
};
export const LOOK_KEYS = Object.keys(LOOKS) as Look[];

/** 이 모양으로 지은 이름의 본보기 */
export const patternOf = (style: Style): string => writeName({ title: '제목', day: { year: 2026, month: 12, day: 3 } }, style);

/** 지금 고른 모양. `now`는 그렇게 골라서 정해진 모양이다. 고르는 곳에 없는 모양을 말로 부탁했으면 null */
export function lookOf({ off, style: { shape, place, gap } }: Wish, now: Style): Look | null {
  if (isStill(off)) return 'still';
  return shape || place || gap ? LOOK_KEYS.find((look) => LOOKS[look].label === patternOf(now)) ?? null : 'own';
}

/** 이름을 그대로 두던 것이면 다시 고치게 한다. */
export const renaming = (wish: Wish): Wish => (isStill(wish.off) ? { ...wish, off: wish.off.filter((rule) => !NAMING.includes(rule)) } : wish);

/** 이름을 이 모양으로 짓게 한다. 낱말 사이를 무엇으로 이을지 따로 부탁한 것은 그대로 둔다. */
export const styled = (wish: Wish, style: Partial<Style>): Wish => ({ ...renaming(wish), style: { ...style, ...(wish.style.inner ? { inner: wish.style.inner } : {}) } });

/** 낱말 사이를 무엇으로 이을지 부탁한 것을 거둔다. 그 말에 따라 날짜 옆까지 정해진 것이면 함께 거둔다. */
export function unjoined(wish: Wish): Wish {
  const { inner: _, gap, ...rest } = wish.style;
  const isPicked = LOOK_KEYS.some((look) => gap && LOOKS[look].style.gap === gap && LOOKS[look].style.shape === rest.shape && LOOKS[look].style.place === rest.place);
  return { ...wish, style: isPicked ? { ...rest, gap } : rest };
}

export const withLook = (wish: Wish, look: Look): Wish => (look === 'still' ? { ...wish, off: [...new Set([...wish.off, ...NAMING])] } : styled(wish, LOOKS[look].style));
