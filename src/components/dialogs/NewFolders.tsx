/** 프로젝트 폴더를 만드는 창. 안에 함께 만들 폴더를 보면서 고친다. */

import { Folder, FolderPlus, Plus, X } from 'lucide-react';
import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from 'react';
import { newFolders } from '../../actions';
import { addBranch, addEmpty, dropBranch, growBranches, writeBranches, wrongBranch } from '../../lib/branches';
import { brief, quoted, withAnd } from '../../lib/format';
import { changeSettings, core } from '../../state/core';
import { closeDialog, report, type Dialog as Open } from '../../state/ui';
import { Button, IconButton } from '../parts';
import { Fold } from '../Fold';
import { Cancel, Dialog } from './Dialog';
import { Field } from './Field';
import { toFix } from './MakeFile';

export function NewFolders({ dir, inside, like, isCut }: Open & { kind: 'newFolders' }) {
  const [name, setName] = useState(like?.normalize('NFC') ?? '');
  const [branches, setBranches] = useState(() => growBranches(inside, like !== null));
  /** 아래 칸에 적는 중인 폴더. 넣지 않고 만들기를 눌러도 빠뜨리지 않는다. */
  const [more, setMore] = useState('');
  const [problem, setProblem] = useState<{ at: 'name' | number; text: string } | null>(null);
  const [touched, setTouched] = useState(false);
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  /** 다시 그린 다음에 포커스를 둘 줄과, 그 줄에서 누를 것. 그런 줄이 없으면 맨 아래 칸에 둔다. */
  const next = useRef<{ id: number | null; at: string } | null>(null);

  useLayoutEffect(() => {
    if (!next.current) return;
    const { id, at } = next.current;
    next.current = null;
    const spot = list.current!.querySelector<HTMLElement>(`[data-id="${id}"] ${at}`) ?? list.current!.querySelector<HTMLElement>('li:last-child input')!;
    spot.focus();
    spot.scrollIntoView({ block: 'nearest' });
  }, [branches]);
  const change = (to: typeof branches) => {
    setBranches(to);
    setTouched(true);
    setProblem(null);
  };
  const add = () => {
    next.current = { id: null, at: 'input' };
    change(addBranch(branches, null, more).branches);
    setMore('');
  };
  const submit = async () => {
    if (busy) return;
    const all = addBranch(branches, null, more).branches;
    const wrong = wrongBranch(all);
    if (wrong) {
      next.current = { id: wrong.id, at: 'input' };
      setBranches([...all]);
      setMore('');
      return setProblem({ at: wrong.id, text: wrong.text });
    }
    setBusy(true);
    const paths = writeBranches(all);
    try {
      await newFolders(dir, name, paths);
      closeDialog();
      if (like === null && paths.join('\n') !== core().settings.projectFolders.join('\n')) void changeSettings({ projectFolders: paths });
    } catch (error) {
      setBusy(false);
      const found = toFix(error);
      if (found) {
        setProblem({ at: 'name', text: found.text });
        return first.current?.focus();
      }
      closeDialog();
      report(error);
    }
  };
  const says = isCut ? '폴더가 많아 바깥쪽 것만 가져왔습니다' : like === null ? '고쳐 두면 다음에도 그대로 나옵니다' : '안에 든 폴더만 만들고 파일은 넣지 않습니다';
  return (
    <Dialog
      title={like === null ? '새 프로젝트 폴더' : `${quoted(brief(like, 16), withAnd)} 같은 구성으로 새 폴더`} body={says} start={first}
      keep={touched || more !== '' || name !== (like?.normalize('NFC') ?? '') || busy} onSubmit={() => void submit()}
      footer={<><Cancel /><Button type="submit" kind="primary" disabled={busy}>만들기</Button></>}
    >
      <Field
        ref={first} label="이름" value={name} problem={problem?.at === 'name' ? problem.text : null}
        onChange={(value) => { setName(value); setProblem(null); }} onFocus={(event) => event.target.select()}
      />
      <h3>안에 만들 폴더</h3>
      <ul ref={list} className="branches" aria-label="안에 만들 폴더">
        {branches.map(({ id, name: own, depth }, i) => (
          <li key={id} data-id={id} style={{ '--depth': depth } as CSSProperties}>
            <Folder size={16} strokeWidth={1.5} />
            <input
              value={own} aria-label="폴더 이름" aria-invalid={problem?.at === id} spellCheck={false}
              onChange={(event) => change(branches.map((one) => (one.id === id ? { ...one, name: event.target.value } : one)))}
            />
            <IconButton
              icon={FolderPlus} label="안에 폴더 추가" small
              onClick={() => {
                const added = addEmpty(branches, id);
                next.current = { id: added.id, at: 'input' };
                change(added.branches);
              }}
            />
            <IconButton
              icon={X} label="빼기" small
              onClick={() => {
                const rest = dropBranch(branches, id);
                // 이어서 여러 줄을 뺄 수 있게, 그 자리에 온 줄의 같은 버튼으로 간다.
                next.current = { id: rest[i]?.id ?? null, at: '[aria-label="빼기"]' };
                change(rest);
              }}
            />
          </li>
        ))}
        <li>
          <Plus size={16} strokeWidth={1.5} />
          <input
            value={more} aria-label="폴더 추가" placeholder="폴더 추가" spellCheck={false} onChange={(event) => setMore(event.target.value)}
            onKeyDown={(event: KeyboardEvent) => {
              // 적은 것이 있으면 넣고 이어서 적는다. 비어 있으면 만들기를 누른 것이다.
              if (event.key !== 'Enter' || event.nativeEvent.isComposing || !more.trim()) return;
              event.preventDefault();
              add();
            }}
          />
        </li>
      </ul>
      <Fold open={typeof problem?.at === 'number'}><p className="problem" role="alert">{problem?.text}</p></Fold>
    </Dialog>
  );
}
