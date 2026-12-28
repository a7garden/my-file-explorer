/** 압축 풀기와 압축하기. 무엇을 어디에 할지 정해서 핵심에 시킨다. */

import { isLocked } from './actions';
import { host, toAppError } from './lib/host';
import { parentOf } from './lib/paths';
import { archiveOf } from './state/archives';
import { openDialog, report } from './state/ui';

/** 고른 폴더에는 쓸 수 없다는 뜻의 문제 */
export const isClosed = (code: string) => code === 'accessDenied' || code === 'readOnly';

/**
 * `make`로 원본의 옆에 만든다. 거기에 쓸 수 없으면 만들 폴더를 물어서 거기에 만든다. `dest`는 이미 고른 폴더다.
 */
export async function besideOr(paths: string[], dest: string | null, words: { body: string; action: string }, make: (dest: string | null) => Promise<void>): Promise<void> {
  const askFolder = () => openDialog({
    kind: 'pickFolder', title: '이 폴더에는 쓸 수 없습니다', ...words, start: null, done: (to) => void besideOr(paths, to, words, make),
  });
  // 보기 전용으로 연결한 곳에는 만들 수 없다. 고치게 할지 묻는 대신 만들 곳을 묻는다.
  if (dest === null && paths.some((path) => isLocked(path))) return askFolder();
  try {
    await make(dest);
  } catch (error) {
    if (isClosed(toAppError(error).code)) askFolder();
    else report(error);
  }
}

/**
 * 압축 파일을 저마다 제 옆에 푼다. `dest`를 골랐으면 모두 그 폴더에 푼다. 비밀번호나 다른 폴더를 물어야 하면, 답을 받을 때까지
 * 아무것도 풀지 않는다.
 */
export async function unpack(paths: string[], dest: string | null = null): Promise<void> {
  // 압축 파일 안에 든 압축 파일은 옆에 풀 자리가 없다.
  const packed = paths.map(archiveOf).find((archive) => archive !== null);
  if (dest === null && packed) return chooseWhereToUnpack(paths, parentOf(packed));
  await besideOr(paths, dest, { body: '압축을 풀 폴더를 골라 주세요', action: '압축 풀기' }, (to) => host.unpack(paths, to));
}

export const chooseWhereToUnpack = (paths: string[], start: string | null) => openDialog({
  kind: 'pickFolder', title: '어디에 풀까요?', action: '압축 풀기', start, done: (dest) => void unpack(paths, dest),
});

/** 이름과 만들 곳을 미리 적은 창을 띄운다. */
export async function askPack(paths: string[]) {
  try {
    openDialog({ kind: 'pack', paths, plan: await host.planPack(paths, null), name: null, password: null });
  } catch (error) {
    report(error);
  }
}
