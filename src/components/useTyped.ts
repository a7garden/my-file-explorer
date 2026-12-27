import { useEffect, useRef, type FormEvent } from 'react';
import type { Entry } from '../bindings/core';
import { jamo, startsWith } from '../lib/hangul';

/** 이만큼 쉬었다가 치는 글자는 새 이름의 첫 글자다. */
const REST = 1000;
/** 도중에 끊은 한글은 이 안에 굳어서 들어온다. 화면이 바쁘면 조금 늦는다. */
const LATE = 300;

/** 글자로 찾아가기. 목록에서 이름의 앞을 치면 그 항목을 고른다. `input`은 친 글자를 받는 보이지 않는 칸이다. */
export function useTyped(entries: Entry[], cursor: string | null, choose: (index: number) => void) {
  const input = useRef<HTMLInputElement>(null);
  /** 마지막으로 찾아본 글자와, 그것으로 찾아간 항목 */
  const sought = useRef('');
  const found = useRef<string | null>(null);
  const clearing = useRef(0);
  const stopped = useRef(-Infinity);

  const stop = () => {
    clearTimeout(clearing.current);
    sought.current = '';
    if (!input.current?.value) return;
    // 쓰던 한글을 먼저 끝내야 다음 글자에 섞이지 않는다.
    const focused = document.activeElement === input.current;
    if (focused) input.current.blur();
    input.current.value = '';
    stopped.current = performance.now();
    if (focused) input.current.focus({ preventScroll: true });
  };
  // 화살표나 마우스로 다른 것을 고르면 치던 이름은 거기서 끝난다.
  useEffect(() => {
    if (cursor !== found.current) stop();
  }, [cursor]);

  const onInput = ({ currentTarget, nativeEvent }: FormEvent<HTMLInputElement>) => {
    const text = currentTarget.value;
    // 새로 친 한글은 늘 쓰는 중인 글자로 들어온다. 그렇지 않은 것은 방금 끊은 글자다.
    if (!(nativeEvent as InputEvent).isComposing && performance.now() - stopped.current < LATE && /[ㄱ-ㅣ가-힣]$/.test(text)) {
      currentTarget.value = '';
      return;
    }
    // 쓰던 한글이 굳으면 같은 글자가 한 번 더 온다.
    if (text === sought.current) return;
    const letters = [...jamo(text)];
    const erased = letters.length < jamo(sought.current).length;
    sought.current = text;
    clearTimeout(clearing.current);
    clearing.current = window.setTimeout(stop, REST);
    if (!text || !entries.length) return;
    const at = entries.findIndex((entry) => entry.path === cursor);
    // 같은 글자를 거듭 치면 그 글자로 시작하는 다음 항목으로 간다.
    const again = letters.length > 1 && letters.every((letter) => letter === letters[0]);
    const wanted = again && !entries.some((entry) => startsWith(entry.name, text)) ? letters[0]! : text;
    const from = !erased && (letters.length === 1 || wanted !== text) ? at + 1 : Math.max(at, 0);
    for (let i = 0; i < entries.length; i++) {
      const index = (from + i) % entries.length;
      const { name, path } = entries[index]!;
      if (!startsWith(name, wanted)) continue;
      found.current = path;
      return choose(index);
    }
  };

  /** 치던 이름에 쓰이는 키인지. 스페이스바는 빈칸으로 이어지는 이름이 있을 때만 그렇다. */
  const takes = (key: string) =>
    sought.current !== '' && (key === 'Backspace' || (key === 'Space' && entries.some((entry) => startsWith(entry.name, `${sought.current} `))));

  return { input, onInput, takes, stop };
}
