/** 정리법마다 다른 이름의 짜임. 이름을 고치는 규칙과 달리, 골라야만 쓴다. */

import { dayOf, spanIn, type Day } from './dates';
import { isGiven, readSpot, reworded, type Item } from './items';
import { kindLast, readName } from './names';
import { isCommon, keyOf } from './topics';

/** 문서의 종류를 이름의 끝에 / 차례를 두 자리로 / 사진을 폴더 이름과 번호로 / 사업 이름을 이름의 맨 앞에 */
export type Form = 'kind' | 'pad' | 'serial' | 'lead';

/** 고르는 곳에 적는 말과, 그렇게 지은 이름의 예 */
export const FORM_SAYS: Record<Form, [label: string, sample: string]> = {
  lead: ['사업 이름은 맨 앞에', '기획안 → AI_기획안'],
  kind: ['문서의 종류는 이름 끝에', '견적서 카페 하루 → 카페 하루 견적서'], pad: ['차례는 두 자리로', '3주차 → 03주차'], serial: ['사진은 폴더 이름과 번호로', 'IMG_2041 → 2026-12-03 제주 여행 001'],
};

/** 문서의 종류 뒤에 와서, 그 문서가 아니라 다른 것을 말하게 하는 말. ‘견적서 요청 메일’은 견적서가 아니다. */
export const ABOUT = new Set('요청 요청서 요청사항 방법 메일 문의 회신 답변 검토 비교 비교표 변경 취소 재발행 발행 접수 승인 받기 보내기 규칙 예시 샘플 폼 대장 관리 통계 분석 준비 계획'.split(' '));

const COUNTED = /(?<![\d.,])(\d)(?=\s?(?:주차|차시|회차|강)(?![가-힣]))|(?<=(?:^|[\s_-])(?:week|lecture|lec|chapter|ch)[\s_-]?)(\d)(?![\d.])/gi;

/** 사람이 지은 이름의 낱말을 고른 짜임으로 다시 놓는다. 한 번 고친 것은 더 고칠 것이 없다. */
export function formed(item: Item, forms: readonly Form[]): Item {
  if (!forms.length || item.left || item.part || item.name.made || item.name.blank || isGiven(item)) return item;
  let now = item;
  const { words, use } = item;
  const others = words.slice(1);
  if (forms.includes('kind') && use?.word && words[0] === use.word && !others.every((word) => /^\d/.test(word)) && !others.some((word) => ABOUT.has(word) || (word.length > 1 && isCommon(word) && !/^\d/.test(word)))) {
    const text = kindLast(now.name, use.word);
    if (text) now = reworded(now, text, 'kind');
  }
  if (forms.includes('pad')) {
    const text = now.name.text.replace(COUNTED, '0$&');
    if (text !== now.name.text) now = reworded(now, text, 'pad');
  }
  return now;
}

/** 사진을 옮기는 기계나 프로그램이 지은 폴더 */
const DEVICES = /^(?:dcim|\d{3}[a-z_]{3,}|camera ?roll|카메라 ?롤|saved pictures|저장된 사진|screenshots?|onedrive|google ?drive|dropbox|icloud.*)$/i;

/** 사진 이름에 넣을 폴더의 이름. ‘2026-08-12 제주 여행’이면 ‘제주 여행’이고, 날짜나 ‘사진’뿐이면 null */
export function albumIn(name: string): string | null {
  const { label, vague, day, group } = readSpot('', name);
  if (vague || day || group || DEVICES.test(label.trim())) return null;
  // 며칠을 묶어 적은 것이면 끝날까지 뺀다.
  const rest = spanIn(label) ? label.replace(/^[\d.\-년월일/ ]*\d(?:일)?(?:\s*~\s*[\d.\-년월일/ ]*\d(?:일)?)?/, '') : label;
  // 언제인지는 날짜로 따로 적는다.
  const words = readName(rest, Date.now()).words.filter((word) => !/^(?:19|20)\d\d년?$/.test(word));
  return words.length && !words.every((word) => isCommon(word.toLowerCase())) ? words.join(' ') : null;
}

/** 폴더 이름과 번호로 지을 사진인지. 사람이 지은 이름은 바꾸지 않는다. */
export const isNumbered = ({ group, left, name, titled }: Item) =>
  !left && (group === 'image' || group === 'video') && (name.made?.by === 'photo' || name.made?.by === 'chat' || (name.blank && !titled));

/** 이 이름이 그 앨범의 몇 번째인지. ‘2026-08-12 제주 여행 007.jpg’는 7이다. 아니면 0 */
export function numberIn(name: string, album: string): number {
  const { day, words } = readName(name, Date.now());
  const number = words.at(-1) ?? '';
  return day && /^\d{3,5}$/.test(number) && keyOf(words.slice(0, -1).join('')) === keyOf(album) ? Number(number) : 0;
}

export type Shot = Day & { time?: string; turn?: number };

/** 찍은 차례대로 세운다. */
export function inTurn(a: Shot, b: Shot): number {
  const at = ({ year, month, day = 0 }: Shot) => year * 10_000 + month * 100 + day;
  return at(a) - at(b) || (a.time ?? '').localeCompare(b.time ?? '') || (a.turn ?? 0) - (b.turn ?? 0);
}

/** 고친 때. 찍은 때를 모르는 사진에 쓴다. */
export const lastly = ({ file }: Item): Shot => dayOf(file.modified);
