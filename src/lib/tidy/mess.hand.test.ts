import { test } from 'vitest';
import { EXAMPLES, grant, hear } from './ask';
import { leaveOut, mergeFolder, nameFile, nameFolder, sendTo, suggestAgain } from './hand';
import { apply, drawn, factsOf, filesIn, wish, type Tree } from './made';
import { dice, FOLDERS, messy, SUBJECTS } from './mess';
import { FIRST_WISH, plan, type Hand, type Plan, type Wish } from './plan';
import { rowsOf } from './rows';

/** 손으로 고친 것과 어긋난 데가 있으면 알려 준다. */
function broken(before: Tree, made: Plan, facts: ReturnType<typeof factsOf>, { names, places, folders, out }: Hand): string | null {
  if (filesIn(apply(before, made.steps)) !== filesIn(before) - made.steps.copies.length) return '잃은 파일이 있다';
  const at = new Map(facts.paths.map((path, index) => [path, index]));
  const changeOf = (path: string) => made.changes.get(at.get(path)!);
  for (const [path, name] of Object.entries(names)) {
    if (!(changeOf(path)?.name ?? path.slice(path.lastIndexOf('/') + 1)).startsWith(name.replace(/\.[^.]*$/, ''))) return `정한 이름이 아니다: ${path} → ${changeOf(path)?.name}`;
  }
  for (const path of [...Object.keys(names), ...Object.keys(places)]) if (changeOf(path)?.same) return `손댄 것을 버린다: ${path}`;
  for (const path of out) if (changeOf(path)) return `빼 둔 것이 바뀐다: ${path}`;
  const isLeft = (path: string) => out.some((one) => path === one || path.startsWith(`${one}/`));
  for (const { path } of made.changes.values()) if (isLeft(path) && !Object.hasOwn(names, path) && !Object.hasOwn(places, path)) return `빼 둔 폴더에 든 것이 바뀐다: ${path}`;
  const { renames, emptied, lifted } = made.steps;
  for (const path of [...renames.map(({ from }) => from), ...lifted.map(({ from }) => from), ...emptied]) if (isLeft(path) && !Object.keys(folders).includes(path)) return `빼 둔 폴더가 바뀐다: ${path}`;
  const listed = rowsOf(facts, made, out).flatMap(({ rows }) => rows.flatMap(({ at }) => at ?? []));
  if (new Set(listed).size !== listed.length) return '한 파일이 목록에 두 번 나온다';
  return [...made.changes.keys()].every((index) => listed.includes(index)) ? null : '바뀌는 파일이 목록에 없다';
}

test('손으로 아무렇게나 고쳐도 덮어쓰거나 잃는 파일이 없고, 고친 대로 된다', () => {
  for (let seed = 1; seed <= 120; seed += 1) {
    const roll = dice(seed * 7 + 3);
    const before = messy(seed);
    const facts = factsOf(before);
    const files = facts.paths.filter((path) => !path.endsWith('desktop.ini'));
    let now = wish({ scope: roll.one(['here', 'names', 'all']), split: roll.one(['auto', 'use', 'section', 'kind', 'date', 'keep']) });
    const done: string[] = [];
    try {
      for (let turn = 0, made = plan(facts, now); turn < 8; turn += 1, made = plan(facts, now)) {
        const problem = broken(before, made, facts, now.hand);
        if (problem) throw new Error(problem);
        const open = made.places.filter(({ kept, gone }) => !kept && !gone);
        const [some, place, other] = [Array.from({ length: 1 + roll.upTo(3) }, () => roll.one(files)), roll.one(open), roll.one(open)];
        const hands: [string, () => Wish][] = [
          [`보내기 ${some} → ${place.key}`, () => sendTo(now, some, { key: place.key, name: place.name, parent: place.parent ?? '' })],
          [`새 폴더로 ${some}`, () => sendTo(now, some, { key: `+hand:${turn}`, name: roll.one(FOLDERS), parent: '' })],
          [`이름 ${some[0]}`, () => nameFile(now, some[0]!, `${roll.one(SUBJECTS)}${/\.[^.]*$/.exec(some[0]!)?.[0] ?? ''}`)],
          [`빼기 ${some}`, () => leaveOut(now, some)],
          [`폴더 빼기 ${place.key}`, () => (place.was ? leaveOut(now, [place.key]) : now)],
          [`폴더 이름 ${place.key} → ${other.name}`, () => (place.parent === null || !other.name ? now : nameFolder(now, place.key, other.name))],
          [`합치기 ${place.key} → ${other.key}`, () => (place.was === null ? mergeFolder(now, place.key, other.key) : now)],
          ['부탁', () => grant(now, hear(roll.one(EXAMPLES))!, FIRST_WISH)],
          [`처음대로 ${some}, ${place.key}`, () => suggestAgain(now, [...some, place.key])],
        ];
        const [says, act] = roll.one(hands);
        done.push(says);
        now = act();
      }
    } catch (error) {
      throw new Error(`${(error as Error).message}\n${seed} ${JSON.stringify(now)}\n${done.join('\n')}\n\n${drawn(before)}`, { cause: error });
    }
  }
});
