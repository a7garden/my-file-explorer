/**
 * 폴더 정리. 무엇이 있는지는 핵심이 읽어 주고, 어떻게 바꿀지는 여기서 짠다.
 * 읽은 것과 고친 것은 이 창의 메모리에만 있고, 정리하던 화면으로 돌아갈 길이 없어지면 함께 사라진다.
 */

import { create } from 'zustand';
import type { AppError, TidyDetail, TidyLook, Untidy } from '../bindings/core';
import { host, nextId, toAppError } from '../lib/host';
import { pathKey, samePath, serverOf } from '../lib/paths';
import { packed, unpacked } from '../lib/tidy/keep';
import type { Split } from '../lib/tidy/place';
import { FIRST_WISH, plan, type Facts, type Plan, type Scope, type Wish } from '../lib/tidy/plan';
import { alikeIn, dimIn, pathsOf } from '../lib/tidy/read';
import { isIdle, sayPlaces } from '../lib/tidy/rows';
import { pickOnly, withWay } from '../lib/tidy/ways';
import { connectionOf, core, placeName } from './core';
import { canSurvey } from './survey';
import { endTidy, useTabs, type Pane } from './tabs';
import { report } from './ui';

/** 휴대폰과 보기 전용으로 연결한 곳은 정리하지 않는다. 나머지 까닭은 둘러본 다음에 핵심이 알려 준다. */
export const canTidy = (path: string) => canSurvey(path) && serverOf(path) === null && !connectionOf(core(), path)?.readOnly;

export interface Tidying {
  root: string;
  /** 둘러보기 전이면 null */
  facts: Facts | null;
  /** 여기서는 정리하지 않는 까닭 */
  refused: Untidy | null;
  error: AppError | null;
  /** 파일 안에서 읽을 것을 얼마나 읽었는지. 1이면 다 읽어서 정리할 수 있다. */
  read: number;
  wish: Wish;
  /** 지난번에 이 폴더에 쓴 정리법으로 시작했는지 */
  recalled: boolean;
  /** 앞서 바랐던 것과, 되돌리기 전에 바랐던 것 */
  past: Wish[];
  future: Wish[];
  /** 접었거나 펼친 묶음의 열쇠. ‘그대로 두는 것’만 처음에 접혀 있다. */
  turned: readonly string[];
  /** 이름을 고치고 있는 줄이나 폴더 */
  editing: { path: string } | { key: string } | null;
}

/** 보는 모습. 고른 것과 달리 되돌리기에 들어가지 않는다. */
type Sight = Pick<Tidying, 'turned' | 'editing'>;

export const useTidy = create<Record<string, Tidying>>()(() => ({}));

export const tidyingAt = (all: Record<string, Tidying>, root: string | undefined): Tidying | undefined => (root === undefined ? undefined : all[pathKey(root)]);

const plans = new WeakMap<Facts, { wish: Wish; plan: Plan | null }>();

/** 짜다가 잘못되면 null. 그래도 화면은 그대로 있어서 다른 방법을 고를 수 있다. */
function drawUp(facts: Facts, wish: Wish): Plan | null {
  try {
    return plan(facts, wish);
  } catch (error) {
    console.error(error);
    return null;
  }
}

/** 본 것과 바라는 것이 그대로면 앞서 짠 것을 준다. */
export function planOf(facts: Facts, wish: Wish): Plan | null {
  const before = plans.get(facts);
  if (before?.wish === wish) return before.plan;
  const next = drawUp(facts, wish);
  plans.set(facts, { wish, plan: next });
  return next;
}

// ── 정리법마다의 결과 ─────────────────────────────────────────

/** 파일이 이보다 많으면 하나 셈하는 데도 화면이 멈칫한다. */
const MOST_FORESEEN = 1000;

const ends = new WeakMap<Facts, { base: string; says: Map<Split, string> }>();

/** 정리법만 빼고 바라는 것이 그대로면 앞서 셈한 것을 쓴다. */
function endsOf(facts: Facts, wish: Wish): Map<Split, string> {
  const base = JSON.stringify(withWay(wish, 'keep'));
  const before = ends.get(facts);
  if (before?.base === base) return before.says;
  const says = new Map<Split, string>();
  ends.set(facts, { base, says });
  return says;
}

/** 이 정리법이면 어느 폴더로 가는지. 아직 셈하지 않았으면 undefined */
export const endOf = (facts: Facts, wish: Wish, split: Split): string | undefined => endsOf(facts, wish).get(split);

/** 정리법마다 어느 폴더로 가는지 한가할 때 하나씩 셈해 두고, 다 셈하면 `done`을 부른다. 돌려주는 것을 부르면 그만둔다. */
export function foresee(facts: Facts, wish: Wish, splits: Split[], done: () => void): () => void {
  const says = endsOf(facts, wish);
  const left = splits.filter((split) => !says.has(split));
  if (!left.length || facts.look.files.length > MOST_FORESEEN) return () => {};
  let waiting = 0;
  const next = () => {
    const split = left.shift();
    if (!split) return done();
    const made = split === wish.split ? planOf(facts, wish) : drawUp(facts, withWay(wish, split));
    if (made) says.set(split, sayPlaces(made));
    waiting = requestIdleCallback(next);
  };
  waiting = requestIdleCallback(next);
  return () => cancelIdleCallback(waiting);
}

// ── 바라는 것 ─────────────────────────────────────────────────

const change = (key: string, next: Partial<Tidying>) => {
  const now = useTidy.getState()[key];
  if (now) useTidy.setState({ [key]: { ...now, ...next } });
};

export const lookTidy = (root: string, sight: Partial<Sight>) => change(pathKey(root), sight);

const MOST_PAST = 200;

/** 바라는 것을 고친다. 고친 것은 하나씩 되돌릴 수 있다. */
export function wishFor(root: string, next: (wish: Wish) => Wish) {
  const key = pathKey(root);
  const now = useTidy.getState()[key];
  if (!now) return;
  const wish = next(now.wish);
  if (wish === now.wish) return;
  change(key, { wish, past: [...now.past.slice(1 - MOST_PAST), now.wish], future: [] });
  if (wish.scope !== now.wish.scope) readMore(key);
}

/** 고른 것만 정리하도록 여는 자리에서 정해 둔 것 */
interface Aim {
  only: readonly string[] | null;
  /** 폴더도 골랐는지. 그러면 그 안의 파일까지 본다. */
  deeper: boolean;
}
const aims = new Map<string, Aim>();

/** 정리를 열기 전에 부른다. `only`는 `root`의 바로 안에 있는 것의 이름이고, null이면 모두다. */
export function aimTidy(root: string, only: readonly string[] | null, deeper = false) {
  const key = pathKey(root);
  const now = useTidy.getState()[key];
  if (!now) return void aims.set(key, { only, deeper });
  if (now.wish.only === null && only === null) return;
  // 고르기 전으로 되돌리면 고르지 않은 것까지 정리하게 되므로, 되돌리기는 여기서부터 새로 센다.
  change(key, { wish: pickOnly(now.wish, only, deeper), past: [], future: [] });
  readMore(key);
}

/** 지난번에 고른 것을 잊고 처음으로 돌아간다. */
export function forgetTidy(root: string) {
  void host.setTidyWish(root, null).catch(() => {});
  wishFor(root, ({ only, scope, hand }) => pickOnly({ ...FIRST_WISH, hand }, only, scope !== 'here'));
  change(pathKey(root), { recalled: false });
}

export function undoWish(root: string) {
  const key = pathKey(root);
  const { wish, past = [], future = [] } = useTidy.getState()[key] ?? {};
  const last = past.at(-1);
  if (!wish || !last) return;
  change(key, { wish: last, past: past.slice(0, -1), future: [wish, ...future] });
  if (last.scope !== wish.scope) readMore(key);
}

export function redoWish(root: string) {
  const key = pathKey(root);
  const { wish, past = [], future = [] } = useTidy.getState()[key] ?? {};
  const [next, ...rest] = future;
  if (!wish || !next) return;
  change(key, { wish: next, past: [...past, wish], future: rest });
  if (next.scope !== wish.scope) readMore(key);
}

/** 정리를 시키는 중인 폴더. 잇달아 눌러도 한 번만 시킨다. */
const applying = new Set<string>();

/** 보이는 대로 바꾼다. 시작하면 바뀌는 모습이 보이게 목록으로 돌아간다. */
export async function applyTidy(paneId: string, root: string) {
  const key = pathKey(root);
  const { facts, wish, read } = useTidy.getState()[key] ?? {};
  if (!facts || !wish || read !== 1 || applying.has(key)) return;
  const made = planOf(facts, wish);
  if (!made || isIdle(made)) return;
  applying.add(key);
  try {
    await host.tidy(root, made.steps);
    // 다음에 이 폴더를 정리할 때 다시 고르지 않아도 된다. '이 폴더 관례'는 실제로 따른 방법을 적어 두어,
    // 다시 열었을 때 같은 방법으로 시작하게 한다. 적어 두지 못했어도 정리는 된 것이다.
    if (!wish.only) void host.setTidyWish(root, packed({ ...wish, split: made.chosen })).catch(() => {});
    endTidy(paneId, true);
  } catch (error) {
    report(error);
  } finally {
    applying.delete(key);
  }
}

// ── 읽기 ──────────────────────────────────────────────────────

interface Session {
  root: string;
  /** 파일마다 안에서 읽은 것과, 비교해 본 것끼리의 결과. 크기나 고친 때가 바뀐 파일만 다시 읽는다. */
  details: Map<string, TidyDetail>;
  pairs: Map<string, string[][]>;
  /** 핵심에 시켜 둔 일 */
  tasks: Set<number>;
  /** 새로 읽기 시작할 때마다 늘어난다. */
  turn: number;
  /** 보고 있는 칸의 수 */
  seen: number;
  /** 아직 둘러본 적이 없어서, 지난번에 고른 것이 있는지 물어봐야 하는지 */
  starting: boolean;
  /** 안 보는 동안 바뀌어서 다시 둘러봐야 하는지 */
  stale: boolean;
  /** 마지막으로 둘러본 것. 둘러보는 중이면 null */
  looked: TidyLook | null;
  /** 어느 범위까지 읽어서 보여 주고 있는지 */
  scope: Scope | null;
  waking: number;
  leaving: number;
}

const sessions = new Map<string, Session>();

/** 다 읽을 때까지 이만큼은 기다렸다가 보여 준다. 잠깐 뒤에 바뀔 이름을 먼저 보여 주면 어수선하다. */
const PATIENCE = 700;
/** 그 뒤로는 이만큼마다 읽은 데까지 보여 준다. */
const PACE = 400;
/** 큰 폴더는 한 번 그리는 데도 오래 걸린다. 걸린 시간의 이만큼은 쉬어야 읽는 동안에도 누르거나 내려 볼 수 있다. */
const BREATH = 3;
/** 한 번에 읽어 달라고 하는 파일의 수와, 함께 시키는 일의 수 */
const CHUNK = 48;
const AT_ONCE = 3;
/** 파일 하나를 들여다보는 품. 비교하느라 읽는 바이트와 견준다. */
const PEEK = 256 << 10;
/** 떠난 뒤에도 이만큼은 읽어 둔 것을 둔다. */
const KEEP = 5 * 60_000;

const stamps = new WeakMap<TidyLook, string[]>();
function stampsOf(look: TidyLook): string[] {
  let list = stamps.get(look);
  if (!list) stamps.set(look, (list = pathsOf(look).map((path, at) => `${path}|${look.files[at]!.size}|${look.files[at]!.modified}`)));
  return list;
}

/** 읽어 둔 것을 모아 본 것으로 만든다. */
function gather(session: Session, look: TidyLook, scope: Scope): Facts {
  const marks = stampsOf(look);
  const details = new Map(marks.flatMap((mark, at) => {
    const detail = session.details.get(mark);
    return detail ? [[at, detail] as const] : [];
  }));
  const at = new Map(pathsOf(look).map((path, index) => [path, index]));
  const same = alikeIn(look, scope).flatMap((group) => session.pairs.get(group.map((one) => marks[one]).join('\n')) ?? []);
  return { name: placeName(core(), session.root), look, details, same: same.map((group) => group.map((path) => at.get(path)!)) };
}

const isSameLook = (a: TidyLook, b: TidyLook) => JSON.stringify(a) === JSON.stringify(b);

/** 새로 읽기 시작한다. 앞서 읽던 것은 그만둔다. 돌려주는 것은 그사이에 또 새로 시작했는지 알려 준다. */
function begin(session: Session): () => boolean {
  const turn = (session.turn += 1);
  for (const id of session.tasks) void host.cancel(id);
  session.tasks.clear();
  return () => session.turn === turn;
}

async function ask<T>(session: Session, task: (id: number) => Promise<T>): Promise<T> {
  const id = nextId();
  session.tasks.add(id);
  try {
    return await task(id);
  } finally {
    session.tasks.delete(id);
  }
}

/** 폴더를 둘러보고, 이름을 짓는 데 필요한 것을 읽는다. */
async function look(key: string) {
  const session = sessions.get(key);
  if (!session) return;
  session.stale = false;
  session.looked = null;
  const live = begin(session);
  try {
    const [seen, kept] = await Promise.all([
      ask(session, (id) => host.tidyLook(id, session.root)), session.starting ? host.tidyWish(session.root).catch(() => null) : null,
    ]);
    if (!live()) return;
    if (seen.refused) return change(key, { facts: null, refused: seen.refused, error: null, read: 1 });
    recall(key, session, kept);
    const before = useTidy.getState()[key]?.facts?.look;
    // 달라진 것이 없으면 읽어 둔 것을 그대로 쓴다.
    session.looked = before && isSameLook(before, seen) ? before : seen;
    await fill(key, session, session.looked, live);
  } catch (error) {
    if (live()) change(key, { facts: null, refused: null, error: toAppError(error), read: 0 });
  }
}

/** 처음 연 폴더면 지난번에 고른 것으로 시작한다. */
function recall(key: string, session: Session, kept: string | null) {
  if (!session.starting) return;
  session.starting = false;
  const last = kept === null ? null : unpacked(kept, FIRST_WISH);
  if (!last) return;
  const { wish } = useTidy.getState()[key]!;
  change(key, { recalled: true, wish: pickOnly(last, wish.only, wish.widened) });
}

/** 바라는 범위가 넓어졌으면 더 읽는다. 둘러보는 중이면 다 둘러본 다음에 그 범위로 읽는다. */
function readMore(key: string) {
  const session = sessions.get(key);
  if (!session?.looked) return;
  const live = begin(session);
  void fill(key, session, session.looked, live).catch((error) => live() && change(key, { error: toAppError(error), facts: null }));
}

async function fill(key: string, session: Session, seen: TidyLook, live: () => boolean) {
  const { scope } = useTidy.getState()[key]!.wish;
  const [paths, marks] = [pathsOf(seen), stampsOf(seen)];
  const dim = dimIn(seen, scope).filter((at) => !session.details.has(marks[at]!));
  const alike = alikeIn(seen, scope).filter((group) => !session.pairs.has(group.map((at) => marks[at]).join('\n')));
  const work: { weight: number; run: (id: number) => Promise<void> }[] = [];
  for (let from = 0; from < dim.length; from += CHUNK) {
    const part = dim.slice(from, from + CHUNK);
    work.push({
      weight: part.length * PEEK,
      run: async (id) => {
        const details = await host.tidyDetails(id, session.root, part.map((at) => paths[at]!));
        part.forEach((at, i) => session.details.set(marks[at]!, details[i]!));
      },
    });
  }
  for (const group of alike) {
    work.push({
      weight: group.length * (seen.files[group[0]!]!.size + (PEEK >> 2)),
      run: async (id) => void session.pairs.set(group.map((at) => marks[at]).join('\n'), await host.tidySame(id, session.root, group.map((at) => paths[at]!))),
    });
  }

  const total = work.reduce((sum, { weight }) => sum + weight, 0);
  let done = 0;
  const show = (read: number) => {
    session.scope = read === 1 ? scope : null;
    change(key, { facts: gather(session, seen, scope), refused: null, error: null, read });
  };
  // 다시 둘러봐도 그대로면 화면을 다시 그리지 않는다.
  if (!work.length && session.scope === scope && useTidy.getState()[key]!.facts?.look === seen) return change(key, { read: 1 });
  if (!work.length) return show(1);
  // 이미 보여 주던 것이 있으면 그것을 둔 채로 얼마나 읽었는지만 알린다.
  if (useTidy.getState()[key]!.facts) change(key, { read: 0 });
  let due = performance.now() + PATIENCE;
  const worker = async () => {
    for (let next = work.shift(); next; next = work.shift()) {
      await ask(session, next.run);
      if (!live()) return;
      done += next.weight;
      if (performance.now() < due || !work.length) continue;
      const from = performance.now();
      due = Infinity;
      show(Math.min(done / total, 0.99));
      // 화면은 여기서 나간 다음에 그려진다. 다 그린 다음부터 센다.
      setTimeout(() => (due = performance.now() + Math.max(PACE, BREATH * (performance.now() - from))));
    }
  };
  // 느린 파일 하나를 읽는 동안에도 정해진 때에는 보여 준다.
  const late = window.setTimeout(() => live() && !useTidy.getState()[key]?.facts && show(Math.min(done / total, 0.99)), PATIENCE);
  try {
    await Promise.all(Array.from({ length: AT_ONCE }, worker));
  } finally {
    clearTimeout(late);
  }
  if (live()) show(1);
}

// ── 보고 있는 칸 ──────────────────────────────────────────────

/** 이 칸이 정리한 모습을 보고 있는 동안. 돌려주는 것을 부르면 그만 본다. */
export function followTidying(root: string): () => void {
  const key = pathKey(root);
  let session = sessions.get(key);
  if (!session) {
    session = { root, details: new Map(), pairs: new Map(), tasks: new Set(), turn: 0, seen: 0, starting: !useTidy.getState()[key], stale: true, looked: null, scope: null, waking: 0, leaving: 0 };
    sessions.set(key, session);
    const { only, deeper }: Aim = aims.get(key) ?? { only: null, deeper: false };
    const wish = useTidy.getState()[key]?.wish ?? pickOnly(FIRST_WISH, only, deeper);
    aims.delete(key);
    useTidy.setState({
      [key]: { root, facts: null, refused: null, error: null, read: 0, wish, recalled: false, past: [], future: [], turned: [], editing: null },
    });
  }
  session.seen += 1;
  if (session.stale) void look(key);
  return () => void (session.seen -= 1);
}

/** 정리하던 폴더의 안이 바뀌었다. 잇달아 바뀔 때는 잠잠해진 다음에 한 번만 둘러본다. */
export function wakeTidying(dirs: string[]) {
  for (const [key, session] of sessions) {
    if (!dirs.some((dir) => samePath(dir, session.root))) continue;
    session.stale = true;
    clearTimeout(session.waking);
    session.waking = window.setTimeout(() => sessions.get(key) === session && session.seen > 0 && session.stale && void look(key), 500);
  }
}

/** 새로 고침을 눌렀다. */
export function lookAgain(root: string | undefined) {
  if (root !== undefined) void look(pathKey(root));
}

function forget(key: string) {
  const session = sessions.get(key);
  if (!session) return;
  begin(session);
  clearTimeout(session.waking);
  clearTimeout(session.leaving);
  sessions.delete(key);
  const { [key]: _, ...rest } = useTidy.getState();
  useTidy.setState(rest, true);
}

/** 오래 떠나 있으면 읽은 것만 버린다. 바랐던 것은 돌아왔을 때 그대로다. */
function rest(key: string) {
  const session = sessions.get(key);
  if (!session) return;
  begin(session);
  session.leaving = 0;
  session.stale = true;
  session.looked = null;
  session.details.clear();
  session.pairs.clear();
  change(key, { facts: null, read: 0 });
}

useTabs.subscribe(({ panes }, before) => {
  if (panes === before.panes || !sessions.size) return;
  const all: Pane[] = Object.values(panes);
  const rootsOf = (visits: { tidy?: string }[]) => new Set(visits.flatMap(({ tidy }) => (tidy === undefined ? [] : [pathKey(tidy)])));
  const used = rootsOf(all.map((pane) => pane.visits[pane.at]!));
  const passed = rootsOf(all.flatMap((pane) => pane.visits));
  for (const [key, session] of [...sessions]) {
    if (used.has(key)) {
      clearTimeout(session.leaving);
      session.leaving = 0;
    } else if (!passed.has(key)) forget(key);
    else session.leaving ||= window.setTimeout(rest, KEEP, key);
  }
});
