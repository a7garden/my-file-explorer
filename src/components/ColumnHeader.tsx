import { ChevronsDownUp, ChevronsUpDown, ChevronUp } from 'lucide-react';
import type { PointerEvent } from 'react';
import type { FolderView, SortKey } from '../bindings/core';
import { moveEdge, type Widths } from '../lib/columns';
import { textScale } from '../state/scale';
import type { ListColumn } from './FileRow';
import { IconButton } from './parts';

interface Props {
  view: FolderView;
  columns: ListColumn[];
  /** 자리가 넉넉할 때 이름 칸의 너비와, 유난히 긴 이름이 잘려 있으면 그것까지 다 보이는 너비 */
  name: number;
  whole: number | null;
  /** 트리로 볼 때, 하나라도 펼쳐 두었는지와 한꺼번에 펼치고 접는 일 */
  folds?: { any: boolean; toggle: () => void };
  onSort: (key: SortKey) => void;
  onResize?: (widths: Widths) => void;
}

/** 열 제목. 누르면 정렬하고, 열 사이의 경계를 끌면 너비가 바뀐다. */
export function ColumnHeader({ view, columns, name, whole, folds, onSort, onResize }: Props) {
  const title = (key: ListColumn['key'] | 'name', label: string) => (
    <button type="button" disabled={key === 'where'} onClick={() => key !== 'where' && onSort(key)}>
      <span className="cut">{label}</span>
      {view.sort === key && <ChevronUp size={14} strokeWidth={1.5} data-down={view.descending || undefined} />}
    </button>
  );
  const keys = ['name' as const, ...columns.map((column) => column.key)];

  const resize = (event: PointerEvent, at: number) => {
    event.preventDefault();
    event.stopPropagation();
    const grip = event.currentTarget;
    const list = grip.closest<HTMLElement>('.list')!;
    const scale = textScale();
    const cells = [...grip.closest('.columns')!.querySelectorAll('.column')].map((cell) => cell.getBoundingClientRect());
    const before = [cells[0]!.width / scale, ...columns.map((column) => column.width)];
    const spare = Math.max((grip.closest('.columns')!.getBoundingClientRect().right - 8 - cells.at(-1)!.right) / scale, 0);
    // 마지막 열의 오른쪽 끝은 그 옆이 비어 있을 때만 잡힌다.
    if (at === keys.length && spare < 1) return;
    const more = Math.max(name - before[0]!, 0);
    const from = event.clientX;
    let now = before;
    // 끄는 동안에는 화면만 바꾸고, 놓으면 기억한다.
    const show = (widths: number[], own: number) => {
      list.style.setProperty('--name', `${own / 10}rem`);
      list.style.setProperty('--values', widths.slice(1).map((width) => `${width / 10}rem`).join(' '));
    };
    const move = (e: Event) => {
      now = moveEdge(before, at, ((e as MouseEvent).clientX - from) / scale, spare, more).map(Math.round);
      show(now, now[0]!);
    };
    const up = () => {
      grip.removeEventListener('pointermove', move);
      grip.removeEventListener('pointerup', up);
      grip.removeEventListener('pointercancel', up);
      show(before, name);
      const changed: Widths = {};
      columns.forEach(({ key }, i) => {
        if (key !== 'where' && now[i + 1] !== before[i + 1]) changed[key] = now[i + 1]!;
      });
      // 자리가 모자라 줄어 있던 이름이 그 안에서 늘고 준 것은 정한 것이 아니다.
      if (at === 1 && (now[0]! < before[0]! - 1 || now[0]! > name)) changed.name = now[0]!;
      if (Object.keys(changed).length) onResize!(changed);
    };
    grip.setPointerCapture(event.pointerId);
    grip.addEventListener('pointermove', move);
    grip.addEventListener('pointerup', up);
    grip.addEventListener('pointercancel', up);
  };
  /**
   * `at`번째 열의 왼쪽 경계. 두 번 누르면 왼쪽 열이 처음 너비로 돌아가고, 잘린 이름이 있으면 그것까지 다 보인다.
   * 위치는 저절로 맞추므로 그 양쪽은 끌지 않는다.
   */
  const edge = (at: number) => {
    const left = keys[at - 1]!;
    if (!onResize || left === 'where' || keys[at] === 'where') return null;
    return (
      <i
        className="column-grip" data-last={at === keys.length || undefined}
        onPointerDown={(event) => resize(event, at)} onDoubleClick={() => onResize({ [left]: left === 'name' ? whole : null })}
      />
    );
  };

  const sorted = (key: string) => (view.sort === key ? (view.descending ? 'descending' : 'ascending') : undefined);
  return (
    <div className="columns" role="row">
      <div className="column" role="columnheader" aria-sort={sorted('name')}>
        {folds && <IconButton icon={folds.any ? ChevronsDownUp : ChevronsUpDown} label={folds.any ? '모두 접기' : '모두 펼치기'} small onClick={folds.toggle} />}
        {title('name', '이름')}
      </div>
      {columns.map((column, i) => (
        <div key={column.key} className="column" role="columnheader" data-end={column.end || undefined} aria-sort={sorted(column.key)}>
          {title(column.key, column.label)}
          {edge(i + 1)}
          {i === columns.length - 1 && edge(keys.length)}
        </div>
      ))}
    </div>
  );
}
