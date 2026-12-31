/**
 * 프로젝트별로 나누기. 이름의 맨 앞에 되풀이해 적은 말을 프로젝트로 봄
 * 그 프로젝트의 파일은 이름도 그 이름으로 시작하게 함
 */

import { ABOUT, albumIn } from './forms';
import { isGiven, readSpot, reworded, type Item, type Spot } from './items';
import { without, type Gap } from './names';
import { isCommon, isPaperWord, keyOf, speakersOf, speaksOf, spelledIn, subjectOf } from './topics';

const MARK = '사업부|사업단|사업|프로젝트|부문';
const MARKS = new Set([...MARK.split('|'), 'project']);
const MARKED = new RegExp(`(?<=[가-힣]{2})(?:${MARK})$`);
/** ‘교육사업’에서 ‘교육’. 무엇인지 부르는 말뿐이면 빈 글자 */
const coreOf = (word: string) => (MARKS.has(word.toLowerCase()) ? '' : word.replace(MARKED, ''));

/** ‘AI’나 ‘HR’처럼 짧은 영문은 뒤에 무슨 말이 와도 홀로 이름 */
const SHORT = /^[a-z]{2,3}$/;
/** 같은 말로 시작하는 문서가 이만큼은 되어야 프로젝트. 프로젝트별로 나누라고 했으면 둘이어도 됨 */
const LEAST = 3;
/** 파일 이름의 앞에 붙이기에는 긴 이름 */
const [MOST_WORDS, LONGEST] = [3, 16];

export interface Section {
  /** 폴더의 열쇠 */
  key: string;
  /** 이 말이 든 이름이면 이 프로젝트의 것 */
  parts: string[];
}

const isSlight = (word: string | undefined) => word !== undefined && /^[가-힣]$/.test(word);
/** 흔한 말을 뺀 낱말들. ‘봄 이벤트’의 ‘봄’은 뒤의 말과 이어지면 이름이 되므로 남김 */
export function tellingIn(words: readonly string[]): string[] {
  const isTold = (word: string | undefined) => Boolean(word) && !isCommon(word!);
  return words.filter((word, at) => isTold(word) || (isSlight(word) && isTold(words[at + 1])));
}

/** 폴더 이름에서 프로젝트를 가리키는 말. ‘01_AI사업’은 ‘ai’. 없으면 빈 목록 */
export function partsIn(words: readonly string[]): string[] {
  const parts = tellingIn(words.map(coreOf));
  return parts.join('').length > 1 ? parts : [];
}

/** 이름의 맨 앞에서 무엇에 관한 것인지 말하는 낱말과 그 자리. 문서의 종류와 흔한 말은 건너뜀 */
function leadOf({ words }: Pick<Item, 'words'>, own: ReadonlySet<string>): { from: number; lead: string[] } {
  const lead: string[] = [];
  let from = 0;
  for (const [at, word] of words.entries()) {
    const subject = coreOf(subjectOf(word));
    if (!subject || isCommon(subject) || ABOUT.has(subject) || own.has(subject)) {
      if (lead.length) break;
      continue;
    }
    if (!lead.length) {
      from = isSlight(words[at - 1]) ? at - 1 : at;
      lead.push(...words.slice(from, at));
    }
    lead.push(subject);
    if (subject !== word || lead.length === MOST_WORDS || SHORT.test(subject)) break;
  }
  return { from, lead };
}

/** 몇 번째 낱말에 이 프로젝트가 적혀 있는지. 없으면 -1 */
function foundAt(item: Item, parts: string[]): number {
  if (!speaksOf(item, parts)) return -1;
  let end = 1;
  while (end < item.words.length && !speaksOf({ words: item.words.slice(0, end) }, parts)) end += 1;
  return Math.max(0, end - parts.length);
}

/** 이 파일의 프로젝트. 여럿이 적혀 있으면 앞에 적힌 것, 자리가 같으면 더 또렷한 것 */
export function sectionOf<T extends Section>(item: Item, sections: readonly T[]): T | null {
  let best: { one: T; at: number; size: number } | null = null;
  for (const one of sections) {
    const [at, size] = [foundAt(item, one.parts), one.parts.join('').length];
    if (at >= 0 && (!best || at < best.at || (at === best.at && size > best.size))) best = { one, at, size };
  }
  return best?.one ?? null;
}

/**
 * 이름의 앞부분에서 프로젝트가 될 만한 말
 * `whole`은 낱말이 통째로 적혔는지, `sure`는 거기서 끊어 읽는 것이 분명한지
 */
interface Called {
  shape: string;
  whole: boolean;
  sure: boolean;
}

function namesIn(lead: string[], text: string): Map<string, Called> {
  // ‘Moon-River’의 ‘Moon’은 이름의 반쪽일 수 있음
  const runs = text.toLowerCase().split(/[^a-z\d-]+/);
  const isHalf = (word: string) => /[a-z]$/.test(word) && runs.some((run) => run.startsWith(`${word}-`) && /[a-z]/.test(run[word.length + 1] ?? ''));
  const found = new Map<string, Called>(lead.map((word, at) =>
    [lead.slice(0, at + 1).join(''), { shape: lead.slice(0, at + 1).join(' '), whole: true, sure: !isHalf(word) }]));
  // ‘교육계획’과 ‘교육일정’에서 ‘교육’을 찾음
  const first = lead[0]!;
  const most = /^[가-힣]{4,}$/.test(first) ? first.length : 0;
  for (let size = 2; size < most; size += 1) {
    const shape = first.slice(0, size);
    if (!found.has(shape)) found.set(shape, { shape, whole: false, sure: false });
  }
  return found;
}

/** 폴더로 만들 프로젝트의 이름. ‘AI사업’이라고 적은 것이 반은 되면 그대로 부름 */
function called(shape: string, names: string[]): string {
  const name = spelledIn(shape, names);
  const re = new RegExp(`${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replaceAll(' ', '[\\s_-]*')}[\\s_-]*(${MARK})(?![가-힣])`, 'i');
  const marks = names.flatMap((text) => re.exec(text)?.[1] ?? []);
  return marks.length * 2 >= names.length ? `${name}${marks[0]}` : name;
}

interface Paper {
  items: Item[];
  found: Map<string, Called>;
  /** 이름을 여는 말이 문서의 종류면 그 말 */
  kind: string;
}

/** 프로젝트가 될 만한 말 하나가 적힌 문서들과, 그 가운데 몇이 그렇게 적었는지 */
interface Told {
  papers: Set<Paper>;
  whole: number;
  sure: number;
  kinds: Map<string, number>;
}

/**
 * 폴더가 없는 프로젝트를 문서가 많은 것부터 하나씩. 고른 것의 문서는 빼고 다음 것을 찾음
 * - `known`: 이미 폴더가 있는 프로젝트
 * - `others`: 이름만 보고는 알 수 없는 파일의 수
 * - `own`: 정리하는 폴더의 이름에 든 말
 */
function* foundIn(items: readonly Item[], known: readonly Section[], others: number, own: ReadonlySet<string>, least: number): Generator<{ key: string; shape: string; papers: Paper[] }> {
  const all = new Set(items.map(({ paper }) => paper)).size + others;
  const near = speakersOf(known);
  // 같은 문서의 여러 판은 하나로 셈
  const papers = new Map<string, Paper>();
  for (const item of items) {
    const { from, lead } = leadOf(item, own);
    if (!lead.length || near(item).some(({ parts }) => isWithin(foundAt(item, parts), from))) continue;
    const paper = papers.get(item.paper);
    if (paper) paper.items.push(item);
    else papers.set(item.paper, { items: [item], found: namesIn(lead, item.name.text), kind: item.use && item.words[from] === item.use.full ? item.use.full : '' });
  }
  // 고를 때마다 모두 다시 세면 거래처가 천 곳인 폴더에서 몇 초씩 걸려, 뺀 문서의 말만 줄임
  const told = new Map<string, Told>();
  const count = (paper: Paper, by: 1 | -1) => {
    for (const [key, { whole, sure }] of paper.found) {
      const one = told.get(key);
      if (!one) continue;
      if (by > 0) one.papers.add(paper);
      else one.papers.delete(paper);
      one.whole += whole ? by : 0;
      one.sure += sure ? by : 0;
      one.kinds.set(paper.kind, (one.kinds.get(paper.kind) ?? 0) + by);
      if (!one.kinds.get(paper.kind)) one.kinds.delete(paper.kind);
    }
  };
  for (const paper of papers.values()) {
    for (const key of paper.found.keys()) if (!told.has(key)) told.set(key, { papers: new Set(), whole: 0, sure: 0, kinds: new Map() });
    count(paper, 1);
  }
  for (;;) {
    let [best, score] = ['', 0];
    for (const [key, { papers: { size }, whole, sure, kinds }] of told) {
      if (size < LEAST && sure < least) {
        // 세는 것은 줄기만 하므로, 한 번 모자라면 다시 볼 것이 없음
        told.delete(key);
        continue;
      }
      // 모두 같은 말로 시작하면 나눌 것이 없음. 두 글자로 자른 앞부분은 우연히 같을 때가 많음
      if (size >= all || key.length < (whole ? 2 : 3)) continue;
      // 모두 ‘검수확인서’로 시작하면 ‘검수’라는 프로젝트가 아니라 검수확인서끼리
      if (kinds.size === 1 && !kinds.has('')) continue;
      const value = size * (whole ? 1.1 : 1);
      if (value > score || (value === score && key.length > best.length)) [best, score] = [key, value];
    }
    if (!score) return;
    const members = [...told.get(best)!.papers];
    const shapes = members.map(({ found }) => found.get(best)!.shape);
    for (const paper of members) count(paper, -1);
    yield { key: best, shape: shapes.find((one) => one.includes(' ')) ?? shapes[0]!, papers: members };
  }
}
const isWithin = (at: number, last: number) => at >= 0 && at <= last;

/** 새로 폴더를 만들 프로젝트들. 많아도 `most`개까지 */
export function sectionsIn(items: readonly Item[], known: readonly Section[], others: number, own: ReadonlySet<string>, most: number, least = LEAST): { key: string; name: string }[] {
  const sections: { key: string; name: string }[] = [];
  for (const { key, shape, papers } of foundIn(items, known, others, own, least)) {
    sections.push({ key, name: called(shape, papers.flatMap((paper) => paper.items.map(({ name }) => name.text))) });
    if (sections.length >= most) break;
  }
  return sections;
}

/**
 * 이 이름의 폴더에 든 파일의 앞에 붙일 프로젝트 이름. ‘01_AI사업’은 ‘AI’
 * 종류나 날짜로 나눈 폴더면 null
 */
export function sectionIn(folder: string): string | null {
  const { use } = readSpot('', folder);
  const words = (use ? null : albumIn(folder))?.split(' ').map(coreOf).filter(Boolean) ?? [];
  // ‘카페 하루 계약서’에 든 것도 카페 하루의 것
  while (words.length > 1 && (!subjectOf(words.at(-1)!.toLowerCase()) || isCommon(words.at(-1)!.toLowerCase()))) words.pop();
  const name = words.join(' ');
  if (words.length === 1 && isPaperWord(name.toLowerCase())) return null;
  return words.length > 0 && words.length <= MOST_WORDS && name.length > 1 && name.length <= LONGEST ? name : null;
}

/**
 * 정리하는 폴더가 곧 프로젝트 하나의 폴더면 그 이름. ‘AI사업’이거나 반이 넘게 그 이름을 적었을 때
 * 안에 같은 이름의 폴더가 또 있으면 거기에 든 것은 세지 않음
 */
export function sectionHere(folder: string, items: readonly Item[], pathOf: (item: Item) => string): string | null {
  const section = sectionIn(folder);
  if (!section) return null;
  if (readSpot('', folder).words.some((word) => coreOf(word) !== word)) return section;
  const parts = section.toLowerCase().split(' ');
  const told = items.filter((item) => !item.left && !item.lead && !item.name.made && !item.name.blank && !keyOf(pathOf(item)).includes(keyOf(section)));
  return told.length >= LEAST && told.filter((item) => speaksOf(item, parts)).length * 2 > told.length ? section : null;
}

/**
 * 이름을 프로젝트 이름으로 시작하게 함. 뒤에 있으면 앞으로 옮기고, 없으면 붙임
 * 기계나 만든 곳에서 지은 이름은 그대로 둠
 */
export function led(item: Item, section: string, gap: Gap): Item {
  const { text, words, spans, made, blank } = item.name;
  if (item.left || item.part || made || blank || isGiven(item)) return item;
  const key = keyOf(section);
  /** 이 낱말부터 프로젝트 이름이면 그 이름의 마지막 낱말 */
  const runFrom = (from: number): number => {
    for (let at = from, joined = ''; at < words.length && joined.length < key.length; at += 1) {
      // ‘강사 계약 교육사업’의 ‘교육사업’은 ‘교육’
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
    // ‘교육-만족도 조사’의 붙임표도 고른 것으로 맞춤. ‘Moon-River’처럼 영문끼리 이은 것은 둠
    if (!open || !close) {
      const after = text.slice(to);
      const joined = /[a-z]$/i.test(section) && /^-[a-z]/i.test(after) ? after : after.replace(/^[\s_]*[-–:][\s_]*(?=[\p{L}\p{N}])/u, gap);
      return write(`${text.slice(0, from)}${section}${joined}`);
    }
    const rest = text.slice(to + close);
    return write(`${text.slice(0, from - open)}${section}${rest && gap}${rest}`);
  }
  // ‘교육생 명단’은 ‘교육’으로 시작함
  if (/[가-힣]$/.test(section) && keyOf(words.join('')).startsWith(key)) return item;
  const start = spans[0] ? spans[0].from - (/[([{（【「『]\s*$/.exec(text.slice(0, spans[0].from))?.[0].length ?? 0) : 0;
  const from = words.findIndex((_, at) => runFrom(at) >= 0);
  if (from < 0) return write(`${text.slice(0, start)}${section}${text ? gap : ''}${text.slice(start)}`);
  let last = runFrom(from);
  // ‘2차 AI사업 계획’의 ‘AI사업’은 함께 옮김
  if (words[last + 1] && !coreOf(words[last + 1]!) && spans[last + 1]!.from === spans[last]!.to) last += 1;
  const [at, to] = [spans[from]!.from, spans[last]!.to];
  const own = text.slice(at, to);
  const head = `${keyOf(own) === key ? section : own}${gap}`;
  return write(without(`${text.slice(0, start)}${head}${text.slice(start)}`, [{ from: at + head.length, to: to + head.length }], null));
}

/** 이름을 여는 프로젝트 이름의 뒤를 `gap`으로 이음. ‘AI_서비스 기획안’처럼 낱말 사이와 다르게 쓰기도 함 */
export function joinedBy(title: string, section: string, gap: Gap): string {
  // 이 식은 프로젝트마다 새로 만듦. `\p{L}`이 든 식은 만드는 데 오래 걸려서 따로 둠
  const found = new RegExp(`^(${section.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replaceAll(' ', '[\\s_-]*')}(?:${MARK})?)[\\s_-]+`, 'i').exec(title);
  const rest = title.slice(found?.[0].length);
  return found && /^[\p{L}\p{N}]/u.test(rest) ? found[1]! + gap + rest : title;
}

/** 이름이 ‘AI사업’, ‘교육 프로젝트’처럼 프로젝트를 가리키는 폴더인지 */
const isSectionFolder = ({ name, words }: Pick<Spot, 'name' | 'words'>) => words.some((word) => coreOf(word) !== word) && sectionIn(name) !== null;

/**
 * 프로젝트마다 나눠 온 곳인지
 * 그런 폴더가 둘 이상이거나, 둘이 넘는 프로젝트의 이름으로 시작하는 문서가 반을 넘을 때
 */
export function isSectioned(items: readonly Item[], spots: readonly Spot[], own: ReadonlySet<string>): boolean {
  if (spots.filter(isSectionFolder).length > 1) return true;
  const half = new Set(items.map(({ paper }) => paper)).size / 2;
  let [sections, told] = [0, 0];
  for (const { papers } of foundIn(items, [], 0, own, LEAST)) {
    [sections, told] = [sections + 1, told + papers.length];
    if (sections > 1 && told > half) return true;
  }
  return false;
}
