import { expect, test } from 'vitest';
import { familyOf } from './office';

test('문서에 정해 둔 글꼴을 읽고, 엔진이 이 컴퓨터에서 찾아 쓴 것은 뺀다', () => {
  expect(familyOf('normal 700 24px "맑은 고딕", "Noto Sans KR", sans-serif')).toBe('맑은 고딕');
  expect(familyOf('12.5px Batang, serif')).toBe('Batang');
  expect(familyOf('24px "__ooxml_local_00006c00006f000063", "맑은 고딕", sans-serif')).toBeUndefined();
});
