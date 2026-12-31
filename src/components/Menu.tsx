import { Check } from 'lucide-react';
import { DropdownMenu } from 'radix-ui';
import { Fragment, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type RefObject } from 'react';
import type { MenuEntry, MenuItem } from '../lib/menu';
import { PANEL, useLeave } from '../lib/motion';
import { returnFocus } from '../state/shown';
import { closeMenu, pressOutside, useUi, type At, type OpenMenu } from '../state/ui';
import { useOutside, useWindowLeft } from './useOutside';

const Arrow = () => (
  <svg width="5" height="6" viewBox="0 0 5 6" fill="currentColor"><path d="M0 0 5 3 0 6z" /></svg>
);

function Inside({ item, icons }: { item: MenuItem; icons: boolean }) {
  const Icon = item.checked ? Check : item.icon;
  return (
    <>
      {icons && (Icon ? <Icon size={16} strokeWidth={1.5} /> : <svg width="16" height="16" />)}
      <span className="cut">{item.label}</span>
      {item.items ? <Arrow /> : item.keys && <small>{item.keys}</small>}
    </>
  );
}

/** 마우스를 움직여서 일어난 일인지. 키보드로 옮겨 갔으면 옆 메뉴를 바로 닫음 */
let pointing = false;
/** 방금 마우스가 지나온 자리 */
let trail: { x: number; y: number; at: number }[] = [];
/** 마우스가 멈추면 할 일 */
let resting = 0;
const watchInput = {
  onPointerMoveCapture: ({ clientX: x, clientY: y, timeStamp: at }: PointerEvent) => {
    pointing = true;
    clearTimeout(resting);
    trail = [...trail.filter((point, i) => i === trail.length - 1 || at - point.at < TRAIL), { x, y, at }];
  },
  onKeyDownCapture: (event: KeyboardEvent<HTMLElement>) => {
    pointing = false;
    clearTimeout(resting);
    acrossRow(event);
  },
};

/** 나란히 놓은 줄에서는 ←와 →로 오감. 위아래로는 줄 하나로 쳐서 맨 앞의 것부터 고름 */
function acrossRow(event: KeyboardEvent<HTMLElement>) {
  const all = (kind: string) => [...event.currentTarget.querySelectorAll<HTMLElement>(`${kind}:not([data-disabled])`)];
  const cells = all('.menu-cell');
  const at = cells.indexOf(document.activeElement as HTMLElement);
  const [line] = all('.menu-item');
  const next = at >= 0
    ? { ArrowLeft: cells.at(at - 1), ArrowRight: cells[(at + 1) % cells.length], ArrowUp: cells[at], ArrowDown: line }[event.key]
    : event.key === 'ArrowUp' && document.activeElement === line ? cells[0] : undefined;
  if (!next) return;
  event.preventDefault();
  next.focus();
}

/** 가는 쪽을 이만큼 전에 있던 자리로 판단함. 한 번에 1픽셀씩 움직여서는 알 수 없음 */
const TRAIL = 60;
/** 이만큼 멈춰 있으면 옆 메뉴로 가는 중이 아님 */
const RESTS = 70;
/** 옆 메뉴가 있는 항목을 가리킨 다음 그것이 열릴 때까지. 훑고 지나갈 때는 열리지 않음 */
const OPENS = 100;
/** 마우스가 떠난 옆 메뉴를 두는 시간. 다음 메뉴가 열릴 때까지보다 조금 길어 그 자리에서 바뀜 */
const LINGERS = OPENS + 30;

/** 마우스가 열려 있는 옆 메뉴로 가고 있는지. 가던 대로 가면 그 옆면에 닿는지를 봄 */
function headsAside(item: Element | null): boolean {
  const opened = item?.closest('[role="menu"]')?.querySelector('[aria-haspopup="menu"][aria-expanded="true"]');
  const aside = document.getElementById(opened?.getAttribute('aria-controls') ?? '')?.getBoundingClientRect();
  const [from, now] = [trail[0], trail.at(-1)];
  if (!aside || !from || !now) return false;
  const run = (aside.left > from.x ? aside.left : aside.right) - from.x;
  const passed = (now.x - from.x) / run;
  if (passed <= 0) return false;
  const lands = from.y + (now.y - from.y) / passed;
  return lands > aside.top && lands < aside.bottom;
}

/**
 * 가리킨 항목을 바로 고름. 옆 메뉴로 비스듬히 가는 중일 때만 기다리고, 멈추면 고른 것으로 봄
 * 라이브러리는 옆 메뉴가 떠 있으면 0.3초 동안 다른 항목을 보지 않아 직접 함
 */
function follow({ currentTarget: item, pointerType }: PointerEvent<HTMLElement>) {
  if (pointerType !== 'mouse' || document.activeElement === item) return;
  if (!headsAside(item)) item.focus({ preventScroll: true });
  else resting = window.setTimeout(() => item.matches(':hover') && item.focus({ preventScroll: true }), RESTS);
}

/** `time` 뒤에 함. 그때 옆 메뉴로 가는 중이면 거기에 닿거나 멈출 때까지 미룸 */
function later(timer: RefObject<number>, time: number, run: () => void) {
  timer.current = window.setTimeout(() => {
    if (performance.now() - (trail.at(-1)?.at ?? 0) < RESTS && headsAside(document.activeElement)) later(timer, RESTS, run);
    else run();
  }, time);
}

interface Side {
  /** 옆 메뉴가 열려 있는 항목 */
  at: number | null;
  /** 다른 옆 메뉴가 있던 자리에 바로 나온 것인지 */
  swapped: boolean;
}

/** 한 메뉴에서 옆 메뉴는 하나만 열림 */
function useSide() {
  const [side, setSide] = useState<Side>({ at: null, swapped: false });
  const latest = useRef(side);
  const closing = useRef(0);
  const opening = useRef(0);
  const set = (next: Side) => setSide((latest.current = next));
  const keep = () => {
    clearTimeout(closing.current);
    closing.current = 0;
  };
  const pass = () => clearTimeout(opening.current);
  /** 열려 있는 옆 메뉴 안으로 들어왔음. 닫으려던 것도, 다른 것을 열려던 것도 거둠 */
  const stay = () => {
    keep();
    pass();
  };
  useEffect(() => stay, []);
  const linger = () => {
    keep();
    later(closing, LINGERS, () => set({ at: null, swapped: false }));
  };
  const turn = (index: number, open: boolean) => {
    const { at } = latest.current;
    if (open) {
      stay();
      if (at !== index) set({ at: index, swapped: at !== null });
    } else if (at === index) {
      if (!pointing) {
        keep();
        set({ at: null, swapped: false });
      } else if (!closing.current) linger();
    }
  };
  return {
    side, latest, turn, pass, stay,
    /** 옆 메뉴가 있는 항목에 닿았음. 그것이 열릴 때까지 앞의 것을 둠 */
    reach: (index: number) => {
      const { at } = latest.current;
      pass();
      if (at === index) return keep();
      if (!pointing) return;
      if (at !== null) linger();
      later(opening, OPENS, () => turn(index, true));
    },
  };
}

function Row({ items }: { items: MenuItem[] }) {
  return (
    <div className="menu-row">
      {items.map(({ icon: Icon, label, short, keys, disabled, run }) => (
        <DropdownMenu.Item
          key={label} className="menu-cell" aria-label={label} data-tip={keys ? `${label} (${keys})` : label} data-tip-always=""
          disabled={disabled} onPointerMove={disabled ? undefined : follow} onSelect={run}
        >
          {Icon && <Icon size={18} strokeWidth={1.5} />}
          <span>{short ?? label}</span>
        </DropdownMenu.Item>
      ))}
    </div>
  );
}

function Items({ items }: { items: MenuEntry[] }) {
  const { side, latest, turn, reach, pass, stay } = useSide();
  const icons = items.some((item) => item !== '-' && 'label' in item && (item.icon || item.checked !== undefined));
  return items.map((item, i) => {
    if (item === '-') return <DropdownMenu.Separator key={i} className="menu-line" />;
    if ('row' in item) return <Row key={i} items={item.row} />;
    if ('title' in item) return <DropdownMenu.Label key={i} className="menu-title cut">{item.title}</DropdownMenu.Label>;
    if (item.items) {
      return (
        <DropdownMenu.Sub key={i} open={side.at === i} onOpenChange={(open) => turn(i, open)}>
          <DropdownMenu.SubTrigger className="menu-item" disabled={item.disabled} onPointerMove={item.disabled ? undefined : follow} onFocus={() => reach(i)} onBlur={pass}>
            <Inside item={item} icons={icons} />
          </DropdownMenu.SubTrigger>
          <DropdownMenu.Portal>
            <SubPopup items={item.items} swapped={side.swapped} onEnter={stay} replaced={() => ![null, i].includes(latest.current.at)} />
          </DropdownMenu.Portal>
        </DropdownMenu.Sub>
      );
    }
    const inside = <Inside item={item} icons={icons} />;
    return (
      <Fragment key={i}>
        {item.checked === undefined ? (
          <DropdownMenu.Item className="menu-item" disabled={item.disabled} onPointerMove={item.disabled ? undefined : follow} onSelect={item.run}>{inside}</DropdownMenu.Item>
        ) : (
          <DropdownMenu.CheckboxItem
            className="menu-item" checked={item.checked} disabled={item.disabled} onPointerMove={item.disabled ? undefined : follow} onSelect={item.run}
          >
            {inside}
          </DropdownMenu.CheckboxItem>
        )}
      </Fragment>
    );
  });
}

interface SubProps {
  items: MenuEntry[];
  swapped: boolean;
  /** 마우스나 키보드가 이 안으로 들어왔을 때 */
  onEnter: () => void;
  /** 사라질 때, 다른 옆 메뉴가 그 자리에 나왔는지 */
  replaced: () => boolean;
}

function SubPopup({ items, swapped, onEnter, replaced }: SubProps) {
  const box = useLeave<HTMLDivElement>('roll', () => !replaced());
  return (
    <DropdownMenu.SubContent
      ref={box} className="menu" data-aside="" data-swapped={swapped || undefined} collisionPadding={8} sideOffset={4} alignOffset={-5}
      onPointerEnter={onEnter} onFocus={onEnter} {...watchInput}
    >
      <Items items={items} />
    </DropdownMenu.SubContent>
  );
}

function Popup({ at, items }: OpenMenu) {
  const { width, height, start } = at;
  const box = useLeave<HTMLDivElement>('roll');
  useOutside(box, ({ button, target }) => {
    if (button === 0) pressOutside(at, target as Element);
    closeMenu();
  }, '[role="menu"]');
  useWindowLeft(closeMenu);
  return (
    <DropdownMenu.Content
      ref={box}
      className="menu"
      // 누른 자리에서 열 때는 아래가 모자라면 위로 밀어 올림
      side={height ? 'bottom' : 'right'}
      align={width && !start ? 'end' : 'start'}
      sideOffset={height ? 4 : 0}
      collisionPadding={8}
      {...watchInput}
      onContextMenu={(event) => event.preventDefault()}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        returnFocus();
      }}
    >
      <Items items={items} />
    </DropdownMenu.Content>
  );
}

/** 패널을 여닫는 중에 열었으면 버튼도 움직이고 있음. 멈출 때까지 메뉴가 따라감 */
function stayUnder(button: Element, anchor: HTMLElement, { x, y }: At): () => void {
  const until = performance.now() + PANEL;
  let frame = requestAnimationFrame(function step(now) {
    const at = button.getBoundingClientRect();
    // 눌렀던 버튼은 도로 커지면서 자리가 조금 달라짐
    if (Math.hypot(at.x - x, at.y - y) > 4) Object.assign(anchor.style, { left: `${at.x}px`, top: `${at.y}px` });
    if (now < until) frame = requestAnimationFrame(step);
  });
  return () => cancelAnimationFrame(frame);
}

/** 우클릭과 더보기로 여는 메뉴. 누른 자리나 버튼에 붙어서 나옴 */
export function Menu() {
  const menu = useUi((state) => state.menu);
  const anchor = useRef<HTMLSpanElement>(null);
  useEffect(() => (menu?.at.by ? stayUnder(menu.at.by, anchor.current!, menu.at) : undefined), [menu]);
  if (!menu) return null;
  const { x, y, width, height } = menu.at;
  return (
    <DropdownMenu.Root key={menu.id} open modal={false} onOpenChange={(open) => !open && closeMenu()}>
      <DropdownMenu.Trigger asChild>
        <span ref={anchor} className="menu-anchor" style={{ left: x, top: y, width, height }} />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal><Popup {...menu} /></DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
