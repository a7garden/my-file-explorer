/** 주석이 다시 제각각이 되지 않게 함. 짧은 말끝으로 맺고, 마침표를 붙이지 않고, 한 줄은 120칸까지 */

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';

const codeIn = (dir: string) => readdirSync(dir, { recursive: true, encoding: 'utf8' })
  .filter((name) => /\.(?:tsx?|css|mjs|rs)$/.test(name) && !/^(?:bindings|gen)[\\/]/.test(name))
  .map((name) => join(dir, name));

const NOTE = /^\s*(?:\{?\/\*|\/\/|\*\s)/;
/** 한글은 두 칸을 차지함 */
const widthOf = (line: string) => line.length + (line.match(/[가-힣]/g)?.length ?? 0);

test('주석은 짧은 말끝으로 맺고 한 줄에 다 보인다', () => {
  const files = ['src', 'e2e', 'scripts', 'src-tauri/src', 'src-tauri/core/src'].flatMap(codeIn);
  const wrong = files.flatMap((file) => readFileSync(file, 'utf8').split('\n').flatMap((line, i) => {
    if (!NOTE.test(line)) return [];
    const note = line.trimEnd().replace(/\s?\*\/\}?$/, '');
    return /(?:[가-힣](?<!마)다|요)[.)]*$|[^.]\.$/.test(note) || widthOf(line) > 120 ? [`${file}:${i + 1} ${line.trim()}`] : [];
  }));
  expect(wrong).toEqual([]);
});
