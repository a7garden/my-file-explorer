/** 폴더 정리와 디스크 정리에서 읽어 둔 것을 치움. 떠나도 잠깐은 두어, 뒤로 돌아오면 바로 나옴 */

import { pathKey } from '../lib/paths';
import { useTabs, type Pane, type Visit } from './tabs';

const KEEP = 5 * 60_000;

interface Leaving {
  /** 치울 때를 재는 것. 보고 있으면 0 */
  leaving: number;
}

/** 오래 떠나 있으면 `rest`로 읽은 것만 버리고, 돌아갈 길이 없어졌으면 `forget`으로 모두 잊음 */
export function whenLeft<S extends Leaving>(
  kind: 'tidy' | 'clean', sessions: Map<string, S>, rest: (key: string, session: S) => void, forget: (key: string, session: S) => void,
) {
  const rootsOf = (visits: Visit[]) => new Set(visits.flatMap(({ [kind]: root }) => (root === undefined ? [] : [pathKey(root)])));
  useTabs.subscribe(({ panes }, before) => {
    if (panes === before.panes || !sessions.size) return;
    const all: Pane[] = Object.values(panes);
    const used = rootsOf(all.map((pane) => pane.visits[pane.at]!));
    const passed = rootsOf(all.flatMap((pane) => pane.visits));
    for (const [key, session] of sessions) {
      if (used.has(key) || !passed.has(key)) {
        clearTimeout(session.leaving);
        session.leaving = 0;
        if (!used.has(key)) forget(key, session);
      } else {
        session.leaving ||= window.setTimeout(() => {
          session.leaving = 0;
          rest(key, session);
        }, KEEP);
      }
    }
  });
}
