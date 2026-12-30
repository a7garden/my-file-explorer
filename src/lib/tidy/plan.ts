/** 본 것과 바라는 것으로 정리할 계획을 짠다. 아무것도 바꾸지 않고, 같은 것을 넣으면 같은 계획이 나온다. */

import type { KeptFolder, TidyDetail, TidyLook, TidyPlan } from '../../bindings/core';
import { compareNames } from '../sort';
import type { Ask } from './ask';
import { dayNumber, dayOf as dayAt, writeDay, type Day } from './dates';
import { albumIn, formed, type Form } from './forms';
import { noted, problemIn } from './hand';
import { datedAs, gather, isGiven, isSpoken, matesIn, relead, reworded, itemsOf, matcherOf, readSpot, respelled, spotsOf, titled, type Item, type Spot } from './items';
import { FORBIDDEN, mend, PLAIN, readName, styleOf, type Style } from './names';
import { isOlderFolder, editionsOf } from './older';
import { conventionOf, describe, folderShape, homesIn, isByDate, isByWords, isShot, monthShape, NEARLY_ALL, place, type Fresh, type Split } from './place';
import { isRule, isStill, rename, shotAt, spelled, stampOf, swapped, type Rule, type Why } from './rename';
import { led, sectionHere, sectionIn } from './sections';
import { isMixed, keyOf, spellOf, useOfFormat, type Spell } from './topics';

/** 폴더를 둘러보고 안 것 */
export interface Facts {
  /** 정리하는 폴더의 이름 */
  name: string;
  look: TidyLook;
  /** 파일의 번호마다 안에서 읽은 것 */
  details: ReadonlyMap<number, TidyDetail>;
  /** 내용이 똑같은 파일끼리의 번호 */
  same: readonly number[][];
}

/** 흩어진 파일만 / 하위 폴더에 든 파일의 이름까지 / 하위 폴더에 든 것도 모두 꺼내서 */
export type Scope = 'here' | 'names' | 'all';

/** 파일을 손으로 옮겨 놓은 폴더. 규칙이 바뀌어 그 폴더가 없어져도 다시 만들 수 있게 이름까지 적어 둔다. */
export type Target = Pick<Fresh, 'key' | 'name' | 'parent'>;

/** 손으로 고친 것. 파일은 정리하는 폴더에서부터의 경로로, 폴더는 열쇠로 적는다. */
export interface Hand {
  names: Readonly<Record<string, string>>;
  places: Readonly<Record<string, Target>>;
  /** 빼 둔 파일과 폴더 */
  out: readonly string[];
  /** `into`는 합칠 폴더. 빈 글자면 새 폴더를 만들지 않고 든 것을 제자리에 둔다. */
  folders: Readonly<Record<string, FolderEdit>>;
}

interface FolderEdit {
  name?: string;
  into?: string;
}

export interface Wish {
  split: Split;
  scope: Scope;
  /** 고른 것만 있다. 나머지는 폴더에서 가장 많이 쓴 모양을 따른다. */
  style: Partial<Style>;
  off: readonly Rule[];
  stamp: boolean;
  /** 골라서 켜는 이름의 짜임 */
  forms: readonly Form[];
  /** 한 폴더에 많이 모이면 그 안에서 또 나눌지 */
  deep: boolean;
  asks: readonly Ask[];
  /** 고른 것만 정리할 때의 파일과 폴더. 나머지는 건드리지 않는다. */
  only: readonly string[] | null;
  /** 고른 폴더의 안까지 보느라 `scope`를 넓혀 둔 것인지. 고른 것을 거두면 넓히기 전으로 돌아간다. */
  widened: boolean;
  hand: Hand;
}

export const NO_HAND: Hand = { names: {}, places: {}, out: [], folders: {} };
export const FIRST_WISH: Wish = { split: 'auto', scope: 'here', style: {}, off: [], stamp: false, forms: [], deep: true, asks: [], only: null, widened: false, hand: NO_HAND };

/** 정리한 뒤의 폴더 하나 */
export interface Place {
  /** 맨 위는 빈 글자, 있던 폴더는 경로, 새 폴더는 `+`로 시작한다. */
  key: string;
  parent: string | null;
  name: string;
  /** 지금 이름. 새 폴더면 null */
  was: string | null;
  /** 새로 만들거나 이름을 바꾸는 까닭. 그대로인 폴더면 빈 글자 */
  reason: string;
  kept: KeptFolder | null;
  /** 정리한 뒤에 든 파일 */
  items: Item[];
  /** 비어서 없앤다 */
  gone: boolean;
}

export interface Change {
  item: Item;
  /** 정리하는 폴더에서부터의 지금 경로 */
  path: string;
  /** 갈 폴더의 열쇠 */
  to: string;
  moved: boolean;
  name: string;
  why: Why[];
  /** 휴지통으로 보내는 것이면, 똑같아서 남기는 파일 */
  same: Item | null;
}

export interface Plan {
  style: Style;
  scope: Scope;
  /** 파일의 번호 차례대로 */
  items: Item[];
  /** 빼 두었거나 그대로 두라고 부탁한 파일의 번호 */
  outside: ReadonlySet<number>;
  /** 고른 것만 정리할 때, 고르지 않은 파일의 번호 */
  unpicked: ReadonlySet<number>;
  /** 바깥 폴더가 먼저 온다. */
  places: Place[];
  /** 있던 폴더의 번호마다 정리한 뒤의 열쇠. 겹친 폴더의 안쪽은 바깥쪽과, 합치는 폴더는 남는 폴더와 같다. */
  homes: string[];
  /** 바뀌는 파일. 파일의 번호로 찾는다. */
  changes: Map<number, Change>;
  /** 규칙마다 바뀌는 수 */
  counts: Partial<Record<Rule, number>>;
  steps: TidyPlan;
  /** '이 폴더 관례'가 따라 해석한 정리법. 다른 정리법은 고른 것과 같다. */
  chosen: Split;
}

const lower = (name: string) => name.normalize('NFC').toLowerCase();
const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
const dirOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')));
const depthOf = (path: string) => path.split('/').length;
/** 그 자리나, 그것이 든 바깥 폴더 가운데 하나가 `list`에 있는지 */
function isWithin(list: ReadonlySet<string>, path: string): boolean {
  for (let at = path; at; at = dirOf(at)) if (list.has(at)) return true;
  return false;
}
/** 폴더 이름으로 쓸 수 있게. `CON`처럼 Windows가 쓰는 이름이면 밑줄을 붙인다. */
function clean(name: string): string {
  const plain = name.replace(FORBIDDEN, ' ').replace(/\s+/g, ' ').replace(/^\s+|[\s.]+$/g, '');
  return plain && problemIn(plain) ? plain.replace(/^[^\s.]+/, '$&_') : plain;
}
const wordsOf = (name: string) => readSpot('', name).words;

/** 파일을 넣을 수 있는, 있던 폴더들 */
interface Known {
  spots: Spot[];
  at: ReadonlyMap<string, Spot>;
  /** 이 종류의 문서를 넣을 폴더 */
  homeOf: ReturnType<typeof homesIn>;
}

/** 문서가 이보다 많으면 그 폴더가 곧 문서 폴더다. 그 안에 ‘문서’를 또 만들면 무엇이 들었는지 알 수 없는 폴더만 하나 늘어난다. 바탕 화면이나 다운로드는 `NEARLY_ALL`까지 본다. */
const MOSTLY = 0.5;

/** 폴더를 만들 때 Windows나 맥이 남겨 둔 것. 이것만 남은 폴더는 빈 폴더다. */
const LEFTOVERS = new Set(['desktop.ini', 'thumbs.db', '.ds_store']);

/**
 * 그대로 두는 폴더가 안에 든 폴더의 번호. 이름이나 자리를 바꾸면 안쪽의 경로까지 달라져서, 프로그램이 제 것을 찾지 못한다.
 * 웹 페이지는 딸린 것을 가까운 자리로 찾으므로 폴더째 옮겨도 된다.
 */
function holdersOf({ folders }: TidyLook): Set<number> {
  const at = new Map(folders.map(({ path }, index) => [path, index]));
  const holders = new Set<number>();
  for (let index = folders.length - 1; index > 0; index -= 1) {
    const { path, kept } = folders[index]!;
    if ((kept && kept !== 'web') || holders.has(index)) holders.add(at.get(dirOf(path))!);
  }
  return holders;
}

/** 겹친 폴더의 이름이 사실은 같은 이름인지. 어느 한쪽이 뜻 없는 이름이어도 하나로 줄인다. */
function alike(a: Spot, b: Spot): boolean {
  const [short, long] = [keyOf(a.name), keyOf(b.name)].sort((x, y) => x.length - y.length) as [string, string];
  return a.vague || b.vague || (short.length > 1 && long.startsWith(short));
}

/** 겹친 폴더를 줄일 때 안쪽 이름이 나은지. 바깥이 뜻 없는 이름이거나, 풀 때 겹쳐서 `(1)`이 붙은 이름이면 그렇다. */
const isBetter = (inner: string, outer: string) =>
  !readSpot('', inner).vague && (readSpot('', outer).vague || lower(outer.replace(/\s*\(\d+\)$/, '')) === lower(inner));

/** 다른 폴더에 합쳐서 없어지는 폴더의 열쇠. 세로줄은 이름에 쓸 수 없는 글자다. */
export const mergedKey = (path: string) => `|${path}`;

/** 있던 폴더의 이름. `reason`이 비었으면 그대로다. */
interface Title {
  name: string;
  was: string;
  by: Rule | 'hand' | null;
  reason: string;
}

/** 계획을 짜기 전에 이름만 보고 안 것 */
interface Read {
  style: Style;
  items: Item[];
  spell: Spell;
}

type Label = Pick<Title, 'name' | 'reason'>;

/** 앞서 짠 계획을 보고 안 것. 그 계획대로 했을 때의 모습을 보고 다시 짜야 두 번 정리할 일이 없다. 모두 번호로 적는다. */
interface Hint {
  /** 하나로 줄일 겹친 폴더의 안쪽 */
  nested: ReadonlySet<number>;
  /** 제 폴더를 떠나서 이번에도 떠나야 하는 파일 */
  loose: ReadonlySet<number>;
  /** 비어서 없어질 것이라, 다른 폴더가 이름을 가져가도 되는 폴더 */
  vacated: ReadonlySet<number>;
  /** 이름이 같은 뜻이라 합칠 폴더마다, 남길 폴더 */
  merged: ReadonlyMap<number, number>;
  /** 안쪽 폴더에 지어 준 이름. 새 이름에 맞는 파일도 거기에 넣는다. */
  labels: ReadonlyMap<number, Label>;
}

/** 계획 하나를 처음부터 끝까지 짠다. 차례대로 부르는 것은 `plan`이다. */
class Draft {
  readonly style: Style;
  readonly items: Item[];
  /** 있던 폴더의 번호마다 정리한 뒤의 열쇠. 겹친 폴더의 안쪽은 바깥쪽과, 합치는 폴더는 남는 폴더와 같다. */
  readonly keys: string[] = [];
  /** 열쇠마다 지금 경로. 겹친 폴더면 맨 안쪽이고, 새 폴더면 만들 경로다. */
  readonly paths = new Map<string, string>();
  readonly target = new Map<Item, string>();
  readonly emptied = new Set<number>();
  private readonly nested: Set<number>;
  private readonly merged: ReadonlyMap<number, number>;
  private readonly look: TidyLook;
  private readonly spots: Spot[];
  private readonly scope: Scope;
  private readonly off: Set<Rule>;
  private readonly out: Set<string>;
  private readonly only: Set<string> | null;
  private readonly outside: Set<Item>;
  /** 고른 것만 정리할 때, 고르지 않은 것 */
  private readonly unpicked: Set<Item>;
  /** 정리하는 폴더가 곧 프로젝트 하나의 폴더면 그 프로젝트의 이름 */
  private readonly section: string | null;
  private readonly parents: number[];
  private readonly children: number[][];
  /** 폴더의 번호마다, 맨 위에서부터 첫 폴더 */
  private readonly tops: number[];
  private readonly holders: Set<number>;
  private readonly titles = new Map<string, Title>();
  /** '이 폴더 관례'가 따라 쓴 정리법. 정리할 때마다 있던 폴더를 새로 세어 정한다. */
  private chosen: Split = 'auto';
  /** 폴더마다 안에서 쓰는 이름. 넣을 수 없는 폴더와 곧 바뀔 이름은 null */
  private readonly used = new Map<string, Map<string, string | null>>();
  /** 여기에 넣지 않으면 비어서 없어질 폴더의 열쇠. 없앤 다음에 이름을 바꾸므로 이 이름은 다른 폴더가 써도 된다. */
  private readonly hollow = new Set<string>();
  /** 다른 폴더에 합쳐서 없어질 폴더의 자리. 이름을 바꿀 때는 비어 있다. */
  private readonly ceded = new Set<string>();
  /** 이름을 쓰려고 했으나 이미 있어서 쓰지 못한 폴더의 열쇠 */
  private readonly wanted = new Set<string>();
  private readonly fresh = new Map<string, Fresh>();
  private made: Fresh[] = [];
  /** 합친 폴더가 가리키는 폴더 */
  private readonly alias = new Map<string, string>();
  /** 파일의 번호마다, 내용이 똑같은 무리의 번호 */
  private groups: Map<number, number> | null = null;
  private shared: Map<string, number[]> | null = null;
  private captures: number | null = null;
  private readonly twins = new Map<Item, Item>();
  private readonly gathered = new Map<string, Item[]>();
  private readonly finals = new Map<Item, Pick<Change, 'name' | 'why'>>();

  constructor(private readonly facts: Facts, private readonly wish: Wish, private readonly read: Read, private readonly hint: Hint) {
    const { look } = facts;
    this.look = look;
    this.merged = hint.merged;
    this.nested = new Set([...hint.nested].filter((index) => !this.merged.has(index)));
    this.spots = spotsOf(look);
    this.scope = wish.split === 'keep' && wish.scope === 'all' ? 'names' : wish.scope;
    this.off = new Set(wish.off);
    this.out = new Set(wish.hand.out);
    this.only = wish.only && new Set(wish.only);
    this.style = read.style;
    this.items = read.items;
    this.section = wish.split === 'section' || wish.forms.includes('lead') ? sectionHere(facts.name, read.items, ({ file }) => look.folders[file.folder]!.path) : null;
    // 자막이나 나눈 압축 파일의 조각은 짝과 떨어지면 쓸 수 없다. 하나를 고르면 모두 고른 것이고, 하나를 빼면 모두 뺀 것이다.
    const mates = matesIn(this.items);
    const any = (item: Item, test: (one: Item) => boolean) => (mates.get(item.at) ?? [item]).some(test);
    const leaves = this.asked('leave').map(({ what }) => matcherOf(what));
    const isLeft = (item: Item) => isWithin(this.out, this.pathOf(item)) || (!item.left && leaves.some((test) => test(item)));
    this.unpicked = new Set(this.items.filter((item) => !any(item, (one) => this.byHand(one) || this.picks(this.pathOf(one)))));
    // 두라고 부탁했거나 빼 둔 폴더에 든 것이라도 직접 고친 것은 고친 대로 한다.
    this.outside = new Set(this.items.filter((item) => this.unpicked.has(item) || this.out.has(this.pathOf(item)) || (!this.byHand(item) && any(item, isLeft))));

    const at = new Map(look.folders.map(({ path }, index) => [path, index]));
    this.parents = look.folders.map(({ path }, index) => (index ? at.get(dirOf(path))! : -1));
    this.children = look.folders.map(() => []);
    this.tops = [];
    this.parents.forEach((parent, index) => {
      if (index) this.children[parent]!.push(index);
      this.tops.push(parent > 0 ? this.tops[parent]! : index);
    });
    this.holders = holdersOf(look);
    const hollow = this.findHollow();
    look.folders.forEach((_, index) => {
      this.settle(index);
      if (!this.merged.has(index) && (hollow.has(index) || hint.vacated.has(index))) this.hollow.add(this.keys[index]!);
    });
  }

  on = (rule: Rule) => !this.off.has(rule);
  pathOf = ({ file }: Item) => join(this.look.folders[file.folder]!.path, file.name);
  /** 들어 있는 폴더가 정리한 뒤에 무엇이 되는지 */
  private homeOf = ({ file }: Item) => this.keys[file.folder]!;
  private detailOf = (item: Item) => this.facts.details.get(item.at);
  private dayOf = (item: Item): Day => item.name.day ?? shotAt(this.detailOf(item)) ?? dayAt(item.name.epoch ?? item.file.modified);
  private asked = <K extends Ask['kind']>(kind: K) => this.wish.asks.filter((ask): ask is Extract<Ask, { kind: K }> => ask.kind === kind);
  private nameByHand = (item: Item) => noted(this.wish.hand.names, this.pathOf(item));
  private placeByHand = (item: Item) => noted(this.wish.hand.places, this.pathOf(item));
  private byHand = (item: Item) => (this.placeByHand(item) ?? this.nameByHand(item)) !== undefined;
  /** 정리하기로 고른 것인지. 고른 폴더의 안에 든 것도 들어간다. */
  private picks = (path: string) => this.only === null || isWithin(this.only, path);
  /** 그대로 둘 폴더인지. 빼 둔 폴더의 안에 든 폴더도 그렇다. */
  private isOut = (path: string) => isWithin(this.out, path) || !this.picks(path);
  /** 다른 폴더에 합치는 폴더에 든 파일인지 */
  private swept = (item: Item) => !item.left && this.merged.has(item.file.folder);
  /** 이름을 맞출 파일인지 */
  private touched = (item: Item) =>
    !this.outside.has(item) && ((!item.left && (item.file.folder === 0 || this.scope !== 'here' || this.swept(item))) || this.byHand(item));

  private usable = (index: number) => this.look.folders[index]!.kept === null;
  private usedIn(key: string) {
    let names = this.used.get(key);
    if (!names) this.used.set(key, (names = new Map()));
    return names;
  }
  /** `key`의 이름을 `name`으로 바꿀 수 있는지. 곁에 그 이름이 있어도, 없어질 빈 폴더면 된다. */
  private isFree(key: string, name: string): boolean {
    const there = this.usedIn(dirOf(key)).get(lower(name));
    if (there === undefined || there === key || (there === null && this.ceded.has(join(dirOf(key), lower(name))))) return true;
    if (there !== null && !this.hollow.has(there)) this.wanted.add(there);
    return there !== null && this.hollow.has(there);
  }
  /** `key`의 이름을 지금 쓰고 있는 폴더 */
  private ownerOf = (key: string) => this.usedIn(dirOf(key)).get(lower(this.titles.get(key)!.name));
  /** 이름을 다른 폴더에 내준 빈 폴더가 아닌지 */
  private keepsName = (key: string) => !this.hollow.has(key) || this.ownerOf(key) === key;
  /** 넣을 것이 생겼으니 이제 이름을 내주지 않는다. */
  private fill(key: string) {
    for (let at = key; at; at = dirOf(at)) this.hollow.delete(at);
  }

  // ── 있던 폴더 ───────────────────────────────────────────────

  private findHollow(): Set<number> {
    const { places, folders } = this.wish.hand;
    const aims = [...Object.values(places).map(({ key }) => key), ...Object.values(folders).flatMap(({ into }) => into ?? [])];
    const hollow = new Set<number>();
    const left = this.look.folders.map(({ items }) => items);
    for (const { folder, name } of this.look.files) if (LEFTOVERS.has(lower(name))) left[folder]! -= 1;
    for (let index = left.length - 1; index > 0 && this.on('empty'); index -= 1) {
      const { path } = this.look.folders[index]!;
      if (left[index]! > 0 || !this.usable(index) || this.isOut(path) || aims.some((key) => `${key}/`.startsWith(`${path}/`))) continue;
      hollow.add(index);
      left[this.parents[index]!]! -= 1;
    }
    return hollow;
  }

  /** 폴더 하나의 열쇠와 이름을 정한다. 바깥 폴더와, 합쳐서 남길 폴더를 먼저 정한다. */
  private settle(index: number) {
    if (this.keys[index] !== undefined) return;
    if (index) this.settle(this.parents[index]!);
    const { path, kept } = this.look.folders[index]!;
    const { name } = this.spots[index]!;
    const into = this.merged.get(index);
    if (into !== undefined) {
      this.settle(into);
      this.keys[index] = this.keys[into]!;
      // 다 옮길 때까지는 폴더가 남아 있으므로 그 이름을 새 폴더에 쓸 수 없다. 이름은 그 뒤에 바꾸므로 있던 폴더는 써도 된다.
      const parent = this.keys[this.parents[index]!]!;
      const siblings = this.usedIn(parent);
      if (!siblings.has(lower(name))) {
        siblings.set(lower(name), null);
        this.ceded.add(join(parent, lower(name)));
      }
      return;
    }
    if (this.nested.has(index) && !this.clashes(this.parents[index]!, index)) {
      const key = this.keys[this.parents[index]!]!;
      const { was, name: outer } = this.titles.get(key)!;
      const better = this.prefersInner(this.parents[index]!, index);
      const inner = this.innerName(index);
      this.keys[index] = key;
      this.paths.set(key, path);
      this.titles.set(key, { name: better ? inner : outer, was: `${was} › ${name}`, by: 'nested', reason: '겹친 폴더를 하나로' });
      if (better) this.usedIn(dirOf(key)).set(lower(inner), key);
      return;
    }
    this.nested.delete(index);
    let key = index ? join(this.keys[this.parents[index]!]!, name) : '';
    // 겹친 폴더를 줄이면 안쪽에 있던 것이, 비어서 없어질 폴더와 이름이 같은 채로 그 곁에 온다. 별표는 이름에 쓸 수 없는 글자다.
    while (this.titles.has(key)) key += '*';
    this.keys[index] = key;
    this.paths.set(key, path);
    this.titles.set(key, { name: index ? name : this.facts.name, was: index ? name : this.facts.name, by: null, reason: '' });
    if (index && (kept || !this.wraps(this.parents[index]!))) this.usedIn(dirOf(key)).set(lower(name), kept ? null : key);
  }

  /** 겹친 폴더를 하나로 줄일 때 안쪽 이름을 쓸지 */
  private prefersInner = (outer: number, inner: number) => isBetter(this.innerName(inner), this.titles.get(this.keys[outer]!)!.name);
  /** 안쪽 폴더의 이름. 안쪽도 더 안쪽과 겹쳐 있으면 하나로 줄인 다음의 이름이다. */
  private innerName(index: number): string {
    const { name } = this.spots[index]!;
    const deeper = this.children[index]!.find((child) => this.nested.has(child));
    const inner = deeper === undefined ? name : this.innerName(deeper);
    return isBetter(inner, name) ? inner : name;
  }
  /** 안쪽 이름을 써야 하는데 곁에 같은 이름의 폴더가 있는지. 그러면 이름을 잃게 되므로 줄이지 않는다. */
  private clashes(outer: number, inner: number): boolean {
    const [key, name] = [this.keys[outer]!, this.innerName(inner)];
    // 새로 만들 폴더는 그 이름의 폴더가 있으면 거기에 합친다.
    return this.prefersInner(outer, inner) && !this.isFree(key, name) && !this.usedIn(dirOf(key)).get(lower(name))?.startsWith('+');
  }

  /** 있던 폴더의 이름을 바꾼다. 정리하는 동안에는 옛 이름의 폴더가 그대로 있으므로, 옛 이름은 다른 폴더가 쓸 수 없다. */
  private retitle(key: string, name: string, by: Title['by'], reason: string): boolean {
    const siblings = this.usedIn(dirOf(key));
    const current = this.titles.get(key)!;
    if (!name || name === current.name || !this.isFree(key, name)) return false;
    siblings.set(lower(current.name), lower(current.name) === lower(name) ? key : null);
    siblings.set(lower(name), key);
    this.titles.set(key, { ...current, name, by, reason });
    return true;
  }

  /** 이름을 고쳐도 되는 폴더인지 */
  private isNamed = (index: number) =>
    this.usable(index) && !this.holders.has(index) && !this.nested.has(index) && !this.merged.has(index) && !this.isOut(this.look.folders[index]!.path);

  private mendFolders() {
    if (!this.on('mend')) return;
    this.look.folders.forEach((_, index) => {
      if (index && this.isNamed(index)) this.retitle(this.keys[index]!, clean(mend(this.titles.get(this.keys[index]!)!.name)), 'mend', '깨진 글자를 바로잡음');
    });
  }

  /** `2026.09`와 `2026-10`처럼 달을 다르게 적은 폴더가 나란히 있으면 많이 쓴 모양으로 맞춘다. */
  private dateFolders() {
    if (!this.on('date')) return;
    for (const children of this.children) {
      const months = children.filter((index) => this.isNamed(index)).map((index) => ({ index, spot: this.spotAt(index) })).filter(({ spot }) => spot.day?.month && !spot.copied);
      const asked = this.wish.style.shape;
      // 숫자만 적으면 연도와 달인지 알아보기 어려워서 `2026-12`로 적는다.
      const shape = (asked && folderShape(asked)) ?? monthShape(months.map(({ spot }) => spot));
      if (!shape || (months.length < 2 && !asked)) continue;
      for (const { index, spot: { name, label, day } } of months) {
        const written = writeDay({ year: day!.year, month: day!.month }, shape);
        if (day!.shape !== shape && name.endsWith(label)) this.retitle(this.keys[index]!, name.slice(0, -label.length) + written, 'date', '날짜 모양을 맞춤');
      }
    }
  }

  /** 앱이 지은 폴더 이름. ‘회의’를 ‘미팅’으로 바꿔 달라고 했으면 폴더 이름도 그렇게 짓는다. */
  private called = (name: string) => clean(swapped(name, this.asked('swap')));

  /** 뜻 없는 이름의 폴더에, 정리한 뒤에 들어 있을 것을 보고 이름을 지어 준다. */
  private nameFolder(index: number, contents: () => Item[]) {
    const key = this.keys[index]!;
    if (!this.on('vague') || !this.isNamed(index)) return;
    if (!readSpot('', this.titles.get(key)!.name).unnamed) return;
    // 하위 폴더에 든 것도 꺼낼 때는 뜻 없는 이름의 폴더가 없어진다.
    if (this.scope === 'all' && this.spots[this.tops[index]!]!.vague) return;
    const label = this.hint.labels.get(index);
    if (label) return void this.retitle(key, label.name, 'vague', label.reason);
    const own = new Set([this.facts.name, ...key.split('/').slice(0, -1)].flatMap(wordsOf));
    const found = describe(this.distinct(contents()), { style: this.style, dayOf: this.dayOf, own });
    if (found) this.retitle(key, this.called(found.name), 'vague', found.reason);
  }

  /** 내용이 똑같은 무리의 번호. 짝이 없으면 undefined */
  private groupOf({ at }: Item): number | undefined {
    this.groups ??= new Map(this.facts.same.flatMap((list, index) => list.map((one) => [one, index] as const)));
    return this.groups.get(at);
  }

  /** 똑같은 파일은 하나만 남는다. 버릴 것까지 세어 이름을 지으면 정리한 뒤에 맞지 않는 이름이 된다. */
  private distinct(items: Item[]): Item[] {
    if (!this.on('same')) return items;
    const seen = new Set<number>();
    return items.filter((item) => {
      const index = this.groupOf(item);
      if (index === undefined) return true;
      return !seen.has(index) && seen.add(index);
    });
  }

  // ── 파일이 갈 폴더 ──────────────────────────────────────────

  private spotAt = (index: number) => readSpot(this.keys[index]!, this.titles.get(this.keys[index]!)!.name);

  placeFiles() {
    this.mendFolders();
    this.dateFolders();
    const inTop = new Map<number, Item[]>();
    for (const item of this.items) {
      const top = this.tops[item.file.folder]!;
      if (!item.left) gather(inTop, this.merged.get(top) ?? top, item);
    }
    const tops = this.children[0]!.filter((index) => !this.merged.has(index));
    for (const index of tops) this.nameFolder(index, () => inTop.get(index) ?? []);
    const size = (index: number) => inTop.get(index)?.length ?? 0;
    // 같은 뜻의 폴더가 여럿이면 복사본이 아닌 것, 많이 든 것을 먼저 쓴다.
    const known = tops.filter((index) => this.usable(index) && this.keepsName(this.keys[index]!))
      .sort((a, b) => Number(this.spots[a]!.copied) - Number(this.spots[b]!.copied) || size(b) - size(a)).map(this.spotAt);
    // 이름만 직접 고친 것은 추천한 폴더로 그대로 간다. 빼 둔 폴더에 든 것은 이름만 바꾼다.
    const movable = (item: Item) => !item.left && !this.outside.has(item) && !this.placeByHand(item) && !(this.out.size && isWithin(this.out, this.pathOf(item)));
    // 짝이 있는 것은 앞장서는 파일이 가는 대로 간다.
    const old: Known = { spots: known, at: new Map(known.map((spot) => [spot.path, spot])), homeOf: homesIn(known) };
    // 이 폴더의 관례를 따르겠다고 하면, 있던 폴더가 무엇으로 나눠 왔는지 본다.
    const split = this.wish.split === 'habit' ? conventionOf(known) : this.wish.split;
    this.chosen = split;
    const settled = (item: Item) => this.isSettled(item.lead ? this.items[item.lead.at]! : item, old, split);
    const loose = this.items.filter((item) => movable(item) && (item.file.folder === 0 || (this.scope === 'all' && !settled(item))));
    const loosened = new Set(loose);
    const stays = new Map<string, Item[]>();
    if (this.scope === 'all') for (const item of this.items) if (movable(item) && !loosened.has(item)) gather(stays, this.homeOf(item), item);
    // 프로젝트의 폴더에서 꺼내는 것은 이름에 없어도 그 프로젝트의 것이다.
    const read = (items: Item[]) => {
      if (this.scope !== 'all' || !this.wish.forms.includes('lead')) return items;
      const now = new Map(items.map((item) => [item.at, item.file.folder ? this.ledIn(this.homeOf(item), [item])[0]! : item]));
      return [...now.values()].map((item) => (item.lead && now.has(item.lead.at) ? Object.assign(item === this.items[item.at] ? { ...item } : item, { lead: now.get(item.lead.at)! }) : item));
    };
    const here = readSpot('', this.facts.name);
    const mixed = isMixed(this.facts.name);
    // 바탕 화면의 바로 가기처럼 옮기지 않는 것도 옆에 함께 있는 것이다.
    const stands = (item: Item) => (item.left ? mixed && item.left !== 'hidden' : this.only !== null && this.outside.has(item));
    const placed = place(read(loose), known, {
      split: this.wish.split, isPapers: this.papers() > (here.vague || mixed ? NEARLY_ALL : MOSTLY), isMixed: mixed, collects: this.asked('collect'), sections: this.asked('section').map(({ what }) => what), home: this.section === null ? null : here, style: this.style, dayOf: this.dayOf, own: new Set(wordsOf(this.facts.name)),
      inside: this.inside, around: this.items.filter((item) => item.file.folder === 0 && !item.lead && stands(item)).length,
      picked: this.wish.style.shape !== undefined, deep: this.wish.deep, within: null, followers: this.followers,
      settled: (path) => read(stays.get(path) ?? []),
    });
    for (const one of placed.fresh) this.fresh.set(one.key, one.key.startsWith('+ask') ? one : { ...one, name: this.called(one.name) });
    const placedAt = new Map([...placed.to].map(([{ at }, to]) => [at, to]));
    for (const item of this.items) this.target.set(item, placedAt.get(item.at) ?? this.homeOf(item));
    this.setOlderAside(movable);
    for (const to of placed.to.values()) this.fill(to);
  }

  /** 한 폴더에 모인 것 가운데, 똑같아서 버릴 것은 남길 것을 따라가고 따로 모을 이전 버전은 새것을 따라간다. */
  private followers = (items: Item[]): Map<Item, Item> => {
    const follow = new Map<Item, Item>();
    const same = new Map<number, Item[]>();
    for (const item of items) {
      const group = this.on('same') ? this.groupOf(item) : undefined;
      if (group !== undefined) gather(same, group, item);
    }
    for (const list of same.values()) {
      const [keep, ...rest] = this.bestFirst(list);
      for (const item of rest) follow.set(item, keep!);
    }
    if (this.asked('older').length) {
      for (const { newest, older } of this.editions(items.filter((item) => !follow.has(item)))) for (const item of older) follow.set(item, newest[0]!);
      for (const [item, leader] of follow) follow.set(item, follow.get(leader) ?? leader);
    }
    return follow;
  };
  /** 하위 폴더에 든 것까지 통틀어 문서가 차지하는 몫. 파일을 옮겨도 달라지지 않아야 두 번 정리해도 같은 답이 나온다. */
  private papers(): number {
    const isPaper = new Map<number | string, boolean>();
    for (const item of this.items) if (!item.left && !item.lead) isPaper.set(this.groupOf(item) ?? `${item.at}`, item.group === 'document' || (isPaper.get(this.groupOf(item) ?? '') ?? false));
    return [...isPaper.values()].filter(Boolean).length / isPaper.size;
  }
  private editions = (items: Item[]) => editionsOf(items, this.wish.stamp ? (item) => stampOf(item, this.detailOf(item)) : null);

  /** 정리한 뒤의 열쇠마다, 그 폴더가 될 지금 폴더의 번호들 */
  private sharing(): Map<string, number[]> {
    if (!this.shared) {
      this.shared = new Map();
      for (const [index, key] of this.keys.entries()) gather(this.shared, key, index);
    }
    return this.shared;
  }
  /** 겹친 폴더의 바깥쪽인지. 안쪽만 남기고 다 비워야 하므로, 곁에 있던 폴더를 다시 쓰면 안 된다. */
  private wraps = (index: number) => this.children[index]!.some((child) => this.nested.has(child));

  /** 정리한 뒤에 그 폴더의 바로 안에 있을 폴더들 */
  private inside = (key: string): Spot[] =>
    (this.sharing().get(key) ?? []).flatMap((index) => (this.wraps(index) ? [] : this.children[index]!))
      .filter((child) => this.usable(child) && !this.merged.has(child) && this.keys[child] !== key)
      .map((child) => (this.hint.labels.has(child) ? readSpot(this.keys[child]!, this.hint.labels.get(child)!.name) : this.spotAt(child)));

  /** 같은 문서의 이전 버전은 가장 새것이 있는 폴더 안에 따로 모아 달라는 부탁 */
  private setOlderAside(movable: (item: Item) => boolean) {
    const ask = this.asked('older').at(-1);
    if (!ask) return;
    const homes = new Map<string, Item[]>();
    for (const item of this.items) if (movable(item) && (item.file.folder === 0 || this.scope === 'all')) gather(homes, this.target.get(item)!, item);
    for (const [home, items] of homes) {
      const name = this.fresh.get(home)?.name ?? (home && this.titles.get(home)?.name);
      if (name && isOlderFolder(name, ask.folder)) continue;
      const known = this.paths.has(home) ? this.inside(home).find((spot) => isOlderFolder(spot.label, ask.folder))?.path : undefined;
      for (const { newest, older } of this.editions(this.ledIn(home, items)).map((all) => ({ newest: this.own(all.newest), older: this.own(all.older) }))) {
        const key = known ?? `${home}+older`;
        const isCopy = (item: Item) => this.on('same') && this.groupOf(item) !== undefined && newest.some((one) => this.groupOf(one) === this.groupOf(item));
        for (const item of older) {
          // 새 판과 내용이 똑같으면 옮길 것 없이 하나만 남긴다.
          if (isCopy(item)) continue;
          if (!known) this.fresh.set(key, { key, name: ask.folder, parent: home, reason: '새 판이 따로 있음' });
          this.target.set(item, key);
          this.fill(key);
          for (const one of this.items) if (one.lead === item && movable(one)) this.target.set(one, key);
        }
      }
    }
  }

  /** 하위 폴더에 든 것도 꺼낼 때, 이미 맞는 자리에 있어서 두는 것 */
  private isSettled(item: Item, known: Known, split: Split): boolean {
    const home = this.homeOf(item);
    const spot = known.at.get(this.keys[this.tops[item.file.folder]!]!);
    if (!spot || spot.vague || this.hint.loose.has(item.at)) return false;
    // 이전 버전은 새것이 있는 폴더를 따라간 것이다. 이름만 보면 다른 폴더가 맞을 수 있다.
    if (this.asked('older').length && home !== spot.path && isOlderFolder(this.spots[item.file.folder]!.label, '')) return true;
    // 뜻이 같은 폴더는 많이 든 쪽으로 합친다. 그 안에 폴더를 또 나눠 두었으면 나눈 대로 둔다.
    const isBest = (test: (spot: Spot) => boolean) => home !== spot.path || known.spots.find((one) => !one.vague && test(one)) === spot;
    const day = this.dayOf(item);
    if (spot.span && split === 'event' && isShot(item)) return day.day !== undefined && spot.span.from <= dayNumber(day) && dayNumber(day) <= spot.span.to;
    if (spot.day) {
      return split !== 'kind' && spot.day.year === day.year && (!spot.day.month || spot.day.month === day.month);
    }
    // 찍은 날끼리 나눌 때는 ‘사진’에 한데 모아 둔 사진도 나누고, 문서의 종류로 나눌 때는 ‘문서’에 바로 든 것도 나눈다.
    if (spot.group) {
      const parted = (split === 'event' && isShot(item)) || (split === 'use' && home === spot.path && (item.use ?? useOfFormat(item.file.name)) !== null);
      return !isByDate(split) && !parted && spot.group === this.groupIn(item, known.spots) && isBest(({ group }) => group === spot.group);
    }
    // 안에서 또 나눠 두었으면 나눈 대로 둔다.
    if (spot.kinds.length) return (split === 'use' || isByWords(split)) && item.use !== null && (home === spot.path ? known.homeOf : homesIn([spot]))(item.use) === spot;
    // 문서의 종류로 나눌 때는, 종류를 아는 것이 다른 폴더에 있으면 꺼낸다.
    return split === 'use' ? !item.use : isByWords(split);
  }

  /** 캡처가 하나뿐이고 따로 모으는 폴더도 없으면 그림으로 친다. */
  private groupIn(item: Item, known: Spot[]): Item['group'] {
    if (item.group !== 'capture' || known.some(({ group }) => group === 'capture')) return item.group;
    this.captures ??= this.items.filter(({ group, left }) => group === 'capture' && !left).length;
    return this.captures < 2 ? 'image' : 'capture';
  }

  // ── 손으로 고친 폴더와 새 폴더 ──────────────────────────────

  private real = (key: string): string => (this.alias.has(key) ? this.real(this.alias.get(key)!) : key);

  applyHand() {
    for (const item of this.items) {
      const to = this.placeByHand(item);
      if (!to || this.outside.has(item)) continue;
      if (!this.paths.has(to.key) && !this.fresh.has(to.key)) this.fresh.set(to.key, { ...to, parent: this.paths.has(to.parent) ? to.parent : '', reason: '직접 옮김' });
      this.target.set(item, to.key);
    }
    for (const [key, edit] of [...this.askedFolders(), ...Object.entries(this.wish.hand.folders)]) {
      const made = this.fresh.get(key);
      const { into } = edit;
      const name = edit.name && clean(edit.name);
      if (name && made) this.fresh.set(key, { ...made, name });
      else if (name && key && this.titles.has(key)) this.retitle(key, name, 'hand', '직접 고침');
      if (!made || into === undefined) continue;
      if (into === '') for (const [item, to] of this.target) if (to === key) this.target.set(item, this.homeOf(item));
      // 합칠 폴더가 그 사이에 이름을 내주었으면 그 이름을 받은 폴더로 간다. 서로에게 합치라고 하면 먼저 고친 대로 둔다.
      const aim = into && this.titles.has(into) && !this.keepsName(into) ? this.ownerOf(into) ?? into : into;
      if (!aim || this.real(aim) === key || !(this.fresh.has(aim) || this.paths.has(aim))) continue;
      this.alias.set(key, aim);
      this.fill(aim);
    }
  }

  /** ‘사진’ 폴더를 ‘여행’으로 바꿔 달라는 부탁. 그런 이름의 폴더가 이미 있으면 거기에 합친다. */
  private askedFolders(): [string, FolderEdit][] {
    const all = [...this.fresh.values(), ...[...this.titles].slice(1).filter(([key]) => this.keepsName(key)).map(([key, { name }]) => ({ key, name }))];
    return this.asked('folder').flatMap(({ from, to }): [string, FolderEdit][] => {
      const found = all.find(({ name }) => keyOf(name) === keyOf(from));
      if (!found) return [];
      const isFresh = this.fresh.has(found.key);
      if (!to) return isFresh ? [[found.key, { into: '' }]] : [];
      const into = all.find(({ key, name }) => keyOf(name) === keyOf(to) && key !== found.key);
      return [[found.key, into && isFresh ? { into: into.key } : { name: to }]];
    });
  }

  /** 든 것이 있는 새 폴더만 만든다. 같은 이름의 폴더가 이미 있으면 그것을 쓴다. */
  makeFolders() {
    const wanted = new Set<string>();
    for (const to of this.target.values()) for (let key = this.real(to); this.fresh.has(key); key = this.real(this.fresh.get(key)!.parent)) wanted.add(key);
    // 확장자가 없는 파일은 폴더와 이름이 겹칠 수 있다.
    for (const item of this.items) if (!item.name.ext && !this.usedIn(this.homeOf(item)).has(lower(item.file.name))) this.usedIn(this.homeOf(item)).set(lower(item.file.name), null);
    const make = (key: string) => {
      const one = this.fresh.get(key)!;
      if (this.alias.has(key) || this.paths.has(key)) return;
      if (this.fresh.has(this.real(one.parent))) make(this.real(one.parent));
      const parent = this.real(one.parent);
      const siblings = this.usedIn(parent);
      const name = clean(one.name) || '새 폴더';
      const there = siblings.get(lower(name));
      if (there) return void this.alias.set(key, there);
      let unique = name;
      for (let turn = 2; siblings.has(lower(unique)); turn += 1) unique = `${name}${this.style.gap}${turn}`;
      siblings.set(lower(unique), key);
      this.paths.set(key, join(this.paths.get(parent)!, unique));
      this.made.push({ ...one, name: unique, parent });
    };
    for (const key of wanted) make(key);
    for (const [item, to] of this.target) this.target.set(item, this.real(to));

    // 더 안쪽에 있는 폴더의 이름은 파일이 갈 자리를 정하는 데 쓰지 않는다. 옮긴 다음에 들어 있을 것을 보고 짓는다.
    const inside = new Map<string, Item[]>();
    for (const item of this.items) {
      for (let key = item.left ? '' : this.target.get(item)!; key; key = dirOf(key)) gather(inside, key, item);
    }
    this.look.folders.forEach((_, index) => {
      if (index && this.parents[index]) this.nameFolder(index, () => inside.get(this.keys[index]!) ?? []);
    });
  }

  // ── 파일의 이름 ─────────────────────────────────────────────

  /** 똑같은 파일을 이름이 나은 차례로 */
  private bestFirst(list: Item[]): Item[] {
    const worth = (item: Item) => {
      const { tail, blank, made, marks } = item.name;
      return [Number(this.touched(item)), Number(tail !== null), Number(blank || item.titled), Number(made !== null), marks.length, item.file.modified];
    };
    return [...list].sort((a, b) => {
      const [x, y] = [worth(a), worth(b)];
      return x.map((value, index) => value - y[index]!).find((difference) => difference) ?? compareNames(this.pathOf(a), this.pathOf(b));
    });
  }

  /** 한 폴더에 모인 똑같은 파일은 이름이 가장 나은 것 하나만 남긴다. */
  dropTwins() {
    if (!this.on('same')) return;
    for (const group of this.facts.same) {
      const together = new Map<string, Item[]>();
      for (const at of group) {
        const item = this.items[at];
        if (item) gather(together, this.target.get(item)!, item);
      }
      for (const list of together.values()) {
        const [keep, ...rest] = this.bestFirst(list);
        for (const item of rest) if (!item.left && !item.part && this.touched(item) && !this.byHand(item)) this.twins.set(item, keep!);
      }
    }
  }

  nameFiles() {
    for (const [item, to] of this.target) if (!this.twins.has(item)) gather(this.gathered, to, item);
    const folderOf = (key: string) => key && this.nameOf(key);
    const ledAt = new Map([...this.gathered].map(([key, list]) => [key, this.ledIn(key, list)]));
    // 새로 만든 폴더의 이름도 따른다. 비어서 없어질 폴더의 이름은 따르지 않는다. 프로젝트 이름을 앞에 붙인 것도 한 번 맞춘 다음의 모습을 보고 정한다.
    const again = this.on('gap') ? spellOf(
      [...ledAt.values()].flatMap((list) => list.filter(isSpoken).map(({ words }) => this.read.spell(words.join(' ')))),
      [...this.spots.flatMap((_, index) => {
        if (!index || this.nested.has(index) || this.merged.has(index) || this.emptied.has(index)) return [];
        const { vague, words } = this.spotAt(index);
        return vague ? [] : words.join(' ');
      }), ...this.made.map(({ name }) => wordsOf(name).join(' '))],
    ) : this.read.spell;
    for (const [to, list] of ledAt) {
      const folder = folderOf(to);
      const spell = (text: string) => spelled(again(this.read.spell(text)), folder);
      const taken = [...list.filter((item) => !this.touched(item)).map(({ file }) => file.name), ...this.usedIn(to).keys()];
      const named = rename(list.filter(this.touched), taken, {
        style: this.style, on: this.on, stamp: this.wish.stamp, swaps: this.asked('swap'), detailOf: this.detailOf, spell, album: this.albumOf(to), lead: this.sectionAt(to),
        handOf: (item) => this.nameByHand(item) ?? (item.left || item.part || (this.swept(item) && this.scope === 'here') ? item.file.name : undefined),
      });
      for (const [item, { name, why }] of named) this.finals.set(this.items[item.at]!, { name, why: why[0] === 'hand' && this.nameByHand(item) === undefined ? ['twin'] : why });
    }
  }

  /** 이 폴더에 모일 파일의 이름을 프로젝트 이름으로 시작하게 고쳐 읽은 것 */
  private ledIn(key: string, items: Item[]): Item[] {
    const section = this.sectionAt(key);
    return section === null ? items : items.map((item) => (this.touched(item) && this.nameByHand(item) === undefined ? led(item, section, this.style.gap) : item));
  }
  /** 고쳐 읽은 것의 원래 파일 */
  private own = (items: Item[]) => items.map(({ at }) => this.items[at]!);

  /** 파일 이름의 앞에 붙일 프로젝트 이름. 바깥 폴더부터 보고 처음 나오는 것이다. */
  private sectionAt(key: string): string | null {
    if (!this.wish.forms.includes('lead')) return null;
    if (this.section !== null || !key) return this.section;
    const made = this.made.find((one) => one.key === key) ?? this.fresh.get(key);
    const outer = made ? made.parent : dirOf(key);
    return this.sectionAt(outer) ?? sectionIn(this.titles.get(key)?.name ?? made?.name ?? '');
  }

  /** 사진 이름에 넣을, 이 폴더의 이름. 날짜뿐인 폴더면 바깥 폴더의 이름을 쓴다. */
  private albumOf(key: string): string | null {
    if (!this.wish.forms.includes('serial')) return null;
    for (let at = key; ; at = this.made.find((one) => one.key === at)?.parent ?? dirOf(at)) {
      const album = albumIn(at ? this.nameOf(at) : this.facts.name);
      if (album || !at) return album;
    }
  }

  private nameOf = (key: string) => this.titles.get(key)?.name ?? this.made.find((one) => one.key === key)!.name;

  // ── 비는 폴더 ───────────────────────────────────────────────

  /** 옮겨야 하는지. 겹친 폴더는 안쪽으로 모은 다음 하나로 줄이므로, 열쇠가 같아도 옮길 수 있다. */
  private shifts = (item: Item) =>
    !(item.left && this.merged.has(item.file.folder) && !this.byHand(item)) && this.paths.get(this.target.get(item)!) !== this.look.folders[item.file.folder]!.path;
  /** 옮기거나 휴지통으로 보내서 제 폴더를 떠나는 파일의 번호. 폴더를 합쳐서 옮기는 것은 떠나는 것이 아니다. */
  leaving = () => this.items.filter((item) => this.twins.has(item) || (this.shifts(item) && !(this.swept(item) && this.target.get(item) === this.homeOf(item)))).map(({ at }) => at);

  /** 폴더의 번호마다 정리한 뒤에 남는 것의 수. `strict`가 아니면 Windows가 만든 것은 세지 않는다. */
  private remains(strict: boolean): number[] {
    const remains = this.look.folders.map(({ items }) => items);
    const at = new Map(this.look.folders.map(({ path }, index) => [path, index]));
    const come = (key: string) => {
      const index = at.get(this.paths.get(key)!);
      if (index !== undefined) remains[index]! += 1;
    };
    for (const item of this.items) {
      const leaves = this.twins.has(item) || this.shifts(item);
      if (leaves || (!strict && LEFTOVERS.has(lower(item.file.name)))) remains[item.file.folder]! -= 1;
      if (leaves && !this.twins.has(item)) come(this.target.get(item)!);
    }
    for (const { parent } of this.made) come(parent);
    return remains;
  }

  findEmpty() {
    const remains = this.remains(false);
    for (let index = remains.length - 1; index > 0; index -= 1) {
      if (!this.on('empty') && !this.merged.has(index)) continue;
      if (!this.usable(index) || remains[index]! > 0 || this.isOut(this.look.folders[index]!.path)) continue;
      this.emptied.add(index);
      remains[this.parents[index]!]! -= 1;
    }
  }

  /** 정리하고 나면 폴더 하나만 든 폴더. 압축을 풀면 이렇게 겹치기 쉽다. */
  findNested(): number[] {
    if (!this.on('nested')) return [];
    const remains = this.remains(true);
    for (const index of this.emptied) remains[this.parents[index]!]! -= 1;
    return this.look.folders.flatMap(({ path }, index) => {
      if (!index || !this.usable(index) || this.holders.has(index) || this.emptied.has(index) || remains[index] !== 1 || this.isOut(path)) return [];
      const [only, more] = this.children[index]!.filter((child) => !this.emptied.has(child));
      const nests = only !== undefined && more === undefined && this.usable(only) && !this.isOut(this.look.folders[only]!.path) && alike(this.spotAt(index), this.spotAt(only));
      return nests && !this.clashes(index, only) ? [only] : [];
    });
  }

  /**
   * ‘사진’과 ‘사진 (2)’처럼 정리한 뒤의 이름이 같은 뜻인 폴더. 뒤의 것에 든 것을 앞의 것으로 모두 옮길 수 있을 때만 합친다.
   * 안쪽 폴더는 앞의 것에도 같은 이름으로 있어야 한다. 비어서 없어질 폴더는 없는 것으로 친다.
   */
  findMerged(): Map<number, number> {
    const found = new Map(this.merged);
    if (!this.on('merge')) return found;
    const { places, folders } = this.wish.hand;
    const { folders: list, files } = this.look;
    const counts = list.map((_, index) => this.children[index]!.length);
    const stuck = new Set<number>();
    for (const { folder } of files) counts[folder]! += 1;
    for (const item of this.items) if (this.outside.has(item) || (item.left && !LEFTOVERS.has(lower(item.file.name)))) stuck.add(item.file.folder);
    const aims = new Set([...Object.values(places).flatMap(({ key, parent }) => [key, parent]), ...Object.keys(folders), ...Object.values(folders).flatMap(({ into }) => into ?? [])]);

    // 겹친 폴더를 하나로 줄인 것은 폴더 하나로 친다.
    const members = new Map<string, number[]>();
    const inside = new Map<string, Set<string>>();
    this.keys.forEach((key, index) => {
      if (this.merged.has(index) || this.emptied.has(index)) return;
      gather(members, key, index);
      const parent = index ? this.keys[this.parents[index]!]! : key;
      if (parent !== key) inside.set(parent, (inside.get(parent) ?? new Set()).add(key));
    });
    const nameAt = (key: string) => this.titles.get(key)!.name;
    const within = (key: string) => [...(inside.get(key) ?? [])];
    const open = (key: string) => members.get(key)!.every((index) => this.usable(index) && !this.isOut(list[index]!.path));
    const pair = (from: string, into: string): [number, number][] | null => {
      const all = members.get(from)!;
      const goes = all.every((index) => !stuck.has(index) && list[index]!.items === counts[index] && !aims.has(list[index]!.path));
      if (!open(from) || !open(into) || !goes || aims.has(from)) return null;
      const pairs = all.map((index): [number, number] => [index, members.get(into)![0]!]);
      const children = within(from);
      // 압축을 두 번 풀면 ‘사진 (2)’ 안에 ‘사진’이 하나 들어 있다. 그 안의 것을 바로 옮긴다.
      const wraps = children.length === 1 && lower(nameAt(children[0]!)) === lower(nameAt(into)) && all.every((index) => this.children[index]!.length === counts[index]);
      for (const child of children) {
        const twin = wraps ? into : within(into).find((one) => lower(nameAt(one)) === lower(nameAt(child)));
        const inner = twin === undefined ? null : pair(child, twin);
        if (!inner) return null;
        pairs.push(...inner);
      }
      return pairs;
    };
    for (const children of inside.values()) {
      const twins = new Map<string, { key: string; copied: boolean }[]>();
      for (const key of children) {
        const spot = this.spots[members.get(key)![0]!]!;
        const { twin, copied } = spot.name === nameAt(key) ? spot : readSpot('', nameAt(key));
        if (twin && open(key)) gather(twins, twin, { key, copied });
      }
      for (const group of twins.values()) {
        // 표시가 붙지 않은 것이 원래 폴더다. 그런 것이 없으면 번호로 나눠 둔 것일 수 있어서 그대로 둔다.
        if (group.length < 2) continue;
        const plans = group.filter(({ copied }) => !copied).map((into) => group.flatMap((from) => (from === into ? [] : [pair(from.key, into.key)])).filter((pairs) => pairs !== null));
        const most = Math.max(0, ...plans.map(({ length }) => length));
        for (const [one, other] of most ? plans.find(({ length }) => length === most)!.flat() : []) if (!found.has(one)) found.set(one, other);
      }
    }
    const last = (index: number): number => (found.has(index) ? last(found.get(index)!) : index);
    return new Map([...found].map(([from, into]) => [from, last(into)]));
  }

  /** 뜻 없는 이름이어서, 든 것을 보고 이름을 지어 준 안쪽 폴더 */
  findLabels = () => new Map(this.look.folders.flatMap((_, index) => {
    const { by, name, reason } = this.titles.get(this.keys[index]!)!;
    return this.parents[index]! > 0 && by === 'vague' && !this.emptied.has(index) && !this.merged.has(index) && !this.nested.has(index) ? [[index, { name, reason }] as const] : [];
  }));

  /** 이름을 내줄 수 있었는데 몰랐던 폴더. 비어서 없어지므로 다음에는 그 이름을 쓸 수 있다. */
  findVacated = () => [...this.emptied].filter((index) => !this.merged.has(index) && this.wanted.has(this.keys[index]!));

  /** 하나로 줄이려면 바깥 폴더에 안쪽 폴더만 남아야 하고, 이름을 내주거나 합친 폴더는 정말로 비어야 한다. */
  isSound(): boolean {
    const remains = this.remains(true);
    for (const index of this.emptied) remains[this.parents[index]!]! -= 1;
    return [...this.nested].every((index) => this.emptied.has(index) || remains[this.parents[index]!] === 1)
      && [...this.merged.keys()].every((index) => this.emptied.has(index))
      && [...this.hint.labels].every(([index, { name }]) => this.emptied.has(index) || this.nested.has(index) || this.titles.get(this.keys[index]!)!.name === name)
      && [...this.hint.vacated].every((index) => this.emptied.has(index) || this.keepsName(this.keys[index]!));
  }

  /** 정리한 뒤의 이름들에서 가장 많이 쓴 모양. 이번에 맞춘 것과 다르면, 다음에 정리할 때 또 바뀐다. */
  styleAfter(): Style {
    const before = itemsOf(this.look);
    return styleIn(this.items.filter((item) => !this.twins.has(item)).map((item) => {
      const name = this.finals.get(item)?.name ?? item.file.name;
      const old = before[item.at]!;
      return name === item.file.name ? old : { ...old, name: readName(name, item.file.modified) };
    }), this.wish);
  }

  // ── 그림과 할 일 ────────────────────────────────────────────

  finish(): Plan {
    const { look, paths, target, twins } = this;
    const changes = new Map<number, Change>();
    for (const item of this.items) {
      const same = twins.get(item) ?? null;
      const { name, why } = (!same && this.finals.get(item)) || { name: item.file.name, why: [] };
      const to = same ? this.homeOf(item) : target.get(item)!;
      const moved = to !== this.homeOf(item) || (this.swept(item) && !same);
      if (same || moved || name !== item.file.name) changes.set(item.at, { item, path: this.pathOf(item), to, moved, name, why: same ? ['same'] : name === item.file.name ? [] : why, same });
    }
    const order = (a: Item, b: Item) => compareNames(changes.get(a.at)?.name ?? a.file.name, changes.get(b.at)?.name ?? b.file.name);
    const contents = (key: string) => (this.gathered.get(key) ?? []).filter(({ left }) => left !== 'hidden').sort(order);
    const places: Place[] = look.folders.flatMap(({ path, kept }, index) => {
      if (index && this.nested.has(index)) return [];
      if (this.merged.has(index)) {
        const { name } = this.spots[index]!;
        // 안쪽 폴더까지 하나하나 알릴 것은 없다.
        return this.merged.has(this.parents[index]!) ? [] : [{
          key: mergedKey(path), parent: this.keys[this.parents[index]!]!, name, was: name, reason: `‘${this.titles.get(this.keys[index]!)!.name}’에 합침`, kept, items: [], gone: true,
        }];
      }
      const key = this.keys[index]!;
      const { name, was, reason } = this.titles.get(key)!;
      const gone = this.emptied.has(index);
      return [{ key, parent: index ? this.keys[this.parents[index]!]! : null, name: gone ? was : name, was, reason: gone ? '비어 있음' : reason, kept, items: contents(key), gone }];
    });
    for (const { key, parent, name, reason } of this.made) places.push({ key, parent, name, was: null, reason, kept: null, items: contents(key), gone: false });

    const deepest = <T>(list: T[], path: (one: T) => string) => [...list].sort((a, b) => depthOf(path(b)) - depthOf(path(a)));
    const folderAt = (index: number) => look.folders[index]!.path;
    const steps: TidyPlan = {
      copies: [...twins].map(([item, keep]) => ({ path: this.pathOf(item), same: this.pathOf(keep) })),
      folders: this.made.map(({ key }) => paths.get(key)!),
      moves: this.items.filter((item) => !twins.has(item) && (changes.has(item.at) || this.shifts(item)))
        .map((item) => ({ from: this.pathOf(item), to: join(paths.get(target.get(item)!)!, changes.get(item.at)?.name ?? item.file.name) })),
      emptied: deepest([...this.emptied].map(folderAt), (path) => path),
      lifted: deepest([...this.nested].filter((index) => !this.emptied.has(index)).map((index) => ({ from: folderAt(index), to: folderAt(this.parents[index]!) })), ({ from }) => from),
      renames: deepest(look.folders.flatMap(({ path }, index) => {
        if (!index || this.nested.has(index) || this.merged.has(index) || this.emptied.has(index)) return [];
        const { name } = this.titles.get(this.keys[index]!)!;
        return name === this.spots[index]!.name ? [] : [{ from: path, to: join(dirOf(path), name) }];
      }), ({ from }) => from),
    };

    const counts: Plan['counts'] = {};
    const add = (rule: Rule, n = 1) => n && (counts[rule] = (counts[rule] ?? 0) + n);
    for (const { why } of changes.values()) for (const one of why) if (isRule(one)) add(one);
    this.keys.forEach((key, index) => {
      const { by, name, was } = this.titles.get(key)!;
      if (this.merged.has(index)) add('merge');
      else if (this.emptied.has(index)) add('empty');
      else if (this.nested.has(index)) add('nested');
      else if (by && by !== 'hand' && by !== 'nested' && name !== was) add(by);
    });
    return {
      style: this.style, scope: this.scope, items: this.items, outside: new Set([...this.outside].map(({ at }) => at)),
      unpicked: new Set([...this.unpicked].map(({ at }) => at)),
      places, homes: this.keys, changes, counts, steps, chosen: this.chosen,
    };
  }
}

/** 이 이름들에 맞출 모양. 고른 것이 있으면 고른 대로다. */
const styleIn = (items: readonly Item[], { forms, style }: Wish): Style =>
  ({ ...styleOf(items.filter((item) => !item.left && !isGiven(item)).map(({ name }) => name), forms.includes('lead')), ...style });

function readNames(facts: Facts, wish: Wish, style: Style): Read {
  const { items, spell } = readWords(facts, wish);
  return { style, spell, items: wish.stamp ? relead(items.map((item) => datedAs(item, stampOf(item, facts.details.get(item.at))))) : items };
}

function readWords({ look, details }: Facts, { off, forms }: Wish): Omit<Read, 'style'> {
  const items = itemsOf(look);
  const known = relead(items.map((item) => formed(titled(formed(item, forms), details.get(item.at), !off.includes('title')), forms)));
  if (off.includes('gap')) return { items: known, spell: (text) => text };
  const { items: spaced, spell } = respelled(known, spotsOf(look));
  if (!forms.length) return { items: spaced, spell };
  // ‘회의록카페하루’는 띄어 쓰고 나서야 문서의 종류가 앞에 온 것을 알 수 있다.
  const again = spaced.map((item) => (item.words[0] === known[item.at]!.words[0] ? item : formed(reworded(item, spell(item.name.text)), forms)));
  return { items: relead(again), spell };
}

function draft(facts: Facts, wish: Wish, read: Read, hint: Hint): Draft {
  const made = new Draft(facts, wish, read, hint);
  made.placeFiles();
  made.applyHand();
  made.makeFolders();
  made.dropTwins();
  made.findEmpty();
  made.nameFiles();
  return made;
}

/** 처음부터 겹쳐 있던 폴더의 안쪽 */
function nestedNow({ look }: Facts, { off, hand, only }: Wish): Set<number> {
  const spots = spotsOf(look);
  const at = new Map(look.folders.map(({ path }, index) => [path, index]));
  const [holders, outs, picked] = [holdersOf(look), new Set(hand.out), only && new Set(only)];
  return new Set(look.folders.flatMap(({ path, kept }, index) => {
    const outer = index ? at.get(dirOf(path))! : 0;
    const { path: outerPath, items } = look.folders[outer]!;
    return outer && !kept && !holders.has(index) && items === 1 && !off.includes('nested') && !isWithin(outs, path) && (!picked || isWithin(picked, outerPath)) && alike(spots[outer]!, spots[index]!) ? [index] : [];
  }));
}

const isSameStyle = (a: Style, b: Style) => a.shape === b.shape && a.place === b.place && a.gap === b.gap && a.inner === b.inner;

export function plan(facts: Facts, asked: Wish): Plan {
  // 이름을 그대로 두기로 했으면 고른 짜임도, 붙일 날짜도 쓰지 않는다.
  const wish: Wish = isStill(asked.off) ? { ...asked, forms: [], stamp: false } : asked;
  let style = styleIn(itemsOf(facts.look), wish);
  for (let turn = 0; turn < 4; turn += 1) {
    const made = drafted(facts, wish, style);
    const after = made.styleAfter();
    if (isSameStyle(after, style)) return made.finish();
    // 이름을 고치고 나면 가장 많이 쓴 모양이 달라지기도 한다. 그 모양으로 다시 맞춘다.
    style = after;
  }
  // 맞출수록 달라지면 모두 권하는 모양으로 한다.
  return drafted(facts, wish, { ...PLAIN, inner: PLAIN.gap, ...wish.style }).finish();
}

function drafted(facts: Facts, wish: Wish, style: Style): Draft {
  const read = readNames(facts, wish, style);
  let hint: Hint = { nested: nestedNow(facts, wish), loose: new Set(), vacated: new Set(), merged: new Map(), labels: new Map() };
  let best = draft(facts, wish, read, hint);
  // 파일을 옮기고 나서야 겹치거나 비는 폴더도 있다. 그 이름을 보고 처음부터 다시 짜야 두 번 정리할 일이 없다.
  for (let turn = 0; turn < 5; turn += 1) {
    const nested = best.findNested().filter((index) => !hint.nested.has(index));
    const vacated = best.findVacated().filter((index) => !hint.vacated.has(index));
    const merged = best.findMerged();
    const labels = wish.deep ? best.findLabels() : hint.labels;
    if (!nested.length && !vacated.length && merged.size === hint.merged.size && [...labels].every(([index, { name }]) => hint.labels.get(index)?.name === name)) break;
    hint = { nested: new Set([...hint.nested, ...nested]), loose: new Set([...hint.loose, ...best.leaving()]), vacated: new Set([...hint.vacated, ...vacated]), merged, labels };
    const next = draft(facts, wish, read, hint);
    if (!next.isSound()) break;
    best = next;
  }
  return best;
}
