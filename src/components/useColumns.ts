import { useMemo, useRef } from 'react';
import type { Entry, ViewMode } from '../bindings/core';
import { fitWidth, NAME_ROOM, nameWidth, wholeName } from '../lib/columns';
import { fontOf, ruler } from '../lib/measure';
import type { Group } from '../lib/sort';
import type { Unfolded } from '../lib/unfold';
import type { ListColumn } from './FileRow';

/** 이름 앞뒤에 놓이는 것. 아이콘과 그 옆의 틈, 옆 열과의 틈이다. styles/list.css와 같다. */
export const BESIDE = 16 + 8 + 12;
const CHECK = 16 + 8;
/** 트리에서 펼치는 화살표와 한 단계 */
const TWIST = 24;
const DEPTH = 20;
/** 잰 것과 실제가 조금 달라도 잘리지 않게 두는 틈 */
const SLACK = 4;

/** 자리가 모자라면 종류부터 숨기고 이름, 날짜, 크기를 남긴다. 그래도 모자라면 날짜를 좁힌다. 남으면 위치를 다 보인다. */
function fitColumns(columns: ListColumn[], room: number, scale: number, name: number, where: number): ListColumn[] {
  const left = (list: ListColumn[]) => room - 48 - list.reduce((sum, column) => sum + column.width * scale, 0);
  let list = columns;
  for (const [key, wanted] of [['kind', 240], ['where', 240], ['created', 240]] as const) {
    if (left(list) < wanted * scale) list = list.filter((column) => column.key !== key);
  }
  if (left(list) < 220 * scale) {
    list = list.map((column) => (column.width > 100 ? { ...column, width: 100 } : column));
  }
  for (const key of ['size', 'modified', 'created', 'where'] as const) {
    if (left(list) < 120 * scale) list = list.filter((column) => column.key !== key || column.share);
  }
  // 용량을 볼 때는 크기를 끝까지 남긴다. 막대부터 뺀다.
  if (left(list) < 120 * scale) list = list.map((column) => (column.share ? { ...column, width: 72, share: undefined } : column));
  const spare = left(list) / scale - name;
  if (spare < 1) return list;
  return list.map((column) => (column.key === 'where' ? { ...column, width: Math.round(Math.max(column.width, Math.min(where, column.width + spare))) } : column));
}

/** 너비가 바뀌는 동안에도 열이 그대로면 앞의 것을 준다. 새것을 주면 줄마다 다시 그린다. */
function useKept(now: ListColumn[]): ListColumn[] {
  const last = useRef(now);
  const same = last.current.length === now.length
    && now.every((one, i) => (['key', 'label', 'width', 'text', 'share'] as const).every((part) => one[part] === last.current[i]![part]));
  if (!same) last.current = now;
  return last.current;
}

interface Measured<T> {
  text: (one: T) => string;
  beside: (one: T) => number;
  font: string;
  /** 글자 하나가 차지하는 가장 넓은 너비 */
  em: number;
}

/** 지금까지 나온 것 가운데 가장 넓은 것. 걸러서 보거나 긴 이름이 없어져도 열이 되돌아오지 않게, 이 목록을 보는 동안에는 줄이지 않는다. */
function useWidest<T>(groups: readonly { entries: readonly T[] }[] | null, shape: string, { text, beside, font, em }: Measured<T>): number {
  const last = useRef({ shape, most: 0 });
  return useMemo(() => {
    let most = last.current.shape === shape ? last.current.most : 0;
    const measure = ruler(font);
    for (const { entries } of groups ?? []) {
      for (const entry of entries) {
        const [seen, more] = [text(entry), beside(entry)];
        // 다 넓은 글자여도 넘지 않는 것은 재지 않는다. 대부분이 여기서 걸러진다.
        if (seen.length * em + more > most) most = Math.max(most, measure(seen) + more);
      }
    }
    last.current = { shape, most };
    return most;
  }, [groups, shape, text]);
}

/** 열 제목이 없는 목록의 이름 칸. `beside`는 이름의 앞뒤에 놓이는 것의 너비다. 홈의 최근 파일, 디스크 정리, 압축 파일의 미리보기에서 쓴다. */
export function useNameWidth<T>(
  entries: readonly T[], text: (one: T) => string, beside: (one: T) => number, scale: number, [least, most] = NAME_ROOM,
): number {
  const font = useMemo(() => fontOf(document.body), [scale]);
  const groups = useMemo(() => [{ entries }], [entries]);
  return fitWidth(useWidest(groups, `${scale}`, { text, font, em: 13 * scale, beside: (one) => beside(one) + SLACK }) / scale, least, most);
}

interface Table {
  mode: ViewMode;
  columns: ListColumn[];
  /** 접어 둔 묶음에 든 것까지 */
  groups: Group[];
  nodes: Unfolded['nodes'] | undefined;
  /** 손수 정해 둔 이름 칸의 너비 */
  own: number | undefined;
  room: number;
  scale: number;
  checkbox: boolean;
}

const nameOf = (entry: Entry) => entry.name;
const nothing = () => '';

interface Fitted {
  columns: ListColumn[];
  /** 자리가 넉넉할 때 이름 칸의 너비 */
  name: number;
  /** 유난히 긴 이름이 잘려 있으면, 그것까지 다 보이는 너비 */
  whole: number | null;
}

/**
 * 목록에 놓을 열과 이름 칸의 너비. 이름 칸은 가장 긴 이름에 맞춰서, 날짜와 크기가 이름 바로 옆에 붙는다.
 * 남는 너비를 이름에 다 주면 넓은 창에서는 이름과 날짜가 양 끝으로 벌어져 한 줄로 읽기 어렵다.
 */
export function useColumns({ mode, columns, groups, nodes, own, room, scale, checkbox }: Table): Fitted {
  const [tree, lines] = [mode === 'tree', mode === 'content'];
  const on = tree || lines || mode === 'details';
  const [font, small] = useMemo(() => {
    const now = fontOf(document.body);
    return [now, now.replace(/[\d.]+px/, `${12 * scale}px`)];
  }, [scale]);
  const beside = SLACK + (lines ? 0 : BESIDE + (checkbox ? CHECK : 0) + (tree ? TWIST * scale : 0));
  const widest = useWidest(on ? groups : null, `${mode} ${scale} ${checkbox}`, {
    text: nameOf, font, em: 13 * scale,
    beside: tree ? ({ path }) => beside + (nodes?.get(path)?.depth ?? 0) * DEPTH * scale : () => beside,
  });
  const place = columns.find((column) => column.key === 'where');
  const where = useWidest(place && on ? groups : null, `${scale}`, { text: place?.text ?? nothing, font: small, em: 12 * scale, beside: () => 12 + SLACK });
  const [usual, all] = [nameWidth(widest / scale, tree), wholeName(widest / scale, tree)];
  const name = own ?? usual;
  const fitted = useMemo(() => fitColumns(columns, room, scale, name, where / scale), [columns, room, scale, name, where]);
  return { columns: useKept(fitted), name, whole: all > usual && name !== all ? all : null };
}
