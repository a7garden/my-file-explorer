import { expect, test } from 'vitest';
import { pagesName, readPages, writePages } from './pages';

const pagesOf = (text: string, count = 12) => readPages(text, count).pages;

test('적은 쪽을 차례대로 한 번씩만 읽는다', () => {
  expect(pagesOf('1-3, 5')).toEqual([1, 2, 3, 5]);
  expect(pagesOf('5 2 2,1')).toEqual([1, 2, 5]);
  expect(pagesOf('7-5')).toEqual([5, 6, 7]);
  expect(pagesOf('')).toEqual([]);
  for (const text of ['1~3', '1 – 3', '１－３', '1쪽 - 3쪽', '1~3페이지', 'p1-3'.slice(1), '1、2·3', '1∼3', '1〜3', '1−3']) {
    expect(readPages(text, 12), text).toEqual({ pages: [1, 2, 3], problem: null });
  }
});

test('덜 적은 것은 적은 데까지만 본다', () => {
  expect(readPages('1-3, 5-', 12)).toEqual({ pages: [1, 2, 3, 5], problem: null });
  expect(readPages('-3', 12)).toEqual({ pages: [3], problem: null });
  expect(readPages('1,,', 12)).toEqual({ pages: [1], problem: null });
  expect(readPages('-', 12)).toEqual({ pages: [], problem: null });
});

test('없는 쪽과 알아볼 수 없는 글은 까닭을 알려 준다', () => {
  expect(readPages('10-20', 12)).toEqual({ pages: [10, 11, 12], problem: '12쪽까지 있습니다' });
  expect(readPages('99999999999', 3)).toEqual({ pages: [], problem: '3쪽까지 있습니다' });
  expect(readPages('0-2', 12)).toEqual({ pages: [1, 2], problem: '1쪽부터 있습니다' });
  expect(readPages('1-2-3, 4', 12)).toEqual({ pages: [4], problem: '‘1-3, 5’처럼 적어 주세요' });
  expect(readPages('앞의 세 쪽', 12).problem).toBe('‘1-3, 5’처럼 적어 주세요');
});

test('이어지는 쪽은 묶어 적고, 다시 읽으면 그대로다', () => {
  expect(writePages([5, 3, 1, 2])).toBe('1-3, 5');
  expect(writePages([])).toBe('');
  const pages = [1, 2, 4, 6, 7, 8, 12];
  expect(pagesOf(writePages(pages))).toEqual(pages);
});

test('고른 쪽이 이름에 나오고, 너무 길면 ‘일부’라고만 적는다', () => {
  expect(pagesName('계약서', [1, 2, 3, 5])).toBe('계약서 1-3, 5쪽.pdf');
  expect(pagesName('계약서', [])).toBe('계약서 일부.pdf');
  expect(pagesName('계약서', [1, 3, 5, 7, 9, 11, 13, 15, 17])).toBe('계약서 일부.pdf');
});
