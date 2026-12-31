import { test } from 'vitest';
import { hear } from './ask';
import { wish } from './made';
import { tidyTwice } from './mess';
import type { Split } from './place';
import type { Wish } from './plan';
import { withWay } from './ways';

const OLDER = hear('이전 버전은 따로 모아 줘')!.asks;
const way = (split: Split, more: Partial<Wish> = {}) => withWay(wish(more), split);
/** 이름마다 날짜를 맨 앞에 붙이고, 문서의 종류는 끝에 적음 */
const DATED: Partial<Wish> = { style: { shape: 'dash', place: 'front', gap: ' ' }, stamp: true, forms: ['kind'] };

test('정리법마다 다른 짜임으로 두 번 정리해도 바꿀 것이 없다', () => {
  // 낱말의 차례가 뒤섞인 이름으로 봄
  const others: [Split, Partial<Wish>][] = [['auto', {}], ['habit', {}], ['use', {}], ['section', {}], ['topic', DATED], ['month', DATED], ['event', {}], ['topic', { forms: ['kind', 'pad'] }], ['year', { ...DATED, asks: OLDER }]];
  const ways = [...others.flatMap(([split, more]) => (['here', 'names', 'all'] as const).map((scope) => way(split, { ...more, scope }))), way('topic', { ...DATED, off: ['gap', 'copy'] }), way('event', { off: ['camera'], scope: 'all' })];
  tidyTwice(1001, 1600, ways, true);
  // ‘카페하루’ 폴더로 모으면서 이름은 ‘카페 하루’로 띄어 쓰던 곳들
  for (const seed of [830, 2425, 2469]) tidyTwice(seed, seed, [way('section', { scope: 'all' })], true);
});
