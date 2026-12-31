/** 시험에서 쓰는, 아무렇게나 어질러진 폴더. 실패한 폴더는 씨앗으로 다시 만들어 볼 수 있음 */

import { apply, DAY, drawn, factsOf, filesIn, START, wish, type Tree } from './made';
import { plan, type Wish } from './plan';

/** 같은 씨앗이면 같은 차례로 나오는 수 */
export function dice(seed: number) {
  let state = seed;
  const next = () => {
    state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
    return state / 2_147_483_648;
  };
  const one = <T,>(list: readonly T[]) => list[Math.floor(next() * list.length)]!;
  return { next, one, chance: (share: number) => next() < share, upTo: (most: number) => Math.floor(next() * (most + 1)) };
}

export const SUBJECTS = ['카페 하루', '카페하루', '봄_이벤트', '마케팅 계획', '제주 여행', '우리집', 'Project Alpha', '3학년 2반', '이준호', 'summer-camp', '2026 예산'];
const THINGS = ['영수증', '견적서', '계약서', '회의록', '메뉴판', '로고', '일정표', '보고서', 'invoice', '사진', '발표자료', '정산', '매뉴얼', '출석부', '안내문'];
const ENDS = ['', '', '', ' 최종', '_최종', ' 진짜최종', '_수정', ' v2', '_v3', ' (1)', ' (2)', ' - 복사본', '_final', ' 수정본 (1)', '최종최종', ' ver.2', '_초안'];
const LEADS = [null, null, '영수증', '하루 상사\n견 적 서\n작성일 2026-11-03', '표준근로계약서', '회의록(1차)', '모두 함께해요\n다음 줄'];
const EXTS = ['.hwp', '.pdf', '.docx', '.xlsx', '.pptx', '.jpg', '.PNG', '.txt', '.zip', '.mp4', '.psd', '.JPG', '.heic', '.mp3', '.exe', '.xyz'];
export const FOLDERS = ['사진', '이미지', '문서', '새 폴더', '새 폴더 (2)', '카페 하루', '영수증', '2026-10', '2026-11', '기타', 'ㅇㅇ', '01_기획', '02 디자인', 'Photos', '카페 하루 (1)', '제주 여행', 'backup', '사진 (2)', '카페하루', '2026.10', '2026-10 (2)', '문서 - 복사본', '2026-11-01~05', '이전 판'];

/** 사람이 어질러 놓은 것처럼 이름을 지음 */
function messyName({ one, chance, upTo }: ReturnType<typeof dice>, mixed: boolean): string {
  const two = (n: number) => String(n).padStart(2, '0');
  const [month, day] = [two(9 + upTo(2)), two(1 + upTo(27))];
  const clock = `${two(upTo(23))}${two(upTo(59))}${two(upTo(3))}`;
  if (chance(0.3)) {
    return one([
      `KakaoTalk_2026${month}${day}_${clock}${upTo(999)}.jpg`, `IMG_2026${month}${day}_${clock}.jpg`, `IMG_${1000 + upTo(20)}.JPG`, `IMG_${1000 + upTo(20)}.MOV`, `Screenshot_2026${month}${day}-${clock}.png`,
      `스크린샷 2026-${month}-${day} ${clock}.png`, `2026${month}${day}_${clock}.jpg`, `문서${upTo(9)}.docx`, '제목 없음.hwp', '새 텍스트 문서.txt', `새 텍스트 문서 (${2 + upTo(3)}).txt`, 'image.png', `image (${1 + upTo(4)}).png`,
      `${upTo(30)}.jpg`, 'ㅁㄴㅇㄹ.txt', 'download.pdf', `IMG-2026${month}${day}-WA000${upTo(9)}.jpg`, `여행 (${1 + upTo(6)}).jpg`, `녹음 ${upTo(5)}.m4a`, 'desktop.ini', '프로그램.lnk', '받는 중.crdownload',
      `2026-${month}-${day} ${clock.slice(0, 5)}${upTo(9)} 카톡.jpg`, `2026-${month}-${day} ${clock}-2.jpg`,
    ]);
  }
  const date = one([`2026${month}${day}`, `2026-${month}-${day}`, `26${month}${day}`, `2026.${month}.${day}`, `2026년 ${+month}월 ${+day}일`, `${+month}월${+day}일`, `(2026.${month}.${day})`, `2026-${month}`]);
  const [gap, sep, subject, thing] = [one([' ', '_', '-', ' ']), one([' ', '_', '', ' - ']), one(SUBJECTS), one(THINGS)];
  const body = !mixed || chance(0.4) ? `${subject}${sep}${thing}` : one([`${thing}${sep}${subject}`, `${thing}(${subject})`, `[${thing}] ${subject} 1차`, `${subject} ${1 + upTo(14)}주차 ${thing}`, `${thing} ${upTo(12)}강 ${subject}`, `${thing} 요청 ${subject}`]);
  const name = chance(0.45) ? (chance(0.5) ? `${date}${gap}${body}` : `${body}${gap}${date}`) : body;
  return `${chance(0.1) ? `${upTo(12)}. ` : ''}${name}${one(ENDS)}${one(EXTS)}`;
}

/** `mixed`면 낱말의 차례가 뒤섞인 이름도 있음 */
export function messy(seed: number, mixed = false): Tree {
  const roll = dice(seed);
  const all: Tree = new Map();
  const dirs = [''];
  for (let n = roll.upTo(9); n > 0; n -= 1) {
    const dir = `${roll.one(dirs.filter((path) => path.split('/').length < 3))}/${roll.one(FOLDERS)}`.replace(/^\//, '');
    if (!dirs.includes(dir)) dirs.push(dir);
  }
  for (const dir of dirs) if (dir && roll.chance(0.2)) all.set(`${dir}/`, null);
  const seen = new Set<string>();
  for (let n = 3 + roll.upTo(60); n > 0; n -= 1) {
    const dir = roll.chance(0.6) ? '' : roll.one(dirs);
    const path = `${dir}${dir && '/'}${messyName(roll, mixed)}`;
    if (seen.has(path.toLowerCase()) || dirs.some((one) => one.toLowerCase() === path.toLowerCase())) continue;
    seen.add(path.toLowerCase());
    const taken = roll.chance(0.3) ? `2026-1${roll.upTo(1)}-0${1 + roll.upTo(8)}T0${roll.upTo(9)}:0${roll.upTo(2)}:00` : null;
    all.set(path, {
      size: 1 + roll.upTo(300), modified: START - roll.upTo(40) * DAY + roll.upTo(3) * 3_600_000,
      detail: { taken: /\.(jpe?g|heic)$/i.test(path) ? taken : null, title: roll.chance(0.6) ? `${roll.one(SUBJECTS)} ${roll.one(THINGS)}` : null, lead: /\.(hwp|pdf|docx|xlsx|txt)$/.test(path) ? roll.one(LEADS) : null },
    });
  }
  return all;
}

/** 씨앗마다 폴더 하나를 두 번 정리해 봄. 잃는 파일이 없고, 따른 정리법으로 다시 열면 바꿀 것이 없어야 함 */
export function tidyTwice(from: number, to: number, wishes: Partial<Wish>[], mixed = false) {
  for (let seed = from; seed <= to; seed += 1) {
    const more = wishes[seed % wishes.length]!;
    const before = messy(seed, mixed);
    // 이것저것 모이는 곳은 나누는 규칙이 조금 다름
    const name = seed % 3 ? undefined : '다운로드';
    const fail = (says: string, after?: Tree) => new Error(`${says}\n${seed} ${JSON.stringify(more)}\n${drawn(before)}${after ? `\n\n→\n${drawn(after)}` : ''}`);
    const first = plan(factsOf(before, name), wish(more));
    let after: Tree;
    try {
      after = apply(before, first.steps);
    } catch (error) {
      throw fail((error as Error).message);
    }
    for (const { item, name, why } of first.changes.values()) if (name !== item.file.name && !why.length) throw fail(`까닭이 없다: ${name}`);
    if (filesIn(after) !== filesIn(before) - first.steps.copies.length) throw fail('잃은 파일이 있다', after);
    const { steps } = plan(factsOf(after, name), wish({ ...more, split: first.split }));
    if (Object.values(steps).flat().length) throw fail(`두 번째에 ${JSON.stringify(steps)}`, after);
  }
}
