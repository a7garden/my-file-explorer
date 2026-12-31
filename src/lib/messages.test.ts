import { describe, expect, it } from 'vitest';
import type { ErrorCode, Job } from '../bindings/core';
import { broughtText, doing, finished, notDone } from './messages';

const job = (more: Partial<Job>): Job => ({
  id: 1, kind: 'unpack', phase: 'done', window: 'w1', count: 1, firstName: '견적서.zip', dest: null, filesDone: 0, filesTotal: 0, progress: 0,
  etaSecs: null, verifying: false, conflicts: [], failures: [], results: ['C:\\일\\견적서'], build: null, cleaned: null, links: 0, ...more,
});
const failed = (...codes: ErrorCode[]): Partial<Job> => ({
  failures: codes.map((code, i) => ({ name: `${i}.txt`, path: `C:\\일\\${i}.txt`, error: { code, message: '', path: null, program: null } })),
});

describe('일을 마친 뒤의 말', () => {
  it('모두 건너뛰어 바뀐 것이 없으면 했다고 하지 않는다', () => {
    for (const kind of ['copy', 'move', 'unpack', 'takeOut'] as const) expect(finished(job({ kind, results: [] })), kind).toBe('바뀐 것이 없습니다');
    // 지우고 나면 남는 것이 없는 일은 결과로 알 수 없음
    expect(finished(job({ kind: 'trash', count: 3, results: [] }))).toBe('3개 항목을 휴지통으로 옮겼습니다');
    expect(finished(job({ kind: 'undo', results: [] }))).toBe('실행을 취소했습니다');
  });

  it('몇 개만 건너뛰었으면 그 수를 덧붙인다', () => {
    expect(finished(job({ kind: 'copy', count: 3 }), 1)).toBe('3개 항목을 복사했습니다 · 1개는 건너뛰었습니다');
    expect(finished(job({ links: 2 }), 1)).toBe('‘견적서.zip’의 압축을 풀었습니다 · 링크 2개는 뺐습니다 · 1개는 건너뛰었습니다');
    expect(finished(job({ kind: 'move', results: [] }), 1)).toBe('바뀐 것이 없습니다');
  });

  it('다 하지 못했으면 몇 개를 무엇하지 못했는지 적는다', () => {
    expect(notDone(job({ kind: 'copy', ...failed('locked', 'notFound') }))).toBe('2개를 복사하지 못했습니다');
    expect(notDone(job({ kind: 'restore', ...failed('notInBin') }))).toBe('1개를 복원하지 못했습니다');
    // 하나라도 읽지 못하면 zip을 만들지 않으므로 수를 세지 않음
    expect(notDone(job({ kind: 'pack', ...failed('locked', 'locked') }))).toBe('압축하지 못했습니다');
    // 찾은 뒤에 바뀐 것은 일부러 지우지 않은 것
    expect(notDone(job({ kind: 'clean', ...failed('verifyFailed') }))).toBe('1개를 그대로 두었습니다');
    expect(notDone(job({ kind: 'clean', ...failed('verifyFailed', 'locked') }))).toBe('2개를 비우지 못했습니다');
  });
});

it('다른 이름으로 저장한 것을 다운로드로 옮겼으면 무엇인지 알린다', () => {
  expect(broughtText(['C:\\Users\\minji\\Downloads\\견적서 v2.docx'])).toBe('‘견적서 v2.docx’를 다운로드로 옮겼습니다');
  expect(broughtText(['C:\\a.txt', 'C:\\b.txt'])).toBe('따로 저장한 2개를 다운로드로 옮겼습니다');
});

describe('압축을 풀고 만든 뒤의 말', () => {
  it('푼 것은 zip의 이름이나 수로, 만든 것은 만든 zip의 이름으로 알린다', () => {
    expect(finished(job({}))).toBe('‘견적서.zip’의 압축을 풀었습니다');
    expect(finished(job({ count: 3 }))).toBe('3개의 압축을 풀었습니다');
    const packed = { kind: 'pack', firstName: '여행', count: 2, results: ['C:\\일\\여행 사진.zip'] } as const;
    expect(finished(job({ ...packed, results: [...packed.results] }))).toBe('‘여행 사진.zip’으로 압축했습니다');
    expect(finished(job({ phase: 'cancelled' }))).toBe('작업을 그만두었습니다');
  });

  it('빠진 링크가 있으면 몇 개인지 덧붙인다', () => {
    expect(finished(job({ links: 3 }))).toBe('‘견적서.zip’의 압축을 풀었습니다 · 링크 3개는 뺐습니다');
    expect(finished(job({ kind: 'pack', links: 1, results: ['C:\\일\\여행.zip'] }))).toBe('‘여행.zip’으로 압축했습니다 · 링크 1개는 뺐습니다');
  });

  it('하는 동안에는 무엇을 하고 있는지 적는다', () => {
    expect(doing(job({ phase: 'running' }))).toEqual(['견적서.zip', '압축 푸는 중']);
    expect(doing(job({ phase: 'running', kind: 'pack', count: 1204 }))).toEqual(['1,204개', '압축하는 중']);
    expect(doing(job({ phase: 'diskFull' }))).toEqual(['', '공간이 부족해 멈췄습니다']);
    expect(doing(job({ phase: 'diskFull', kind: 'copy' }))).toEqual(['', '공간이 부족해 멈췄습니다']);
  });
});
