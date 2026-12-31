/** 폴더 정리. 어떤 파일이 어디로 가서 무슨 이름이 되는지 먼저 보여 줌. 누르기 전에는 바꾸지 않음 */

import { ChevronDown, ChevronsDownUp, ChevronsUpDown } from 'lucide-react';
import { useEffect, useMemo, useRef, type Ref } from 'react';
import type { Untidy } from '../../bindings/core';
import { count } from '../../lib/format';
import type { MenuEntry } from '../../lib/menu';
import { explainFolder } from '../../lib/messages';
import { useSoftWidth } from '../../lib/motion';
import { SCOPE_SAYS } from '../../lib/tidy/ask';
import type { Scope } from '../../lib/tidy/plan';
import { isIdle, rowsOf, sayPlan, type Section } from '../../lib/tidy/rows';
import { grow, useScale } from '../../state/scale';
import { registerList, type ShownList } from '../../state/shown';
import { endTidy, setQuery, useTabs, type Pane } from '../../state/tabs';
import { applyTidy, followTidying, lookAgain, tidyingAt, undoWish, useTidy, wishFor, type Tidying } from '../../state/tidy';
import { openMenu, type At } from '../../state/ui';
import { isShut, sheetOf, turnAll, type Sheet } from '../../tidy';
import { useLift } from '../Dock';
import { Waiting } from '../Pane';
import { Button, IconButton } from '../parts';
import { useMenuButton } from '../Toolbar';
import { useRoom, useSize } from '../useSize';
import { AskBar } from './AskBar';
import { Changes, type ChangeList } from './Changes';
import { NameRules } from './NameRules';
import { useHalves } from './useHalves';
import { WayPicker } from './WayPicker';

const REFUSED: Record<Untidy, string> = {
  system: 'Windows가 쓰는 폴더라 정리하지 않습니다', program: '프로그램이 쓰는 폴더라 정리하지 않습니다',
  project: '프로젝트에 든 폴더라 정리하지 않습니다', home: 'Windows의 폴더가 모인 곳이라 정리하지 않습니다',
};

/** 이보다 좁으면 새 이름을 지금 이름의 아랫줄에 적음 */
const NARROW = 560;
/** 새 이름의 옆에 까닭까지 적을 수 있는 너비 */
const WIDE = 760;

const ACTIVE = 'input:not(.typed), [role="menu"], [role="dialog"] *';
const NOTHING: readonly Section[] = [];

export function Tidy({ pane, root }: { pane: Pane; root: string }) {
  const tidying = useTidy((all) => tidyingAt(all, root));
  useEffect(() => followTidying(root), [root]);
  const body = useRef<HTMLDivElement>(null);
  const { width } = useRoom(body, true);
  const sheet = tidying ? sheetOf(tidying, pane.query) : null;
  const scale = useScale((state) => state.value);
  const noted = width >= WIDE * scale;
  const halves = useHalves({ sections: sheet ? rowsOf(sheet.facts, sheet.plan, tidying!.wish.hand.out) : NOTHING, root, width, scale, noted });

  const list = useRef<ChangeList>(null);
  const latest = useRef(sheet?.entries ?? []);
  latest.current = sheet?.entries ?? [];
  useEffect(() => {
    const inside = (index: number) => Math.min(Math.max(index, 0), latest.current.length - 1);
    const shown: ShownList = {
      get entries() {
        return latest.current;
      },
      step: (index, _, dy) => inside(index + dy),
      page: (index, direction) => inside(index + direction * (list.current?.page() ?? 10)),
      reveal: (index) => list.current?.reveal(index),
      focus: () => list.current?.focus(),
      pointOf: (index) => {
        const { left, top } = body.current!.getBoundingClientRect();
        return list.current?.pointOf(index) ?? { x: left + 40, y: top + 80 };
      },
    };
    return registerList(pane.id, shown);
  }, [pane.id]);

  const ready = Boolean(sheet);
  const active = useTabs((state) => state.tabs.find((tab) => tab.id === state.active)?.focus === pane.id);
  useEffect(() => {
    if (active && !document.activeElement?.matches(ACTIVE)) list.current?.focus();
  }, [active, ready]);

  const leave = <Button onClick={() => endTidy(pane.id)}>목록으로</Button>;
  return (
    <div className="tidy" data-tidy={root} style={halves}>
      {tidying && !tidying.refused && <AskBar pane={pane} tidying={tidying} sheet={sheet} />}
      <div ref={body} className="tidy-body">
        {!tidying ? null
          : tidying.refused ? <div className="empty" role="alert"><p>{REFUSED[tidying.refused]}</p><div>{leave}</div></div>
          : tidying.error ? (
            <div className="empty" role="alert">
              <p>{explainFolder(tidying.error, root)}</p>
              <div><Button onClick={() => lookAgain(root)}>다시 시도</Button>{leave}</div>
            </div>
          )
          : !tidying.facts ? <Waiting text="둘러보는 중" onCancel={() => endTidy(pane.id)} />
          : !sheet ? (
            <div className="empty" role="alert">
              <p>정리할 방법을 찾지 못했습니다</p>
              <div>{tidying.past.length > 0 && <Button onClick={() => undoWish(root)}>고친 것 되돌리기</Button>}{leave}</div>
            </div>
          )
          : width > 0 && <View ref={list} pane={pane} tidying={tidying} sheet={sheet} stacked={width < NARROW * scale} noted={noted} />}
      </div>
      {tidying && sheet && !tidying.error && <Foot pane={pane} tidying={tidying} sheet={sheet} />}
    </div>
  );
}

interface ViewProps {
  ref: Ref<ChangeList>;
  pane: Pane;
  tidying: Tidying;
  sheet: Sheet;
  stacked: boolean;
  noted: boolean;
}

/** 무엇을 어떻게 정리할지 고르는 줄과, 바뀌는 것의 목록 */
function View({ ref, pane, tidying, sheet, stacked, noted }: ViewProps) {
  const { root, wish, turned } = tidying;
  const { facts, plan, sections } = sheet;
  const inner = useMemo(() => facts.look.files.some(({ folder, hidden }) => folder > 0 && !hidden), [facts.look]);
  const scopes = (Object.entries(SCOPE_SAYS) as [Scope, string][])
    .map(([scope, label]): MenuEntry => ({ label, checked: scope === wish.scope, run: () => reach(root, scope) }));
  // ‘그대로 두는 것’은 처음부터 접혀 있으므로 세지 않음
  const folds = sections.filter(({ key }) => key !== '#left');
  const open = folds.some((section) => !isShut(section, turned, ''));
  return (
    <>
      <header className="tidy-tools">
        <WayPicker tidying={tidying} facts={facts} />
        <NameRules tidying={tidying} style={plan.style} />
        {(inner || wish.scope !== 'here') && <Drop pane={pane} label="어디까지 정리할지" onOpen={(at) => openMenu(at, scopes)}>{SHORT[wish.scope]}</Drop>}
        {folds.length > 1 && !pane.query.trim() && (
          <IconButton icon={open ? ChevronsDownUp : ChevronsUpDown} label={open ? '모두 접기' : '모두 펼치기'} onClick={() => turnAll(root, sheet, turned, open)} />
        )}
      </header>
      <div className="tidy-pane">
        {!stacked && sections.length > 0 && <header className="tidy-heads"><h3>지금</h3><h3>정리한 뒤</h3></header>}
        <Changes ref={ref} pane={pane} tidying={tidying} sheet={sheet} stacked={stacked} noted={noted} />
        {!sections.length && <NoChange pane={pane} tidying={tidying} />}
      </div>
    </>
  );
}

/** 어디까지 정리할지 정함 */
const reach = (root: string, scope: Scope) => wishFor(root, (now) => ({ ...now, scope, widened: false }));

const SHORT: Record<Scope, string> = { here: '흩어진 파일만', names: '하위 폴더 이름까지', all: '하위 폴더까지 모두' };

function Drop({ pane, label, onOpen, children }: { pane: Pane; label: string; onOpen: (at: At) => void; children: string }) {
  const button = useMenuButton(pane, onOpen, true);
  const wide = useSoftWidth<HTMLButtonElement>(children);
  return <button ref={wide} type="button" className="tidy-drop" aria-label={`${label}, ${children}`} {...button}>{children}<ChevronDown size={14} strokeWidth={1.5} /></button>;
}

/** 바뀌는 것이 하나도 없거나, 찾은 것이 없을 때 */
function NoChange({ pane, tidying: { root, wish, facts } }: { pane: Pane; tidying: Tidying }) {
  const searching = pane.query.trim() !== '';
  const deeper = wish.scope === 'here' && facts!.look.files.some(({ folder }) => folder > 0);
  return (
    <div className="empty">
      <p>{searching ? '일치하는 항목이 없습니다' : '이미 가지런합니다'}</p>
      <div>
        {searching && <Button onClick={() => setQuery(pane.id, '')}>검색 지우기</Button>}
        {!searching && deeper && <Button onClick={() => reach(root, 'names')}>하위 폴더까지 보기</Button>}
      </div>
    </div>
  );
}

function Foot({ pane, tidying: { root, read }, sheet: { plan, facts } }: { pane: Pane; tidying: Tidying; sheet: Sheet }) {
  const idle = isIdle(plan);
  const reading = read < 1;
  const says = sayPlan(plan);
  const nothing = reading ? '파일을 읽는 중입니다' : '이미 가지런합니다';
  // 진행 상황이나 모아 둔 것의 막대가 이 줄을 가리지 않게 그 위로 올림
  const foot = useRef<HTMLElement>(null);
  const { height } = useSize(foot);
  useLift(Math.max(height + 12 - grow(16, 20, useScale((state) => state.value)), 0), 'foot');
  return (
    <footer ref={foot} className="tidy-foot">
      <p role="status">
        <strong className="whole" data-keep>{(says.length ? says : [nothing]).map((one, i) => <span key={one}>{i ? ` · ${one}` : one}</span>)}</strong>
        {facts.look.cut && <small>앞의 {count(facts.look.files.length)}개만 봤습니다</small>}
      </p>
      {idle && !reading ? <Button onClick={() => endTidy(pane.id)}>목록으로</Button> : (
        <Button kind="primary" disabled={reading} data-tip={reading ? undefined : 'Ctrl+Enter'} onClick={() => void applyTidy(pane.id, root)}>
          {reading ? `읽는 중 ${Math.floor(read * 100)}%` : '이대로 정리하기'}
        </Button>
      )}
    </footer>
  );
}
