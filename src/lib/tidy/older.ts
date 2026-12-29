/** 같은 문서를 고쳐 가며 저장한 것 가운데 가장 새 판과, 그보다 앞선 판을 가려낸다. */

import type { Day } from './dates';
import { gather, isGiven, type Item } from './items';
import { keyOf } from './topics';

/** 이미 있으면 새로 만들지 않고 쓰는 폴더 */
const FOLDERS = new Set(['이전판', '이전버전', '옛날판', '옛판', '구버전', '지난판', 'old', 'oldversions']);
export const isOlderFolder = (name: string, folder: string) => keyOf(name) === keyOf(folder) || FOLDERS.has(keyOf(name));

export interface Editions {
  newest: Item[];
  older: Item[];
}

const modified = (items: Item[]) => Math.min(...items.map(({ file }) => file.modified));
const rank = ([head]: Item[]) => Math.max(head!.name.version ? 1 : 0, ...head!.name.marks.map((mark) => mark.rank), head!.name.marks.length ? 0 : 1);

/**
 * 이름이 같은 문서끼리. 날짜가 다르면 다른 문서다. 확장자만 다른 것은 `units`에서 이미 하나로 묶여 있다.
 * `stamped`는 날짜가 없는 이름에 붙일 날짜다. 그 날짜가 적힌 것이 곁에 있으면 함께 센다.
 */
export function papersOf(units: Item[][], stamped: ((item: Item) => Day) | null): Map<string, Item[][]> {
  const papers = new Map<string, Item[][]>();
  const known = units.filter(([head]) => !head!.name.made && !head!.name.blank && head!.name.words.length > 0 && !isGiven(head!));
  const keyFor = ({ words }: Item, day: Day | null) => `${keyOf(words.join(''))}|${day ? `${day.year}-${day.month}-${day.day ?? ''}` : ''}`;
  for (const unit of known) if (unit[0]!.name.day) gather(papers, keyFor(unit[0]!, unit[0]!.name.day), unit);
  const dated = new Set(papers.keys());
  for (const unit of known) {
    const head = unit[0]!;
    if (head.name.day) continue;
    const key = stamped && keyFor(head, stamped(head));
    gather(papers, key && dated.has(key) ? key : keyFor(head, null), unit);
  }
  return papers;
}

/**
 * `items`는 한 폴더에 모일 것들이다. 판을 뜻하는 말이 하나라도 있어야 같은 문서의 여러 판으로 본다.
 * 모두 번호를 붙여 왔으면 번호가 큰 것이, 아니면 나중에 고친 것이 새 판이다.
 */
export function editionsOf(items: Item[], stamped: ((item: Item) => Day) | null = null): Editions[] {
  const units = new Map<string, Item[]>();
  // 확장자만 다른 것은 한 판이다.
  for (const item of items) if (!item.left && !item.lead) gather(units, item.unit, item);
  return [...papersOf([...units.values()], stamped).values()].flatMap((all) => {
    const names = all.map(([head]) => head!.name);
    if (all.length < 2 || !names.some(({ version, marks }) => version || marks.length) || names.some(({ version }) => version?.fine)) return [];
    const isNumbered = names.every(({ version, marks }) => version && !marks.length);
    const order = [...all].sort((a, b) => (isNumbered ? a[0]!.name.version!.number - b[0]!.name.version!.number : 0) || modified(a) - modified(b) || rank(a) - rank(b));
    return [{ newest: order.at(-1)!, older: order.slice(0, -1).flat() }];
  });
}
