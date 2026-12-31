import { useEffect, useRef, type RefObject } from 'react';

/**
 * 떠 있는 것의 바깥을 누르면 그 순간에 `leave`를 부름. `except`는 스스로 여닫는 바깥 것의 선택자
 * 누름을 더 알리지 않는 곳과 막힌 버튼이 있어서 누구보다 먼저 들음
 */
export function useOutside(box: RefObject<Element | null>, leave: (event: PointerEvent) => void, except?: string) {
  const latest = useRef(leave);
  latest.current = leave;
  useEffect(() => {
    const press = (event: PointerEvent) => {
      const target = event.target as Element;
      if (!box.current?.contains(target) && !(except && target.closest?.(except))) latest.current(event);
    };
    window.addEventListener('pointerdown', press, true);
    return () => window.removeEventListener('pointerdown', press, true);
  }, [except]);
}

/** 다른 프로그램을 눌렀거나 창의 크기를 바꾸기 시작하면 부름. 메뉴가 엉뚱한 자리에 남지 않음 */
export function useWindowLeft(leave: () => void) {
  const latest = useRef(leave);
  latest.current = leave;
  useEffect(() => {
    const gone = (event: Event) => event.target === window && latest.current();
    for (const type of ['blur', 'resize']) window.addEventListener(type, gone);
    return () => {
      for (const type of ['blur', 'resize']) window.removeEventListener(type, gone);
    };
  }, []);
}
