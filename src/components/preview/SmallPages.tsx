/** 쪽을 작게 그린 그림. 문서 옆의 축소판과, 쪽을 고르는 창이 함께 쓴다. */

import { useEffect, useMemo, useRef } from 'react';
import type { Paged } from '../../lib/paged';

/** 그림의 너비 */
export const PAGE_WIDTH = 112;
/** 그려 둔 그림의 수. 다시 올라가도 새로 그리지 않는다. */
const KEPT = 200;

type Draw = (page: number, signal: AbortSignal) => Promise<HTMLCanvasElement>;

/** 다른 것을 보는 데 방해되지 않게 한 장씩 그린다. */
export function useSmallPages(doc: Paged, edition: number): Draw {
  const kept = useMemo(() => new Map<number, HTMLCanvasElement>(), [doc, edition]);
  const line = useRef(Promise.resolve());
  return (page, signal) => {
    const ready = kept.get(page);
    if (ready) return Promise.resolve(ready);
    const work = line.current.then(async () => {
      signal.throwIfAborted();
      const canvas = document.createElement('canvas');
      const { width } = await doc.size(page);
      await doc.draw(page, canvas, (PAGE_WIDTH / width) * window.devicePixelRatio, signal);
      kept.set(page, canvas);
      if (kept.size > KEPT) kept.delete(kept.keys().next().value!);
      return canvas;
    });
    line.current = work.then(() => {}, () => {});
    return work;
  };
}

interface Props {
  page: number;
  /** 바뀌면 다시 그린다. */
  edition: number;
  height: number;
  hidden?: boolean;
  draw: Draw;
}

export function SmallPage({ page, edition, height, hidden, draw }: Props) {
  const paper = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const stop = new AbortController();
    draw(page, stop.signal).then((canvas) => stop.signal.aborted || paper.current?.replaceChildren(canvas), () => {});
    return () => stop.abort();
  }, [edition]);
  return <span ref={paper} className="thumb-paper" data-hidden={hidden || undefined} style={{ width: PAGE_WIDTH, height }} />;
}
