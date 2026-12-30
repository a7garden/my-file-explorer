/** 폴더에서 찾은 것을 정리하기 좋게 미리 읽어 둔다. 한 번 읽은 것은 규칙을 바꿀 때마다 다시 쓴다. */

import type { TidyDetail, TidyFile, TidyLook } from '../../bindings/core';
import { kindOf } from '../kinds';
import { extOf, splitName } from '../paths';
import { dayOf, findDay, spanIn, writeDay, type Day, type Found } from './dates';
import type { Form } from './forms';
import { mend, readName, splitExt, withoutCopy, type Name } from './names';
import {
  extsOfFormat, formatCalled, groupOf, groupOfFolder, headIn, isCommon, isUnnamed, isVague, keyOf, speaksOf, spellOf, useOf, usesOfFolder, type Group, type Named, type Spell,
} from './topics';

/** 파일을 그대로 두는 까닭 */
export type Left = 'shortcut' | 'code' | 'partial' | 'hidden' | 'odd';

export interface Item extends Named {
  /** `look.files`에서의 번호 */
  at: number;
  file: TidyFile;
  name: Name & { epoch: number | null };
  group: Group | null;
  left: Left | null;
  /** 확장자만 다른 것끼리 같다. 이름을 함께 바꾼다. */
  unit: string;
  /** 자막처럼 따라다니는 파일이면 앞장서는 것 */
  lead: Item | null;
  /** 뜻 없는 이름이라 문서의 첫 줄에서 이름을 가져왔는지 */
  titled: boolean;
  /** `자료.zip.001`처럼 나눈 압축 파일의 조각인지. 이름이 하나라도 달라지거나 흩어지면 풀 수 없다. */
  part: boolean;
  /** 고른 짜임대로 낱말을 다시 놓았으면 그 짜임 */
  forms: readonly Form[];
}

/** 열쇠가 같은 것끼리 모은다. */
export function gather<K, V>(groups: Map<K, V[]>, key: K, value: V) {
  const list = groups.get(key);
  if (list) list.push(value);
  else groups.set(key, [value]);
}

/** 받는 중이거나 열어 둔 동안에만 있는 것 */
const PARTIAL = new Set('crdownload part partial download opdownload aria2 !ut tmp'.split(' '));
/** 프로그램이 이름으로 찾는 것. 바꾸면 그 프로그램이 돌지 않는다. */
const PROGRAMS = new Set('dll sys drv ocx cpl cfg conf inf cat dat db sqlite sqlite3 bin so dylib jar class o obj lib pdb wasm map lock pak asar reg vbs wsf htaccess env plist pst ost vhd vhdx vmdk vdi vmx vbox nvram'.split(' '));

const PAGE = /^html?$/;
/** 웹 페이지 옆에 이런 것이 있거나 페이지가 여럿이면 서로 이어진 사이트다. */
const SITE = new Set('css js mjs ts php asp aspx jsp vue scss'.split(' '));
const MOST_PAGES = 3;

/** 폴더의 번호마다, 거기 든 웹 페이지를 문서처럼 다뤄도 되는지. 사이트의 한 쪽이면 이름이나 자리가 바뀌었을 때 깨진다. */
function pagesIn({ files, folders }: TidyLook): (file: TidyFile) => boolean {
  const pages = new Map<number, number>();
  for (const { folder, name } of files) if (PAGE.test(extOf(name))) pages.set(folder, (pages.get(folder) ?? 0) + 1);
  if (!pages.size) return () => false;
  const sites = new Set(files.filter(({ name }) => SITE.has(extOf(name))).map(({ folder }) => folder));
  const dirs = new Set(folders.map(({ path }) => path.toLowerCase()));
  return ({ folder, name }) => {
    const [stem, path] = [splitName(name, false)[0].toLowerCase(), folders[folder]!.path.toLowerCase()];
    // 브라우저로 저장한 페이지는 그림을 ‘이름_files’에 둔다.
    const parts = ['_files', '.files', '_파일'].some((end) => dirs.has(`${path}${path && '/'}${stem}${end}`));
    return PAGE.test(extOf(name)) && !sites.has(folder) && pages.get(folder)! <= MOST_PAGES && !parts && !/^(?:index|default|home|main)$/.test(stem);
  };
}

/** `withParts`는 프로그램의 부품이 바로 옆에 놓여 있다는 뜻이다. 그러면 exe는 설치 파일이 아니라 거기서 도는 프로그램이다. */
function leftOf({ name, hidden }: TidyFile, withParts: boolean, isPage: boolean): Left | null {
  const [ext, { label }] = [extOf(name), kindOf({ name, isDir: false })];
  if (hidden || name.startsWith('.')) return 'hidden';
  if (PARTIAL.has(ext) || name.startsWith('~$')) return 'partial';
  if (label === '바로 가기' || ext === 'webloc') return 'shortcut';
  if (isPage) return null;
  return label === '코드' || label === '명령 파일' || PROGRAMS.has(ext) || !ext || (withParts && ext === 'exe') ? 'code' : null;
}

/** 만든 곳에서 지은 이름은 어느 판인지 알려 주므로, 깨진 글자와 복사본 표시만 고친다. */
export const isGiven = ({ group, name }: Pick<Item, 'group' | 'name'>) =>
  (group === 'setup' || group === 'font' || group === 'archive' || group === 'music') && !/[가-힣]/.test(name.text);

/** 같은 이름의 앞장서는 파일을 따라다니는 것 */
const FOLLOWS: [string, string][] = [
  ['srt smi ass ssa sub vtt', 'mp4 mkv avi mov wmv webm m4v ts'], ['lrc', 'mp3 flac m4a wav'], ['xmp aae cr2 cr3 nef arw dng raf orf rw2', 'jpg jpeg heic heif cr2 cr3 nef arw dng raf orf rw2'],
  // 아이폰의 라이브 포토
  ['mov', 'heic heif jpg jpeg'],
];

function leadOf(item: Item, unit: Item[]): Item | null {
  const [, leads] = FOLLOWS.find(([follows]) => follows.split(' ').includes(extOf(item.file.name))) ?? [];
  return leads ? unit.find((one) => one !== item && leads.split(' ').includes(extOf(one.file.name)) && !(leads === FOLLOWS[2]![1] && !/^(jpe?g|hei[cf])$/.test(extOf(one.file.name)))) ?? null : null;
}

/** 날짜가 다르면 다른 문서다. 사진은 번호로만 나누는 일이 흔해서 번호까지 본다. */
function paperOf({ words, day, tail }: Name, at: number, group: Group | null): string {
  const number = tail && (group === 'image' || group === 'video') ? tail.number : '';
  return words.length ? `${keyOf(words.join(''))}|${day ? `${day.year}-${day.month}-${day.day ?? ''}` : ''}|${number}` : String(at);
}

const PIECE = /\.(?:part\d+\.rar|r\d\d|z\d\d|\d{3})$/i;
/** 조각마다 다른 번호를 뺀 이름 */
const wholeOf = (name: string) => name.replace(PIECE, '').replace(/\.(?:zip|rar)$/i, '');

/** 나눈 압축 파일의 조각은 첫 조각을 따라다니게 한다. */
function joinParts(items: Item[]) {
  const setOf = ({ file }: Item) => `${file.folder}/${wholeOf(file.name).toLowerCase()}`;
  const isPiece = ({ file, group }: Item) => PIECE.test(file.name) && (group === 'archive' || /\.(?:part\d+\.rar|r\d\d|z\d\d)$/i.test(file.name));
  const sets = new Map<string, Item[]>();
  for (const item of items) if (isPiece(item)) gather(sets, setOf(item), item);
  if (!sets.size) return;
  // `자료.z01`의 마지막 조각은 그냥 `자료.zip`이다.
  for (const item of items) if (!isPiece(item) && /\.(?:zip|rar)$/i.test(item.file.name)) sets.get(setOf(item))?.push(item);
  for (const [key, list] of sets) {
    const [first, ...rest] = list;
    for (const item of list) Object.assign(item, { part: true, unit: key });
    for (const item of rest) item.lead = first!;
  }
}

/** 파일의 번호마다, 떨어지면 쓸 수 없는 짝들. 자막과 영상, 나눈 압축 파일의 조각들이다. 짝이 없는 파일은 담지 않는다. */
export function matesIn(items: readonly Item[]): Map<number, Item[]> {
  const sets = new Map<number, Item[]>();
  for (const item of items) {
    let head = item;
    while (head.lead) head = items[head.lead.at]!;
    if (head !== item) gather(sets, head.at, item);
  }
  return new Map([...sets].flatMap(([at, rest]) => {
    const all = [items[at]!, ...rest];
    return all.map((one) => [one.at, all] as const);
  }));
}

/** 하나의 이름을 `name`으로 정할 때 짝마다 받을 이름 */
export function nameTogether(mates: readonly Item[], name: string): [Item, string][] {
  const stemOf = (one: string) => (mates[0]?.part ? wholeOf(one) : splitExt(one)[0]);
  return mates.map((item) => [item, stemOf(name) + item.file.name.slice(stemOf(item.file.name).length)]);
}

/** 이름을 읽지 못한 파일. 그대로 둔다. */
const oddOne = (file: TidyFile, at: number): Item => ({
  at, file, words: [], use: null, group: null, left: 'odd', unit: `${file.folder}/${file.name}`, lead: null, titled: false, part: false, forms: [], paper: String(at),
  name: { text: file.name, ext: '', mended: false, day: null, version: null, marks: [], tail: null, made: null, blank: false, words: [], spans: [], epoch: null },
});

const readItems = new WeakMap<TidyLook, Item[]>();

export function itemsOf(look: TidyLook): Item[] {
  let items = readItems.get(look);
  if (items) return items;
  const units = new Map<string, Item[]>();
  const programs = new Set(look.files.filter(({ name }) => extOf(name) === 'dll').map(({ folder }) => folder));
  const isPage = pagesIn(look);
  const read = (file: TidyFile, at: number): Item => {
    const name = readName(file.name, file.modified);
    const words = name.words.map((word) => word.toLowerCase());
    const captured = name.made?.by === 'capture' || name.made?.by === 'record';
    const kind = groupOf(file.name);
    // 뜻 없는 이름이 우연히 같은 것은 서로 다른 문서다.
    const unit = `${file.folder}/${splitExt(file.name)[0].toLowerCase()}${name.blank ? extOf(file.name) : ''}`;
    return {
      at, file, name, words, unit, use: name.made || name.blank ? null : useOf(words), left: leftOf(file, programs.has(file.folder), isPage(file)), lead: null, titled: false, part: false, forms: [],
      group: captured && (kind === 'image' || kind === 'video') ? 'capture' : kind, paper: paperOf(name, at, kind),
    };
  };
  items = look.files.map((file, at) => {
    let item: Item;
    try {
      item = read(file, at);
    } catch (error) {
      // 이름 하나를 읽지 못해도 나머지는 정리한다.
      console.error(file.name, error);
      item = oddOne(file, at);
    }
    gather(units, item.unit, item);
    return item;
  });
  for (const unit of units.values()) if (unit.length > 1) for (const item of unit) item.lead = leadOf(item, unit);
  joinParts(items);
  readItems.set(look, items);
  return items;
}

/** 첫 줄이 길면 이만큼만 쓴다. */
const TITLE = 40;

/** 문서의 첫 줄을 이름으로 쓸 만하게 다듬는다. */
export function titleFrom(line: string): string {
  const plain = mend(line).replace(/\s+/g, ' ').replace(/^[^\p{L}\p{N}([「『《<]+|[\s\-–—•·*#=_.,:;~|]+$/gu, '');
  if (plain.length <= TITLE) return plain;
  const cut = plain.slice(0, TITLE + 1);
  return (cut.includes(' ', 10) ? cut.slice(0, cut.lastIndexOf(' ')) : cut.slice(0, TITLE)).replace(/[\s\-–—,.:;([]+$/, '');
}

/** 이름만 보고는 무슨 문서인지 알 수 없는 것. ‘스캔0001’, ‘문서1’, ‘자료 최종’ */
export const isMute = ({ group, use, words, name }: Item) => group === 'document' && !use && (name.blank || name.made !== null || words.every(isCommon));

/** 이런 말이 든 줄의 날짜는 문서를 만든 날이다. */
const DATED = /작성|발행|발급|거래|계약|일자|날짜|date/i;

/** 문서에 적힌, 만든 날. 기간이나 납부 마감일일 수도 있어서 무슨 날짜인지 적혀 있을 때만 믿는다. */
function dayInside(lead: string, near: number): Day | null {
  for (const line of lead.split('\n').slice(0, 30)) {
    const found = DATED.test(line) ? findDay(line, near) : null;
    if (found && found !== 'many' && found.day && /(?:19|20)\d\d/.test(line.slice(found.from, found.to))) return found;
  }
  return null;
}

/** 이름에는 없고 안에 적힌 것을 이름에 적힌 것처럼 본다. 안에도 쓸 말이 없으면 그대로다. */
export function titled(item: Item, detail: TidyDetail | undefined, renames: boolean): Item {
  if (!detail || !(isMute(item) || item.name.blank)) return item;
  const head = item.group === 'document' ? headIn(detail.lead ?? '') : null;
  const { name: old, file } = item;
  const first = old.blank && detail.title ? titleFrom(detail.title) : '';
  const isLine = first.length > 1 && /[a-z가-힣]{2}/i.test(first);
  const known = useOf((head ?? '').toLowerCase().split(' '));
  // 폴더는 쓰임을 보고 정한다. 쓰임이 새 이름에 없으면 다음에 정리할 때 다른 폴더로 간다.
  const speaks = isLine && extOf(file.name) !== 'pdf' ? (!known || useOf(first.toLowerCase().split(/[\s_]+/)) ? first : `${first} ${head}`) : (head ?? (isLine ? first : ''));
  // 이름이 같아도 안에 적힌 것이 다르면 다른 문서다.
  const informed = item.use || !known ? item : { ...item, use: known, paper: `${old.blank ? item.at : item.paper}|${known.name}` };
  if (!renames || !(old.blank || (old.made && head)) || !speaks || speaks.length > TITLE * 2) return informed;
  // 원래 이름에 적힌 날짜는 남긴다. 스캔한 문서는 문서에 적힌 날을, 없으면 스캔한 날을 적는다.
  const inside = head && !old.day ? dayInside(detail.lead!, file.modified) : null;
  const when = old.day ? (old.made ? writeDay({ year: old.day.year, month: old.day.month, ...(old.day.day ? { day: old.day.day } : {}) }, 'dash') : old.text.slice(old.day.from, old.day.to))
    : inside || old.made ? writeDay(inside ?? dayOf(old.epoch ?? file.modified), 'dash') : '';
  const name = readName(`${when && !findDay(speaks, file.modified) ? `${when} ` : ''}${speaks}${old.ext}`, file.modified);
  if (name.blank || name.made) return informed;
  const words = name.words.map((word) => word.toLowerCase());
  return { ...item, name: { ...name, mended: false }, words, use: useOf(words), titled: true, paper: paperOf(name, item.at, item.group) };
}

/** 낱말의 자리만 바꾼 이름으로 다시 읽는다. 갈 폴더와 판의 번호도 바꾼 이름을 보고 정해야 두 번 정리할 일이 없다. */
export function reworded(item: Item, text: string, form?: Form): Item {
  const name = readName(`${text}${item.name.ext}`, item.file.modified);
  const words = name.words.map((word) => word.toLowerCase());
  const [before, after] = [paperOf(item.name, item.at, item.group), paperOf(name, item.at, item.group)];
  return {
    ...item, name: { ...name, mended: item.name.mended }, words, use: useOf(words) ?? item.use, forms: form ? [...item.forms, form] : item.forms,
    paper: item.paper.startsWith(before) ? after + item.paper.slice(before.length) : after,
  };
}

/** 날짜를 붙일 이름은, 붙인 다음의 이름으로 같은 문서인지 가린다. 그러지 않으면 다음에 정리할 때는 다른 문서로 보인다. */
export function datedAs(item: Item, day: Day): Item {
  if (item.left || item.name.day || item.name.made) return item;
  const [before, after] = [paperOf(item.name, item.at, item.group), paperOf({ ...item.name, day: { ...day, from: 0, to: 0 } }, item.at, item.group)];
  return { ...item, paper: item.paper.startsWith(before) ? after + item.paper.slice(before.length) : after };
}

/** 사람이 말로 지은 이름인지 */
export const isSpoken = (item: Item) => !item.left && !item.name.made && !isGiven(item) && item.words.length > 0;

/**
 * 띄어쓰기를 맞춘 이름으로 다시 읽는다. ‘우리집로고’를 ‘우리집 로고’로 고칠 것이면 갈 폴더도 고친 이름을 보고 정해야 한다.
 * 그러지 않으면 두 번째로 정리할 때 자리를 또 옮긴다.
 */
export function respelled(items: Item[], folders: Spot[]): { items: Item[]; spell: Spell } {
  const spell = spellOf(items.filter(isSpoken).map(({ words }) => words.join(' ')), folders.filter(({ vague }) => !vague).map(({ words }) => words.join(' ')));
  const changed = items.map((item) => {
    const text = item.words.join(' ');
    const now = isSpoken(item) ? spell(text) : text;
    if (now === text) return item;
    const words = now.split(' ');
    return { ...item, words, use: useOf(words) };
  });
  return { items: relead(changed), spell };
}

/** 하나씩 고쳐 읽은 다음에, 앞장서는 파일도 고쳐 읽은 것을 가리키게 한다. */
export const relead = (items: Item[]) => items.map((item) => (item.lead && items[item.lead.at] !== item.lead ? { ...item, lead: items[item.lead.at]! } : item));

/** 문서가 아닌데 사람들이 형식으로 부르는 것 */
const CALLED = new Map([['움짤', 'gif'], ['포토샵', 'psd'], ['일러스트', 'ai'], ['일러스트레이터', 'ai'], ['집파일', 'zip']]);

function extsOf(key: string): string[] | null {
  const plain = key.replace(/파일$/, '');
  const format = formatCalled(key) ?? formatCalled(plain);
  const ext = CALLED.get(key) ?? CALLED.get(plain);
  return format ? extsOfFormat(format) : ext ? [ext] : null;
}
const groupCalled = (what: string) => groupOfFolder(what) ?? groupOfFolder(what.replace(/\s*파일$/, ''));

// ── 오래된 것과 큰 것 ─────────────────────────────────────────

const COUNTS: Record<string, number> = { 한: 1, 두: 2, 세: 3, 네: 4 };
const THING = '(?: ?(?:것|거|파일)(?:들)?)?(?: (.+))?$';
const OLD = new RegExp(`^(\\d+|한|두|세|네) ?(년|달|개월|주일|주|일)(?:이|간)? ?(?:넘은|넘게 지난|지난|이상 ?(?:된|지난))${THING}`);
const BIG = new RegExp(`^(\\d+(?:\\.\\d+)?) ?(kb|mb|gb|킬로|메가|기가)(?:바이트)?(?:가|이|를|보다|이상)? ?(넘는|넘은|큰|이상인|인|작은|안 되는|이하인|미만인)${THING}`, 'i');
const UNITS: Record<string, number> = { kb: 1 << 10, 킬로: 1 << 10, mb: 1 << 20, 메가: 1 << 20, gb: 1 << 30, 기가: 1 << 30 };

/** ‘1년 넘은 것’, ‘100MB 넘는 동영상’처럼 고친 때나 크기로 부른 것이면 그것만 고르는 법. 오늘부터 거꾸로 센다. */
function measured(what: string): { by: 'age' | 'size'; test: (item: Item) => boolean } | null {
  const [old, count, unit, some] = OLD.exec(what.trim()) ?? [];
  if (old) {
    const [n, at] = [COUNTS[count!] ?? Number(count), new Date()];
    if (unit === '년') at.setFullYear(at.getFullYear() - n);
    else if (unit === '달' || unit === '개월') at.setMonth(at.getMonth() - n);
    else at.setDate(at.getDate() - n * (unit === '일' ? 1 : 7));
    const [before, matches] = [at.getTime(), some ? matcherOf(some) : () => true];
    return { by: 'age', test: (item) => item.file.modified < before && matches(item) };
  }
  const [big, size, scale, side, more] = BIG.exec(what.trim()) ?? [];
  if (!big) return null;
  const [edge, matches] = [Number(size) * UNITS[scale!.toLowerCase()]!, more ? matcherOf(more) : () => true];
  const isUnder = /작은|안|이하|미만/.test(side!);
  return { by: 'size', test: (item) => (isUnder ? item.file.size < edge : item.file.size >= edge) && matches(item) };
}

/** 고친 때나 크기로 부른 것이면 어느 쪽인지. 모을 폴더의 이름을 지을 때 쓴다. */
export const measureOf = (what: string) => measured(what)?.by ?? null;

/** 이름에 든 말이 아니라 파일의 종류나 쓰임을 부르는 말인지 */
export const isKnownKind = (what: string) =>
  measureOf(what) !== null || extsOf(keyOf(what)) !== null || groupCalled(what) !== null || /^[a-z\d]{2,5}$/i.test(what) || useOf([what])?.word === what;

/** ‘영수증’, ‘엑셀’, ‘사진’, ‘pdf’, ‘2025년 10월’처럼 부른 말에 맞는 파일인지. 부탁을 들을 때 쓴다. */
export function matcherOf(what: string): (item: Item) => boolean {
  const measure = measured(what);
  if (measure) return measure.test;
  const key = keyOf(what);
  const parts = mend(what).toLowerCase().trim().split(/\s+/);
  const exts = extsOf(key) ?? [key.replace(/파일$/, '')];
  const group = groupCalled(what);
  const use = useOf(parts);
  // ‘2025년 영수증’은 그해의 영수증이다.
  const [, year, month, rest] = /^(?:(20\d\d)년)?\s*(?:(\d{1,2})월)?(?:에|의)?(?:\s+(.+))?$/.exec(what.trim()) ?? [];
  if (year || month) {
    const matches = rest ? matcherOf(rest) : () => true;
    return (item) => {
      const day = item.name.day ?? dayOf(item.name.epoch ?? item.file.modified);
      return (!year || day.year === +year) && (!month || day.month === +month) && matches(item);
    };
  }
  return (item) => exts.includes(extOf(item.file.name)) || (group !== null && (item.group === group || (group === 'image' && item.group === 'capture')))
    || speaksOf(item, parts) || (item.name.made !== null && speaksOf({ words: item.name.made.label.toLowerCase().split(' ') }, parts))
    // 영어로 적은 receipt도 영수증이다.
    || (use !== null && use.word === key && item.use?.kind === use.kind && !item.use.word);
}

/** 있던 폴더 */
export interface Spot {
  /** 정리할 폴더에서 이어지는 경로. `/`로 나눈다. */
  path: string;
  name: string;
  /** 앞에 붙인 번호를 뺀 이름 */
  label: string;
  number: { value: number; width: number; gap: string } | null;
  words: string[];
  key: string;
  group: Group | null;
  /** ‘엑셀’, ‘PDF’처럼 문서의 형식으로 나눈 폴더면 그 형식 */
  format: string | null;
  /** ‘현장 사진’처럼 끝의 말이 종류면 그 종류. 다른 것은 이름이 맞아도 넣지 않는다. */
  only: Group | null;
  /** 문서의 종류만 적은 이름이면 그 종류들. ‘계약서와 영수증’은 둘이다. */
  kinds: string[];
  /** 모두 한 쓰임이면 그것. ‘계약과 견적’은 하나다. */
  use: string | null;
  /** 이름이 통째로 날짜일 때만 있다. 연도만 있으면 달이 0이다. */
  day: (Day & { shape: Found['shape'] | 'year' }) | null;
  /** 이름이 하루나 이어진 며칠로 시작하면 그 첫날과 끝날의 번호 */
  span: { from: number; to: number } | null;
  /** ‘사진 (2)’처럼 복사본 표시가 붙었는지 */
  copied: boolean;
  /** 이 열쇠가 같은 폴더는 이름만 다르게 적은 같은 폴더다. 뜻 없는 이름이면 빈 글자다. */
  twin: string;
  vague: boolean;
  unnamed: boolean;
}

/** `01_기획`의 번호. `03_2026-09`처럼 날짜 앞에 붙이기도 한다. */
const NUMBER = /^(\d{1,3})(?:([._)\-\s]+)(?=\D)|([._)\s]+)(?=20\d\d(?!\d)|\d{6}(?:\d\d)?(?!\d)))/;

/** 이름이 `2026`, `2026년`, `2026-12`, `2026년 12월`인 폴더 */
function dayOfFolder(name: string): Spot['day'] {
  const year = /^(20\d\d|19\d\d)년?$/.exec(name)?.[1];
  if (year) return { year: +year, month: 0, shape: 'year' };
  const found = findDay(name, Date.now());
  return found && found !== 'many' && /^20\d\d/.test(name) && !name.slice(found.to).trim() && !found.day
    ? { year: found.year, month: found.month, shape: found.shape } : null;
}

/** ‘현장 사진’의 ‘사진’. 붙여 쓴 ‘현장사진’도 같다. */
const MEDIA: [RegExp, Group][] = [
  [/(?:사진|사진첩|이미지|그림|앨범)$|^(?:photos?|images?|pictures?|pics)$/, 'image'], [/(?:동영상|영상)$|^videos?$/, 'video'], [/(?:캡처|캡쳐|스크린샷)$|^screenshots?$/, 'capture'], [/(?:녹음|음악)$/, 'music'], [/(?:문서|서류)$/, 'document'],
];
const onlyOf = (words: string[]): Group | null => MEDIA.find(([re]) => re.test(words.at(-1) ?? ''))?.[1] ?? null;

export function readSpot(path: string, name: string): Spot {
  const text = mend(name).trim();
  const [all, digits, before, beforeDay] = NUMBER.exec(text) ?? [];
  const label = all ? text.slice(all.length) : text;
  // ‘사진 (2)’도 사진을 모아 둔 곳이다.
  const plain = withoutCopy(label);
  const { words } = readName(label, Date.now());
  const small = words.map((word) => word.toLowerCase());
  const [day, vague] = [dayOfFolder(plain), isVague(text)];
  // ‘1.2’와 ‘12’는 다르다. 글자 사이의 칸만 가리지 않는다.
  const same = day ? `${day.year}-${day.month}` : plain.toLowerCase().replace(/(?<=\p{L})[\s_-]+(?=\p{L})/gu, '');
  const group = groupOfFolder(plain);
  const uses = group ? [] : usesOfFolder(small);
  return {
    path, name, label, words: small, key: keyOf(plain), number: digits ? { value: +digits, width: digits.length, gap: (before ?? beforeDay)! } : null,
    group, format: group ? null : formatCalled(plain), only: group ? null : onlyOf(small), kinds: uses.map(({ kind }) => kind),
    use: uses.length && uses.every(({ name }) => name === uses[0]!.name) ? uses[0]!.name : null, day, span: day ? null : spanIn(plain), copied: plain !== label, twin: vague ? '' : `${digits ? +digits : ''}|${same}`,
    vague, unnamed: isUnnamed(text),
  };
}

const readSpots = new WeakMap<TidyLook, Spot[]>();

/** 폴더마다 읽어 둔 것. 번호는 `look.folders`와 같다. */
export function spotsOf(look: TidyLook): Spot[] {
  let spots = readSpots.get(look);
  if (!spots) readSpots.set(look, (spots = look.folders.map(({ path }) => readSpot(path, path.slice(path.lastIndexOf('/') + 1)))));
  return spots;
}

/** 곁에 이름이 같은 뜻인 폴더가 있어서 하나로 합칠지도 모르는 폴더와, 그 안의 폴더 */
export function doublesIn(look: TidyLook): Set<number> {
  const spots = spotsOf(look);
  const twins = new Map<string, number[]>();
  const placeOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')));
  spots.forEach(({ path, twin }, index) => index && twin && gather(twins, `${placeOf(path)}/${twin}`, index));
  const paths = new Set([...twins.values()].flatMap((list) => (list.length > 1 ? list.map((index) => spots[index]!.path) : [])));
  if (!paths.size) return new Set();
  // 바깥 폴더가 먼저 온다.
  spots.forEach(({ path }) => paths.has(placeOf(path)) && path && paths.add(path));
  return new Set(spots.flatMap(({ path }, index) => (path && paths.has(path) ? [index] : [])));
}
