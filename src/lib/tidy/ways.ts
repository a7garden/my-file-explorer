/** 정리법. 나누는 방법을 하나만 고르면 어울리는 이름의 짜임까지 함께 켜짐 */

import type { Form } from './forms';
import type { Item } from './items';
import { ALBUM, isShot, type Split } from './place';
import type { Wish } from './plan';

interface Way {
  label: string;
  /** 어떤 폴더가 생기는지. 이 폴더에서 나올 결과를 세어 보지 못했을 때 적음 */
  folders: string;
  /** 함께 켜는 이름의 짜임 */
  forms: readonly Form[];
}

/** 고르는 곳에 놓는 차례대로 */
export const WAYS: Record<Split, Way> = {
  auto: { label: '알아서', folders: '있던 폴더에 넣고, 모이는 것만 새 폴더로', forms: [] },
  habit: { label: '이 폴더 관례', folders: '이 폴더가 나눠 온 방법대로', forms: [] },
  use: { label: '문서 종류별', folders: '계약서, 회의록, 보고서처럼', forms: [] },
  section: { label: '프로젝트별', folders: '이름 맨 앞에 적은 프로젝트마다', forms: ['lead'] },
  topic: { label: '주제별', folders: '이름에 되풀이되는 말마다', forms: [] },
  month: { label: '월별', folders: '2026-11, 2026-12처럼', forms: [] },
  year: { label: '연도별', folders: '2025, 2026처럼', forms: [] },
  date: { label: '날짜별', folders: '몇 달치면 달마다, 여러 해면 해마다', forms: [] },
  kind: { label: '파일 형식별', folders: '한글, 엑셀, PDF, 사진처럼', forms: [] },
  event: { label: '찍은 날끼리', folders: '이어서 찍은 사진을 한 폴더로', forms: ['serial'] },
  keep: { label: '이름만 맞추기', folders: '폴더는 그대로', forms: [] },
};

/** 다른 정리법과 겹쳐서, 말로 부탁했을 때만 고르는 곳에 나오는 것 */
const ASKED: readonly Split[] = ['topic', 'date'];

/** 고르는 곳에 놓을 정리법. ‘찍은 날끼리’는 사진이 많을 때만 나옴 */
export const waysFor = (items: readonly Item[], now: Split): Split[] =>
  (Object.keys(WAYS) as Split[]).filter((split) => split === now || (!ASKED.includes(split) && (split !== 'event' || items.filter((item) => !item.left && isShot(item)).length >= ALBUM)));

/**
 * 고른 것만 정리하게 함. 폴더도 골랐으면(`deeper`) 그 안까지 보고, `only`가 null이면 모두 정리함
 * 고른 폴더를 보느라 넓힌 범위는 다음 것까지 따라가지 않음
 */
export function pickOnly(wish: Wish, only: Wish['only'], deeper = false): Wish {
  const scope = wish.widened ? 'here' : wish.scope;
  const widened = only !== null && deeper && scope === 'here';
  return { ...wish, only, widened, scope: widened ? 'names' : scope };
}

/** 이 정리법으로 바꿈. 따로 고른 이름의 모양, 부탁한 것, 손으로 고친 것은 그대로 둠 */
export function withWay(wish: Wish, split: Split): Wish {
  if (split === wish.split) return wish;
  const own = wish.forms.filter((form) => !WAYS[wish.split].forms.includes(form) && !WAYS[split].forms.includes(form));
  return { ...wish, split, forms: [...own, ...WAYS[split].forms] };
}
