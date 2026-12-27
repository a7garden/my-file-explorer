/** 엑셀 통합 문서를 연다. 시트를 그리는 일은 엔진이 하고, 찾기와 고른 칸으로 하는 일은 `cells.ts`에 있다. */

import { XlsxWorkbook } from '@silurus/ooxml/xlsx';
import type { Entry } from '../bindings/core';
import { show } from './bitmap';
import { forget, markOf, share } from './held';
import { wholeFile } from './host';
import { BLANK, load } from './office';
import { extOf } from './paths';

/** 한국어 엑셀은 날짜를 2026-03-02로, mmm과 ddd를 Mar와 Mon으로 보여 준다. ko-KR은 ‘2026. 3. 2.’와 ‘3월’이라 맞는 것을 빌린다. */
const DATES = 'en-CA';

async function open({ path, size }: Entry, signal: AbortSignal): Promise<XlsxWorkbook> {
  if (extOf(path) === 'xlsb') throw new Error('엔진이 모르는 형식');
  const file = await wholeFile(path, size, signal);
  signal.throwIfAborted();
  const book = await load(
    (options) => XlsxWorkbook.load(file, { ...options, regionalFormat: DATES }),
    async () => ({ legacyXls: (await import('@silurus/ooxml-legacy-office/xls')).legacyXls }), signal,
  );
  signal.addEventListener('abort', () => book.destroy());
  return book;
}

/** 다른 곳에서 보고 있거나 방금까지 본 문서이면 그것을 함께 쓴다. `signal`을 그만두면 다 본 것이다. */
export const openBook = (entry: Entry, signal: AbortSignal) => share(markOf(entry), (life) => open(entry, life), signal);

/** 작은 그림에 넣을 줄과 열. 이보다 많아도 그림 밖으로 나간다. */
const CORNER = { row: 1, col: 1, rows: 80, cols: 40 };

interface Corner {
  width: number;
  height: number;
  /** 100%일 때를 1로 한 배율 */
  scale: number;
  /** 화면의 한 점에 넣을 픽셀 수 */
  dense: number;
}

/** 처음 보이는 시트의 왼쪽 위만 그린다. `once`이면 다시 볼 일이 없는 것이라, 그리고 나서 바로 덮는다. */
export async function drawCorner(entry: Entry, { width, height, scale, dense }: Corner, signal: AbortSignal, once = false) {
  const stop = new AbortController();
  const until = AbortSignal.any([signal, stop.signal]);
  try {
    const book = await (once ? open(entry, until) : openBook(entry, until));
    const sheet = Math.max(0, book.sheetNames.findIndex((_, i) => !book.isHidden(i)));
    const picture = await book.renderViewportToBitmap(sheet, CORNER, { width, height, dpr: dense, cellScale: scale, errorPlaceholder: BLANK });
    const canvas = document.createElement('canvas');
    show(picture, canvas, signal);
    return canvas;
  } catch (error) {
    if (!signal.aborted && !once) forget();
    throw error;
  } finally {
    stop.abort();
  }
}
