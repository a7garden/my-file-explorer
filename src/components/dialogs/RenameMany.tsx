import { ArrowRight } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { undoAction } from '../../actions';
import type { Entry, Renaming } from '../../bindings/core';
import { count } from '../../lib/format';
import { host, toAppError } from '../../lib/host';
import { explain } from '../../lib/messages';
import { nameOf, splitName } from '../../lib/paths';
import { core } from '../../state/core';
import { closeDialog, notify } from '../../state/ui';
import { Fold } from '../Fold';
import { Button, Name, Segmented } from '../parts';
import { Cancel, Dialog } from './Dialog';

const WAYS: { value: Renaming['how']; label: string }[] = [
  { value: 'number', label: '번호 붙이기' },
  { value: 'replace', label: '글자 바꾸기' },
];
/** 미리 보여 주는 수. 이보다 많이 읽어 보는 사람은 없다. */
const MOST = 300;
/** 굴리지 않고 보이는 수. 적게 골랐으면 그만큼만 자리를 둔다. */
const SHOWN = 5;
/** 이보다 많이 고르면, 치는 동안에는 묻지 않고 손을 멈춘 다음에 묻는다. */
const MANY = 500;

/** 여러 개의 이름을 한꺼번에 바꾼다. 누르기 전에 무엇이 어떻게 바뀌는지 모두 보여 준다. */
export function RenameMany({ entries }: { entries: Pick<Entry, 'path' | 'name' | 'isDir'>[] }) {
  const [way, setWay] = useState<Renaming['how']>('number');
  const [base, setBase] = useState(() => splitName(entries[0]!.name.normalize('NFC'), entries[0]!.isDir)[0]);
  const [find, setFind] = useState('');
  const [to, setTo] = useState('');
  const [names, setNames] = useState<string[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const first = useRef<HTMLInputElement>(null);
  const paths = useMemo(() => entries.map((entry) => entry.path), [entries]);
  const how = useMemo<Renaming>(() => (way === 'number' ? { how: way, base: base.trim() } : { how: way, find, to }), [way, base, find, to]);
  const ready = way === 'number' ? base.trim() !== '' : find !== '';

  useEffect(() => {
    if (!ready) {
      setNames(null);
      setProblem(null);
      return;
    }
    let stale = false;
    const timer = setTimeout(() => host.planNames(paths, how).then((next) => {
      if (stale) return;
      setNames(next);
      setProblem(null);
    }, (error) => stale || setProblem(explain(toAppError(error)))), paths.length > MANY ? 200 : 0);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [paths, how, ready]);

  const submit = async () => {
    setBusy(true);
    const { last } = core().history;
    try {
      const renamed = await host.renameMany(paths, how);
      const changed = renamed.filter((path, i) => nameOf(path) !== entries[i]!.name).length;
      if (!changed) return setBusy(false);
      closeDialog();
      notify(`${count(changed)}개의 이름을 바꿨습니다`, undoAction(last));
    } catch (error) {
      setProblem(explain(toAppError(error)));
      setBusy(false);
    }
  };

  const changes = names?.flatMap((name, i) => (name === entries[i]!.name ? [] : [{ ...entries[i]!, to: name }])) ?? [];
  const sum = !names ? '' : !changes.length ? '이 글자가 든 이름이 없습니다'
    : changes.length < entries.length ? `${count(entries.length)}개 가운데 ${count(changes.length)}개가 바뀝니다` : `${count(changes.length)}개가 모두 바뀝니다`;
  return (
    <Dialog
      title={`${count(entries.length)}개의 이름을 한꺼번에 변경`} wide start={first} onSubmit={() => ready && !busy && void submit()}
      body={way === 'number' ? '뒤에 번호가 붙고, 확장자는 그대로입니다' : '겹치는 이름에는 번호가 붙고, 확장자는 그대로입니다'}
      footer={
        <>
          <span data-start="" className="note" aria-live="polite">{sum}</span>
          <Cancel />
          <Button type="submit" kind="primary" disabled={busy || !ready}>변경</Button>
        </>
      }
    >
      <Segmented
        label="바꾸는 방법" value={way} options={WAYS}
        onChange={(next) => {
          setWay(next);
          requestAnimationFrame(() => first.current?.select());
        }}
      />
      <div className="entry-pair" key={way}>
        {way === 'number' ? (
          <label className="entry">
            <span>새 이름</span>
            <input
              ref={first} className="field" value={base} spellCheck={false} aria-invalid={problem !== null}
              onFocus={(event) => event.target.select()} onChange={(event) => setBase(event.target.value)}
            />
          </label>
        ) : (
          <>
            <label className="entry">
              <span>찾을 글자</span>
              <input ref={first} className="field" value={find} spellCheck={false} onChange={(event) => setFind(event.target.value)} />
            </label>
            <label className="entry">
              <span>바꿀 글자</span>
              <input
                className="field" value={to} placeholder="비워 두면 지웁니다" spellCheck={false} aria-invalid={problem !== null}
                onChange={(event) => setTo(event.target.value)}
              />
            </label>
          </>
        )}
      </div>
      <Fold open={problem !== null}><p className="problem" role="alert">{problem}</p></Fold>
      <ul
        className="renames" aria-label="바뀔 이름" tabIndex={changes.length ? 0 : undefined} data-stale={problem !== null || undefined}
        style={{ '--rows': Math.min(entries.length, SHOWN) } as CSSProperties}
      >
        {changes.slice(0, MOST).map(({ path, name, isDir, to: next }) => (
          <li key={path}><Name text={name} isDir={isDir} /><ArrowRight size={14} strokeWidth={1.5} /><Name text={next} isDir={isDir} /></li>
        ))}
        {changes.length > MOST && <li className="note">외 {count(changes.length - MOST)}개</li>}
      </ul>
    </Dialog>
  );
}
