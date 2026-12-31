import { ArrowUp, ChevronDown, ChevronLeft, ChevronRight, Ellipsis, Package, PanelRight, Search, SlidersHorizontal, Trash2, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type MouseEvent } from 'react';
import { emptyTrash, togglePanel } from '../actions';
import { read } from '../lib/asked';
import { fadeAway, PANEL, useSlide } from '../lib/motion';
import { KINDS } from '../lib/projects';
import { openAskMenu, openMoreMenu, openProjectMenu, openVisitsMenu } from '../menus';
import { usePlaces } from '../state/places';
import { useProject } from '../state/projects';
import { focusList } from '../state/shown';
import { cleanOf, folderOf, focusPane, goUp, isWorking, parentPlace, placeOf, searchDeep, setQuery, step, tidyOf, type Pane } from '../state/tabs';
import { under, useUi, type At } from '../state/ui';
import { IconButton } from './parts';
import { PathBar } from './PathBar';
import { ViewButton } from './ViewSettings';

/** 누르면 메뉴가 바로 아래에 붙어 나오는 버튼 */
export function useMenuButton(pane: Pane, open: (at: At) => void, start = false) {
  const [at, setAt] = useState<At | null>(null);
  const shown = useUi((state) => at !== null && state.menu?.at === at);
  return {
    'aria-haspopup': 'menu' as const,
    'aria-expanded': shown,
    onClick: (event: MouseEvent<HTMLElement>) => {
      focusPane(pane.id);
      const now = under(event.currentTarget, start);
      setAt(now);
      open(now);
    },
  };
}

export function Toolbar({ pane, split }: { pane: Pane; split: boolean }) {
  const place = placeOf(pane);
  const more = useMenuButton(pane, (at) => void openMoreMenu(pane.id, at));
  // 나란히 보면 줄어든 칸의 끝까지, 하나로 합치면 넓어지는 칸을 따라감
  const bar = useRef<HTMLDivElement>(null);
  useSlide(bar, ':scope > :not(.path)', 'x', String(split), { time: PANEL });
  return (
    <div ref={bar} className="toolbar" onPointerDown={() => focusPane(pane.id)}>
      <StepButton pane={pane} by={-1} />
      <StepButton pane={pane} by={1} />
      {place.kind !== 'home' && (
        <IconButton icon={ArrowUp} label="상위 폴더" keys="Alt+↑" disabled={parentPlace(pane) === null} onClick={() => goUp(pane.id)} />
      )}
      <PathBar pane={pane} split={split} />
      <ProjectButton pane={pane} />
      {place.kind === 'trash' && <EmptyButton />}
      <SearchField pane={pane} />
      <ViewButton pane={pane} off={folderOf(pane) === null || isWorking(pane)} />
      <IconButton icon={Ellipsis} label="더보기" {...more} />
      {!split && <IconButton icon={PanelRight} label="오른쪽 패널" className="panel-open" onClick={togglePanel} />}
    </div>
  );
}

/** 이만큼 누르고 있으면 목록이 나옴 */
const HOLDS = 450;

/** 뒤로와 앞으로. 길게 누르거나 오른쪽 클릭하면 다녀온 곳이 나옴. 누른 채 끌어가 놓아도 골라짐 */
function StepButton({ pane, by }: { pane: Pane; by: -1 | 1 }) {
  const holding = useRef(0);
  const held = useRef(false);
  const letGo = () => clearTimeout(holding.current);
  const show = (button: Element) => {
    letGo();
    focusPane(pane.id);
    openVisitsMenu(pane.id, by, under(button, true));
  };
  useEffect(() => letGo, []);
  return (
    <IconButton
      icon={by < 0 ? ChevronLeft : ChevronRight} label={by < 0 ? '뒤로' : '앞으로'} keys={by < 0 ? 'Alt+←' : 'Alt+→'}
      data-wide={by > 0 ? '' : undefined} disabled={!pane.visits[pane.at + by]}
      onPointerDown={({ button, currentTarget }) => {
        held.current = false;
        if (button !== 0) return;
        holding.current = window.setTimeout(() => {
          held.current = true;
          show(currentTarget);
        }, HOLDS);
      }}
      onPointerUp={letGo} onPointerLeave={letGo} onPointerCancel={letGo}
      onClick={() => {
        if (!held.current) step(pane.id, by);
        held.current = false;
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        show(event.currentTarget);
      }}
    />
  );
}

/** 보고 있는 폴더가 프로젝트일 때만 나옴. 앱으로 만들거나 보내기 좋게 묶음 */
function ProjectButton({ pane }: { pane: Pane }) {
  const project = useProject(folderOf(pane));
  const button = useMenuButton(pane, (at) => project && openProjectMenu(project, at));
  if (!project) return null;
  return (
    <button ref={fadeAway} type="button" className="icon-button labeled" aria-label="프로젝트" data-tip={KINDS[project.kind]} {...button}>
      <Package size={16} strokeWidth={1.5} /><span>프로젝트</span><ChevronDown size={14} strokeWidth={1.5} />
    </button>
  );
}

/** 휴지통에 무엇이 있을 때만 나옴 */
function EmptyButton() {
  const isEmpty = usePlaces((state) => !state.trash?.length);
  if (isEmpty) return null;
  return (
    <button ref={fadeAway} type="button" className="icon-button labeled" aria-label="휴지통 비우기" data-tip="휴지통 비우기" onClick={emptyTrash}>
      <Trash2 size={16} strokeWidth={1.5} /><span>비우기</span>
    </button>
  );
}

function SearchField({ pane }: { pane: Pane }) {
  const { kind } = placeOf(pane);
  const label = kind === 'home' ? '파일과 폴더 찾기'
    : kind === 'trash' ? '휴지통에서 찾기'
    : tidyOf(pane) !== undefined ? '바뀌는 이름에서 찾기'
    : cleanOf(pane) !== undefined ? '찾은 것에서 찾기' : '이 폴더에서 찾기';
  const opened = useUi((state) => state.searching === pane.id);
  const input = useRef<HTMLInputElement>(null);
  const conditions = useMenuButton(pane, (at) => openAskMenu(pane.id, at));
  /** 이름만으로 거르는 곳에는 고를 조건이 없음 */
  const asks = kind !== 'network' && !isWorking(pane);
  const chosen = useMemo(() => asks && read(pane.query).tokens.length > 0, [asks, pane.query]);
  const open = opened || pane.query !== '' || conditions['aria-expanded'];

  useEffect(() => {
    if (!opened) return;
    const field = input.current!;
    field.focus();
    // 메뉴에서 고른 조건 뒤에 이어 적을 때는 적힌 것을 지우지 않음
    if (field.value.endsWith(':')) field.setSelectionRange(field.value.length, field.value.length);
    else field.select();
  }, [opened]);

  const close = () => {
    setQuery(pane.id, '');
    useUi.setState({ searching: null });
    focusList();
  };
  return (
    <>
      <IconButton icon={Search} label="찾기" keys="Ctrl+F" className="search-open" onClick={() => useUi.setState({ searching: pane.id })} />
      <div className="search" role="search" data-open={open || undefined} data-filled={pane.query !== '' || undefined} data-asks={asks || undefined}>
        <Search size={16} strokeWidth={1.5} />
        <input
          ref={input}
          className="field"
          value={pane.query}
          placeholder={label}
          aria-label={label}
          spellCheck={false}
          onChange={(event) => setQuery(pane.id, event.target.value)}
          onFocus={() => {
            focusPane(pane.id);
            useUi.setState({ searching: pane.id });
          }}
          onBlur={() => useUi.setState((state) => (state.searching === pane.id ? { searching: null } : state))}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === 'Enter') searchDeep(pane.id, event.ctrlKey);
            else if (event.key === 'Escape') close();
          }}
        />
        {pane.query !== '' && <IconButton icon={X} label="검색 지우기" small className="search-clear" onClick={close} />}
        {/* 누르는 동안에도 찾기 칸에 글을 적던 자리가 그대로여야, 좁은 창에서 칸이 접히지 않음 */}
        {asks && (
          <IconButton
            icon={SlidersHorizontal} label="찾기 조건" small className="search-ask" data-on={chosen || undefined}
            onMouseDown={(event) => event.preventDefault()} {...conditions}
          />
        )}
      </div>
    </>
  );
}
