/** 연 문서를 함께 씀. 작게 보던 문서를 크게 열 때 다시 읽지 않고, 다 본 문서도 잠깐 두었다가 덮음 */

import type { Entry } from '../bindings/core';
import { pathKey } from './paths';

type Failed = (error: unknown) => void;

interface Held {
  doc: Promise<unknown>;
  opened: boolean;
  /** 그만두면 문서를 덮음 */
  life: AbortController;
  /** 지금 보고 있는 곳마다 하나 */
  users: Set<{ failed: Failed }>;
  leaving?: ReturnType<typeof setTimeout>;
}

/** 보는 곳이 없어진 문서를 두는 시간 */
export const KEPT = 30_000;

/** 고쳐서 저장한 파일은 다른 문서로 봄 */
export const markOf = ({ path, modified, size }: Entry) => `${pathKey(path)}|${modified}|${size}`;

const held = new Map<string, Held>();

function cover(key: string, one: Held) {
  if (held.get(key) === one) held.delete(key);
  clearTimeout(one.leaving);
  one.life.abort();
}

/** 다음에 여는 것은 처음부터 다시 읽음. 새로 고침을 눌렀거나 제대로 그리지 못했을 때 부름 */
export function forget() {
  for (const [key, one] of held) {
    if (one.users.size) held.delete(key);
    else cover(key, one);
  }
}

function start<T>(key: string, open: (life: AbortSignal, failed: Failed) => Promise<T>): Held {
  const users: Held['users'] = new Set();
  const life = new AbortController();
  const doc = open(life.signal, (error) => {
    cover(key, one);
    for (const { failed } of users) failed(error);
  });
  const one: Held = { doc, opened: false, life, users };
  // 열지 못한 것은 두지 않음. 다음에는 처음부터 다시 열기
  doc.then(() => (one.opened = true), () => cover(key, one));
  held.set(key, one);
  return one;
}

/** 작은 그림을 그리는 동안만 문서를 봄. `once`는 함께 쓰지 않고 따로 연 문서라는 뜻 */
export async function glance<T>(draw: (until: AbortSignal) => Promise<T>, signal: AbortSignal, once: boolean): Promise<T> {
  const stop = new AbortController();
  try {
    return await draw(AbortSignal.any([signal, stop.signal]));
  } catch (error) {
    if (!signal.aborted && !once) forget();
    throw error;
  } finally {
    stop.abort();
  }
}

/**
 * `key`의 문서를 `open`으로 열기. 다른 곳에서 보고 있거나 방금까지 본 것이면 그대로 줌
 * `signal`을 그만두면 다 본 것. `failed`는 다 연 다음에 더 읽지 못하게 되었을 때 부름
 */
export async function share<T>(
  key: string, open: (life: AbortSignal, failed: Failed) => Promise<T>, signal: AbortSignal, failed: Failed = () => {},
): Promise<T> {
  signal.throwIfAborted();
  // 보는 곳이 없는 다른 문서는 새 문서를 여는 동안 자리와 힘을 나누어 쓰지 않게 바로 덮음
  for (const [other, one] of held) if (other !== key && !one.users.size) cover(other, one);
  const one = held.get(key) ?? start(key, open);
  const user = { failed };
  one.users.add(user);
  clearTimeout(one.leaving);
  signal.addEventListener('abort', () => {
    one.users.delete(user);
    if (one.users.size) return;
    if (one.opened && held.get(key) === one) one.leaving = setTimeout(() => cover(key, one), KEPT);
    else cover(key, one);
  }, { once: true });
  const doc = (await one.doc) as T;
  signal.throwIfAborted();
  return doc;
}
