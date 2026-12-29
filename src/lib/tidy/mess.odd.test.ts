import { expect, test } from 'vitest';
import { apply, factsOf, filesIn, tree, wish } from './made';
import { dice } from './mess';
import { plan } from './plan';
import { rowsOf } from './rows';
import { WAYS, withWay } from './ways';

/** 이름을 읽는 데서 걸려 넘어지기 쉬운 조각 */
const PIECES = [
  "'26.5.", "'26. 5. 12.", '’26년', '26.13.', '2026.', '13월', '0월 0일', '2월 30일', '12:30', '~', '..', '.', '-', '_', ' ', '()', '(', ')', '[', ']', '%', '%2', '%E', '%20', '#', '&', '+', '$1', '\\d', '＊',
  'constructor', '__proto__', 'toString', 'hasOwnProperty', 'null', 'undefined', 'NaN', '0', '00', '1', '999999', '20260230', '2026-02-31', '가', '봄', 'ㅋㅋ', 'é', 'ｆｕｌｌ', '😀', '👨‍👩‍👧', '\u200b', '\u202e', '\u0301', '계약서', '회의록', '견적서',
  'v', 'v0', 'v1.2.3', '최종', '최종최종', '(1)', ' - 복사본', '사업', '프로젝트', 'IMG_', 'KakaoTalk_', 'Screenshot_', '여행', '1주차', '제3장',
];
const EXTS = ['.hwp', '.pdf', '.jpg', '.mp4', '.zip', '', '.constructor', '.__proto__', '.toString', '.', '.HWP', '.한글', '.7', '.tar.gz'];

test('어떤 글자로 지은 이름이 섞여 있어도 정리를 멈추지 않는다', () => {
  const splits = Object.keys(WAYS) as (keyof typeof WAYS)[];
  for (let seed = 1; seed <= 300; seed += 1) {
    const { one, upTo, chance } = dice(seed * 11 + 5);
    const names = Array.from({ length: 4 + upTo(10) }, () => `${Array.from({ length: 1 + upTo(4) }, () => one(PIECES)).join(chance(0.5) ? ' ' : '')}${one(EXTS)}`.trim()).filter((name) => !/^\.*$/.test(name));
    const before = tree([...new Set(names.map((name) => name.toLowerCase()))].map((name) => (chance(0.3) ? `${one(['자료', "'26.5. 점검", '__proto__'])}/${name}` : name)));
    const facts = factsOf(before);
    const more = withWay(wish({ scope: one(['here', 'names', 'all']), stamp: chance(0.3), forms: chance(0.3) ? ['kind', 'pad'] : [] }), one(splits));
    const where = `${seed} ${JSON.stringify(more)}\n${[...before.keys()].join('\n')}`;
    try {
      const made = plan(facts, more);
      expect(filesIn(apply(before, made.steps)), where).toBe(filesIn(before) - made.steps.copies.length);
      rowsOf(facts, made, []);
    } catch (error) {
      throw new Error(`${(error as Error).message}\n${where}`, { cause: error });
    }
  }
});
