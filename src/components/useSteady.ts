import { useEffect, useRef, useState } from 'react';
import { inOrderOf } from '../lib/sizes';

/** 세는 동안 이만큼마다 줄의 차례를 다시 정함 */
const PACE = 1000;
/** 마우스를 쓴 지 이만큼 지나야 줄을 옮김 */
const CALM = 700;

/**
 * 크기가 계속 바뀌는 동안에도 누르려는 줄이 달아나지 않게 함
 * 적힌 것은 바로 고치고, 줄의 차례는 마우스를 쓰지 않을 때만 뜸하게 바꿈
 * - `shape`: 정렬처럼 사용자가 정한 것. 달라지면 바로 새 차례로 놓음
 * - `keyOf`: 내용이 바뀌어도 같은 것인지 알아보는 데 씀
 * - `moved`: 목록 위에서 마우스를 움직이거나 누를 때마다 부름
 */
export function useSteady<T>(
  sorted: T[], on: boolean, counting: boolean, shape: string, keyOf: (one: T) => unknown,
): { entries: T[]; moved: () => void } {
  const [, redraw] = useState(0);
  const last = useRef({ shape, sorted, entries: sorted, calm: false, moved: 0 });
  const now = last.current;
  if (now.sorted !== sorted || now.shape !== shape || now.calm) {
    const kept = on && now.shape === shape && !now.calm ? inOrderOf(now.entries, sorted, keyOf) : sorted;
    const entries = kept.every((entry, i) => entry === sorted[i]) ? sorted : kept;
    Object.assign(now, { shape, sorted, entries, calm: false });
  }
  const settled = now.entries === sorted;
  useEffect(() => {
    if (settled) return;
    const timer = setInterval(() => {
      if (performance.now() - now.moved < CALM) return;
      now.calm = true;
      redraw((n) => n + 1);
    }, counting ? PACE : CALM / 2);
    return () => clearInterval(timer);
  }, [settled, counting]);
  return { entries: now.entries, moved: () => void (now.moved = performance.now()) };
}
