import { test } from 'vitest';
import { hear } from './ask';
import { tidyTwice } from './mess';
import type { Wish } from './plan';

const OLDER = hear('이전 버전은 따로 모아 줘')!.asks;

test('어떤 폴더를 정리해도 덮어쓰거나 잃는 파일이 없고, 두 번 정리하면 바꿀 것이 없다', () => {
  const wishes: Partial<Wish>[] = [
    {}, { scope: 'names' }, { scope: 'all' }, { split: 'use' }, { split: 'use', scope: 'all' }, { split: 'section', scope: 'all' }, { split: 'use', asks: OLDER, scope: 'all' }, { split: 'kind' }, { split: 'date' }, { split: 'keep', scope: 'names' }, { split: 'kind', scope: 'all' }, { split: 'date', scope: 'all' },
    { style: { shape: 'plain', place: 'back', gap: '_' } }, { style: { shape: 'korean', gap: '-' }, scope: 'names' }, { style: { shape: 'short', place: 'back' }, scope: 'all' }, { stamp: true }, { off: ['same', 'gap', 'title'], scope: 'all' },
    { off: ['date', 'camera', 'vague'], scope: 'names' }, { off: ['copy', 'version', 'empty', 'nested'] }, { off: ['merge', 'empty'] },
    { split: 'event' }, { split: 'event', scope: 'all' }, { split: 'event', scope: 'all', style: { shape: 'plain' } }, { asks: OLDER }, { asks: OLDER, scope: 'all' }, { asks: OLDER, split: 'kind', scope: 'all' }, { asks: OLDER, split: 'keep' },
    { asks: hear('사진은 행사별로 나눠 줘')!.asks, scope: 'all' }, { asks: hear('한 달 넘은 것은 보관 폴더로')!.asks, scope: 'all' },
  ];
  tidyTwice(1, 1000, wishes);
});
