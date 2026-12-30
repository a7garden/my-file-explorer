/** 사진 변환, PDF로 묶기, PDF 쪽 빼내기. 늘 새 파일을 만들고 원본은 그대로 둔다. */

import type { Entry, PictureFormat } from './bindings/core';
import { host, toAppError } from './lib/host';
import { explainPreview } from './lib/messages';
import { LockedError, SealedError, type Paged } from './lib/paged';
import { openPaper } from './lib/papers';
import { compareNames } from './lib/sort';
import { notify, openDialog, report } from './state/ui';
import { besideOr } from './zip';

export interface PictureWish {
  format: PictureFormat;
  /** 긴 쪽의 길이. 없으면 원래 크기다. */
  longest: number | null;
}

export const convertPictures = (paths: string[], { format, longest }: PictureWish) =>
  besideOr(paths, null, { body: '바꾼 사진을 둘 폴더를 골라 주세요', action: '변환' }, (dest) => host.convertPictures(paths, format, longest, dest));

/** 사진과 PDF를 묶는 창을 띄운다. 찍은 차례대로 이름이 붙으므로, 목록을 어떻게 놓고 보던 이름 차례로 시작한다. */
export async function askMerge(entries: Entry[]) {
  const order = [...entries].sort((a, b) => compareNames(a.name.normalize('NFC'), b.name.normalize('NFC')));
  const paths = order.map(({ path }) => path);
  try {
    openDialog({ kind: 'merge', paths, order, turns: {}, per: 1, plan: await host.planMerge(paths, null), name: null });
  } catch (error) {
    report(error);
  }
}

/** 쪽을 빼낼 문서를 연다. 고치지 못하게 막아 둔 것이면 쪽을 다 고른 다음이 아니라 여기서 그만둔다. */
export async function openPages(entry: Entry, signal: AbortSignal, failed?: (error: unknown) => void): Promise<Paged> {
  const doc = await openPaper('pdf', entry, signal, failed);
  if (await doc.isSealed?.()) throw new SealedError();
  return doc;
}

/** 문서를 여는 데 이보다 오래 걸리면 창을 먼저 띄우고 거기서 기다린다. */
const SOON = 700;

/** PDF에서 빼낼 쪽을 고르는 창을 띄운다. 열 수 없는 문서면 빈 창을 띄우는 대신 까닭을 알린다. */
export async function askPages(entry: Entry) {
  const paths = [entry.path];
  const stop = new AbortController();
  // 여기서 연 문서를 창이 이어서 쓴다.
  const opening = openPages(entry, stop.signal).finally(() => stop.abort());
  opening.catch(() => {});
  try {
    const [plan] = await Promise.all([host.planMerge(paths, null), Promise.race([opening, new Promise((done) => setTimeout(done, SOON))])]);
    openDialog({ kind: 'extract', paths, entry, pages: '', plan, name: null });
  } catch (error) {
    notify(whyNoPages(error));
  }
}

/** 쪽을 빼낼 수 없는 까닭 */
export function whyNoPages(error: unknown): string {
  const why = error instanceof LockedError ? '암호가 걸려 있어' : error instanceof SealedError ? '고치지 못하게 막아 둔 문서라' : null;
  return why === null ? explainPreview(toAppError(error)) : `${why} 쪽을 빼낼 수 없습니다`;
}
