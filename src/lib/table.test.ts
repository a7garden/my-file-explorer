import { describe, expect, it } from 'vitest';
import { columnName, columnWidths, grouped, track } from './table';

describe('표', () => {
  it('제목이 없는 열을 엑셀처럼 부른다', () => {
    expect([0, 25, 26, 51, 52, 701, 702].map(columnName)).toEqual(['A', 'Z', 'AA', 'AZ', 'BA', 'ZZ', 'AAA']);
  });

  it('세 자리마다 쉼표를 넣고 소수는 그대로 둔다', () => {
    expect(['5', '1234', '-1234567.12345', '12345678901234567890'].map(grouped))
      .toEqual(['5', '1,234', '-1,234,567.12345', '12,345,678,901,234,567,890']);
  });

  it('열은 적힌 글에 맞추고, 남는 자리는 긴 글에만 준다', () => {
    // 짧은 열은 자리가 남아도 벌어지지 않는다.
    expect(columnWidths([80, 120, 64], 320, 1600)).toEqual([80, 120, 64]);
    // 긴 열은 조금 모자란 것부터 다 보이게 넓힌다.
    expect(columnWidths([80, 900, 400], 320, 1000)).toEqual([80, 520, 400]);
    expect(columnWidths([80, 900, 400], 320, 2000)).toEqual([80, 900, 400]);
    // 모자라면 넓히지 않고 옆으로 굴린다.
    expect(columnWidths([80, 900, 400], 320, 500)).toEqual([80, 320, 320]);
    expect(columnWidths([], 320, 500)).toEqual([]);
  });

  it('짧은 표는 스크롤한 만큼 그대로 움직인다', () => {
    const { tall, topOf, scrollOf } = track(32_000, 600);
    expect([tall, topOf(1234), scrollOf(1234)]).toEqual([32_000, 1234, 1234]);
  });

  it('긴 표는 높이를 줄이고도 처음과 끝에 정확히 닿는다', () => {
    const [full, room] = [96_000_000, 600];
    const { tall, topOf, scrollOf } = track(full, room);
    expect(tall).toBe(8_000_000);
    expect([topOf(0), topOf(100), topOf(tall - room), topOf(tall - room - 100)]).toEqual([0, 100, full - room, full - room - 100]);
    for (const top of [0, 50, 4800, 1_000_000, 48_000_000, full - room - 5000, full - room]) {
      expect(topOf(scrollOf(top))).toBeCloseTo(top, 3);
    }
  });
});
