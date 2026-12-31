/** 정리법. 폴더를 무엇으로 나눌지 하나만 고름. 닫히지 않아서 뒤에서 바뀌는 모습을 보며 견줌 */

import { ChevronDown } from 'lucide-react';
import { Popover } from 'radix-ui';
import { useEffect, useReducer, useRef, useState } from 'react';
import { useSoftWidth } from '../../lib/motion';
import { DEEP_SAYS } from '../../lib/tidy/ask';
import type { Facts } from '../../lib/tidy/plan';
import { WAYS, waysFor, withWay } from '../../lib/tidy/ways';
import { endOf, foresee, wishFor, type Tidying } from '../../state/tidy';
import { CheckRow } from '../parts';
import { Sheet } from '../Sheet';
import { Picks } from './Picks';

export function WayPicker({ tidying: { root, wish, read }, facts }: { tidying: Tidying; facts: Facts }) {
  const [open, setOpen] = useState(false);
  const { label } = WAYS[wish.split];
  const wide = useSoftWidth<HTMLButtonElement>(label);
  const [, redraw] = useReducer((count: number) => count + 1, 0);
  useEffect(() => (read === 1 ? foresee(facts, wish, waysFor(facts.look, wish.split), redraw) : undefined), [facts, wish, read]);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button ref={wide} type="button" className="tidy-drop" aria-label={`정리법, ${label}`}><small>정리법</small>{label}<ChevronDown size={14} strokeWidth={1.5} /></button>
      </Popover.Trigger>
      <Popover.Portal><Ways root={root} wish={wish} facts={facts} shut={() => setOpen(false)} /></Popover.Portal>
    </Popover.Root>
  );
}

function Ways({ root, wish, facts, shut }: Pick<Tidying, 'root' | 'wish'> & { facts: Facts; shut: () => void }) {
  // 고르는 동안에는 줄도 글도 바뀌지 않게, 열 때 적은 것을 그대로 둠
  const [splits] = useState(() => waysFor(facts.look, wish.split));
  // 다 셈하기 전에 열었으면 나누는 방법만 적어 두었다가, 다 셈했을 때 이 폴더의 결과로 바꿈
  const ends = useRef<string[] | null>(null);
  const found = ends.current ? [] : splits.map((split) => endOf(facts, wish, split));
  if (!ends.current && found.every((end) => end !== undefined)) ends.current = found;
  const ways = splits.map((split, at) => {
    const { label, folders } = WAYS[split];
    return { value: split, label, end: split === 'keep' || !ends.current ? folders : ends.current[at] || '옮길 것 없음' };
  });
  return (
    <Sheet className="view-sheet tidy-sheet" aria-label="정리법" align="start" shut={shut}>
      <Picks label="정리법" value={wish.split} options={ways} onChange={(split) => wishFor(root, (now) => withWay(now, split))} />
      <div className="tidy-more"><CheckRow label={DEEP_SAYS} checked={wish.deep} onChange={(deep) => wishFor(root, (now) => ({ ...now, deep }))} /></div>
    </Sheet>
  );
}
