import { expect, test } from 'vitest';
import { packed, unpacked } from './keep';
import { FIRST_WISH, NO_HAND, type Wish } from './plan';
import type { Split } from './place';
import { WAYS, withWay } from './ways';

test('폴더마다 쓴 정리법을 적어 두었다가 그대로 읽는다', () => {
  for (const key of Object.keys(WAYS) as Split[]) expect(unpacked(packed(withWay(FIRST_WISH, key)), FIRST_WISH), key).toEqual(withWay(FIRST_WISH, key));
  const mine: Wish = {
    ...FIRST_WISH, split: 'kind', scope: 'all', style: { gap: '_', inner: '_' }, off: ['same', 'merge'], stamp: true, forms: ['pad'], deep: false,
    asks: [{ kind: 'collect', what: '영수증', folder: '지출', by: 'month' }, { kind: 'swap', from: '회의', to: '' }, { kind: 'leave', what: '엑셀' }, { kind: 'older', folder: '이전 판' }, { kind: 'folder', from: '사진', to: '여행' }],
  };
  expect(unpacked(packed(mine), FIRST_WISH)).toEqual(mine);
  // 손으로 고친 것과 고른 것은 그때의 파일에만 맞는다.
  expect(unpacked(packed({ ...mine, only: ['가.txt'], hand: { ...NO_HAND, out: ['나.txt'] } }), FIRST_WISH)).toEqual(mine);
});

test('읽을 수 없는 것은 버린다', () => {
  for (const text of ['', '{', 'null', '[]', '{"split":"moon","scope":"here"}', '{"split":"kind"}']) expect(unpacked(text, FIRST_WISH), text).toBe(null);
  const odd = { split: 'kind', scope: 'here', style: { shape: 'moon', gap: '_', inner: 3 }, off: ['same', 'moon', 3], forms: 'kind', asks: [{ kind: 'leave' }, { kind: 'moon', what: 'a' }, null, { kind: 'collect', what: '영수증', folder: '지출', by: 'day' }] };
  expect(unpacked(JSON.stringify(odd), FIRST_WISH)).toEqual({ ...FIRST_WISH, split: 'kind', style: { gap: '_' }, off: ['same'], asks: [{ kind: 'collect', what: '영수증', folder: '지출' }] });
});
