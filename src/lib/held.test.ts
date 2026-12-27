import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Entry } from '../bindings/core';
import { forget, KEPT, markOf, share } from './held';

/** 문서를 여는 척한다. 열 때마다, 덮을 때마다 `log`에 적는다. */
let log: string[] = [];
let broken: (error: unknown) => void = () => {};
const open = (name: string, result: Promise<unknown> = Promise.resolve()) => (life: AbortSignal, failed: (error: unknown) => void) => {
  log.push(`${name} 열기`);
  life.addEventListener('abort', () => log.push(`${name} 덮기`));
  broken = failed;
  return result.then(() => name);
};

beforeEach(() => {
  vi.useFakeTimers();
  log = [];
});
afterEach(() => {
  forget();
  vi.useRealTimers();
});

it('작게 보던 문서를 크게 열어도 한 번만 읽고, 모두 다 본 뒤에 덮는다', async () => {
  const [small, large] = [new AbortController(), new AbortController()];
  // 작은 것이 아직 열리는 중이어도 함께 기다린다.
  const both = [share('가', open('가'), small.signal), share('가', open('가'), large.signal)];
  expect(await Promise.all(both)).toEqual(['가', '가']);
  small.abort();
  vi.advanceTimersByTime(KEPT * 2);
  expect(log).toEqual(['가 열기']);
  large.abort();
  vi.advanceTimersByTime(KEPT + 1);
  expect(log).toEqual(['가 열기', '가 덮기']);
});

it('방금까지 보던 문서는 다시 읽지 않고, 다른 문서를 열면 자리를 내준다', async () => {
  const see = async (name: string) => {
    const stop = new AbortController();
    await share(name, open(name), stop.signal);
    stop.abort();
  };
  await see('가');
  vi.advanceTimersByTime(KEPT - 1);
  await see('가');
  vi.advanceTimersByTime(KEPT - 1);
  expect(log).toEqual(['가 열기']);
  await see('나');
  expect(log).toEqual(['가 열기', '가 덮기', '나 열기']);
});

it('여는 도중에 그만두면 바로 덮고, 열지 못한 것은 다음에 처음부터 연다', async () => {
  const passing = new AbortController();
  const slow = share('가', open('가', new Promise(() => {})), passing.signal);
  slow.catch(() => {});
  passing.abort();
  expect(log).toEqual(['가 열기', '가 덮기']);

  const stop = new AbortController();
  await expect(share('나', open('나', Promise.reject(new Error('깨진 파일'))), stop.signal)).rejects.toThrow('깨진 파일');
  expect(await share('나', open('나'), stop.signal)).toBe('나');
  expect(log.slice(2)).toEqual(['나 열기', '나 덮기', '나 열기']);
  stop.abort();
});

it('보는 동안 못 쓰게 된 문서는 모두에게 알리고, 새로 고치면 처음부터 다시 연다', async () => {
  const told: string[] = [];
  const [first, second] = [new AbortController(), new AbortController()];
  await share('가', open('가'), first.signal, () => told.push('작은 것'));
  await share('가', open('가'), second.signal, () => told.push('큰 것'));
  broken(new Error('멈춘 엔진'));
  expect(told).toEqual(['작은 것', '큰 것']);
  expect(log).toEqual(['가 열기', '가 덮기']);
  first.abort();
  second.abort();

  // 새로 고치는 동안에도 보던 것은 그대로 있다가, 새것이 나온 다음에 덮는다.
  const [old, fresh] = [new AbortController(), new AbortController()];
  await share('가', open('가'), old.signal);
  forget();
  await share('가', open('가'), fresh.signal);
  expect(log.slice(2)).toEqual(['가 열기', '가 열기']);
  old.abort();
  expect(log.slice(4)).toEqual(['가 덮기']);
  fresh.abort();
});

it('고쳐서 저장한 파일은 다른 문서로 본다', () => {
  const entry = { path: 'C:\\문서\\가.docx', modified: 1, size: 10 } as Entry;
  expect(markOf(entry)).toBe(markOf({ ...entry, path: 'c:\\문서\\가.docx' }));
  expect(markOf(entry)).not.toBe(markOf({ ...entry, modified: 2 }));
});
