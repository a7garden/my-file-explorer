/** 이름 규칙. 이름의 모양을 하나만 고름. 닫히지 않아서 뒤에서 바뀌는 이름을 보며 고름 */

import { ChevronDown } from 'lucide-react';
import { Popover } from 'radix-ui';
import { useState } from 'react';
import { useSoftWidth } from '../../lib/motion';
import { LOOK_KEYS, lookOf, LOOKS, patternOf, renaming, styled, withLook, type Look } from '../../lib/tidy/looks';
import type { Style } from '../../lib/tidy/names';
import { wishFor, type Tidying } from '../../state/tidy';
import { CheckRow } from '../parts';
import { Sheet } from '../Sheet';
import { Picks } from './Picks';

interface RulesProps {
  tidying: Tidying;
  /** 지금 이름을 맞추는 모양 */
  style: Style;
}

export function NameRules(props: RulesProps) {
  const [open, setOpen] = useState(false);
  const look = lookOf(props.tidying.wish, props.style);
  const label = look ? LOOKS[look].label : patternOf(props.style);
  const wide = useSoftWidth<HTMLButtonElement>(label);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button ref={wide} type="button" className="tidy-drop" aria-label={`이름 규칙, ${label}`}><small>이름 규칙</small>{label}<ChevronDown size={14} strokeWidth={1.5} /></button>
      </Popover.Trigger>
      <Popover.Portal><Rules {...props} shut={() => setOpen(false)} /></Popover.Portal>
    </Popover.Root>
  );
}

function Rules({ tidying: { root, wish }, style, shut }: RulesProps & { shut: () => void }) {
  const look = lookOf(wish, style);
  // 말로 부탁한 모양이 여기에 없으면 한 줄을 더 둠. 돌아올 수 있게 닫을 때까지 남김
  const [said] = useState(() => (look ? null : { label: patternOf(style), style: wish.style }));
  const options: { value: Look | 'said'; label: string }[] = LOOK_KEYS.map((value) => ({ value, label: LOOKS[value].label }));
  if (said) options.splice(1, 0, { value: 'said', label: said.label });
  return (
    <Sheet className="view-sheet tidy-sheet tidy-names" aria-label="이름 규칙" align="start" shut={shut}>
      <Picks
        label="이름 규칙" value={look ?? 'said'} options={options}
        onChange={(value) => wishFor(root, (now) => (value === 'said' ? styled(now, said!.style) : withLook(now, value)))}
      />
      <div className="tidy-more">
        <CheckRow label="날짜가 없으면 고친 날 붙이기" checked={wish.stamp && look !== 'still'} onChange={(stamp) => wishFor(root, (now) => ({ ...renaming(now), stamp }))} />
      </div>
    </Sheet>
  );
}
