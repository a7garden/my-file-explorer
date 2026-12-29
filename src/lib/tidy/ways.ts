/** 정리법. 무엇을 정리하는지에 따라 폴더 나누는 방법과 이름 짓는 방법을 한 번에 고른다. 고른 다음에 하나씩 바꿔도 된다. */

import type { Ask } from './ask';
import type { Form } from './forms';
import type { Item } from './items';
import type { Style } from './names';
import { isShot, type Split } from './place';
import type { Wish } from './plan';
import { isSectioned, isSectionFolder } from './sections';

export type WayKey = 'auto' | 'section' | 'work' | 'proof' | 'photo' | 'study' | 'got' | 'past';

interface Way extends Pick<Wish, 'split' | 'stamp'> {
  label: string;
  /** 폴더를 무엇으로 나누는지. 고르는 곳에 이름의 예와 함께 적는다. */
  folders: string;
  /** 이 정리법으로 지은 이름 */
  sample: string;
  split: Split;
  /** 비었으면 폴더에서 많이 쓴 모양을 따른다. */
  style: Partial<Style>;
  forms: readonly Form[];
  asks: readonly Ask[];
}

const DATED: Style = { shape: 'dash', place: 'front', gap: ' ' };

export const WAYS: Record<WayKey, Way> = {
  auto: { label: '알아서', folders: '이름과 종류를 보고', sample: '쓰던 모양 그대로', split: 'auto', style: {}, stamp: false, forms: [], asks: [] },
  section: { label: '사업별', folders: '사업마다, 많으면 그 안에서 달마다', sample: 'AI_서비스_기획안_v2', split: 'section', style: { shape: 'dash', place: 'back', gap: '_' }, stamp: false, forms: ['kind', 'lead'], asks: [] },
  work: { label: '업무 문서', folders: '거래처와 주제마다', sample: '2026-12-03 카페 하루 견적서 v2', split: 'topic', style: DATED, stamp: true, forms: ['kind'], asks: [] },
  proof: { label: '영수증과 증빙', folders: '달마다', sample: '2026-12-03 카페 하루 영수증', split: 'month', style: DATED, stamp: true, forms: ['kind'], asks: [] },
  photo: { label: '사진과 동영상', folders: '행사마다', sample: '2026-12-03 제주 여행 001', split: 'event', style: DATED, stamp: false, forms: ['serial'], asks: [] },
  study: { label: '수업 자료', folders: '과목마다', sample: '선형대수 03주차 과제 v2', split: 'topic', style: {}, stamp: false, forms: ['kind', 'pad'], asks: [] },
  got: { label: '내려받은 파일', folders: '종류마다', sample: '고칠 것만 고쳐서', split: 'kind', style: {}, stamp: false, forms: [], asks: [] },
  past: { label: '끝난 일 보관', folders: '해마다, 이전 판은 따로', sample: '2026-12-03 카페 하루 계약서 v3', split: 'year', style: DATED, stamp: true, forms: ['kind'], asks: [{ kind: 'older', folder: '이전 판' }] },
};
export const WAY_KEYS = Object.keys(WAYS) as WayKey[];

const isSame = (a: Ask, b: Ask) => JSON.stringify(a) === JSON.stringify(b);
const has = (asks: readonly Ask[], ask: Ask) => asks.some((one) => isSame(one, ask));
/** 정리법이 함께 부탁하는 것 */
const GIVEN = WAY_KEYS.flatMap((key) => WAYS[key].asks);

/** 지금 고른 것과 똑같은 정리법. 하나라도 따로 바꿨으면 null */
export function wayOf({ split, style, stamp, forms, asks }: Wish): WayKey | null {
  return WAY_KEYS.find((key) => {
    const way = WAYS[key];
    return way.split === split && way.stamp === stamp && way.style.shape === style.shape && way.style.place === style.place && way.style.gap === style.gap
      && way.forms.length === forms.length && way.forms.every((form) => forms.includes(form)) && GIVEN.every((ask) => has(way.asks, ask) === has(asks, ask));
  }) ?? null;
}

/** 이 정리법으로 바꾼다. 따로 부탁한 것과 손으로 고친 것은 그대로 둔다. */
export function withWay(wish: Wish, key: WayKey): Wish {
  const { split, style, stamp, forms, asks } = WAYS[key];
  return { ...wish, split, style, stamp, forms, asks: [...wish.asks.filter((ask) => !has(GIVEN, ask)), ...asks] };
}

const USES: [WayKey, share: number, uses: string[]][] = [
  ['proof', 0.5, ['영수증과 청구서', '급여와 세금']], ['study', 0.4, ['수업과 과제']],
  ['work', 0.5, ['계약과 견적', '회의', '보고서', '기획과 발표', '영수증과 청구서', '급여와 세금']],
];
/** 이보다 적으면 무엇을 모아 둔 곳인지 알 수 없다. */
const FEW = 5;

/** 든 것을 보고 권하는 정리법. `folders`는 바로 안에 있는 폴더의 이름들이다. */
export function suits(items: readonly Item[], folders: readonly string[] = []): WayKey {
  const files = items.filter(({ left, lead }) => !left && !lead);
  const share = (test: (item: Item) => boolean) => files.filter(test).length / files.length;
  if (files.length < FEW) return 'auto';
  if (share(isShot) >= 0.6) return 'photo';
  if (isSectioned(files) || folders.filter(isSectionFolder).length > 1) return 'section';
  const [found] = USES.find(([, least, uses]) => share(({ use }) => use !== null && uses.includes(use.name)) >= least) ?? [];
  if (found) return found;
  return share(({ group }) => group === 'setup' || group === 'archive') >= 0.25 && new Set(files.map(({ group }) => group)).size > 2 ? 'got' : 'auto';
}
