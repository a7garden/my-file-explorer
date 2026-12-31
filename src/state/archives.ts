/**
 * 폴더처럼 연 압축 파일. `C:\자료.zip\사진`처럼 이어 적은 경로를 씀
 * 그 안의 것은 보고 꺼낼 수만 있어서, 바꾸는 일을 내기 전에 여기에 물어봄
 */

import type { Entry } from '../bindings/core';
import { host } from '../lib/host';
import { ARCHIVES, isArchive } from '../lib/kinds';
import { isInside, nameOf, onServer, parentOf, pathKey } from '../lib/paths';

/** 이름만 `자료.zip`인 폴더. 드물어서, 보이는 대로 적어 두고 나머지는 압축 파일로 봄 */
const folders = new Set<string>();

/** 대부분의 경로는 여기서 끝남 */
const HINT = new RegExp(`${ARCHIVES}([\\\\/]|$)`, 'i');

const isPacked = (path: string) => isArchive(nameOf(path)) && !folders.has(pathKey(path));

/** 이 폴더가 든 압축 파일. 압축 파일 안의 압축 파일이면 바깥의 것. 서버의 것은 폴더처럼 열지 않음 */
export function archiveAt(dir: string): string | null {
  if (!HINT.test(dir) || onServer(dir)) return null;
  let found: string | null = null;
  for (let at: string | null = dir; at !== null; at = parentOf(at)) if (isPacked(at)) found = at;
  return found;
}

/** 이 파일이나 폴더가 압축 파일 안에 있으면 그 압축 파일 */
export function archiveOf(path: string): string | null {
  const parent = HINT.test(path) ? parentOf(path) : null;
  return parent === null ? null : archiveAt(parent);
}

export const isPackedIn = (paths: string[]) => paths.some((path) => archiveOf(path) !== null);

const learn = (path: string, isFolder: boolean) => void (isFolder ? folders.add(pathKey(path)) : folders.delete(pathKey(path)));

/** 목록에 나온 것 가운데 이름이 압축 파일 같은 것이 정말 파일인지 적어 둠 */
export function noteEntries(entries: Entry[]) {
  for (const { name, path, isDir } of entries) if (isArchive(name)) learn(path, isDir);
}

/** 목록에서 본 적이 없는 곳을 바로 열 때, 경로에 낀 이름이 압축 파일인지 폴더인지 물어봄 */
export async function askArchive(dir: string): Promise<void> {
  if (!HINT.test(dir) || onServer(dir)) return;
  const real = await host.archiveAbove(dir).catch(() => undefined);
  if (real === undefined) return;
  for (let at: string | null = dir; at !== null; at = parentOf(at)) {
    if (isArchive(nameOf(at))) learn(at, real === null || !isInside(at, real));
  }
}
