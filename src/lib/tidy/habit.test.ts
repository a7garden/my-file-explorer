import { expect, test } from 'vitest';
import { hear } from './ask';
import { readSpot } from './items';
import { apply, factsOf, tree } from './made';
import { plan, type Wish } from './plan';
import { conventionOf } from './place';
import { WAYS, waysFor, withWay } from './ways';
import { FIRST_WISH } from './plan';

/** 정리한 뒤의 경로들. 한 번 더 정리해도 바뀔 것이 없는지 함께 본다. */
function tidied(list: Parameters<typeof tree>[0], more: Partial<Wish> = {}, name = '정리할 곳'): string[] {
  const before = tree(list);
  const after = apply(before, plan(factsOf(before, name), { ...FIRST_WISH, ...more }).steps);
  const again = plan(factsOf(after, name), { ...FIRST_WISH, ...more });
  expect(again.steps, '다시 정리해도 그대로다').toEqual({ copies: [], folders: [], moves: [], lifted: [], emptied: [], renames: [] });
  return [...after.keys()].sort();
}

const spot = (name: string) => readSpot(name, name);

test('문서의 종류로 나눠 온 폴더는 그 종류를 이어서 나눈다', () => {
  expect(tidied([
    '계약서/', '회의록/',
    '임대 계약서.pdf', '임원 회의록.hwp', '쿠팡 영수증.pdf', '이마트 영수증.pdf', '부품 사진.jpg',
  ], { split: 'habit' })).toEqual([
    '계약서/임대 계약서.pdf', '회의록/임원 회의록.hwp', '영수증/쿠팡 영수증.pdf', '영수증/이마트 영수증.pdf', '부품 사진.jpg',
  ].sort());
});

test('형식으로 나눠 온 폴더는 그 형식을 이어서 나눈다', () => {
  expect(tidied([
    '사진/', '음악/',
    '여행 사진 1.jpg', '여행 사진 2.png', '여행 사진 3.jpg', '좋은 노래.mp3', '회의록.hwp',
  ], { split: 'habit' })).toEqual([
    '사진/여행 사진 1.jpg', '사진/여행 사진 2.png', '사진/여행 사진 3.jpg', '음악/좋은 노래.mp3', '한글/회의록.hwp',
  ].sort());
});

test('달로 나눠 온 폴더는 달을 이어서 나눈다', () => {
  expect(tidied([
    '2026-10/', '2026-11/',
    '2026-10-05 회의.pdf', '2026-11-20 보고서.pdf', '2026-11-21 영수증.jpg', '메뉴판.hwp',
  ], { split: 'habit' })).toEqual([
    '2026-10/2026-10-05 회의.pdf', '2026-11/2026-11-20 보고서.pdf', '2026-11/2026-11-21 영수증.jpg', '2026-11/메뉴판.hwp',
  ].sort());
});

test('주제로 나눠 온 폴더는 그 주제를 이어서 나눈다', () => {
  expect(tidied([
    '카페 하루/', '제주 여행/',
    '카페 하루 메뉴판.pdf', '카페 하루 로고.png', '제주 여행 사진 1.jpg', '제주 여행 사진 2.jpg', '회의록.hwp',
  ], { split: 'habit' })).toEqual([
    '카페 하루/카페 하루 메뉴판.pdf', '카페 하루/카페 하루 로고.png', '제주 여행/제주 여행 사진 1.jpg', '제주 여행/제주 여행 사진 2.jpg', '회의록.hwp',
  ].sort());
});

const MIXED = ['IMG_20261101_100000.jpg', 'IMG_20261102_100000.jpg', '보고서.docx', '발표자료.pptx', '쿠팡 영수증.pdf', '스타벅스 영수증.pdf'];

test('폴더가 없거나 나눠 온 방법이 뚜렷하지 않으면 알아서와 같다', () => {
  expect(tidied(MIXED, { split: 'habit' })).toEqual(tidied(MIXED, { split: 'auto' }));
  // 뜻 없는 이름의 폴더는 나눠 온 방법이 아니다.
  expect(tidied(['새 폴더/', 'ㅇㅇ/', ...MIXED], { split: 'habit' })).toEqual(tidied(['새 폴더/', 'ㅇㅇ/', ...MIXED], { split: 'auto' }));
  // 서로 다른 방법이 반씩 섰으면 알아서 둔다.
  expect(tidied(['계약서/', '회의록/', '사진/', '음악/', ...MIXED], { split: 'habit' })).toEqual(tidied(['계약서/', '회의록/', '사진/', '음악/', ...MIXED], { split: 'auto' }));
});

test('있던 폴더로 무엇으로 나눠 왔는지 따진다', () => {
  expect(conventionOf([spot('계약서'), spot('회의록'), spot('견적서')])).toBe('use');
  expect(conventionOf([spot('사진'), spot('음악'), spot('한글')])).toBe('kind');
  expect(conventionOf([spot('카페 하루'), spot('제주 여행'), spot('봄 이벤트')])).toBe('topic');
  expect(conventionOf([spot('2026-10'), spot('2026-11'), spot('2026-12')])).toBe('month');
  expect(conventionOf([spot('2025'), spot('2026')])).toBe('year');
  // 뜻 없는 이름과 이전판 폴더는 세지 않는다.
  expect(conventionOf([spot('사진'), spot('문서'), spot('새 폴더'), spot('ㅇㅇ')])).toBe('kind');
  expect(conventionOf([spot('계약서'), spot('보고서'), spot('이전판')])).toBe('use');
  // 폴더가 반을 넘지 않거나 둘 이상이 같으면 알아서 둔다.
  expect(conventionOf([spot('계약서'), spot('회의록'), spot('카페 하루'), spot('사진'), spot('음악')])).toBe('auto');
  expect(conventionOf([spot('계약서'), spot('회의록'), spot('카페 하루'), spot('제주 여행'), spot('사진'), spot('음악')])).toBe('auto');
  // 날짜가 든 이름이 아니면 폴더가 없는 것과 같다.
  expect(conventionOf([])).toBe('auto');
});

test('고르는 곳에는 늘 나오고, 다른 정리법으로 바꿔도 이름의 짜임은 그대로다', () => {
  expect(Object.keys(WAYS)[1]).toBe('habit');
  expect(waysFor([], 'auto')).toContain('habit');
  expect(withWay({ ...FIRST_WISH, split: 'auto', forms: ['kind'] }, 'habit').forms).toEqual(['kind']);
  expect(WAYS.habit.folders).toBe('이 폴더가 나눠 온 방법대로');
});

test('말로도 이 폴더의 관례를 고른다', () => {
  expect(hear('관례대로 정리해 줘')?.set.split).toBe('habit');
  expect(hear('지금까지처럼 정리해 줘')?.set.split).toBe('habit');
  expect(hear('나눠 온 대로 정리해 줘')?.set.split).toBe('habit');
  expect(hear('이 폴더 관례대로 나눠 줘')?.set.split).toBe('habit');
});

test('적어 두는 정리법은 실제로 따른 방법이다', () => {
  const made = (list: string[]) => plan(factsOf(tree(list)), { ...FIRST_WISH, split: 'habit' });
  expect(made(['계약서/', '회의록/', '임대 계약서.pdf', '임원 회의록.hwp']).chosen).toBe('use');
  expect(made(['사진/', '음악/', '여행 사진.jpg', '좋은 노래.mp3']).chosen).toBe('kind');
  expect(made(['IMG_20261101_1.jpg', 'IMG_20261102_1.jpg']).chosen).toBe('auto');
  expect(plan(factsOf(tree(['보고서.docx'])), { ...FIRST_WISH, split: 'use' }).chosen).toBe('use');
});
