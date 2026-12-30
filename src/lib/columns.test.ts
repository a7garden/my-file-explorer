import { describe, expect, test } from 'vitest';
import type { Column } from '../bindings/core';
import { fitMost, fitWidth, moveEdge, nameWidth, wholeName, withWidths } from './columns';

test('이름 칸은 가장 긴 이름에 맞추고, 짧은 이름만 있으면 늘 같은 너비다', () => {
  expect([0, 90, 319, 320].map((widest) => nameWidth(widest))).toEqual([320, 320, 320, 320]);
  expect([321, 400, 401].map((widest) => nameWidth(widest))).toEqual([400, 400, 480]);
  // 트리는 한 단계 펼쳐도 그대로다.
  expect([200, 390, 410].map((widest) => nameWidth(widest, true))).toEqual([400, 400, 480]);
  // 유난히 긴 이름 하나가 나머지 줄을 벌려 놓지 않는다.
  expect([nameWidth(1234), nameWidth(1234, true), wholeName(1234)]).toEqual([640, 720, 1280]);
  // 열 제목이 없는 목록은 끝을 따로 둔다.
  expect([100, 241, 330, 999].map((widest) => fitWidth(widest, 240, 400))).toEqual([240, 320, 400, 400]);
});

test('이름을 견주는 화면에서는 유난히 긴 몇 개에 맞추지 않는다', () => {
  const short = Array.from({ length: 95 }, () => 170);
  expect(fitMost(short, 320, 560)).toBe(320);
  // 백 개에 다섯까지는 긴 쪽이 줄어든다. 그보다 많으면 그것에 맞춘다.
  expect(fitMost([...short, 600, 600, 600, 600, 600], 320, 560)).toBe(320);
  expect(fitMost([...short, 390, 390, 390, 390, 390, 390], 320, 560)).toBe(400);
  // 몇 개 되지 않으면 하나하나가 다 보여야 한다. 그래도 끝은 있다.
  expect([fitMost([170, 390], 320, 560), fitMost([170, 900], 320, 560), fitMost([], 320, 560)]).toEqual([400, 560, 320]);
});

const sum = (widths: number[]) => widths.reduce((all, width) => all + width, 0);
/** 그 경계가 놓인 자리. 이름이 나머지에 맞춰 늘고 주는 것까지 셈에 들어 있다. */
const edgeOf = (widths: number[], at: number) => sum(widths.slice(0, at));

describe('열 사이의 경계를 끌면', () => {
  const WIDTHS = [320, 156, 100, 80];

  test('자리가 남을 때는 왼쪽 열이 바뀌고 오른쪽 열은 그대로 따라온다', () => {
    expect(moveEdge(WIDTHS, 1, 60, 500, 0)).toEqual([380, 156, 100, 80]);
    expect(moveEdge(WIDTHS, 1, -60, 500, 0)).toEqual([260, 156, 100, 80]);
    expect(moveEdge(WIDTHS, 2, -60, 500, 0)).toEqual([320, 96, 100, 80]);
    expect(moveEdge(WIDTHS, 4, 40, 500, 0)).toEqual([320, 156, 100, 120]);
  });

  test('남은 자리를 다 쓰면 오른쪽 열이 내어 주고, 아무것도 밀려 나가지 않는다', () => {
    expect(moveEdge(WIDTHS, 1, 60, 20, 0)).toEqual([380, 116, 100, 80]);
    expect(moveEdge(WIDTHS, 2, 30, 0, 0)).toEqual([320, 186, 70, 80]);
    expect(moveEdge(WIDTHS, 4, 40, 0, 0)).toEqual(WIDTHS);
    expect(moveEdge(WIDTHS, 1, 9999, 20, 0)).toEqual([432, 64, 100, 80]);
  });

  test('이름이 다 보이지 않을 만큼 좁으면, 오른쪽 열과 이름이 자리를 주고받는다', () => {
    expect(moveEdge(WIDTHS, 3, 10, 0, 200)).toEqual([330, 156, 100, 70]);
    expect(moveEdge(WIDTHS, 2, -50, 0, 200)).toEqual([270, 156, 150, 80]);
    expect(moveEdge(WIDTHS, 1, -50, 0, 200)).toEqual([270, 156, 100, 80]);
    // 이름이 다 보이고 나면 왼쪽 열이 넓어진다.
    expect(moveEdge(WIDTHS, 2, 30, 0, 10)).toEqual([330, 176, 70, 80]);
  });

  test('경계는 끝에 닿을 때까지 늘 포인터를 따라간다', () => {
    for (const [spare, more] of [[500, 0], [25, 0], [0, 0], [0, 15], [0, 400]] as const) {
      for (const at of [1, 2, 3]) {
        for (const by of [-90, -36, -5, 0, 7, 16]) {
          const next = moveEdge(WIDTHS, at, by, spare, more);
          const [least] = [at === 1 ? 120 : 64];
          // 왼쪽 열이 더 좁아질 수 없으면 거기서 멈춘다.
          const stops = by < 0 && !(more > 0 && at > 1) ? Math.max(by, least - WIDTHS[at - 1]!) : by;
          expect(edgeOf(next, at), `${spare} ${more} ${at} ${by}`).toBe(edgeOf(WIDTHS, at) + stops);
          expect(sum(next)).toBeLessThanOrEqual(sum(WIDTHS) + spare);
          expect(Math.min(...next)).toBeGreaterThanOrEqual(64);
        }
      }
    }
  });
});

test('이름의 너비는 손수 정했을 때만 적고, 되돌리면 지운다', () => {
  const usual: Column[] = [{ key: 'modified', width: 156, visible: true }, { key: 'size', width: 80, visible: false }];
  const named = withWidths(usual, { name: 250, size: 90 }, usual);
  expect(named).toEqual([usual[0], { key: 'size', width: 90, visible: false }, { key: 'name', width: 250, visible: true }]);
  expect(withWidths(named, { modified: 100 }, usual).find(({ key }) => key === 'name')?.width).toBe(250);
  expect(withWidths(named, { name: null, size: null }, usual)).toEqual(usual);
});
