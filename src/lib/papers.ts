/** 쪽으로 나뉜 문서를 형식에 맞는 엔진으로 열기. 엔진은 그 형식을 처음 볼 때 읽어 옴 */

import type { Entry } from '../bindings/core';
import { glance, markOf, share } from './held';
import { isAppError } from './host';
import { LockedError, type Paged } from './paged';
import type { ViewerKind } from './preview';

/** `signal`을 그만두면 문서를 덮음. `failed`는 다 연 다음에 더 읽지 못하게 되었을 때 부름 */
type OpenPaper = (path: string, size: number, signal: AbortSignal, failed: (error: unknown) => void) => Promise<Paged>;

const OPENERS = {
  pdf: async (...args) => (await import('./pdf')).openPdf(...args),
  hwp: async (...args) => (await import('./hwp')).openHwp(...args),
  word: async (path, size, signal) => (await import('./word')).openWord(path, size, signal),
  slides: async (path, size, signal) => (await import('./slides')).openSlides(path, size, signal),
} satisfies Partial<Record<ViewerKind, OpenPaper>>;

export type PaperKind = keyof typeof OPENERS;
export const isPaper = (kind: ViewerKind): kind is PaperKind => kind in OPENERS;

/** 다른 곳에서 보고 있거나 방금까지 본 문서이면 함께 씀. `signal`을 그만두면 다 본 것 */
export const openPaper = (kind: PaperKind, entry: Entry, signal: AbortSignal, failed?: (error: unknown) => void) =>
  share(markOf(entry), (life, broken) => OPENERS[kind](entry.path, entry.size, life, broken), signal, failed);

/** 엔진이 `error`로 열지 못한 문서에서 글이라도 꺼내 볼지. 읽지 못했거나 암호가 걸렸으면 소용없음 */
export const mayHaveWords = (kind: PaperKind, error: unknown) =>
  (kind === 'word' || kind === 'slides') && !isAppError(error) && !(error instanceof LockedError);

/**
 * 첫 쪽만 그림. `scaleOf`는 100%일 때의 크기를 받아 배율을 정함
 * `once`면 다시 볼 일이 없어 그리고 나서 바로 덮음
 */
export const drawFirst = (
  kind: PaperKind, entry: Entry, scaleOf: (width: number, height: number) => number, signal: AbortSignal, once = false,
) => glance(async (until) => {
  const doc = await (once ? OPENERS[kind](entry.path, entry.size, until, () => {}) : openPaper(kind, entry, until));
  const { width, height } = await doc.size(0);
  const canvas = document.createElement('canvas');
  await doc.draw(0, canvas, scaleOf(width, height), signal);
  return canvas;
}, signal, once);
