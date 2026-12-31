import { Copy, Minus, Plus } from 'lucide-react';
import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { count } from '../../lib/format';
import { menu } from '../../lib/menu';
import { useRelay, useSlide } from '../../lib/motion';
import { nextZoom } from '../../lib/preview';
import { previewed, useTabs } from '../../state/tabs';
import { openMenu, under } from '../../state/ui';
import { useDockSlot } from '../Dock';
import { IconButton } from '../parts';

interface Props {
  label: string;
  /** 막대에 적힌 말. 바뀌면 옆의 버튼이 새 자리까지 미끄러짐 */
  says?: string[];
  children: ReactNode;
}

/** 아래에 떠 있는 도구막대. 쪽, 배율, 재생처럼 보는 동안 쓰는 것. 진행 상황과 알림의 아래에 놓임 */
export function Pill(props: Props) {
  const slot = useDockSlot((state) => state.element);
  // 닫기 시작하면 함께 물러남. 미리보기가 다 사라진 다음까지 혼자 남아 있지 않게 함
  const open = useTabs((state) => previewed(state) !== null);
  return open && slot && createPortal(<Box {...props} />, slot);
}

/** 다음 문서의 막대가 이 안에 오면, 위에 떠 있는 것들은 내려왔다 올라가지 않음 */
const SOON = 400;

function Box({ label, says = [], children }: Props) {
  const box = useRelay<HTMLDivElement>('viewer');
  useSlide(box, ':scope > *', 'x', says.join(), { hugs: true });
  // 문서를 다 읽으면 들어오고 다른 문서로 넘기면 나감. 그때마다 알림과 진행 막대가 비켜 줌
  const slide = useDockSlot((state) => state.slide);
  const fresh = useRef(true);
  if (fresh.current) slide?.hold();
  useLayoutEffect(() => {
    fresh.current = false;
    slide?.go();
    return () => {
      slide?.hold();
      queueMicrotask(() => slide?.go(SOON));
    };
  }, []);
  return <div ref={box} className="pill" data-viewer="" role="toolbar" aria-label={label}>{children}</div>;
}

interface Sums {
  /** 숫자가 든 칸의 수 */
  count: number;
  sum: string;
  average: string;
}

/** 여러 칸을 골랐을 때 적을 말. 숫자가 없으면 고른 칸의 수만 적음 */
export const tally = (cells: number, sums: Sums | null) =>
  (sums?.count ? [`개수 ${count(sums.count)}`, `합계 ${sums.sum}`, `평균 ${sums.average}`] : [`${count(cells)}칸 선택`]);

export const Tally = ({ says, onCopy }: { says: string[]; onCopy: () => void }) => (
  <>
    {says.map((say, i) => <span key={i} className="pill-fact">{say}</span>)}
    <IconButton icon={Copy} label="복사" keys="Ctrl+C" onClick={onCopy} />
  </>
);

interface ZoomsProps {
  /** 100%일 때를 1로 한 배율 */
  scale: number;
  least: number;
  most: number;
  /** 크기를 창에 맞추는 보기이면 그것의 이름과, 지금 그렇게 보고 있는지 */
  fit?: { label: string; on: boolean };
  /** null은 처음 배율. 창에 맞추는 보기이면 맞춘 것 */
  onZoom: (scale: number | null) => void;
}

/** 배율을 바꾸는 버튼. 가운데의 숫자를 누르면 골라서 바꿈 */
export function Zooms({ scale, least, most, fit, onZoom }: ZoomsProps) {
  const now = `${Math.round(scale * 100)}%`;
  return (
    <>
      <IconButton icon={Minus} label="축소" keys="−" disabled={scale <= least} onClick={() => onZoom(nextZoom(scale, -1, most, least))} />
      <button
        type="button" className="pill-label" aria-haspopup="menu" data-wide={fit && ''}
        onClick={(event) => openMenu(under(event.currentTarget), menu(
          fit && { label: fit.label, checked: fit.on, keys: 'Ctrl+0', run: () => onZoom(null) },
          '-',
          ...['50%', '75%', '100%', '125%', '150%', '200%'].map((label) => ({
            label, checked: !fit?.on && label === now, keys: !fit && label === '100%' ? 'Ctrl+0' : undefined, run: () => onZoom(parseInt(label) / 100),
          })),
        ))}
      >
        {fit?.on ? fit.label : now}
      </button>
      <IconButton icon={Plus} label="확대" keys="+" disabled={scale >= most} onClick={() => onZoom(nextZoom(scale, 1, most, least))} />
    </>
  );
}
