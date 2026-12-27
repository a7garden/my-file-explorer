import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { roll } from '../lib/motion';

/** 펼치고 접는 자리. 접는 동안에는 보던 것을 그대로 보여 주고, 다 접히면 치운다. 처음부터 펼쳐져 있으면 움직이지 않는다. */
export function Fold({ open, children }: { open: boolean; children: ReactNode }) {
  const [shown, setShown] = useState(open);
  const element = useRef<HTMLDivElement>(null);
  const last = useRef(children);
  const was = useRef(open);
  const moving = useRef<Animation | null>(null);
  if (open) last.current = children;
  if (open && !shown) setShown(true);

  useLayoutEffect(() => {
    if (was.current === open) return;
    was.current = open;
    // 접는 중에 다시 펼치면 지금 높이에서 이어 간다.
    const now = open && !moving.current ? 0 : element.current!.getBoundingClientRect().height;
    moving.current?.cancel();
    moving.current = roll(element.current!, open, now);
    const settle = () => {
      moving.current = null;
      if (!open) setShown(false);
    };
    // 움직임이 끝나면 높이가 도로 돌아온다. 그 장면을 그리기 전에 치워야, 접은 것이 한 번 번쩍이지 않는다.
    if (moving.current) moving.current.onfinish = () => flushSync(settle);
    else settle();
  }, [open]);

  if (!open && !shown) return null;
  return (
    <div ref={element} className="fold" inert={!open}>
      <div>{last.current}</div>
    </div>
  );
}
