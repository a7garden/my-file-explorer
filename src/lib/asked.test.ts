import { describe, expect, it } from 'vitest';
import { CHOICES, conditionOf, filterOf, fits, isAsking, read, turnInside, withCondition, type Item } from './asked';

const NOW = new Date(2026, 11, 28, 14, 30); // 월요일
const asked = (text: string) => read(text, NOW).asked;
const at = (y: number, m: number, d: number) => new Date(y, m - 1, d).getTime();
const file = (name: string, size = 0, modified = 0): Item => ({ name, isDir: false, size, modified });
const MB = 1024 ** 2;

describe('찾기 칸에 적은 말', () => {
  it('조건이 없으면 적은 그대로 이름이다', () => {
    expect(asked('  분기  보고서 ')).toEqual({ name: '분기  보고서', inside: '', kinds: null, size: null, modified: null });
    // 모르는 이름의 `:`도 그대로 둔다.
    expect(asked('메모: 오늘').name).toBe('메모: 오늘');
  });

  it('조건을 섞어 적으면 나머지가 이름이 된다', () => {
    const found = asked('여행 종류:사진 바다 크기:>10MB');
    expect(found.name).toBe('여행 바다');
    expect(found.kinds?.exts).toContain('jpg');
    expect(found.size).toEqual({ from: 10 * MB + 1, to: null });
  });

  it('원래 탐색기의 말도 알아듣는다', () => {
    expect(asked('kind:=picture').kinds).toEqual(asked('종류:사진').kinds);
    expect(asked('datemodified:this week').modified).toEqual({ from: at(2026, 12, 27), to: at(2027, 1, 3) });
    expect(asked('수정한 날짜:지난 주').modified).toEqual({ from: at(2026, 12, 20), to: at(2026, 12, 27) });
    expect(asked('size:large').size).toEqual({ from: 128 * MB, to: 1024 * MB });
    expect(asked('size:>=1.5 GB').size).toEqual({ from: 1.5 * 1024 * MB, to: null });
    expect(asked('size:10MB..20MB').size).toEqual({ from: 10 * MB, to: 20 * MB + 1 });
    expect(asked('ext:.PDF').kinds).toEqual({ folders: false, exts: ['pdf'] });
    expect(asked('*.hwp 계약')).toMatchObject({ name: '계약', kinds: { exts: ['hwp'] } });
  });

  it('날짜를 여러 가지로 적는다', () => {
    expect(asked('날짜:오늘').modified).toEqual({ from: at(2026, 12, 28), to: at(2026, 12, 29) });
    expect(asked('날짜:지난7일').modified).toEqual({ from: at(2026, 12, 22), to: at(2026, 12, 29) });
    expect(asked('날짜:이번달').modified).toEqual({ from: at(2026, 12, 1), to: at(2027, 1, 1) });
    expect(asked('날짜:작년').modified).toEqual({ from: at(2025, 1, 1), to: at(2026, 1, 1) });
    expect(asked('날짜:2026').modified).toEqual({ from: at(2026, 1, 1), to: at(2027, 1, 1) });
    expect(asked('날짜:2026-02').modified).toEqual({ from: at(2026, 2, 1), to: at(2026, 3, 1) });
    expect(asked('날짜:>2026-02-10').modified).toEqual({ from: at(2026, 2, 11), to: null });
    expect(asked('날짜:2026-01..2026-03').modified).toEqual({ from: at(2026, 1, 1), to: at(2026, 4, 1) });
    expect(read('날짜:2026-02-30', NOW).unknown).toBe('날짜:2026-02-30');
  });

  it('문서 안에서 찾을 글은 띄어쓰기까지 따옴표로 묶는다', () => {
    expect(asked('내용:"계약 조건" 2026')).toMatchObject({ inside: '계약 조건', name: '2026' });
    expect(asked('내용:계약서').inside).toBe('계약서');
  });

  it('여러 번 적은 종류는 어느 하나면 되고, 나머지는 모두 맞아야 한다', () => {
    const { kinds } = asked('종류:사진 종류:폴더');
    expect(kinds).toMatchObject({ folders: true });
    expect(kinds!.exts).toContain('png');
    expect(asked('종류:문서 확장자:pdf').kinds).toEqual({ folders: false, exts: ['pdf'] });
    expect(asked('크기:>1MB 크기:<5MB').size).toEqual({ from: MB + 1, to: 5 * MB });
  });

  it('덜 적었거나 모르는 조건으로는 거르지 않는다', () => {
    expect(isAsking(asked('종류:'))).toBe(false);
    expect(read('종류:', NOW).unknown).toBeNull();
    const { asked: none, unknown } = read('크기:많이 여행', NOW);
    expect(none).toMatchObject({ name: '여행', size: null });
    expect(unknown).toBe('크기:많이');
    // 띄어 적은 것이 아는 말이 아니면 이름이다.
    expect(asked('종류: 여행').name).toBe('여행');
  });
});

describe('목록에서 거르기', () => {
  it('종류, 크기, 날짜가 모두 맞는 것만 남긴다', () => {
    const wanted = asked('바다 종류:사진 크기:>1MB 날짜:올해');
    expect(fits(wanted, file('제주 바다.JPG', 2 * MB, at(2026, 5, 1)))).toBe(true);
    expect(fits(wanted, file('제주 바다.JPG', 2 * MB, at(2025, 5, 1)))).toBe(false);
    expect(fits(wanted, file('제주 바다.JPG', 10, at(2026, 5, 1)))).toBe(false);
    expect(fits(wanted, file('제주 바다.txt', 2 * MB, at(2026, 5, 1)))).toBe(false);
    expect(fits(asked('크기:>=0'), { ...file('폴더'), isDir: true })).toBe(false);
    expect(fits(asked('종류:폴더'), { ...file('폴더'), isDir: true })).toBe(true);
    // 화면에 1.5MB로 적힌 것은 1.5MB로 찾아진다.
    expect(fits(asked('크기:2MB'), file('a', 1.9 * MB))).toBe(true);
  });
});

describe('조건 바꾸기', () => {
  it('메뉴에서 고르는 것은 모두 알아듣는 말이다', () => {
    for (const [key, options] of Object.entries(CHOICES)) {
      for (const [, value] of options) {
        if (value === null) continue;
        const { asked: one, unknown } = read(withCondition('', key as 'kind', value));
        expect(unknown, value).toBeNull();
        expect(isAsking(one), value).toBe(true);
      }
    }
  });

  it('이름으로 찾던 말을 문서 안에서 찾게 하고, 다시 되돌린다', () => {
    expect(turnInside('계약서')).toBe('내용:계약서');
    expect(turnInside('계약 조건 종류:문서')).toBe('내용:"계약 조건" 종류:문서');
    expect(turnInside('내용:"계약 조건" 종류:문서')).toBe('계약 조건 종류:문서');
    expect(turnInside('여행 내용:계약')).toBe('여행 계약');
    expect(turnInside('')).toBe('내용:');
    // 문서 안의 글은 하위 폴더까지 찾을 때만 보므로, 목록은 거르지 않는다.
    expect(filterOf('내용:계약서')).toBeNull();
    expect(filterOf('내용:계약서 종류:문서')).not.toBeNull();
  });

  it('고른 조건만 바꾸고 나머지는 그대로 둔다', () => {
    expect(withCondition('여행', 'kind', '사진')).toBe('여행 종류:사진');
    expect(withCondition('여행 종류:사진 크기:>1MB', 'kind', '문서')).toBe('여행 크기:>1MB 종류:문서');
    expect(withCondition('datemodified:this week 여행', 'date', null)).toBe('여행');
    expect(conditionOf(read('여행 날짜:이번달'), 'date')).toBe('이번달');
  });
});
