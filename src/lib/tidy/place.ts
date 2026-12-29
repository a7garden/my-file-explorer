/** 파일마다 들어갈 폴더를 정한다. 있던 폴더를 먼저 쓰고, 모자란 것만 새로 만든다. */

import { quoted, toward } from '../format';
import { dayAtNumber, dayNumber, findDay, writeDay, writeSpan, type DateShape, type Day } from './dates';
import { gather, matcherOf, readSpot, type Item, type Spot } from './items';
import type { Style } from './names';
import { isOlderFolder } from './older';
import { partsIn, sectionOf, sectionsIn, type Section } from './sections';
import { commonOf, groupName, isCommon, keyOf, speaksOf, spelledIn, topicsOf, useName, type Group, type Use } from './topics';

/**
 * `date`는 파일이 몇 달에 걸쳐 있는지 보고 달이나 해를 고른다. `event`는 사진을 많이 찍은 날끼리 모으고, 나머지는 추천대로 나눈다.
 * `topic`은 추천과 같지만, 문서의 쓰임보다 무엇에 관한 것인지를 먼저 본다.
 * `section`은 이름의 맨 앞에 되풀이해 적은 말을 사업으로 보고 나눈다. 사업에 들지 않는 것은 `topic`처럼 나눈다.
 */
export type Split = 'auto' | 'section' | 'topic' | 'kind' | 'event' | 'date' | 'month' | 'year' | 'keep';

export const isByDate = (split: Asked['split']): split is 'date' | 'month' | 'year' => split === 'date' || split === 'month' || split === 'year';

/** 이름에 든 말을 보고 나누는지 */
export const isByWords = (split: Asked['split']) => split === 'auto' || split === 'section' || split === 'topic' || split === 'event';

/** 새로 만들 폴더. 열쇠는 `+`로 시작하고, 규칙을 바꿔도 같은 폴더면 같다. */
export interface Fresh {
  key: string;
  name: string;
  parent: string;
  reason: string;
}

/** `what`에 맞는 것을 `folder`로 모아 달라는 부탁 */
export interface Collect {
  what: string;
  folder: string;
  /** 그 폴더 안에서 달이나 해로, 사진이면 행사마다 나눈다. */
  by?: 'month' | 'year' | 'event';
}

interface Asked {
  /** `use`는 폴더 안을 또 나눌 때만 쓴다. 문서의 쓰임과 파일의 종류로 나눈다. */
  split: Split | 'use';
  /** 한 폴더에 많이 모이면 그 안에서 또 나눌지 */
  deep: boolean;
  /** 있던 폴더의 바로 안에 있고, 자리는 맞지만 또 나눌 수는 있는 것 */
  settled: (path: string) => Item[];
  collects: Collect[];
  /** 말해 준 사업의 이름들 */
  sections: string[];
  /** 정리하는 폴더가 곧 사업 하나의 폴더면 그 폴더. 이때는 또 사업으로 나누지 않는다. */
  home: Spot | null;
  style: Style;
  /** 이 폴더의 이름에 든 말. 나누는 데 쓰지 않는다. */
  own: Set<string>;
  /** 이 파일의 날짜로 볼 것 */
  dayOf: (item: Item) => Day;
  /** 폴더 안을 또 나눌 때, 그 폴더의 종류나 쓰임. ‘견적서’ 안에 또 ‘견적서’나 ‘문서’를 두지 않는다. */
  within: Pick<Spot, 'group' | 'use'> | null;
  /** 똑같아서 버릴 것과 따로 모을 이전 판마다, 함께 다닐 파일. 곧 빠질 것이라 몇 개나 모였는지 셀 때 넣지 않는다. */
  followers: (items: Item[]) => Map<Item, Item>;
  /** 폴더 안에 있던 폴더들 */
  inside: (path: string) => Spot[];
  /** 고르지 않아서 옆에 그대로 남는 파일의 수. 거의 모두가 가진 말인지 셀 때 넣는다. */
  around: number;
  /** 날짜 모양을 직접 골랐는지 */
  picked: boolean;
}

const REASONS: Record<Group, string> = {
  image: '사진과 그림', capture: '화면을 캡처한 것', video: '동영상', music: '음악과 녹음', document: '문서와 표', archive: '압축 파일', setup: '설치 파일과 프로그램', font: '글꼴', design: '디자인과 도면',
};

/** 새로 만드는 폴더가 이보다 많으면 폴더 목록이 또 하나의 어질러진 곳이 된다. */
const MOST = 12;
/** 거의 다 같은 종류면 이 폴더가 곧 그 종류의 폴더다. */
const NEARLY_ALL = 0.8;
/** 사진이 이보다 많고 여러 달에 걸쳐 있으면 달마다 나눈다. */
const MANY = 60;
/** 한 폴더에 이만큼은 모여야 그 안에서 또 나눈다. */
const CROWDED = 10;
/** 폴더 안에 만드는 폴더에는 이만큼은 들어야 한다. */
const WORTH = 3;
/** 달이 이보다 많고 두 해에 걸쳐 있으면, 해마다 나누고 그 안에서 달마다 나눈다. */
const LONG = 6;
/** 하루에 이만큼은 찍었어야 무슨 일이 있던 날로 본다. */
const BUSY = 8;

export const isShot = ({ group }: Item) => group === 'image' || group === 'video';

/** 달마다 두 개는 들어야 달로 나눈다. 두 해가 넘으면 해로 나눈다. */
export function unitOf(items: Item[], dayOf: Asked['dayOf']): 'month' | 'year' {
  const months = new Set(items.map((item) => monthOf(dayOf(item)))).size;
  return months <= 24 && items.length >= months * 2 ? 'month' : 'year';
}

const monthOf = ({ year, month }: Day) => `${year}-${String(month).padStart(2, '0')}`;

/** 카메라와 메신저가 지은 이름, 만든 회사가 지은 이름에는 무엇에 관한 것인지가 적혀 있지 않다. */
const telling = ({ name, group, use }: Item) => (use !== null || (!name.made && !name.blank)) && group !== 'setup' && group !== 'font';

/** 달이나 연도로 나눠 온 곳이면 그 모양. 반이 넘고 둘은 되어야 한다. */
function habitOf(spots: Spot[]): Spot['day'] {
  const dated = spots.filter(({ day }) => day);
  return dated.length > 1 && dated.length * 2 >= spots.length ? dated[0]!.day : null;
}

/** 달을 적은 폴더들이 가장 많이 쓴 모양. ‘2026-09 (2)’처럼 표시가 붙은 것은 세지 않는다. */
export function monthShape(spots: Spot[]): DateShape | null {
  const votes = new Map<DateShape, number>();
  for (const { day, copied } of spots) if (!copied && day?.month && day.shape && day.shape !== 'year') votes.set(day.shape, (votes.get(day.shape) ?? 0) + 1);
  return votes.size ? [...votes].reduce((a, b) => (b[1] > a[1] ? b : a))[0] : null;
}

export function place(items: Item[], spots: Spot[], asked: Asked): { to: Map<Item, string>; fresh: Fresh[] } {
  const { split, deep, collects, sections, home, style, own, dayOf, inside, around, picked, within, followers } = asked;
  const to = new Map<Item, string>();
  const fresh = new Map<string, Fresh>();
  const rest = new Set(items.filter((item) => !item.lead));
  const total = rest.size + around;
  const put = (members: Iterable<Item>, key: string) => {
    for (const item of members) {
      to.set(item, key);
      rest.delete(item);
    }
  };
  const make = (key: string, name: string, reason: string, parent = '') => {
    if (!fresh.has(key)) fresh.set(key, { key, name, parent, reason });
    return key;
  };
  /** 같은 뜻의 폴더가 여럿이면 앞에 있는 것. 부르는 쪽에서 많이 든 것부터 넘겨준다. */
  const spotOf = (test: (spot: Spot) => boolean, among = spots) => among.find((spot) => !spot.vague && test(spot))?.path;

  /** 여러 해에 걸쳐 있어 폴더가 많아지면, 해마다의 폴더 안에 넣는다. 그 해의 폴더가 이미 있으면 거기에 넣는다. */
  const yearsFor = (members: Item[]): ((year: number) => string) | null => {
    if (!deep) return null;
    const known = new Map(spots.flatMap(({ vague, day, path }) => (!vague && day && !day.month ? [[day.year, path] as const] : [])));
    const [months, years] = [new Set(members.map((item) => monthOf(dayOf(item)))), new Set(members.map((item) => dayOf(item).year))];
    if (!known.size && (years.size < 2 || months.size <= LONG)) return null;
    return (year) => known.get(year) ?? make(`+${year}`, `${year}${style.shape === 'korean' ? '년' : ''}`, '');
  };
  const byDate = (members: Item[], unit: 'month' | 'year', wanted = style.shape, parent = '') => {
    const yearOf = parent || unit === 'year' ? null : yearsFor(members);
    if (!yearOf) return dated(members, unit, wanted, parent);
    const isKnown = (item: Item) => {
      const { year, month } = dayOf(item);
      return spotOf((spot) => spot.day?.year === year && spot.day.month === month) !== undefined;
    };
    dated(members.filter(isKnown), unit, wanted, '');
    const years = new Map<number, Item[]>();
    for (const item of members) if (!isKnown(item)) gather(years, dayOf(item).year, item);
    for (const [year, list] of years) {
      const key = yearOf(year);
      // 한 달 것뿐이면 폴더 안에 폴더 하나만 든 꼴이 된다.
      if (new Set(list.map((item) => dayOf(item).month)).size < 2 && !inside(key).some(({ day }) => day?.month)) put(list, key);
      else dated(list, unit, wanted, key);
    }
  };
  const dated = (members: Item[], unit: 'month' | 'year', wanted: DateShape, parent: string) => {
    const among = parent ? inside(parent) : spots;
    // 달을 적은 폴더가 있으면 새 폴더도 같은 모양으로 적는다. 모양을 직접 골랐으면 고른 대로다.
    const shape = picked ? style.shape : (monthShape(among) ?? wanted);
    for (const item of members) {
      const day = dayOf(item);
      const month = unit === 'month' ? day.month : 0;
      const known = spotOf((spot) => spot.day?.year === day.year && spot.day.month === month, among);
      const name = month ? writeDay({ year: day.year, month }, shape) : `${day.year}${shape === 'korean' ? '년' : ''}`;
      const key = month ? monthOf(day) : String(day.year);
      // 이름이 곧 날짜라서 까닭을 덧붙이지 않는다.
      put([item], known ?? make(`${parent}+${key}`, name, '', parent));
    }
  };
  const byHabit = (members: Item[], habit: NonNullable<Spot['day']>, parent = '') =>
    byDate(members, habit.month ? 'month' : 'year', habit.shape === 'year' || !habit.shape ? style.shape : habit.shape, parent);
  /** 사진을 많이 찍은 날끼리, 하루를 건너뛰어도 이어진 것으로 보고 모은다. 나머지는 달이나 해로 나눈다. */
  const byEvent = (members: Item[], parent = '') => {
    const yearOf = parent ? null : yearsFor(members);
    const among = parent ? inside(parent) : [...spots, ...spots.flatMap(({ day, path }) => (yearOf && day && !day.month ? inside(path) : []))];
    const days = new Map<number, Item[]>();
    const others: Item[] = [];
    for (const item of members) {
      const day = dayOf(item);
      if (!isShot(item) || !day.day) {
        others.push(item);
        continue;
      }
      const number = dayNumber(day);
      const known = spotOf(({ span }) => span !== null && span.from <= number && number <= span.to, among);
      if (known) put([item], known);
      else gather(days, number, item);
    }
    const events: { from: number; to: number }[] = [];
    for (const day of [...days].filter(([, list]) => list.length >= BUSY).map(([day]) => day).sort((a, b) => a - b)) {
      const last = events.at(-1);
      if (last && day - last.to <= 2) last.to = day;
      else events.push({ from: day, to: day });
    }
    for (const event of events) {
      // 떠난 날과 돌아온 날에는 몇 장만 찍기도 한다.
      if (days.has(event.from - 1)) event.from -= 1;
      if (days.has(event.to + 1)) event.to += 1;
      const shots: Item[] = [];
      for (let day = event.from; day <= event.to; day += 1) {
        shots.push(...(days.get(day) ?? []));
        days.delete(day);
      }
      const over = yearOf ? yearOf(dayAtNumber(event.from).year) : parent;
      put(shots, make(`${over}+event:${event.from}-${event.to}`, writeSpan(dayAtNumber(event.from), dayAtNumber(event.to), style.shape), `이어서 찍은 ${shots.length}장`, over));
    }
    others.push(...[...days.values()].flat());
    if (others.length) byDate(others, unitOf(others, dayOf), style.shape, parent);
  };
  const byKind = (least: number) => {
    const groups = new Map<Group, Item[]>();
    for (const item of rest) if (item.group) gather(groups, item.group, item);
    // 캡처가 하나뿐이면 따로 모을 것 없이 그림이다.
    const captures = groups.get('capture');
    if (captures && captures.length < 2 && !spotOf((spot) => spot.group === 'capture')) {
      groups.delete('capture');
      groups.set('image', [...(groups.get('image') ?? []), ...captures]);
    }
    for (const [group, members] of [...groups].sort((a, b) => b[1].length - a[1].length)) {
      const known = spotOf((spot) => spot.group === group);
      const stays = !known && least > 1 && members.length > total * NEARLY_ALL;
      const names = members.map(({ file }) => file.name);
      const visual = group === 'image' || group === 'video' || group === 'capture';
      const months = visual && members.length > MANY && new Set(members.map((item) => monthOf(dayOf(item)))).size > 2;
      if (!known && !stays && members.length < least) continue;
      const others = group === 'document' && [...to.keys()].some((item) => item.group === group);
      const parent = known ?? (stays ? '' : make(`+${group}`, groupName(group, names), others ? '나머지 문서' : REASONS[group]));
      const habit = known ? habitOf(inside(known)) : null;
      if (habit) byHabit(members, habit, known);
      else if (months) byDate(members, 'month', style.shape, parent);
      else if (!stays) put(members, parent);
    }
  };

  /** 이번에 넣은 것이 있거나 이미 많이 든 폴더마다, 바로 안에 들 것들 */
  const nestable = (): [string, Item[]][] => {
    const all = new Map<string, Item[]>();
    for (const [item, key] of to) gather(all, key, item);
    for (const { path } of spots) for (const item of asked.settled(path)) if (!item.lead && !to.has(item)) gather(all, path, item);
    return [...all];
  };
  /** 한 폴더에 많이 모였으면 그 안에서 또 나눈다. 안에 맞는 폴더가 이미 있으면 몇 개뿐이어도 거기에 넣는다. */
  const nest = (key: string, members: Item[]) => {
    const made = fresh.get(key);
    const spot = !key ? home : made ? readSpot(key, made.name) : spots.find(({ path }) => path === key);
    if (!spot || made?.parent || key.startsWith('+ask') || spot.span || spot.vague || isOlderFolder(spot.label, '') || collects.some(({ folder }) => keyOf(folder) === spot.key)) return;
    const { group, use } = spot;
    const among = made ? [] : (key ? inside(key) : spots).filter((one) => (one.group === null || one.group !== group) && (one.use === null || one.use !== use));
    const follow = followers(members);
    const found = splitIn(spot, split, among);
    if (split === 'section' && byDays(key, members.filter((item) => !follow.has(item)), among)) {
      for (const [item, leader] of follow) if (to.has(leader)) to.set(item, to.get(leader)!);
      return;
    }
    if (!found) return;
    // 사진뿐인 해의 폴더는 주제로 나눌 것이 없다.
    const how = spot.day && members.filter(isShot).length > members.length * NEARLY_ALL ? 'month' : found;
    const words = new Set([...own, ...spot.words]);
    // 폴더를 만들 만큼 모이지 않은 것은, 있는 폴더나 다른 폴더에 맞는지 다시 본다.
    for (let left = members.filter((item) => !follow.has(item)), before = 0; left.length && left.length !== before;) {
      before = left.length;
      const habit = habitOf(among);
      // 달이나 해로 나눌 때는 하나뿐인 달도 그 달의 폴더에 넣는다. 몇 달만 밖에 남으면 찾기 어렵다.
      const byTime = habit ? (habit.month ? 'month' : 'year') : how === 'month' ? unitOf(left, dayOf) : null;
      const sub = place(left, among, { ...asked, split: byTime ?? how, deep: false, collects: [], sections: [], home: null, within: spot, own: words, around: 0, inside: (path) => (path.includes('+') ? [] : inside(path)) });
      const sizes = new Map<string, number>();
      for (const inner of sub.to.values()) sizes.set(inner, (sizes.get(inner) ?? 0) + 1);
      const olds = new Set(among.map(({ path }) => path));
      const worth = sub.fresh.filter((one) => !one.parent && (byTime || sizes.get(one.key)! >= WORTH));
      const known = [...sizes.keys()].filter((inner) => olds.has(inner)).length;
      const makes = habit || (left.length >= CROWDED && worth.length > 0 && worth.length + known > 1) ? worth : [];
      for (const one of makes) {
        fresh.set(`${key}${one.key}`, { ...one, key: `${key}${one.key}`, parent: key });
        among.push(readSpot(`${key}${one.key}`, one.name));
      }
      const found = new Set(makes.map((one) => one.key));
      for (const [item, inner] of sub.to) if (found.has(inner) || olds.has(inner)) to.set(item, olds.has(inner) ? inner : `${key}${inner}`);
      left = left.filter((item) => {
        const inner = sub.to.get(item);
        return inner === undefined || !(found.has(inner) || olds.has(inner));
      });
    }
    for (const [item, leader] of follow) if (key || to.has(leader)) to.set(item, to.get(leader) ?? key);
  };
  /** 하루마다 폴더를 만들어 온 곳이면 그대로 이어서 만든다. 그런 곳이 아니면 `false`다. */
  const byDays = (key: string, members: Item[], among: Spot[]): boolean => {
    const days = among.filter(({ span, words, vague }) => span && span.from === span.to && !words.length && !vague);
    if (days.length < 2 || days.length * 2 < among.length) return false;
    const seen = findDay(days[0]!.label, Date.now());
    const shape = (seen !== 'many' && seen?.shape) || style.shape;
    for (const item of members) {
      const day = dayOf(item);
      if (!day.day) continue;
      const number = dayNumber(day);
      const known = days.find(({ span }) => span!.from === number)?.path;
      to.set(item, known ?? make(`${key}+day:${number}`, writeDay({ year: day.year, month: day.month, day: day.day }, shape), '', key));
    }
    return true;
  };
  const bySection = (finds: boolean) => {
    const all: (Section & { name?: string; reason?: string })[] = spots.filter(({ vague, day, group, use, label }) => !vague && !day && !group && !use && !isOlderFolder(label, ''))
      .map(({ path, words }) => ({ key: path, parts: partsIn(words) })).filter(({ parts }) => parts.length > 0);
    const add = (key: string, name: string, reason: string) => {
      const parts = partsIn(readSpot('', name).words);
      if (parts.length && !all.some((one) => one.parts.join('') === parts.join(''))) all.push({ key: `+section:${key}`, parts, name, reason });
    };
    for (const name of sections) add(keyOf(name), name, '부탁한 대로');
    const speaking = [...rest].filter(telling);
    if (finds) for (const { key, name } of sectionsIn(speaking, all, total - speaking.length, own, MOST)) add(key, name, `이름이 ${quoted(name, toward)} 시작`);
    for (const item of speaking) {
      const found = sectionOf(item, all);
      if (found) put([item], found.name === undefined ? found.key : make(found.key, found.name, found.reason!));
    }
  };

  for (const { what, folder, by } of collects) {
    const members = [...rest].filter(matcherOf(what));
    if (!members.length) continue;
    const key = spotOf((spot) => spot.key === keyOf(folder)) ?? make(`+ask:${keyOf(folder)}`, folder, '부탁한 대로');
    if (by === 'event') byEvent(members, key);
    else if (by) byDate(members, by, style.shape, key);
    else put(members, key);
  }

  if (sections.length || (split === 'section' && !home)) bySection(split === 'section' && !home);
  if (split === 'section' && home) {
    if (deep) nest('', [...rest]);
    rest.clear();
  }
  // 달이나 연도로 나눠 온 곳이면 그대로 이어서 나눈다.
  const habit = split === 'auto' ? habitOf(spots) : null;
  if (split === 'event') {
    const shots = [...rest].filter(isShot);
    if (shots.length) byEvent(shots);
  }
  if (habit) byHabit([...rest], habit);
  else if (isByDate(split)) byDate([...rest], split === 'date' ? unitOf([...rest], dayOf) : split);
  else if (split === 'kind') byKind(1);
  else if (isByWords(split)) {
    // 폴더의 이름에 든 말은 그 안의 모든 것에 붙는 말이라, 안에서 나누는 데 쓰지 않는다.
    const ownKey = [...own].join('');
    const about = spots.filter((spot) => !spot.vague && !spot.day && !spot.group && !spot.use)
      .map((spot) => ({ spot, parts: spot.words.filter((word) => !isCommon(word) || spot.words.length === 1).filter((word) => !within || split !== 'topic' || !ownKey.includes(word)) }))
      .filter(({ parts }) => parts.length > 0 && parts.join('').length > 1).sort((a, b) => b.parts.join('').length - a.parts.join('').length);
    for (const item of [...rest].filter(telling)) {
      const known = about.find(({ parts }) => speaksOf(item, parts))?.spot.path ?? (item.use && spotOf((spot) => spot.use === item.use!.name));
      if (known) put([item], known);
    }
    const speaking = [...rest].filter(telling);
    for (const { key, name: words, members, use } of topicsOf(speaking, total - speaking.length, own, MOST, split === 'topic' || split === 'section', within ? { within: within.use, least: WORTH } : {})) {
      const name = use ? words : spelledIn(words, members.map((item) => item.name.text));
      // 띄어쓰기만 다른 같은 문서라도 쓰임은 한쪽에서만 읽힐 수 있다.
      const found = [...new Set(use ? members.map((item) => item.use?.word).filter(Boolean) : [name])].slice(0, 3);
      put(members, make(`+${key}`, name, found.length ? `이름에 ${found.map((word) => `‘${word}’`).join(', ')}` : '쓰임이 같은 문서'));
    }
    if (!within) byKind(2);
    else if (!within.use && !within.group) byKind(WORTH);
  }
  else if (split === 'use') {
    const uses = new Map<string, Item[]>();
    for (const item of rest) if (item.use) gather(uses, item.use.name, item);
    for (const [name, members] of [...uses].sort((a, b) => b[1].length - a[1].length)) {
      const known = spotOf((spot) => spot.use === name);
      if (known || members.length >= WORTH) put(members, known ?? make(`+use:${name}`, useName(members.map((item) => item.use!)), '문서의 종류'));
    }
    byKind(WORTH);
  }
  if (deep) for (const [key, members] of nestable()) nest(key, members);
  for (const item of items) if (item.lead && to.has(item.lead)) to.set(item, to.get(item.lead)!);
  return { to, fresh: numbered([...fresh.values()], spots) };
}

const BY_TIME = new Set(['영수증과 청구서', '급여와 세금']);

/** 폴더 하나에 든 것을 무엇으로 또 나눌지. 나눌 것이 없는 폴더면 null. `among`은 그 안에 이미 있는 폴더다. */
function splitIn({ group, use, day }: Spot, split: Asked['split'], among: Spot[]): Asked['split'] | null {
  if (group) return group === 'image' || group === 'video' ? 'month' : group === 'document' ? 'topic' : null;
  // 돈에 관한 것은 언제 것인지로 찾고, 나머지는 무엇에 관한 것인지로 찾는다.
  if (use) return BY_TIME.has(use) ? 'month' : 'topic';
  if (day) return split === 'year' && !day.month ? 'topic' : null;
  // 사업 하나의 것은 언제 것인지로 찾는다. 안에서 다르게 나눠 왔으면 그대로 따른다.
  if (split === 'section') return among.some((one) => !one.day && !one.span && !one.vague && !isOlderFolder(one.label, '')) ? 'topic' : 'month';
  return 'use';
}

/** 폴더마다 번호를 붙여 왔으면 새 폴더도 다음 번호로 짓는다. */
function numbered(fresh: Fresh[], spots: Spot[]): Fresh[] {
  const used = spots.flatMap(({ number }) => number ?? []);
  if (used.length < 2 || used.length * 2 < spots.length) return fresh;
  let next = Math.max(...used.map(({ value }) => value));
  const { width, gap } = used[0]!;
  const top = fresh.filter(({ parent, key }) => !parent && !key.startsWith('+ask')).sort((a, b) => a.name.localeCompare(b.name, 'ko'));
  const names = new Map(top.map((one) => [one.key, `${String((next += 1)).padStart(width, '0')}${gap}${one.name}`]));
  return fresh.map((one) => ({ ...one, name: names.get(one.key) ?? one.name }));
}

/** 뜻 없는 이름의 폴더에 든 것을 보고 이름을 지어 준다. 섞여 있어서 한마디로 부를 수 없으면 null */
export function describe(items: Item[], { style, own, dayOf }: Pick<Asked, 'style' | 'own' | 'dayOf'>): { name: string; reason: string } | null {
  if (items.length < 2) return null;
  const common = commonOf(items.filter(telling), own);
  if (common && items.filter((item) => speaksOf(item, common.split(' '))).length >= items.length * 0.7) {
    const name = spelledIn(common, items.map((item) => item.name.text));
    return { name, reason: `든 것의 이름에 ‘${name}’` };
  }
  const uses = new Map<string, Use[]>();
  const groups = new Map<Group, Item[]>();
  for (const item of items) {
    if (item.use) gather(uses, item.use.name, item.use);
    if (item.group) gather(groups, item.group, item);
  }
  for (const list of uses.values()) if (list.length >= items.length * 0.7) return { name: useName(list), reason: `든 것이 ${useName(list)}` };
  for (const [group, members] of groups) {
    if (members.length < items.length * NEARLY_ALL) continue;
    const name = groupName(group, members.map(({ file }) => file.name));
    const months = new Set(members.map((item) => monthOf(dayOf(item))));
    const { year, month } = dayOf(members[0]!);
    // 사진은 언제 찍은 것인지가 곧 이름이다.
    return { name: months.size === 1 && (group === 'image' || group === 'video') ? `${writeDay({ year, month }, style.shape)}${style.gap}${name}` : name, reason: `든 것이 ${REASONS[group]}` };
  }
  return null;
}
