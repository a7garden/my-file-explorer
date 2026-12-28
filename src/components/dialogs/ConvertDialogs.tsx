/** 사진의 형식과 크기를 고르는 창과, PDF를 합칠 차례를 정하는 창 */

import { ChevronDown, ChevronUp } from 'lucide-react';
import { useLayoutEffect, useRef, useState } from 'react';
import { isLocked } from '../../actions';
import type { PictureFormat } from '../../bindings/core';
import { convertPictures } from '../../convert';
import { brief, count } from '../../lib/format';
import { host } from '../../lib/host';
import { extOf, nameOf, splitName } from '../../lib/paths';
import { closeDialog, report, type Dialog as Open } from '../../state/ui';
import { Button, IconButton, Name, Segmented } from '../parts';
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

export function MergeDialog(dialog: Open & { kind: 'merge' }) {
  const { paths, plan } = dialog;
  const [order, setOrder] = useState(dialog.order);
  const [typed, setTyped] = useState(dialog.name);
  const [problem, setProblem] = useState<ReturnType<typeof toFix>>(null);
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLInputElement>(null);
  const name = typed ?? plan.name;
  const at = (place: 'name' | 'dest') => (problem?.at === place ? problem.text : null);

  const submit = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await host.mergePdfs(order, plan.dest, name);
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
      title={`PDF ${count(paths.length)}개 합치기`} body="위에서부터 차례대로 이어 붙입니다" start={first}
      keep={typed !== null || order !== paths || busy} onSubmit={() => void submit()}
      footer={<><Cancel /><Button type="submit" kind="primary" disabled={busy}>합치기</Button></>}
    >
      <Order paths={order} onChange={setOrder} />
      <Field
        ref={first} label="이름" value={name} problem={at('name')} onChange={(value) => { setTyped(value); setProblem(null); }}
        onFocus={(event) => event.target.setSelectionRange(0, splitName(name, false)[0].length)}
      />
      <MakePlace dest={plan.dest} problem={at('dest')} onMove={() => askPlace({ ...dialog, order, name: typed }, host.planMerge)} />
    </Dialog>
  );
}

/** 끌거나 화살표를 눌러 차례를 바꾸는 목록. 바뀐 자리가 바로 보인다. */
function Order({ paths, onChange }: { paths: string[]; onChange: (paths: string[]) => void }) {
  const list = useRef<HTMLUListElement>(null);
  const [held, setHeld] = useState<string | null>(null);
  /** 방금 옮긴 것과 누른 버튼. 자리를 옮기면 버튼이 포커스를 잃는다. */
  const moved = useRef<{ path: string; button: number | null } | null>(null);
  const move = (path: string, to: number, button: number | null) => {
    if (to < 0 || to >= paths.length || paths[to] === path) return;
    const rest = paths.filter((other) => other !== path);
    moved.current = { path, button };
    onChange([...rest.slice(0, to), path, ...rest.slice(to)]);
  };
  useLayoutEffect(() => {
    if (!moved.current) return;
    const { path, button } = moved.current;
    moved.current = null;
    const row = list.current!.children[paths.indexOf(path)]!;
    row.scrollIntoView({ block: 'nearest' });
    if (button !== null) row.querySelectorAll('button')[button]!.focus();
  }, [paths]);
  const drop = () => setHeld(null);
  return (
    <ul
      ref={list} className="order" aria-label="합칠 차례" data-held={held !== null || undefined}
      onPointerDown={(event) => {
        const row = (event.target as Element).closest('li');
        if (event.button !== 0 || !row || (event.target as Element).closest('button')) return;
        event.preventDefault();
        // 줄은 자리를 옮기면서 화면에서 잠깐 빠지므로, 포인터는 목록이 붙잡는다.
        event.currentTarget.setPointerCapture(event.pointerId);
        setHeld(paths[[...event.currentTarget.children].indexOf(row)]!);
      }}
      onPointerMove={({ clientY }) => {
        if (held === null) return;
        const under = [...list.current!.children].findIndex((row) => clientY < row.getBoundingClientRect().bottom);
        move(held, under < 0 ? paths.length - 1 : under, null);
      }}
      onPointerUp={drop} onPointerCancel={drop} onLostPointerCapture={drop}
    >
      {paths.map((path, i) => (
        <li key={path} data-held={path === held || undefined}>
          <small>{i + 1}</small>
          <Name text={nameOf(path)} />
          <IconButton icon={ChevronUp} label="위로" small aria-disabled={i === 0} onClick={() => move(path, i - 1, 0)} />
          <IconButton icon={ChevronDown} label="아래로" small aria-disabled={i === paths.length - 1} onClick={() => move(path, i + 1, 1)} />
        </li>
      ))}
    </ul>
  );
}
