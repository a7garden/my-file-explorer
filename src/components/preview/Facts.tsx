import { createContext, useContext, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type { Encoding } from '../../bindings/core';
import { menu, type MenuEntry } from '../../lib/menu';
import { openMenu, under } from '../../state/ui';
import { Segmented } from '../parts';
import type { ViewerProps } from './viewer';

const Slot = createContext<HTMLElement | null>(null);

/** 위쪽 막대 아래의 한 줄. 파일에 관한 것을 적고, 읽는 방법을 바꾸는 버튼을 둠 */
export function Facts({ children }: { children: ReactNode }) {
  const slot = useContext(Slot);
  return slot ? createPortal(children, slot) : <div className="facts">{children}</div>;
}

interface View {
  value: string;
  label: string;
  show: (props: Omit<ViewerProps, 'entry'>) => ReactNode;
}

/** 한 파일을 꾸민 모습과 원문으로 보여 줌. 고른 모습은 준비된 다음에 바뀌고, 다음에도 그대로 나옴 */
export function TwoViews({ views, place, on, onReady, onTrouble }: Omit<ViewerProps, 'entry'> & {
  /** 두 번째가 원문 */
  views: [View, View];
  place: { raw?: boolean };
}) {
  const [value, setValue] = useState(views[place.raw ? 1 : 0].value);
  const [shown, setShown] = useState(value);
  const slots = [useState<HTMLElement | null>(null), useState<HTMLElement | null>(null)] as const;
  return (
    <>
      <div className="facts">
        <Segmented
          label="보는 방법" value={value} options={views}
          onChange={(next) => {
            place.raw = next === views[1].value;
            setValue(next);
          }}
        />
        {views.map((view, i) => <div key={view.value} ref={slots[i]![1]} className="facts-own" hidden={view.value !== shown} />)}
      </div>
      <div className="stage-view">
        {views.map(({ value: own, show }, i) => (own === shown || own === value) && slots[i]![0] && (
          <div key={own} className="take" data-on={own === shown || undefined} data-motion={i ? 'forward' : 'back'} inert={own !== shown}>
            <Slot value={slots[i]![0]}>
              {show({
                on: on && own === shown, onTrouble,
                onReady: () => {
                  setShown(own);
                  onReady();
                },
              })}
            </Slot>
          </div>
        ))}
      </div>
    </>
  );
}

/** 지금 어떻게 읽고 있는지 적힌 글. 누르면 바꾸거나 고르는 메뉴가 나옴 */
export function Fact({ label, tip, items, run }: { label: string; tip: string; items?: MenuEntry[]; run?: () => void }) {
  return (
    <button
      type="button" className="fact" data-tip={tip} aria-label={`${tip}: ${label}`} aria-haspopup={items && 'menu'}
      onClick={(event) => (items ? openMenu(under(event.currentTarget, true), items) : run?.())}
    >
      <span className="cut">{label}</span>
    </button>
  );
}

const ENCODINGS: Record<Encoding, string> = { utf8: 'UTF-8', cp949: '한국어 (EUC-KR)', utf16Le: 'UTF-16 LE', utf16Be: 'UTF-16 BE' };

/** 글자를 적은 방식. 스스로 알아낸 것이 틀려서 글자가 깨져 보이면 바꿈 */
export function EncodingFact({ value, onChange }: { value: Encoding; onChange: (encoding: Encoding) => void }) {
  const items = (Object.keys(ENCODINGS) as Encoding[]).map((encoding) => ({
    label: ENCODINGS[encoding], checked: encoding === value, run: () => onChange(encoding),
  }));
  return <Fact label={ENCODINGS[value]} tip="글자를 읽는 방식" items={menu(...items)} />;
}
