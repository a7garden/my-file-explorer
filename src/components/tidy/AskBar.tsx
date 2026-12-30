/** 말로 고치는 칸. 치는 동안 알아들은 뜻을 보여 주고, Enter를 누르면 그대로 한다. 인터넷도 다른 프로그램도 쓰지 않는다. */

import { CornerDownLeft, Redo2, Undo2, WandSparkles, X } from 'lucide-react';
import { useMemo, useRef, useState } from 'react';
import { count, object, quoted } from '../../lib/format';
import { askedFor, EXAMPLES, grant, hear, sayAsk, sayHeard, type Ask } from '../../lib/tidy/ask';
import { matcherOf } from '../../lib/tidy/items';
import { editionsOf } from '../../lib/tidy/older';
import { FIRST_WISH } from '../../lib/tidy/plan';
import { swapped } from '../../lib/tidy/rename';
import { keyOf } from '../../lib/tidy/topics';
import { pickOnly } from '../../lib/tidy/ways';
import { endTidy, type Pane } from '../../state/tabs';
import { forgetTidy, redoWish, undoWish, wishFor, type Tidying } from '../../state/tidy';
import type { Sheet } from '../../tidy';
import { Fold } from '../Fold';
import { IconButton } from '../parts';
import { useOutside } from '../useOutside';

/** 부탁이 닿는 것의 수. 하나도 없으면 하기 전에 알려 준다. */
function reachOf(ask: Ask, { plan }: Sheet): string {
  const files = plan.items.filter(({ left }) => !left);
  const say = (found: number) => (found ? `파일 ${count(found)}개` : '맞는 파일이 없습니다');
  switch (ask.kind) {
    case 'swap': return say(files.filter(({ file }) => swapped(file.name.normalize('NFC'), [ask]) !== file.name.normalize('NFC')).length);
    case 'older': return say(editionsOf(files).reduce((sum, { older }) => sum + older.length, 0));
    case 'folder': return plan.places.some(({ name }) => keyOf(name) === keyOf(ask.from)) ? '' : '그런 폴더가 없습니다';
    default: return say(files.filter(matcherOf(ask.what)).length);
  }
}

/** 부탁한 것 하나. 누르면 거둔다. */
const Chip = ({ says, onDrop }: { says: string; onDrop: () => void }) => (
  <button type="button" aria-label={`${quoted(says, object)} 거두기`} data-tip={says} onClick={onDrop}><span className="cut">{says}</span><X size={14} strokeWidth={1.5} /></button>
);

export function AskBar({ pane, tidying, sheet }: { pane: Pane; tidying: Tidying; sheet: Sheet | null }) {
  const { root, wish, recalled, past, future } = tidying;
  const [text, setText] = useState('');
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  useOutside(box, () => setOpen(false));
  const typed = text.trim();
  const heard = useMemo(() => (typed ? hear(typed) : null), [typed]);
  const said = askedFor(wish);

  const send = () => {
    if (!heard) return setOpen(true);
    wishFor(root, (now) => grant(now, heard, FIRST_WISH));
    setText('');
    setOpen(false);
  };
  return (
    <>
      <div ref={box} className="tidy-ask" onBlur={(event) => event.currentTarget.contains(event.relatedTarget) || setOpen(false)}>
        <div className="tidy-say">
          <WandSparkles size={16} strokeWidth={1.5} />
          <input
            ref={input} className="field" value={text} aria-label="말로 고치기" spellCheck={false} disabled={!sheet}
            placeholder="예: 영수증은 따로 모아 줘"
            onChange={(event) => {
              setText(event.target.value);
              setOpen(true);
            }}
            onFocus={() => setOpen(true)}
            onPointerDown={() => setOpen(true)}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return;
              if (event.key === 'Enter') send();
              else if (event.key === 'Escape' && text) setText('');
              else if (event.key === 'Escape') input.current!.blur();
            }}
          />
          {open && sheet && (
            <div className="tidy-heard">
              {heard ? (
                <button type="button" aria-label={`${sayHeard(heard).join(', ')}. 이대로 바꾸기`} onPointerDown={(event) => event.preventDefault()} onClick={send}>
                  <span role="status">
                    {heard.asks.map((ask, i) => <span key={i}>{sayAsk(ask)} <small>{reachOf(ask, sheet)}</small></span>)}
                    {sayHeard({ ...heard, asks: [] }).map((line) => <span key={line}>{line}</span>)}
                  </span>
                  <CornerDownLeft size={14} strokeWidth={1.5} />
                </button>
              ) : (
                <>
                  <p role="status">{typed ? '알아듣지 못했습니다. 이렇게 적어 보세요' : '이렇게 적어 보세요'}</p>
                  {EXAMPLES.map((example) => (
                    <button
                      key={example} type="button" onPointerDown={(event) => event.preventDefault()}
                      onClick={() => {
                        setText(example);
                        input.current!.focus();
                      }}
                    >{example}</button>
                  ))}
                </>
              )}
            </div>
          )}
        </div>
        <div className="tidy-tools">
          <IconButton icon={Undo2} label="고친 것 되돌리기" keys="Ctrl+Z" disabled={!past.length} onClick={() => undoWish(root)} />
          <IconButton icon={Redo2} label="되돌린 것 다시 하기" keys="Ctrl+Y" disabled={!future.length} onClick={() => redoWish(root)} />
          <IconButton icon={X} label="폴더 정리 그만두기" onClick={() => endTidy(pane.id)} />
        </div>
      </div>
      <Fold open={said.length > 0 || wish.only !== null || recalled}>
        <div className="tidy-asks" role="group" aria-label="부탁한 것">
          {wish.only && <Chip says={`고른 ${count(wish.only.length)}개만`} onDrop={() => wishFor(root, (now) => pickOnly(now, null))} />}
          {recalled && <Chip says="지난번처럼" onDrop={() => forgetTidy(root)} />}
          {said.map(({ says, drop }) => <Chip key={says} says={says} onDrop={() => wishFor(root, drop)} />)}
        </div>
      </Fold>
    </>
  );
}
