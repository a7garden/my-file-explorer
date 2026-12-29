/** 정리법. 폴더를 무엇으로 나눌지 하나만 고른다. 닫히지 않아서, 뒤에서 바뀌는 모습을 보며 견준다. */

import { ChevronDown } from 'lucide-react';
import { Popover } from 'radix-ui';
import { useEffect, useState } from 'react';
import { DEEP_SAYS } from '../../lib/tidy/ask';
import { itemsOf } from '../../lib/tidy/items';
import type { Facts } from '../../lib/tidy/plan';
import { WAYS, waysFor, withWay } from '../../lib/tidy/ways';
import { endOf, foresee, wishFor, type Tidying } from '../../state/tidy';
import { CheckRow } from '../parts';
import { Sheet } from '../Sheet';
import { Picks } from './Picks';

export function WayPicker({ tidying: { root, wish, read }, facts }: { tidying: Tidying; facts: Facts }) {
  const [open, setOpen] = useState(false);
  const { label } = WAYS[wish.split];
  useEffect(() => (read === 1 ? foresee(facts, wish, waysFor(itemsOf(facts.look), wish.split)) : undefined), [facts, wish, read]);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" className="tidy-drop" aria-label={`정리법, ${label}`}><small>정리법</small>{label}<ChevronDown size={14} strokeWidth={1.5} /></button>
      </Popover.Trigger>
      <Popover.Portal><Ways root={root} wish={wish} facts={facts} shut={() => setOpen(false)} /></Popover.Portal>
    </Popover.Root>
  );
}

function Ways({ root, wish, facts, shut }: Pick<Tidying, 'root' | 'wish'> & { facts: Facts; shut: () => void }) {
  // 고르는 동안에는 줄도 글도 바뀌지 않게, 열 때 적은 것을 그대로 둔다. 아직 다 셈하지 못했으면 모두 어떤 폴더가 생기는지만 적는다.
  const [ways] = useState(() => {
    const splits = waysFor(itemsOf(facts.look), wish.split);
    const known = splits.every((split) => endOf(facts, wish, split) !== undefined);
    return splits.map((split) => {
      const { label, folders } = WAYS[split];
      return { value: split, label, end: split === 'keep' || !known ? folders : endOf(facts, wish, split) || '옮길 것 없음' };
    });
  });
  return (
    <Sheet className="view-sheet tidy-sheet" aria-label="정리법" align="start" shut={shut}>
      <Picks label="정리법" value={wish.split} options={ways} onChange={(split) => wishFor(root, (now) => withWay(now, split))} />
      <div className="tidy-more"><CheckRow label={DEEP_SAYS} checked={wish.deep} onChange={(deep) => wishFor(root, (now) => ({ ...now, deep }))} /></div>
    </Sheet>
  );
}
