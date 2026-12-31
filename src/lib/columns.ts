/** 목록에 놓이는 열의 너비. 화면과 상관없는 계산만. 너비는 모두 글자 크기 100%일 때의 것 */

import type { Column, SortKey } from '../bindings/core';

/** 끌어서 바뀐 너비. null은 처음대로 되돌리라는 뜻 */
export type Widths = Partial<Record<SortKey, number | null>>;

/** 이름 칸의 가장 좁은 너비와 넓은 너비, 넓히는 단위. 폴더를 옮길 때마다 흔들리지 않게 성큼 넓힘 */
export const NAME_ROOM: readonly [least: number, most: number] = [320, 640];
const [NAME, LONG_NAME] = NAME_ROOM;
const STEP = 80;
/** 끌어서 좁히고 넓힐 수 있는 끝 */
const [NARROW, WIDE] = [64, 480];
const NARROW_NAME = 120;

/** 가장 긴 것에 맞춘 너비. `least`보다 좁지 않고 `most`보다 넓지 않음 */
export const fitWidth = (widest: number, least: number, most: number) => Math.min(Math.max(least, Math.ceil(widest / STEP) * STEP), most);

/** 거의 모두가 들어가는 너비. 스무 개에 하나까지는 유난히 긴 것으로 보고 셈에서 뺌 */
export function fitMost(widths: readonly number[], least: number, most: number): number {
  let room = least;
  while (room < most && widths.filter((width) => width > room).length > widths.length / 20) room += STEP;
  return Math.min(room, most);
}

/** 가장 긴 이름이 다 보이는 너비. 트리에서는 펼치면 이름이 안으로 밀려 한 단계 넓게 시작함 */
export const wholeName = (widest: number, tree = false) => fitWidth(widest, NAME + (tree ? STEP : 0), Infinity);

/** 저절로 정하는 이름 칸의 너비. 유난히 긴 이름 하나 때문에 벌어지지 않게 끝을 둠 */
export const nameWidth = (widest: number, tree = false) => Math.min(wholeName(widest, tree), LONG_NAME + (tree ? STEP : 0));

/**
 * `at`번째 열의 왼쪽 경계를 `by`만큼 끌었을 때의 너비들. 경계는 포인터를 따라가고 되돌아가지 않음
 * - `widths`: 맨 앞은 이름. `at`이 끝이면 마지막 열의 오른쪽 끝
 * - `spare`: 열이 다 놓이고 남은 자리
 * - `more`: 이름이 다 보이지 않을 만큼 좁을 때 이름에 더 줄 수 있는 너비
 */
export function moveEdge(widths: readonly number[], at: number, by: number, spare: number, more: number): number[] {
  const next = [...widths];
  const [left, right] = [at - 1, at];
  const least = left === 0 ? NARROW_NAME : NARROW;
  const most = left === 0 ? Infinity : WIDE;
  if (by < 0) {
    if (more > 0 && left > 0 && right < next.length) {
      const taken = Math.min(-by, WIDE - next[right]!, next[0]! - NARROW_NAME);
      if (taken > 0) [next[right], next[0]] = [next[right]! + taken, next[0]! - taken];
    } else next[left] = Math.max(Math.min(least, next[left]!), next[left]! + by);
    return next;
  }
  const own = Math.max(Math.min(by, spare, most - next[left]!), 0);
  next[left]! += own;
  // 자리가 남지 않았으면 오른쪽 열이 그만큼 내어 줌
  if (right < next.length) {
    let rest = Math.min(by - own, next[right]! - NARROW);
    for (const [to, room] of [[0, more], [left, most - next[left]!]] as const) {
      const given = Math.max(Math.min(rest, room), 0);
      next[to]! += given;
      next[right]! -= given;
      rest -= given;
    }
  }
  return next;
}

/** 보기에 적어 둘 열. 이름은 손수 정했을 때만 적고, 없으면 가장 긴 이름에 맞춤 */
export function withWidths(columns: readonly Column[], widths: Widths, usual: readonly Column[]): Column[] {
  const next = columns.filter(({ key }) => key !== 'name' || widths.name === undefined).map((column) => {
    const width = widths[column.key];
    return width === undefined ? column : { ...column, width: width ?? usual.find(({ key }) => key === column.key)?.width ?? column.width };
  });
  return widths.name ? [...next, { key: 'name', width: widths.name, visible: true }] : next;
}
