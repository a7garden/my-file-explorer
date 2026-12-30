import { expect, test } from 'vitest';
import { addBranch, addEmpty, dropBranch, growBranches, writeBranches, wrongBranch, type Branch } from './branches';

/** 들여 쓴 모양 그대로 */
const drawn = (branches: Branch[]) => branches.map(({ name, depth }) => '-'.repeat(depth) + name);
const idOf = (branches: Branch[], name: string) => branches.find((one) => one.name === name)!.id;

test('적은 폴더를 모양대로 늘어놓고, 다시 적으면 그대로다', () => {
  const branches = growBranches(['계약/견적서', '회의록', '계약', '계약/계약서/2024']);
  expect(drawn(branches)).toEqual(['계약', '-견적서', '-계약서', '--2024', '회의록']);
  expect(writeBranches(branches)).toEqual(['계약', '계약/견적서', '계약/계약서', '계약/계약서/2024', '회의록']);
});

test('다른 폴더에서 가져온 것은 이름 차례로 놓는다', () => {
  const branches = growBranches(['회의록', '10차', '2차', '계약', '계약/2024', '계약/2023', '계약 (예전)', '회의록/정기'], true);
  expect(drawn(branches)).toEqual(['2차', '10차', '계약', '-2023', '-2024', '계약 (예전)', '회의록', '-정기']);
});

test('안에 넣고, 이미 있는 폴더에는 이어서 넣는다', () => {
  const start = growBranches(['계약/견적서', '회의록']);
  expect(drawn(addBranch(start, null, '자료').branches)).toEqual(['계약', '-견적서', '회의록', '자료']);
  expect(drawn(addBranch(start, null, ' 계약 / 계약서 ').branches)).toEqual(['계약', '-견적서', '-계약서', '회의록']);
  expect(drawn(addBranch(start, idOf(start, '계약'), '견적서/작년').branches)).toEqual(['계약', '-견적서', '--작년', '회의록']);
  const { branches, id } = addEmpty(start, idOf(start, '계약'));
  expect(drawn(branches)).toEqual(['계약', '-견적서', '-', '회의록']);
  expect(branches[2]!.id).toBe(id);
  expect(writeBranches(branches)).toEqual(['계약', '계약/견적서', '회의록']);
});

test('빼면 안에 든 것도 함께 빠진다', () => {
  const start = growBranches(['가/나/다', '가/라', '마']);
  expect(drawn(dropBranch(start, idOf(start, '나')))).toEqual(['가', '-라', '마']);
  expect(drawn(dropBranch(start, idOf(start, '가')))).toEqual(['마']);
  expect(drawn(dropBranch(start, idOf(start, '마')))).toEqual(['가', '-나', '--다', '-라']);
});

test('만들 수 없는 이름은 어느 줄인지와 까닭을 알려 준다', () => {
  const start = growBranches(['계약/견적서', '회의록']);
  const named = (at: number, name: string) => start.map((one, i) => (i === at ? { ...one, name } : one));
  expect(wrongBranch(start)).toBeNull();
  expect(wrongBranch(named(1, '견적:서'))).toMatchObject({ id: start[1]!.id, text: expect.stringContaining('문자는 쓸 수 없습니다') });
  // 빈 줄은 만들지 않으면 그만이다. 안에 든 것이 있으면 이름이 있어야 한다.
  expect(wrongBranch(named(2, ' '))).toBeNull();
  expect(wrongBranch(named(0, ''))).toEqual({ id: start[0]!.id, text: '이름을 입력해 주세요' });
  // 한 줄에 안쪽 폴더까지 적어도 된다.
  expect(wrongBranch(named(2, '회의록/정기'))).toBeNull();
});
