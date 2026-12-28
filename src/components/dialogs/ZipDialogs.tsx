/** 잠긴 압축 파일의 비밀번호를 묻는 창과, 고른 것을 zip으로 만드는 창 */

import { useRef, useState } from 'react';
import { brief, count } from '../../lib/format';
import { host, toAppError } from '../../lib/host';
import { explain } from '../../lib/messages';
import { nameOf, splitName } from '../../lib/paths';
import { closeDialog, report, type Dialog as Open } from '../../state/ui';
import { Fold } from '../Fold';
import { Button, CheckRow } from '../parts';
import { Cancel, Dialog } from './Dialog';
import { Field } from './Field';
import { askPlace, MakePlace, toFix } from './MakeFile';

/** 틀려도 닫지 않고 그 자리에서 다시 적게 한다. 맞으면 하려던 일이 이어진다. */
export function Unlock({ path, answer }: { path: string; answer: (yes: boolean) => void }) {
  const [password, setPassword] = useState('');
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const submit = async () => {
    if (busy) return;
    if (password) {
      setBusy(true);
      const found = await host.unlock(path, password).then((yes) => (yes ? null : '비밀번호가 맞지 않습니다'), (error) => explain(toAppError(error)));
      if (found === null) return answer(true);
      setBusy(false);
      setProblem(found);
    }
    input.current?.focus();
    input.current?.select();
  };
  return (
    <Dialog
      title="비밀번호가 필요합니다" body={brief(nameOf(path), 32)} top
      start={input} keep={password !== '' || busy} onClose={() => answer(false)} onSubmit={() => void submit()}
      footer={<><Cancel onClick={() => answer(false)} /><Button type="submit" kind="primary" disabled={busy}>잠금 풀기</Button></>}
    >
      <Field ref={input} label="비밀번호" secret value={password} problem={problem} onChange={(value) => { setPassword(value); setProblem(null); }} />
    </Dialog>
  );
}

/** 다른 프로그램마다 한글 비밀번호를 다르게 적어서, 받은 사람이 맞게 적어도 열리지 않을 수 있다. */
const isPlain = (password: string) => /^[ -~]*$/.test(password);

type Problem = { at: 'name' | 'dest' | 'password'; text: string };

/** 이름과 만들 곳은 이미 적혀 있어서 Enter만 눌러도 된다. */
export function PackDialog(dialog: Open & { kind: 'pack' }) {
  const { paths, plan } = dialog;
  const [typed, setTyped] = useState(dialog.name);
  const [locks, setLocks] = useState(dialog.password !== null);
  const [password, setPassword] = useState(dialog.password ?? '');
  const [problem, setProblem] = useState<Problem | null>(null);
  const [busy, setBusy] = useState(false);
  const [first, second] = [useRef<HTMLInputElement>(null), useRef<HTMLInputElement>(null)];
  const name = typed ?? plan.name;
  const at = (place: Problem['at']) => (problem?.at === place ? problem.text : null);
  const edit = <T,>(set: (value: T) => void) => (value: T) => {
    set(value);
    setProblem(null);
  };
  const refuse = (found: Problem) => {
    setProblem(found);
    (found.at === 'name' ? first : found.at === 'password' ? second : null)?.current?.focus();
  };

  const submit = async () => {
    if (busy) return;
    if (locks && !password) return refuse({ at: 'password', text: '비밀번호를 적어 주세요' });
    if (locks && !isPlain(password)) return second.current?.focus();
    setBusy(true);
    try {
      await host.pack(paths, plan.dest, name, locks ? password : null);
      closeDialog();
    } catch (error) {
      setBusy(false);
      const found = toFix(error);
      if (found) return refuse(found);
      closeDialog();
      report(error);
    }
  };
  const move = () => askPlace({ ...dialog, name: typed, password: locks ? password : null }, host.planPack);

  const what = paths.length > 1 ? `${count(paths.length)}개` : `‘${brief(nameOf(paths[0]!), 20)}’`;
  return (
    <Dialog
      title={`${what} 압축하기`} start={first} keep={typed !== null || password !== '' || busy} onSubmit={() => void submit()}
      footer={<><Cancel /><Button type="submit" kind="primary" disabled={busy}>압축하기</Button></>}
    >
      <Field
        ref={first} label="이름" value={name} problem={at('name')} onChange={edit(setTyped)}
        onFocus={(event) => event.target.setSelectionRange(0, splitName(name, false)[0].length)}
      />
      <MakePlace dest={plan.dest} problem={at('dest')} onMove={move} />
      <CheckRow checked={locks} label="비밀번호 걸기" onChange={edit(setLocks)} />
      <Fold open={locks}>
        <div className="under">
          <Field
            ref={second} label="비밀번호" secret value={password} autoFocus={dialog.password === null}
            problem={at('password') ?? (isPlain(password) ? null : '영문, 숫자, 기호로만 적어 주세요')}
            onChange={edit(setPassword)}
          />
          <p className="note">Windows의 압축 폴더로는 풀리지 않습니다</p>
          <p className="note">안에 든 파일의 이름은 누구나 볼 수 있습니다</p>
        </div>
      </Fold>
    </Dialog>
  );
}
