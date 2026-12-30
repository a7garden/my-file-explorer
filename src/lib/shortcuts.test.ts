import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { ALIASES, SHORTCUTS } from './shortcuts';

const source = readFileSync(new URL('../keys.ts', import.meta.url), 'utf8');
/** `const 이름: Record<string, Run> = { … };`에 적힌 키 */
const keysIn = (table: string) => {
  const body = new RegExp(`const ${table}: Record<string, Run> = \\{\\n([\\s\\S]*?)\\n\\};`).exec(source)![1]!;
  return [...body.matchAll(/^ {2}(?:'([^']+)'|(\w+)):/gm)].map(([, quoted, plain]) => quoted ?? plain!);
};
const items = SHORTCUTS.flatMap((group) => group.items);
const told = items.flatMap(({ codes }) => codes ?? []);

test('안내에 적은 키는 모두 정말로 듣는 키다', () => {
  const heard = [...keysIn('ANYWHERE'), ...keysIn('IN_LIST')];
  expect(heard.length).toBeGreaterThan(40);
  for (const code of [...told, ...ALIASES]) expect(heard, code).toContain(code);
});

test('어디에서나 되는 키와 목록에서 되는 키는 안내에 빠짐없이 있다', () => {
  const missing = [...keysIn('ANYWHERE'), ...keysIn('IN_LIST')].filter((code) => !told.includes(code) && !ALIASES.includes(code));
  expect(missing).toEqual([]);
});

test('적은 글과 부르는 이름이 같은 키를 가리킨다', () => {
  const ARROWS: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓' };
  for (const { what, keys, codes } of items) {
    for (const code of codes ?? []) {
      expect(keys, what).toContain(code.split('+').map((part) => ARROWS[part] ?? part.replace(/^Key/, '')).join('+'));
    }
  }
});

test('같은 일이나 같은 키를 두 번 적지 않는다', () => {
  expect(new Set(items.map(({ what }) => what)).size).toBe(items.length);
  const keys = items.flatMap((item) => item.keys);
  expect(new Set(keys).size).toBe(keys.length);
});
