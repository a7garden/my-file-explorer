import { describe, expect, it } from 'vitest';
import type { Entry } from '../bindings/core';
import { boxOf, inArea, makeLayout, selectionJoins, stepFrom, stripOf, type Layout } from './layout';
import { oneGroup, shutGroups } from './sort';

const group = (label: string, count: number) => oneGroup(Array.from({ length: count }, () => ({}) as Entry), label);
const room = { width: 700, height: 320, scale: 1, compact: false };
const starts = (layout: Layout) => (at: number) => layout.starts[at]!;

describe('여러 파일의 선택 영역', () => {
  const grid = makeLayout('large', [group('', 8)], { ...room, width: 500 });
  const all = () => true;

  it('가운데는 네 변을 잇고 마지막 줄의 빈자리 쪽은 오목하게 잇는다', () => {
    expect(selectionJoins(grid, 0, 0, all)).toBe('right bottom');
    expect(selectionJoins(grid, 1, 1, all)).toBe('top right bottom left');
    expect(selectionJoins(grid, 2, 1, all)).toBe('top left tr');
  });

  it('대각선과 줄바꿈으로만 이어진 두 칸은 붙이지 않는다', () => {
    expect(selectionJoins(grid, 0, 2, (at) => [2, 3, 4].includes(at))).toBeUndefined();
    expect(selectionJoins(grid, 1, 0, (at) => [2, 3].includes(at))).toBeUndefined();
  });

  it('자세히 보기에서 연속 선택만 잇고 제목을 건너뛰지 않는다', () => {
    const layout = makeLayout('details', [group('오늘', 3), group('어제', 1)], room);
    expect(selectionJoins(layout, 2, 0, all)).toBe('top bottom');
    expect(selectionJoins(layout, 3, 0, all)).toBe('top');
    expect(selectionJoins(layout, 5, 0, all)).toBeUndefined();
  });

  it('가로 목록은 같은 그룹 안에서만 옆 열과 잇는다', () => {
    const layout = makeLayout('list', [group('오늘', 4), group('어제', 2)], { ...room, height: 96 });
    expect(selectionJoins(layout, 1, 0, all)).toBe('bottom left');
    expect(selectionJoins(layout, 2, 0, all)).toBe('bottom');
  });
});

describe('목록의 자리', () => {
  it('자세히 보기는 한 줄에 하나다', () => {
    const layout = makeLayout('details', [group('', 5)], room);
    expect(layout.strips).toHaveLength(5);
    expect(layout.row).toBe(32);
    expect(stepFrom(layout, 2, 0, 1, 5)).toBe(3);
    expect(stepFrom(layout, 4, 0, 1, 5)).toBe(4);
    expect(boxOf(layout, 2, starts(layout), 700)).toEqual({ x: 16, y: 64, width: 668, height: 32 });
  });

  it('접어 둔 묶음은 제목만 남고, 화살표는 그 너머로 간다', () => {
    const groups = shutGroups([group('오늘', 2), group('어제', 3), group('올해', 1)], new Set(['어제']));
    const layout = makeLayout('details', groups, room);
    expect(layout.strips.map(({ label, size, shut }) => [label, size, shut])).toEqual([
      ['오늘', 2, false], [null, undefined, undefined], [null, undefined, undefined], ['어제', 3, true], ['올해', 1, false], [null, undefined, undefined],
    ]);
    expect(stepFrom(layout, 1, 0, 1, 3)).toBe(2);
    expect(stepFrom(layout, 2, 0, -1, 3)).toBe(1);
    // 옆으로 넘어가는 보기에서는 제목만 있는 칸이 하나 남음
    expect(makeLayout('list', groups, room).strips.map(({ label, count }) => [label, count])).toEqual([['오늘', 2], ['어제', 0], ['올해', 1]]);
  });

  it('묶으면 제목이 한 줄을 차지하고, 화살표는 제목을 건너뛴다', () => {
    const layout = makeLayout('details', [group('오늘', 2), group('어제', 3)], room);
    expect(layout.strips.map((strip) => strip.label)).toEqual(['오늘', null, null, '어제', null, null, null]);
    expect(stripOf(layout, 0)).toBe(1);
    expect(stripOf(layout, 2)).toBe(4);
    expect(stepFrom(layout, 1, 0, 1, 5)).toBe(2);
    expect(stepFrom(layout, 2, 0, -1, 5)).toBe(1);
  });

  it('아이콘 보기는 너비에 맞춰 여러 개를 놓는다', () => {
    const layout = makeLayout('large', [group('', 10)], room);
    expect(layout.cols).toBe(4);
    expect(layout.strips.map((strip) => strip.count)).toEqual([4, 4, 2]);
    expect(stepFrom(layout, 1, 0, 1, 10)).toBe(5);
    expect(stepFrom(layout, 7, 0, 1, 10)).toBe(9);
    expect(stepFrom(layout, 3, 1, 0, 10)).toBe(4);
  });

  it('아주 좁아도 한 줄에 하나는 놓는다', () => {
    expect(makeLayout('extraLarge', [group('', 3)], { ...room, width: 100 }).cols).toBe(1);
  });

  it('목록 보기는 아래로 채우고 옆으로 넘어간다', () => {
    const layout = makeLayout('list', [group('', 25)], room);
    expect(layout.strips.map((strip) => strip.count)).toEqual([10, 10, 5]);
    expect(stepFrom(layout, 0, 0, 1, 25)).toBe(1);
    expect(stepFrom(layout, 17, 1, 0, 25)).toBe(24);
    expect(boxOf(layout, 11, starts(layout), 700)).toEqual({ x: 260, y: 32, width: 260, height: 32 });
  });

  it('네모에 닿은 항목만 고른다', () => {
    const layout = makeLayout('large', [group('', 10)], room);
    const cell = 668 / 4;
    const area = { x: 16 + cell + 5, y: 10, width: cell, height: layout.row };
    expect(inArea(layout, area, starts(layout), 700)).toEqual([1, 2, 5, 6]);
  });
});
