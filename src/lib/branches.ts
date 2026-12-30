/** 한 번에 만들 폴더들. 주고받을 때는 안쪽 폴더를 `계약/견적서`처럼 적고, 화면에서는 한 줄씩 들여 쓴다. */

import { compareNames } from './sort';
import { problemIn } from './tidy/hand';

export interface Branch {
  id: number;
  name: string;
  /** 몇 겹 안에 있는지 */
  depth: number;
}

let made = 0;
const branch = (name: string, depth: number): Branch => ({ id: ++made, name, depth });

const partsOf = (path: string) => path.split(/[/\\]/).map((part) => part.trim()).filter(Boolean);

/** 그 폴더와 안에 든 것이 끝나는 자리 */
function endOf(branches: Branch[], at: number): number {
  const next = branches.findIndex(({ depth }, i) => i > at && depth <= branches[at]!.depth);
  return next < 0 ? branches.length : next;
}

/** `parent`의 안에 넣는다. 없으면 맨 바깥이다. 이미 있는 폴더를 적었으면 그 안에 이어서 넣는다. `id`는 맨 안쪽에 넣은 것 */
export function addBranch(branches: Branch[], parent: number | null, path: string): { branches: Branch[]; id: number } {
  const list = [...branches];
  let at = list.findIndex(({ id }) => id === parent);
  for (const name of partsOf(path)) {
    const depth = at < 0 ? 0 : list[at]!.depth + 1;
    const end = at < 0 ? list.length : endOf(list, at);
    const same = list.findIndex((one, i) => i > at && i < end && one.depth === depth && one.name.trim().toLowerCase() === name.toLowerCase());
    if (same < 0) list.splice(end, 0, branch(name, depth));
    at = same < 0 ? end : same;
  }
  return { branches: list, id: list[at]?.id ?? 0 };
}

/** 아직 이름이 없는 것을 `parent`의 안에 넣는다. */
export function addEmpty(branches: Branch[], parent: number): { branches: Branch[]; id: number } {
  const at = branches.findIndex(({ id }) => id === parent);
  const one = branch('', branches[at]!.depth + 1);
  const end = endOf(branches, at);
  return { branches: [...branches.slice(0, end), one, ...branches.slice(end)], id: one.id };
}

/** 안에 든 것까지 뺀다. */
export function dropBranch(branches: Branch[], id: number): Branch[] {
  const at = branches.findIndex((one) => one.id === id);
  return [...branches.slice(0, at), ...branches.slice(endOf(branches, at))];
}

/** `paths`를 폴더의 모양대로 늘어놓는다. 다른 폴더에서 가져온 것(`sorted`)은 이름 차례로 놓고, 사람이 적은 것은 적은 차례로 둔다. */
export function growBranches(paths: readonly string[], sorted = false): Branch[] {
  const list = sorted ? paths.map(partsOf).sort(compareParts).map((parts) => parts.join('/')) : paths;
  return list.reduce<Branch[]>((branches, path) => addBranch(branches, null, path).branches, []);
}

/** 윗폴더부터 하나씩 견준다. */
function compareParts(a: string[], b: string[]): number {
  const at = a.findIndex((part, i) => part !== b[i]);
  if (at < 0) return a.length - b.length;
  return b[at] === undefined ? 1 : compareNames(a[at]!, b[at]);
}

/** 적어서 주고받는 모양으로. 이름을 적지 않은 것은 뺀다. */
export function writeBranches(branches: Branch[]): string[] {
  const above: string[] = [];
  return branches.flatMap(({ name, depth }) => {
    above.length = depth;
    above.push(name.trim());
    return name.trim() ? [above.join('/')] : [];
  });
}

/** 이대로는 만들 수 없는 첫 줄과 그 까닭. 비워 둔 줄은 만들지 않으면 그만이지만, 안에 든 것이 있으면 이름이 있어야 한다. */
export function wrongBranch(branches: Branch[]): { id: number; text: string } | null {
  for (const [i, { id, name }] of branches.entries()) {
    const parts = partsOf(name);
    const text = parts.length ? parts.map(problemIn).find((problem) => problem !== null) : endOf(branches, i) > i + 1 && problemIn('');
    if (text) return { id, text };
  }
  return null;
}
