import { expect, test } from 'vitest';
import { LOOK_KEYS, LOOKS, lookOf, patternOf, unjoined, withLook } from './looks';
import { factsOf, tree, wish } from './made';
import type { Style } from './names';
import { plan } from './plan';
import { withWay } from './ways';

const FILES = ['회의록(2026.12.3).hwp', '계약서 20261103.pdf', '견적서 20261104.xlsx', '일정표 20261105.xlsx'];
const facts = factsOf(tree(FILES));
const lookIn = (asked: ReturnType<typeof wish>) => lookOf(asked, plan(facts, asked).style);

test('이름의 모양을 고르면 적힌 그대로 된다', () => {
  expect(LOOK_KEYS.map((look) => LOOKS[look].label)).toEqual(['쓰던 모양으로', '20261203_제목', '2026-12-03 제목', '제목_20261203', '그대로 두기']);
  const names = (asked: ReturnType<typeof wish>) => [...plan(facts, asked).changes.values()].map(({ name }) => name).filter((name) => name.includes('회의록'));
  const wanted = { own: '회의록 20261203.hwp', under: '20261203_회의록.hwp', apart: '2026-12-03 회의록.hwp', behind: '회의록_20261203.hwp', still: undefined };
  for (const look of LOOK_KEYS) {
    const asked = withLook(wish({ split: 'keep' }), look);
    expect(names(asked)[0], LOOKS[look].label).toBe(wanted[look]);
    expect(lookIn(asked)).toBe(look);
    const { shape, place, gap } = LOOKS[look].style;
    if (shape) expect(patternOf({ shape, place, gap, inner: null } as Style)).toBe(LOOKS[look].label);
  }
});

test('고르는 곳에 없는 모양을 말로 부탁했으면 고른 것이 없다', () => {
  const asked = wish({ style: { shape: 'dot' } });
  expect(lookIn(asked)).toBe(null);
  expect(patternOf(plan(facts, asked).style)).toBe('제목 2026.12.03');
  // 말로 부탁했어도 고르는 곳에 있는 모양이면 그것을 고른 것이다.
  expect(lookIn(wish({ style: { place: 'back', gap: '_' } }))).toBe('behind');
});

test('모양을 바꿔도 따로 부탁한 것은 남는다', () => {
  expect(withLook(wish({ off: ['copy'] }), 'under').off).toEqual(['copy']);
  // 이름을 그대로 두던 것은 다시 고친다.
  expect(withLook(withLook(wish({ off: ['empty'] }), 'still'), 'apart').off).toEqual(['empty']);
  const joined = wish({ style: { gap: '_', inner: '_' } });
  expect(withLook(joined, 'apart').style).toEqual({ ...LOOKS.apart.style, inner: '_' });
  // 낱말 사이를 부탁한 것을 거두면 날짜 옆도 함께 돌아온다. 고른 모양은 그대로다.
  expect(unjoined(joined).style).toEqual({});
  expect(unjoined(withLook(joined, 'under')).style).toEqual(LOOKS.under.style);
});

test('이름을 그대로 두기로 하면 고른 짜임도, 붙일 날짜도 쓰지 않는다', () => {
  const more = factsOf(tree([...FILES, 'AI_기획안.hwp', '보고서 AI.hwp', 'AI 일정.xlsx', '견적서 최종.xlsx', '견적서 진짜최종.xlsx']));
  const { changes } = plan(more, withLook(withWay(wish({ stamp: true, forms: ['kind', 'pad'] }), 'section'), 'still'));
  expect(changes.size).toBeGreaterThan(0);
  for (const { item, name } of changes.values()) expect(name).toBe(item.file.name);
});
