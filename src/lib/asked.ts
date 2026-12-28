/**
 * 찾기 칸에 적은 말을 읽는다. ‘여행 종류:사진 크기:>10MB’처럼 이름에 조건을 섞어 적는다.
 *
 * 조건도 글로 적혀 있어서, 메뉴에서 고른 것을 눈으로 보고 손으로 고치거나 지울 수 있고 그대로 저장할 수도 있다.
 * 원래 탐색기의 `kind:`, `size:`, `datemodified:`도 알아듣는다. 파일 이름에는 `:`를 쓸 수 없어 이름과 헷갈리지 않는다.
 */

import type { Asked, AskedKinds, Span } from '../bindings/core';
import { matches } from './hangul';
import { extsCalled } from './kinds';
import { extOf } from './paths';

export type Condition = 'kind' | 'ext' | 'size' | 'date' | 'inside';

interface Token {
  key: Condition;
  /** 적은 그대로 */
  value: string;
  from: number;
  to: number;
}

export interface Reading {
  asked: Asked;
  tokens: Token[];
  /** 알아듣지 못한 조건 */
  unknown: string | null;
}

/** 메뉴에서 고른 것을 적을 때 쓰는 이름 */
const NAMES: Record<Condition, string> = { kind: '종류', ext: '확장자', size: '크기', date: '날짜', inside: '내용' };
const KEYS: Record<string, Condition> = {
  종류: 'kind', kind: 'kind', 확장자: 'ext', ext: 'ext', fileext: 'ext', 크기: 'size', size: 'size',
  날짜: 'date', 수정한날짜: 'date', datemodified: 'date', modified: 'date', date: 'date', 내용: 'inside', content: 'inside', contents: 'inside',
};
const KEY = /(?<=^|\s)(수정한 ?날짜|\p{L}+):=?/giu;
/** 이름을 적는 옛 방법. `*.hwp` */
const STAR = /(?<=^|\s)\*\.([^\s*."]+)(?=\s|$)/gu;

const KB = 1024;
const [MB, GB] = [KB ** 2, KB ** 3];
const UNITS: Record<string, number> = { '': 1, b: 1, 바이트: 1, k: KB, kb: KB, m: MB, mb: MB, g: GB, gb: GB, t: GB * KB, tb: GB * KB };

/** 원래 탐색기가 크기를 부르는 말 */
const SIZES: Record<string, [number, number | null]> = {
  '비어 있음': [0, 1], empty: [0, 1], '아주 작음': [1, 16 * KB], tiny: [1, 16 * KB], 작음: [16 * KB, MB], small: [16 * KB, MB],
  보통: [MB, 128 * MB], medium: [MB, 128 * MB], 큼: [128 * MB, GB], large: [128 * MB, GB], '아주 큼': [GB, 4 * GB], huge: [GB, 4 * GB],
  '굉장히 큼': [4 * GB, null], gigantic: [4 * GB, null],
};

type Days = (year: number, month: number, day: number, week: number) => [Date, Date];
const day = (y: number, m: number, d: number) => new Date(y, m, d);
/** 오늘이 `y`년 `m`월(0부터) `d`일이고 일요일에서 `w`일 지났을 때의 첫날과 그 끝 다음 날 */
const DATES: Record<string, Days> = {
  오늘: (y, m, d) => [day(y, m, d), day(y, m, d + 1)],
  어제: (y, m, d) => [day(y, m, d - 1), day(y, m, d)],
  '지난 7일': (y, m, d) => [day(y, m, d - 6), day(y, m, d + 1)],
  '지난 30일': (y, m, d) => [day(y, m, d - 29), day(y, m, d + 1)],
  '이번 주': (y, m, d, w) => [day(y, m, d - w), day(y, m, d - w + 7)],
  '지난 주': (y, m, d, w) => [day(y, m, d - w - 7), day(y, m, d - w)],
  '이번 달': (y, m) => [day(y, m, 1), day(y, m + 1, 1)],
  '지난 달': (y, m) => [day(y, m - 1, 1), day(y, m, 1)],
  올해: (y) => [day(y, 0, 1), day(y + 1, 0, 1)],
  작년: (y) => [day(y - 1, 0, 1), day(y, 0, 1)],
};
const ENGLISH: Record<string, string> = {
  today: '오늘', yesterday: '어제', 'this week': '이번 주', 'last week': '지난 주', 'this month': '이번 달', 'last month': '지난 달',
  'this year': '올해', 'last year': '작년', 지난해: '작년', '최근 7일': '지난 7일', '최근 30일': '지난 30일',
};
for (const [word, same] of Object.entries(ENGLISH)) DATES[word] = DATES[same]!;

/** 띄어쓰기는 해도 되고 안 해도 된다. */
const bare = (text: string) => text.normalize('NFC').toLowerCase().replace(/\s+/g, '');

/** `rest`의 맨 앞에 적힌 말. 띄어 적은 것까지 한 낱말로 읽고, 긴 것부터 맞춰 본다. */
function wordOf<T>(words: Record<string, T>, rest: string): { word: string; value: T } | null {
  for (const [word, value] of Object.entries(words).sort(([a], [b]) => b.length - a.length)) {
    const pattern = new RegExp(`^${word.replace(/ /g, ' ?')}(?=\\s|$)`, 'iu');
    const found = pattern.exec(rest);
    if (found) return { word: found[0], value };
  }
  return null;
}

/** 여러 번 적은 조건은 모두 맞아야 한다. */
function both(a: Span | null, b: Span | null): Span | null {
  if (!a || !b) return a ?? b;
  const [from, to] = [[a.from, b.from], [a.to, b.to]].map((pair) => pair.filter((n) => n !== null));
  return { from: from!.length ? Math.max(...from!) : null, to: to!.length ? Math.min(...to!) : null };
}

const NUMBER = '(\\d[\\d,]*(?:\\.\\d+)?) ?([a-z]+|바이트)?';
const SIZE = new RegExp(`^([<>]=?)? ?${NUMBER}(?: ?(?:\\.\\.|~|-) ?${NUMBER})?(?=\\s|$)`, 'iu');

function sizeOf(rest: string): { word: string; value: Span } | null {
  const named = wordOf(SIZES, rest);
  if (named) return { word: named.word, value: { from: named.value[0], to: named.value[1] } };
  const [word, sign, first, unit = '', second, lastUnit = ''] = SIZE.exec(rest) ?? [];
  if (word === undefined) return null;
  const scale = UNITS[(unit || lastUnit).toLowerCase()];
  const top = UNITS[(lastUnit || unit).toLowerCase()];
  if (scale === undefined || top === undefined) return null;
  const read = (text: string, by: number) => Math.round(Number(text.replaceAll(',', '')) * by);
  const from = read(first!, scale);
  if (second !== undefined) return { word, value: { from, to: read(second, top) + 1 } };
  const value = sign === '>' ? { from: from + 1, to: null } : sign === '>=' ? { from, to: null }
    : sign === '<' ? { from: null, to: from } : sign === '<=' ? { from: null, to: from + 1 }
    // 화면에 적힌 크기는 반올림한 것이라, 꼭 같은 것만 찾으면 거의 나오지 않는다.
    : { from: Math.ceil(from - scale / 2), to: Math.floor(from + scale / 2) + 1 };
  return { word, value };
}

const DAY = '(\\d{4})(?:년|[-./](\\d{1,2})(?:[-./](\\d{1,2}))?)?';
const DATE = new RegExp(`^([<>]=?)? ?${DAY}(?:(?:\\.\\.|~)${DAY})?(?=\\s|$)`, 'u');

function dateOf(rest: string, now: Date): { word: string; value: Span } | null {
  const [year, month, date] = [now.getFullYear(), now.getMonth(), now.getDate()];
  const named = wordOf(DATES, rest);
  if (named) {
    const [from, to] = named.value(year, month, date, now.getDay());
    return { word: named.word, value: { from: from.getTime(), to: to.getTime() } };
  }
  const [word, sign, ...parts] = DATE.exec(rest) ?? [];
  if (word === undefined) return null;
  const span = ([y, m, d]: (string | undefined)[]): [number, number] | null => {
    const [mm, dd] = [Number(m ?? 1), Number(d ?? 1)];
    const first = day(Number(y), mm - 1, dd);
    // 2월 30일처럼 없는 날은 다음 달로 넘어간다.
    if (first.getMonth() !== mm - 1 || first.getDate() !== dd) return null;
    const end = d !== undefined ? day(Number(y), mm - 1, dd + 1) : m !== undefined ? day(Number(y), mm, 1) : day(Number(y) + 1, 0, 1);
    return [first.getTime(), end.getTime()];
  };
  const first = span(parts.slice(0, 3));
  const last = parts[3] === undefined ? first : span(parts.slice(3));
  if (!first || !last) return null;
  const value = sign === '>' ? { from: first[1], to: null } : sign === '>=' ? { from: first[0], to: null }
    : sign === '<' ? { from: null, to: first[0] } : sign === '<=' ? { from: null, to: first[1] }
    : { from: first[0], to: last[1] };
  return { word, value };
}

const PLAIN = /^"[^"]*"?|^\S*/u;
const unquoted = (text: string) => text.replaceAll('"', '').trim();

/** 적은 말을 조건과 이름으로 나눈다. */
export function read(text: string, now = new Date()): Reading {
  const asked: Asked = { name: '', inside: '', kinds: null, size: null, modified: null };
  const tokens: Token[] = [];
  let unknown: string | null = null;
  const kinds: AskedKinds[] = [];
  const exts: string[] = [];
  const reading = text.normalize('NFC');

  for (const found of reading.matchAll(KEY)) {
    const key = KEYS[bare(found[1]!)];
    if (!key || found.index < (tokens.at(-1)?.to ?? 0)) continue;
    const start = found.index + found[0].length;
    const gap = /^ */.exec(reading.slice(start))![0].length;
    const rest = reading.slice(start + gap);
    const known = key === 'kind' ? extsCalled(rest) : key === 'size' ? sizeOf(rest) : key === 'date' ? dateOf(rest, now) : null;
    // 띄어 적은 것은 알아듣는 말일 때만 조건으로 본다. ‘종류: 여행’의 여행은 이름일 수 있다.
    const word: string = known?.word ?? (gap ? '' : PLAIN.exec(rest)![0]);
    tokens.push({ key, value: word, from: found.index, to: word ? start + gap + word.length : start });
    const value = unquoted(word);
    if (!value) continue;
    if (key === 'inside') asked.inside = [asked.inside, value].filter(Boolean).join(' ');
    else if (key === 'ext') exts.push(...value.toLowerCase().split(/[,;]/).map((ext) => ext.replace(/^\*?\./, '')).filter(Boolean));
    else if (!known) unknown ??= reading.slice(found.index, start) + word;
    else if ('exts' in known) kinds.push(known);
    else {
      const field = key === 'size' ? 'size' : 'modified';
      asked[field] = both(asked[field], known.value);
    }
  }
  for (const found of reading.matchAll(STAR)) {
    if (tokens.some(({ from, to }) => found.index >= from && found.index < to)) continue;
    exts.push(found[1]!.toLowerCase());
    tokens.push({ key: 'ext', value: found[0], from: found.index, to: found.index + found[0].length });
  }
  tokens.sort((a, b) => a.from - b.from);
  // 종류와 확장자를 함께 적었으면 둘 다 맞아야 한다.
  const called = kinds.flatMap((kind) => kind.exts);
  if (exts.length) asked.kinds = { folders: false, exts: kinds.length ? called.filter((ext) => exts.includes(ext)) : exts };
  else if (kinds.length) asked.kinds = { folders: kinds.some(({ folders }) => folders), exts: called };
  asked.name = tokens.length ? without(reading, tokens) : reading.trim();
  return { asked, tokens, unknown };
}

function without(text: string, tokens: Token[]): string {
  let at = 0;
  const left = tokens.map(({ from, to }) => {
    const part = text.slice(at, from);
    at = to;
    return part.trim();
  });
  return [...left, text.slice(at).trim()].filter(Boolean).join(' ');
}

/** 무엇이든 찾을 것이 적혀 있는지. ‘종류:’까지만 적은 것은 아직 아니다. */
export const isAsking = ({ name, inside, kinds, size, modified }: Asked) => Boolean(name || inside || kinds || size || modified);

export interface Item {
  name: string;
  isDir: boolean;
  size: number;
  modified: number;
}

const holds = (span: Span | null, value: number) => !span || ((span.from === null || span.from <= value) && (span.to === null || value < span.to));

/** 보고 있는 목록에서 거를 때. 문서 안의 글은 하위 폴더까지 찾을 때만 본다. */
export function fits({ name, kinds, size, modified }: Asked, item: Item): boolean {
  if (name && !matches(item.name, name)) return false;
  if (kinds && !(item.isDir ? kinds.folders : kinds.exts.includes(extOf(item.name)))) return false;
  if (size && (item.isDir || !holds(size, item.size))) return false;
  return holds(modified, item.modified);
}

/** 보고 있는 목록을 거를 조건. 거를 것이 적혀 있지 않으면 `null` */
export function filterOf(query: string): Asked | null {
  if (!query.trim()) return null;
  const { asked } = read(query);
  return isAsking({ ...asked, inside: '' }) ? asked : null;
}

/** 이 조건을 `value`로 바꾸거나, `null`이면 뺀다. 나머지는 적은 그대로 둔다. */
export function withCondition(text: string, key: Condition, value: string | null): string {
  const { tokens } = read(text);
  const left = without(text.normalize('NFC'), tokens.filter((token) => token.key === key));
  return [left, value !== null && `${NAMES[key]}:${value}`].filter(Boolean).join(' ');
}

/** 이 조건에 적힌 말 */
export const conditionOf = ({ tokens }: Reading, key: Condition) => tokens.find((token) => token.key === key)?.value ?? null;

/** 적은 말을 이름이 아니라 문서 안에서 찾게 하거나, 다시 이름으로 찾게 한다. */
export function turnInside(text: string): string {
  const { asked, tokens } = read(text);
  const [whole, others] = [text.normalize('NFC'), tokens.filter((token) => token.key !== 'inside')];
  const kept = others.map(({ from, to }) => whole.slice(from, to));
  if (asked.inside) return [asked.name, asked.inside, ...kept].filter(Boolean).join(' ');
  return [`${NAMES.inside}:${/\s/.test(asked.name) ? `"${asked.name}"` : asked.name}`, ...kept].join(' ');
}

/** 메뉴에서 고르는 조건. 첫 번째는 그 조건을 빼는 것이다. */
export const CHOICES: Record<'kind' | 'size' | 'date', [label: string, value: string | null][]> = {
  kind: [
    ['모든 종류', null], ['문서', '문서'], ['사진', '사진'], ['동영상', '동영상'], ['음악', '음악'], ['압축 파일', '압축'], ['프로그램', '프로그램'], ['폴더', '폴더'],
  ],
  size: [['모든 크기', null], ['1MB보다 큰 것', '>1MB'], ['10MB보다 큰 것', '>10MB'], ['100MB보다 큰 것', '>100MB'], ['1GB보다 큰 것', '>1GB']],
  date: [
    ['모든 날짜', null], ['오늘', '오늘'], ['어제', '어제'], ['지난 7일', '지난7일'], ['이번 달', '이번달'], ['올해', '올해'], ['작년', '작년'],
  ],
};

export const isSame = (a: string | null, b: string | null) => (a === null || b === null ? a === b : bare(a) === bare(b));
