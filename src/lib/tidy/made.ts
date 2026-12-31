/** 시험에서 쓰는, 핵심이 둘러본 것처럼 만든 폴더 */

import type { KeptFolder, TidyDetail, TidyLook, TidyPlan } from '../../bindings/core';
import { FIRST_WISH, type Facts, type Wish } from './plan';

export const DAY = 86_400_000;
export const START = new Date(2026, 10, 2, 9, 30).getTime();

export interface Made {
  size?: number;
  modified?: number;
  detail?: Partial<TidyDetail>;
  hidden?: boolean;
}
/** 경로마다 파일 하나. `/`로 끝나면 폴더이고, 값이 글자면 그대로 두는 까닭 */
export type Tree = Map<string, Made | KeptFolder | null>;

export const tree = (list: (string | [string, Made | KeptFolder])[]): Tree =>
  new Map(list.map((one, index) => {
    const [path, value] = typeof one === 'string' ? [one, null] : one;
    return [path, path.endsWith('/') ? value : { size: 1000 + index, modified: START + index * DAY * 0.7, ...(value as Made | null) }];
  }));

/** 바깥 폴더부터 늘어놓음 */
export function lookOf(all: Tree): { look: TidyLook; details: Map<number, TidyDetail>; paths: string[] } {
  const dirs = new Map<string, KeptFolder | null>([['', null]]);
  const parentOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')));
  const add = (path: string) => {
    if (dirs.has(path)) return;
    add(parentOf(path));
    dirs.set(path, null);
  };
  for (const [path, value] of all) {
    if (path.endsWith('/')) {
      add(path.slice(0, -1));
      dirs.set(path.slice(0, -1), value as KeptFolder | null);
    } else add(parentOf(path));
  }
  const depth = (path: string) => (path ? path.split('/').length : 0);
  const folders = [...dirs].sort(([a], [b]) => depth(a) - depth(b) || (a < b ? -1 : 1));
  const files = [...all].filter(([path]) => !path.endsWith('/'));
  const items = (dir: string) => files.filter(([path]) => parentOf(path) === dir).length + folders.filter(([path]) => path && parentOf(path) === dir).length;
  const index = new Map(folders.map(([path], at) => [path, at]));
  const sorted = files.sort(([a], [b]) => index.get(parentOf(a))! - index.get(parentOf(b))! || (a < b ? -1 : 1));
  const details = new Map(sorted.flatMap(([, value], at) => {
    const { detail } = value as Made;
    return detail ? [[at, { taken: null, filmed: null, title: null, lead: null, ...detail }] as const] : [];
  }));
  return {
    paths: sorted.map(([path]) => path), details,
    look: {
      folders: folders.map(([path, kept]) => ({ path, kept, items: kept ? 0 : items(path) })),
      files: sorted.map(([path, value]) => ({
        folder: index.get(parentOf(path))!, name: path.slice(path.lastIndexOf('/') + 1), size: (value as Made).size!, modified: (value as Made).modified!,
        hidden: (value as Made).hidden ?? false,
      })),
      refused: null, cut: false,
    },
  };
}

/** 크기가 같으면 똑같은 파일로 침 */
export function factsOf(all: Tree, name = '정리할 곳'): Facts & { paths: string[] } {
  const { look, details, paths } = lookOf(all);
  const bySize = new Map<number, number[]>();
  look.files.forEach(({ size }, at) => bySize.set(size, [...(bySize.get(size) ?? []), at]));
  return { name, look, details, paths, same: [...bySize.values()].filter((group) => group.length > 1) };
}

export const wish = (more: Partial<Wish> = {}): Wish => ({ ...FIRST_WISH, ...more });

/** 핵심이 하는 차례대로 해 봄. 덮어쓰거나 없는 것을 옮기면 시험이 실패함 */
export function apply(before: Tree, steps: TidyPlan): Tree {
  let all: Tree = new Map(before);
  const dirs = new Set<string>();
  const note = (path: string) => {
    for (let at = path.lastIndexOf('/'); at > 0; at = path.lastIndexOf('/', at - 1)) dirs.add(path.slice(0, at));
  };
  for (const path of all.keys()) note(path);
  const moveDir = (from: string, to: string) => {
    if (!dirs.has(from)) throw new Error(`없는 폴더를 옮긴다: ${from}`);
    if (dirs.has(to) || all.has(to)) throw new Error(`폴더를 덮어쓴다: ${from} → ${to}`);
    const goes = (path: string) => (path === from || path.startsWith(`${from}/`) ? to + path.slice(from.length) : path);
    all = new Map([...all].map(([path, value]) => [goes(path), value]));
    const list = [...dirs].map(goes);
    dirs.clear();
    for (const dir of list) dirs.add(dir);
  };
  for (const { path, same } of steps.copies) {
    if ((all.get(path) as Made).size !== (all.get(same) as Made).size) throw new Error(`다른 파일을 지운다: ${path}`);
    all.delete(path);
  }
  for (const dir of steps.folders) {
    if (dirs.has(dir) || all.has(dir)) throw new Error(`있는 폴더를 만든다: ${dir}`);
    if (dir.includes('/') && !dirs.has(dir.slice(0, dir.lastIndexOf('/')))) throw new Error(`들어갈 폴더가 없다: ${dir}`);
    dirs.add(dir);
  }
  const taken = steps.moves.map(({ from, to }) => {
    const value = all.get(from);
    if (!value) throw new Error(`없는 파일을 옮긴다: ${from}`);
    all.delete(from);
    return [to, value] as const;
  });
  const lowered = new Set([...all.keys()].map((path) => path.toLowerCase()));
  for (const [to, value] of taken) {
    if (lowered.has(to.toLowerCase())) throw new Error(`파일을 덮어쓴다: ${to}`);
    if (to.includes('/') && !dirs.has(to.slice(0, to.lastIndexOf('/')))) throw new Error(`들어갈 폴더가 없다: ${to}`);
    lowered.add(to.toLowerCase());
    all.set(to, value);
  }
  const done: [string, string][] = [];
  const now = (path: string) => done.reduce((at, [from, to]) => (at === from || at.startsWith(`${from}/`) ? to + at.slice(from.length) : at), path);
  const inside = (dir: string) => [...all.keys(), ...dirs].filter((path) => path.startsWith(`${dir}/`) && path !== `${dir}/`);
  for (const dir of steps.emptied) {
    if (inside(dir).some((path) => !/desktop\.ini$/.test(path))) throw new Error(`비지 않은 폴더를 없앤다: ${dir}`);
    for (const path of inside(dir)) all.delete(path);
    all.delete(`${dir}/`);
    dirs.delete(dir);
  }
  for (const { from, to } of steps.lifted) {
    if (inside(to).some((path) => path !== from && !path.startsWith(`${from}/`))) throw new Error(`다른 것이 든 폴더를 줄인다: ${to}`);
    all.delete(`${to}/`);
    // 안쪽 폴더를 비켜 두고, 바깥 폴더를 없앤 다음, 그 자리로 옮김
    moveDir(from, '\0');
    dirs.delete(to);
    moveDir('\0', to);
    done.push([from, to]);
  }
  for (const { from, to } of steps.renames) {
    const [here, there] = [now(from), now(to)];
    moveDir(here, there);
    done.push([here, there]);
  }
  for (const dir of dirs) if (!inside(dir).length) all.set(`${dir}/`, all.get(`${dir}/`) ?? null);
  for (const [path, kept] of [...all]) if (path.endsWith('/') && !kept && inside(path.slice(0, -1)).length) all.delete(path);
  return all;
}

/** 폴더의 모양을 알아보기 쉽게 적음. 실패했을 때 읽음 */
export const drawn = (all: Tree) => [...all.keys()].sort().join('\n');

/** 파일의 수. Windows가 만든 것은 세지 않음 */
export const filesIn = (all: Tree) => [...all.keys()].filter((path) => !path.endsWith('/') && !path.endsWith('desktop.ini')).length;
