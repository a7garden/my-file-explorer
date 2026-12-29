/** 정리법. 폴더 나누는 방법과 이름 짓는 방법을 한 번에 고른다. 닫히지 않아서, 뒤에서 바뀌는 모습을 보며 견준다. */

import { ChevronDown } from 'lucide-react';
import { Popover } from 'radix-ui';
import { useState } from 'react';
import { WAY_KEYS, wayOf, WAYS, withWay, type WayKey } from '../../lib/tidy/ways';
import { wishFor, type Tidying } from '../../state/tidy';
import { Sheet } from '../Sheet';

export function WayPicker({ tidying }: { tidying: Tidying }) {
  const [open, setOpen] = useState(false);
  const now = wayOf(tidying.wish);
  const label = now ? WAYS[now].label : '직접 고름';
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" className="tidy-drop" aria-label={`정리법, ${label}`}><small>정리법</small>{label}<ChevronDown size={14} strokeWidth={1.5} /></button>
      </Popover.Trigger>
      <Popover.Portal><Ways tidying={tidying} now={now} shut={() => setOpen(false)} /></Popover.Portal>
    </Popover.Root>
  );
}

function Ways({ tidying: { root, suited }, now, shut }: { tidying: Tidying; now: WayKey | null; shut: () => void }) {
  return (
    <Sheet className="view-sheet tidy-ways" aria-label="정리법" align="start" shut={shut}>
      <div role="radiogroup" aria-label="정리법">
        {WAY_KEYS.map((key) => {
          const { label, folders, sample } = WAYS[key];
          return (
            <button key={key} type="button" role="radio" aria-checked={key === now} onClick={() => key !== now && wishFor(root, (wish) => withWay(wish, key))}>
              <strong>{label}{key === suited && <em>추천</em>}</strong>
              <small className="cut">{folders} · {sample}</small>
            </button>
          );
        })}
      </div>
    </Sheet>
  );
}
