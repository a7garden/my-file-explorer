/** 사진의 형식과 크기를 고르는 창과, 사진과 PDF를 하나로 묶을 차례를 정하는 창 */

import { ChevronDown, ChevronUp, RotateCw } from 'lucide-react';
import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { isLocked } from '../../actions';
import type { Entry, PictureFormat } from '../../bindings/core';
import { convertPictures } from '../../convert';
import { brief, count } from '../../lib/format';
import { host } from '../../lib/host';
import { isPhoto } from '../../lib/kinds';
import { extOf, nameOf, splitName } from '../../lib/paths';
import { closeDialog, report, type Dialog as Open } from '../../state/ui';
import { Button, IconButton, Name, Segmented } from '../parts';
import { Picture } from '../Thumb';
import { Cancel, Dialog } from './Dialog';
import { Field } from './Field';
import { askPlace, MakePlace, toFix } from './MakeFile';

const FORMATS: { value: PictureFormat; label: string }[] = [{ value: 'jpeg', label: 'JPG' }, { value: 'png', label: 'PNG' }];
const WHOLE = '원래 크기';
const SIZES = [WHOLE, '2560', '1920', '1280'].map((size) => ({ value: size, label: size }));

export function ConvertDialog({ paths }: { paths: string[] }) {
  const [format, setFormat] = useState<PictureFormat>('jpeg');
  // 모두 JPG면 형식은 바꿀 것이 없고, 줄이려고 연 것이다.
  const [size, setSize] = useState(paths.every((path) => ['jpg', 'jpeg', 'jfif'].includes(extOf(nameOf(path)))) ? '1920' : WHOLE);
  const start = () => {
    closeDialog();
    void convertPictures(paths, { format, longest: size === WHOLE ? null : Number(size) });
  };
  const many = paths.length > 1;
  const where = paths.some((path) => isLocked(path)) ? '둘 폴더는 다음에 고릅니다' : many ? '‘변환한 사진’ 폴더에 만듭니다' : '옆에 새로 만듭니다';
  return (
    <Dialog
      title={`${many ? `사진 ${count(paths.length)}장` : `‘${brief(nameOf(paths[0]!), 20)}’`} 변환`}
      body={`원본은 그대로 두고 ${where}`} onSubmit={start}
      footer={<><Cancel /><Button type="submit" kind="primary" autoFocus>변환</Button></>}
    >
      <div className="setting">
        <div>형식<small>{format === 'jpeg' ? '어디서나 열리고 파일이 작습니다' : '화질이 그대로고 파일이 큽니다'}</small></div>
        <Segmented label="형식" value={format} options={FORMATS} onChange={setFormat} />
      </div>
      <div className="setting" data-wraps>
        <div>크기<small>{size === WHOLE ? '줄이지 않습니다' : '긴 쪽이 이보다 길면 줄입니다'}</small></div>
        <Segmented label="크기" value={size} options={SIZES} onChange={setSize} />
      </div>
    </Dialog>
  );
}

/** 한 쪽에 놓을 사진의 수 */
const PER = ['1', '2', '4'].map((per) => ({ value: per, label: `${per}장` }));

/** 무엇을 하는 창인지. 사진이 섞여 있으면 종이에 놓아 묶고, PDF뿐이면 이어 붙인다. */
function mergeWords(order: Entry[], photos: number): { title: string; body: string; action: string } {
  const [first, ...others] = order;
  if (!others.length) return { title: `‘${brief(first!.name, 20)}’ PDF로 만들기`, body: '원본은 그대로 두고 A4 종이에 맞춰 놓습니다', action: '만들기' };
  if (!photos) return { title: `PDF ${count(order.length)}개 합치기`, body: '위에서부터 차례대로 이어 붙입니다', action: '합치기' };
  const what = photos === order.length ? `사진 ${count(photos)}장` : `파일 ${count(order.length)}개`;
  return { title: `${what} PDF로 묶기`, body: '위에서부터 차례대로 A4 종이에 놓습니다', action: '묶기' };
}

export function MergeDialog(dialog: Open & { kind: 'merge' }) {
  const { paths, plan } = dialog;
  const [order, setOrder] = useState(dialog.order);
  const [turns, setTurns] = useState(dialog.turns);
  const [per, setPer] = useState(dialog.per);
  const [typed, setTyped] = useState(dialog.name);
  const [problem, setProblem] = useState<ReturnType<typeof toFix>>(null);
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLInputElement>(null);
  const name = typed ?? plan.name;
  const photos = order.filter((entry) => isPhoto(entry.name)).length;
  const { title, body, action } = mergeWords(order, photos);
  const at = (place: 'name' | 'dest') => (problem?.at === place ? problem.text : null);
  const isTouched = typed !== null || per !== 1 || Object.keys(turns).length > 0 || order.some(({ path }, i) => path !== paths[i]);
  const turn = useCallback((path: string) => setTurns((before) => ({ ...before, [path]: (before[path] ?? 0) + 1 })), []);

  const submit = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await host.mergePdfs(order.map(({ path }) => path), order.map(({ path }) => (turns[path] ?? 0) % 4), per, plan.dest, name);
      closeDialog();
    } catch (error) {
      setBusy(false);
      const found = toFix(error);
      setProblem(found);
      if (found?.at === 'name') first.current?.focus();
      if (found) return;
      closeDialog();
      report(error);
    }
  };
  return (
    <Dialog
      title={title} body={body} start={first} keep={isTouched || busy} onSubmit={() => void submit()}
      footer={<><Cancel /><Button type="submit" kind="primary" disabled={busy}>{action}</Button></>}
    >
      <Order entries={order} turns={turns} onMove={setOrder} onTurn={turn} />
      {photos > 1 && (
        <div className="setting">
          <div>한 쪽에 놓을 사진</div>
          <Segmented label="한 쪽에 놓을 사진" value={String(per)} options={PER} onChange={(value) => setPer(Number(value))} />
        </div>
      )}
      <Field
        ref={first} label="이름" value={name} problem={at('name')} onChange={(value) => { setTyped(value); setProblem(null); }}
        onFocus={(event) => event.target.setSelectionRange(0, splitName(name, false)[0].length)}
      />
      <MakePlace dest={plan.dest} problem={at('dest')} onMove={() => askPlace({ ...dialog, order, turns, per, name: typed }, host.planMerge)} />
    </Dialog>
  );
}

interface OrderProps {
  entries: Entry[];
  /** 사진마다 오른쪽으로 돌린 횟수. 한 바퀴를 넘어도 이어서 세어야 거꾸로 돌아가 보이지 않는다. */
  turns: Record<string, number>;
  onMove: (entries: Entry[]) => void;
  onTurn: (path: string) => void;
}

/** 끌거나 화살표를 눌러 차례를 바꾸는 목록. 바뀐 자리가 바로 보인다. */
const Order = memo(function Order({ entries, turns, onMove, onTurn }: OrderProps) {
  const list = useRef<HTMLUListElement>(null);
  const [held, setHeld] = useState<string | null>(null);
  /** 방금 옮긴 것과 누른 버튼. 자리를 옮기면 버튼이 포커스를 잃는다. */
  const moved = useRef<{ path: string; button: string | null } | null>(null);
  const move = (from: number, to: number, button: string | null) => {
    const entry = entries[from]!;
    if (to < 0 || to >= entries.length || to === from) return;
    const rest = entries.filter((other) => other !== entry);
    moved.current = { path: entry.path, button };
    onMove([...rest.slice(0, to), entry, ...rest.slice(to)]);
  };
  const latest = useRef(move);
  latest.current = move;
  const press = useCallback((from: number, to: number, button: string) => latest.current(from, to, button), []);
  useLayoutEffect(() => {
    if (!moved.current) return;
    const { path, button } = moved.current;
    moved.current = null;
    const row = list.current!.children[entries.findIndex((entry) => entry.path === path)]!;
    row.scrollIntoView({ block: 'nearest' });
    if (button !== null) row.querySelector<HTMLElement>(`[aria-label="${button}"]`)!.focus();
  }, [entries]);
  const drop = () => setHeld(null);
  return (
    <ul
      ref={list} className="order" aria-label="이을 차례" data-held={held !== null || undefined}
      onPointerDown={(event) => {
        const row = (event.target as Element).closest('li');
        if (event.button !== 0 || !row || entries.length < 2 || (event.target as Element).closest('button')) return;
        event.preventDefault();
        // 줄은 자리를 옮기면서 화면에서 잠깐 빠지므로, 포인터는 목록이 붙잡는다.
        event.currentTarget.setPointerCapture(event.pointerId);
        setHeld(entries[[...event.currentTarget.children].indexOf(row)]!.path);
      }}
      onPointerMove={({ clientY }) => {
        if (held === null) return;
        const under = [...list.current!.children].findIndex((row) => clientY < row.getBoundingClientRect().bottom);
        move(entries.findIndex(({ path }) => path === held), under < 0 ? entries.length - 1 : under, null);
      }}
      onPointerUp={drop} onPointerCancel={drop} onLostPointerCapture={drop}
    >
      {entries.map((entry, i) => (
        <OrderRow
          key={entry.path} {...{ entry, list, onTurn }} at={i} last={entries.length - 1} turns={turns[entry.path] ?? 0} held={entry.path === held}
          onPress={press}
        />
      ))}
    </ul>
  );
});

const UP = '위로';
const DOWN = '아래로';

interface OrderRowProps {
  entry: Entry;
  /** 몇 번째 줄인지. 0부터 센다. */
  at: number;
  last: number;
  turns: number;
  held: boolean;
  list: RefObject<HTMLElement | null>;
  onPress: (from: number, to: number, button: string) => void;
  onTurn: (path: string) => void;
}

/** 차례 한 줄. 수백 장을 묶을 때 이름을 적거나 하나를 옮길 때마다 모두 다시 그리지 않게, 바뀐 줄만 그린다. */
const OrderRow = memo(function OrderRow({ entry, at, last, turns, held, list, onPress, onTurn }: OrderRowProps) {
  return (
    <li data-held={held || undefined}>
      {last > 0 && <small>{at + 1}</small>}
      <Turned entry={entry} turns={turns} list={list} />
      <Name text={entry.name} />
      {isPhoto(entry.name) && <IconButton icon={RotateCw} label="오른쪽으로 돌리기" small onClick={() => onTurn(entry.path)} />}
      {last > 0 && (
        <>
          <IconButton icon={ChevronUp} label={UP} small aria-disabled={at === 0} onClick={() => onPress(at, at - 1, UP)} />
          <IconButton icon={ChevronDown} label={DOWN} small aria-disabled={at === last} onClick={() => onPress(at, at + 1, DOWN)} />
        </>
      )}
    </li>
  );
});

/** 돌린 대로 보이는 작은 그림. 수백 장을 골랐을 때 모두 읽지 않게, 목록에서 보일 때가 되어야 그린다. */
function Turned({ entry, turns, list }: { entry: Entry; turns: number; list: RefObject<HTMLElement | null> }) {
  const box = useRef<HTMLSpanElement>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    if (seen) return;
    const observer = new IntersectionObserver(([now]) => now!.isIntersecting && setSeen(true), { root: list.current, rootMargin: '100%' });
    observer.observe(box.current!);
    return () => observer.disconnect();
  }, [seen]);
  return <span ref={box} className="turned" style={{ rotate: `${turns * 90}deg` }}>{seen && <Picture entry={entry} box={40} icon={20} />}</span>;
}
