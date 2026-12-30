/** 폴더 정리의 칸 너비. 넓은 창에서도 지금 이름, 화살표, 새 이름, 까닭이 벌어지지 않게 붙여 놓고, 남는 자리는 오른쪽에 모은다. */

import { useMemo, useRef, type CSSProperties } from 'react';
import { fitMost } from '../../lib/columns';
import { fontOf, ruler } from '../../lib/measure';
import type { Section } from '../../lib/tidy/rows';

/** 글자의 앞뒤에 놓이는 여백, 아이콘, 화살표, 버튼을 더한 것. 차례로 지금 이름, 새 이름과 까닭, 폴더의 제목이다. styles/tidy.css와 같다. */
const [BY_NOW, BY_NEW, BY_TITLE] = [72, 76, 196];
/** 잰 것과 실제가 조금 달라도 잘리지 않게 두는 틈 */
const SLACK = 4;
/** ‘지금’이 차지할 수 있는 몫. 새 이름은 보통 더 길어서 ‘정리한 뒤’를 조금 더 넓게 둔다. */
const NOW = 0.45;
/** 이만큼도 남지 않으면 상자를 끝까지 넓힌다. 조금만 모자라면 어긋나 보인다. */
const SPARE = 48;

interface Halves {
  /** 접었거나 거른 것까지 모두 */
  sections: readonly Section[];
  /** 정리하는 폴더. 같은 폴더를 보는 동안에는 칸이 줄어들지 않는다. */
  root: string;
  width: number;
  scale: number;
  /** 새 이름의 옆에 까닭도 적는지 */
  noted: boolean;
}

/** `--half`는 정리한 뒤의 상자가 시작하는 곳, `--new`와 `--note`는 그 안의 칸, `--rest`는 상자의 오른쪽에 남는 너비다. */
export function useHalves({ sections, root, width, scale, noted }: Halves): CSSProperties {
  const last = useRef({ shape: '', now: 0, name: 0, note: 0, title: 0 });
  const needs = useMemo(() => {
    const measure = ruler(fontOf(document.body));
    const rows = sections.flatMap((section) => section.rows);
    const fit = (texts: string[], by: number, least: number, most: number) => fitMost(texts.map((text) => (measure(text) + by + SLACK) / scale), least, most) * scale;
    const next = {
      shape: `${root}|${scale}`,
      now: fit(rows.map(({ from, was }) => (from ? `${from} › ${was}` : was)), BY_NOW, 320, 560),
      name: fit(rows.flatMap(({ name }) => name ?? []), 0, 240, 480),
      note: fit(rows.flatMap(({ name, note }) => (name === null ? [] : note)), 0, 160, 320),
      title: sections.reduce((most, { title }) => Math.max(most, measure(title) * 1.05), 0) + BY_TITLE,
    };
    const before = last.current;
    if (before.shape === next.shape) for (const key of ['now', 'name', 'note', 'title'] as const) next[key] = Math.max(next[key], before[key]);
    return (last.current = next);
  }, [sections, root, scale]);
  const half = Math.round(Math.min(width * NOW, needs.now));
  const rest = noted ? Math.floor(width - half - Math.max(needs.name + needs.note + BY_NEW, needs.title)) : 0;
  return { '--half': `${half}px`, '--new': `${needs.name}px`, '--note': `${needs.note}px`, '--rest': `${rest < SPARE ? 0 : rest}px` } as CSSProperties;
}
