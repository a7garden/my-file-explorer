/** 사업별로 나누기. 이름의 맨 앞에 되풀이해 적은 말을 사업으로 보고, 그 사업의 파일은 이름도 사업 이름으로 시작하게 한다. */

import { ABOUT, albumIn } from './forms';
import { gather, isGiven, readSpot, reworded, type Item } from './items';
import { without } from './names';
import { isCommon, keyOf, speaksOf, spelledIn, subjectOf } from './topics';

const MARK = '사업부|사업단|사업|프로젝트|부문';
const MARKS = new Set([...MARK.split('|'), 'project']);
const MARKED = new RegExp(`(?<=[가-힣]{2})(?:${MARK})$`);
/** ‘교육사업’에서 ‘교육’. 사업이라는 말뿐이면 빈 글자다. */
const coreOf = (word: string) => (MARKS.has(word.toLowerCase()) ? '' : word.replace(MARKED, ''));

/** ‘AI’나 ‘HR’처럼 짧은 영문은 뒤에 무슨 말이 와도 홀로 이름이다. */
const SHORT = /^[a-z]{2,3}$/;
/** 이름이 같은 말로 시작하는 문서가 이만큼은 되어야 사업으로 본다. */
const LEAST = 3;
/** 파일 이름의 앞에 붙이기에는 긴 이름 */
const [MOST_WORDS, LONGEST] = [3, 16];

export interface Section {
  /** 폴더의 열쇠 */
  key: string;
  /** 이 말이 든 이름이면 이 사업의 것이다. */
  parts: string[];
}

/** 폴더 이름에서 사업을 가리키는 말. ‘01_AI사업’은 ‘ai’다. 없으면 빈 목록 */
export function partsIn(words: readonly string[]): string[] {
  const parts = words.map(coreOf).filter((word) => word && !isCommon(word));
  return parts.join('').length > 1 ? parts : [];
}

/** 이름의 맨 앞에서 무엇에 관한 것인지 말하는 낱말들과 그 자리. 문서의 종류와 흔한 말은 건너뛴다. */
function leadOf({ words }: Pick<Item, 'words'>, own: ReadonlySet<string>): { from: number; lead: string[] } {
  const lead: string[] = [];
  let from = 0;
  for (const [at, word] of words.entries()) {
    const subject = coreOf(subjectOf(word));
    if (!subject || isCommon(subject) || ABOUT.has(subject) || own.has(subject)) {
      if (lead.length) break;
      continue;
    }
    if (!lead.length) from = at;
    lead.push(subject);
    if (subject !== word || lead.length === MOST_WORDS || SHORT.test(subject)) break;
  }
  return { from, lead };
}

/** 몇 번째 낱말에 이 사업이 적혀 있는지. 없으면 -1 */
function foundAt(item: Item, parts: string[]): number {
  if (!speaksOf(item, parts)) return -1;
  let end = 1;
  while (end < item.words.length && !speaksOf({ words: item.words.slice(0, end) }, parts)) end += 1;
  return Math.max(0, end - parts.length);
}

/** 이 파일의 사업. 여럿이 적혀 있으면 앞에 적힌 것, 자리가 같으면 더 또렷한 것이다. */
export function sectionOf<T extends Section>(item: Item, sections: readonly T[]): T | null {
  let best: { one: T; at: number; size: number } | null = null;
  for (const one of sections) {
    const [at, size] = [foundAt(item, one.parts), one.parts.join('').length];
    if (at >= 0 && (!best || at < best.at || (at === best.at && size > best.size))) best = { one, at, size };
  }
  return best?.one ?? null;
}

/** 이름의 앞부분에서 사업이 될 만한 말들. 값은 띄어 쓴 모양과, 낱말이 통째로 적혔는지다. */
function namesIn(lead: string[]): Map<string, [string, boolean]> {
  const found = new Map<string, [string, boolean]>(lead.map((_, at) => [lead.slice(0, at + 1).join(''), [lead.slice(0, at + 1).join(' '), true]]));
  // ‘교육계획’과 ‘교육일정’에서 ‘교육’을 찾는다.
  const first = lead[0]!;
  if (/^[가-힣]{4,}$/.test(first)) for (let size = 2; size < first.length; size += 1) if (!found.has(first.slice(0, size))) found.set(first.slice(0, size), [first.slice(0, size), false]);
  return found;
}

/** 폴더로 만들 사업의 이름. ‘AI사업’이라고 적은 것이 반은 되면 그대로 부른다. */
function called(shape: string, names: string[]): string {
  const name = spelledIn(shape, names);
  const re = new RegExp(`${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replaceAll(' ', '[\\s_-]*')}[\\s_-]*(${MARK})(?![가-힣])`, 'i');
  const marks = names.flatMap((text) => re.exec(text)?.[1] ?? []);
  return marks.length * 2 >= names.length ? `${name}${marks[0]}` : name;
}

/**
 * 폴더가 없는 사업들. 가장 많은 것부터 고르고, 고른 파일은 빼고 다시 센다.
 * `known`은 이미 폴더가 있는 사업, `others`는 이름만 보고는 알 수 없는 파일의 수, `own`은 정리하는 폴더의 이름에 든 말이다.
 */
export function sectionsIn(items: Item[], known: readonly Section[], others: number, own: ReadonlySet<string>, most: number): { key: string; name: string }[] {
  const all = new Set(items.map(({ paper }) => paper)).size + others;
  // 같은 문서의 여러 판은 하나로 센다.
  const papers = new Map<string, { items: Item[]; found: Map<string, [string, boolean]> }>();
  for (const item of items) {
    const { from, lead } = leadOf(item, own);
    if (!lead.length || known.some(({ parts }) => [...Array(from + 1).keys()].includes(foundAt(item, parts)))) continue;
    const paper = papers.get(item.paper);
    if (paper) paper.items.push(item);
    else papers.set(item.paper, { items: [item], found: namesIn(lead) });
  }
  const sections: { key: string; name: string }[] = [];
  while (sections.length < most) {
    const counts = new Map<string, { count: number; whole: boolean; shapes: string[] }>();
    for (const { found } of papers.values()) {
      for (const [key, [shape, whole]] of found) {
        const one = counts.get(key) ?? { count: 0, whole: false, shapes: [] };
        counts.set(key, { count: one.count + 1, whole: one.whole || whole, shapes: [...one.shapes, shape] });
      }
    }
    let [best, score] = ['', 0];
    for (const [key, { count, whole }] of counts) {
      // 모두 같은 말로 시작하면 나눌 것이 없다. 두 글자로 자른 앞부분은 우연히 같을 때가 많다.
      if (count < LEAST || count >= all || (!whole && key.length < 3)) continue;
      const value = count * (whole ? 1.1 : 1);
      if (value > score || (value === score && key.length > best.length)) [best, score] = [key, value];
    }
    if (!score) break;
    const { shapes } = counts.get(best)!;
    const shape = shapes.find((one) => one.includes(' ')) ?? shapes[0]!;
    const names: string[] = [];
    for (const [paper, { items: members, found }] of papers) {
      if (!found.has(best)) continue;
      names.push(...members.map(({ name }) => name.text));
      papers.delete(paper);
    }
    sections.push({ key: best, name: called(shape, names) });
  }
  return sections;
}

/** 이 이름의 폴더에 든 파일의 앞에 붙일 사업 이름. ‘01_AI사업’은 ‘AI’다. 종류나 날짜로 나눈 폴더면 null */
export function sectionIn(folder: string): string | null {
  const { use } = readSpot('', folder);
  const words = (use ? null : albumIn(folder))?.split(' ').map(coreOf).filter(Boolean) ?? [];
  // ‘카페 하루 계약서’에 든 것도 카페 하루의 것이다.
  while (words.length > 1 && (!subjectOf(words.at(-1)!.toLowerCase()) || isCommon(words.at(-1)!.toLowerCase()))) words.pop();
  const name = words.join(' ');
  return words.length > 0 && words.length <= MOST_WORDS && name.length > 1 && name.length <= LONGEST ? name : null;
}

/** 정리하는 폴더가 곧 사업 하나의 폴더면 그 이름. ‘AI사업’이거나, 든 것의 반이 넘게 그 이름을 적었으면 그렇다. 안에 같은 이름의 폴더가 또 있으면 거기에 든 것은 세지 않는다. */
export function sectionHere(folder: string, items: readonly Item[], pathOf: (item: Item) => string): string | null {
  const section = sectionIn(folder);
  if (!section) return null;
  if (readSpot('', folder).words.some((word) => coreOf(word) !== word)) return section;
  const [parts, told] = [section.toLowerCase().split(' '), items.filter((item) => !item.left && !item.lead && !item.name.made && !item.name.blank && !keyOf(pathOf(item)).includes(keyOf(section)))];
  return told.length >= LEAST && told.filter((item) => speaksOf(item, parts)).length * 2 > told.length ? section : null;
}

/** 이름을 사업 이름으로 시작하게 한다. 뒤에 적혀 있으면 앞으로 옮기고, 없으면 붙인다. 기계나 만든 곳에서 지은 이름은 그대로 둔다. */
export function led(item: Item, section: string, gap: string): Item {
  const { text, words, spans, made, blank } = item.name;
  if (item.left || item.part || made || blank || isGiven(item)) return item;
  const key = keyOf(section);
  /** 이 낱말부터 사업 이름이면 그 이름의 마지막 낱말 */
  const runFrom = (from: number): number => {
    for (let at = from, joined = ''; at < words.length && joined.length < key.length; at += 1) {
      // ‘강사 계약 교육사업’의 ‘교육사업’은 ‘교육’이다.
      if (joined + keyOf(coreOf(words[at]!)) === key || (joined += keyOf(words[at]!)) === key) return at;
    }
    return -1;
  };
  const write = (next: string) => {
    if (next === text) return item;
    const now = reworded(item, next, 'lead');
    return now.name.made || now.name.blank ? item : now;
  };
  const front = runFrom(0);
  if (front >= 0) {
    const [from, to] = [spans[0]!.from, spans[front]!.to];
    if (keyOf(text.slice(from, to)) !== key) return item;
    // ‘[AI] 기획안’
    const [open, close] = [/[([{（【「『]\s*$/.exec(text.slice(0, from))?.[0].length ?? 0, /^\s*[)\]}）】」』][\s_-]*/.exec(text.slice(to))?.[0].length ?? 0];
    // ‘교육-만족도 조사’의 붙임표도 고른 것으로 맞춘다.
    if (!open || !close) return write(`${text.slice(0, from)}${section}${text.slice(to).replace(/^[\s_]*[-–:][\s_]*(?=[\p{L}\p{N}])/u, gap)}`);
    const rest = text.slice(to + close);
    return write(`${text.slice(0, from - open)}${section}${rest && gap}${rest}`);
  }
  // ‘교육생 명단’은 ‘교육’으로 시작한다.
  if (/[가-힣]$/.test(section) && keyOf(words.join('')).startsWith(key)) return item;
  const start = spans[0] ? spans[0].from - (/[([{（【「『]\s*$/.exec(text.slice(0, spans[0].from))?.[0].length ?? 0) : 0;
  const from = words.findIndex((_, at) => runFrom(at) >= 0);
  if (from < 0) return write(`${text.slice(0, start)}${section}${text ? gap : ''}${text.slice(start)}`);
  let last = runFrom(from);
  // ‘2차 AI사업 계획’의 ‘AI사업’은 함께 옮긴다.
  if (words[last + 1] && !coreOf(words[last + 1]!) && spans[last + 1]!.from === spans[last]!.to) last += 1;
  const [at, to] = [spans[from]!.from, spans[last]!.to];
  const own = text.slice(at, to);
  const head = `${keyOf(own) === key ? section : own}${gap}`;
  return write(without(`${text.slice(0, start)}${head}${text.slice(start)}`, [{ from: at + head.length, to: to + head.length }], gap));
}

/** ‘AI_기획안’처럼 맨 앞의 말을 밑줄이나 괄호로 갈라 적은 이름 */
const PARTED = /^(?:[[(【]\s*([^\s_\])】]+)\s*[\])】]|([^\s_-]+)_)/;

/** 사업별로 이름을 지어 왔는지. 둘 넘는 사업의 이름으로 시작하는 것이 반을 넘으면 그렇다. */
export function isSectioned(items: readonly Item[]): boolean {
  const told = items.filter(({ left, lead, name }) => !left && !lead && !name.made && !name.blank);
  const groups = new Map<string, Item[]>();
  for (const item of told) {
    const [, boxed, plain] = PARTED.exec(item.name.text) ?? [];
    const { from, lead } = leadOf(item, new Set());
    if ((boxed ?? plain) && from === 0 && lead.length) gather(groups, lead[0]!, item);
  }
  const many = [...groups.values()].filter(({ length }) => length >= LEAST);
  return many.length > 1 && many.reduce((sum, { length }) => sum + length, 0) * 2 > told.length;
}

/** 이름이 ‘AI사업’, ‘교육사업’처럼 사업을 가리키는 폴더인지 */
export const isSectionFolder = (name: string) => sectionIn(name) !== null && readSpot('', name).words.some((word) => coreOf(word) !== word);
