/** 폴더마다 지난번에 쓴 정리법을 글로 적고 다시 읽는다. 손으로 고친 것은 그때의 파일에만 맞으므로 적지 않는다. */

import { RULE_SAYS, SCOPE_SAYS, SHAPE_SAYS, type Ask } from './ask';
import { FORM_SAYS, type Form } from './forms';
import type { Gap, Style } from './names';
import type { Scope, Wish } from './plan';
import type { Split } from './place';
import type { Rule } from './rename';
import { WAYS } from './ways';

type Kept = Omit<Wish, 'only' | 'widened' | 'hand'>;

export function packed({ split, scope, style, off, stamp, forms, deep, asks }: Wish): string {
  return JSON.stringify({ split, scope, style, off, stamp, forms, deep, asks } satisfies Kept);
}

const isIn = <T extends string>(says: Record<T, unknown>, value: unknown): value is T => typeof value === 'string' && Object.hasOwn(says, value);
const listOf = (value: unknown): unknown[] => (Array.isArray(value) ? value : []);
const isText = (value: unknown): value is string => typeof value === 'string' && value !== '';

function askOf(value: unknown): Ask[] {
  const { kind, from, to, what, folder, by } = (value ?? {}) as Record<string, unknown>;
  switch (kind) {
    case 'swap': case 'folder': return isText(from) && typeof to === 'string' ? [{ kind, from, to }] : [];
    case 'collect': return isText(what) && isText(folder) ? [{ kind, what, folder, ...(by === 'month' || by === 'year' || by === 'event' ? { by } : {}) }] : [];
    case 'older': return isText(folder) ? [{ kind, folder }] : [];
    case 'leave': case 'section': return isText(what) ? [{ kind, what }] : [];
    default: return [];
  }
}

/** 적어 둔 것. 다른 버전이 적어서 읽을 수 없는 것은 버리고, 나누는 방법조차 모르면 null */
export function unpacked(text: string, first: Wish): Wish | null {
  let kept: Record<string, unknown>;
  try {
    kept = JSON.parse(text) ?? {};
  } catch {
    return null;
  }
  const { split, scope, off, stamp, forms, deep, asks } = kept;
  if (!isIn<Split>(WAYS, split) || !isIn<Scope>(SCOPE_SAYS, scope)) return null;
  const { shape, place, gap, inner } = (kept.style ?? {}) as Record<string, unknown>;
  const isGap = (value: unknown): value is Gap => value === ' ' || value === '_' || value === '-';
  const style: Partial<Style> = {
    ...(isIn<Style['shape']>(SHAPE_SAYS, shape) ? { shape } : {}), ...(place === 'front' || place === 'back' ? { place } : {}), ...(isGap(gap) ? { gap } : {}), ...(isGap(inner) ? { inner } : {}),
  };
  return {
    ...first, split, scope, style, stamp: stamp === true, deep: deep !== false, asks: listOf(asks).flatMap(askOf),
    off: listOf(off).filter((rule) => isIn<Rule>(RULE_SAYS, rule)), forms: listOf(forms).filter((form) => isIn<Form>(FORM_SAYS, form)),
  };
}
