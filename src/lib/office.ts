/** 워드, PPT, 엑셀 엔진을 쓰는 데 함께 필요한 것 */

import { chartEx } from '@silurus/ooxml/chart-ex';
import { math } from '@silurus/ooxml/math';
import { threeD } from '@silurus/ooxml/three-d';
import { tiff } from '@silurus/ooxml/tiff';
import { LockedError } from './paged';

/** 푸는 일과 그리는 일은 엔진의 작업자에서 일어남. 글꼴은 이 컴퓨터의 것만 쓰고 내려받지 않음 */
const SHARED = { mode: 'worker', cjkFallback: 'kr', regionalFormat: 'ko-KR', math, threeD, chartEx, tiff } as const;

const codeOf = (error: unknown) => (typeof error === 'object' && error !== null && 'code' in error ? String(error.code) : '');
const LOCKED = ['encrypted', 'invalid-password', 'unsupported-encryption'];

interface Loaded {
  readonly mode: 'main' | 'worker';
  destroy(): void;
}

/**
 * 문서 열기. 옛 형식인지는 확장자가 아니라 파일을 보고 정하고, 그때 `legacy`를 읽어 옴
 * 엔진은 여는 도중에 그만둘 수 없어, 그사이 다른 파일로 넘어갔으면 열리는 대로 덮음
 */
export async function load<T extends Loaded, L>(
  open: (options: typeof SHARED & Partial<L>) => Promise<T>, legacy: () => Promise<L>, signal: AbortSignal,
): Promise<T> {
  const locked = (error: unknown): never => {
    throw LOCKED.includes(codeOf(error)) ? new LockedError() : error;
  };
  const doc = await open(SHARED as typeof SHARED & Partial<L>).catch(async (error: unknown) => {
    if (codeOf(error) !== 'legacy-binary-format') return locked(error);
    const old = await legacy();
    signal.throwIfAborted();
    return open({ ...SHARED, ...old }).catch(locked);
  });
  // 작업자를 쓰지 못하는 문서는 화면을 멈추게 하므로 열지 않음
  if (!signal.aborted && doc.mode === 'worker') return doc;
  doc.destroy();
  signal.throwIfAborted();
  throw new Error('작업자에서 열 수 없는 문서');
}

/**
 * 엔진이 적어 준 `normal 700 24px "맑은 고딕", …`에서 문서에 정해 둔 글꼴. 뒤의 것은 대신할 글꼴
 * 이 컴퓨터에서 찾아 쓴 글꼴에는 엔진이 따로 이름을 붙이므로 알아볼 것이 없음
 */
export const familyOf = (font: string) =>
  /px\s+(?:"([^"]+)"|([^",]+))/.exec(font)?.slice(1).find((name) => name && !name.startsWith('__ooxml_local_'))?.trim();

/** 그릴 수 없는 쪽이나 시트에 엔진이 대신 적는 말 */
export const BLANK = { title: '이 부분은 보여 줄 수 없습니다', detail: null };
