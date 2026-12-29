import { Network } from 'lucide-react';
import { useRef, useState } from 'react';
import type { AppError, Connection } from '../../bindings/core';
import { brief } from '../../lib/format';
import { host, toAppError } from '../../lib/host';
import { explainConnect, isAboutKey } from '../../lib/messages';
import { Button, CheckRow } from '../parts';
import { Dialog } from './Dialog';
import { useAttempt } from './Field';
import { LoginFields, type Typed } from './LoginFields';

interface Props {
  connection: Connection;
  /** 로그인이 필요해진 까닭 */
  error: AppError;
  answer: (yes: boolean) => void;
}

/** 로그인이 필요할 때 보던 화면 위에 뜨는 창. 틀려도 닫지 않고, 들어가면 하려던 일이 이어진다. */
export function LoginDialog({ connection, error, answer }: Props) {
  const { path, name } = connection;
  const [typed, setTyped] = useState(false);
  const [login, setLogin] = useState<Typed>({ user: connection.user ?? '', password: '', key: connection.key });
  // 지난번에 저장하지 않기로 했으면 이번에도 그대로 둔다.
  const [save, setSave] = useState(connection.user === null || connection.saved);
  const [problem, setProblem] = useState(error.code === 'loginNeeded' && !isAboutKey(error) ? null : explainConnect(error, path));
  const isSftp = path.startsWith('sftp:');
  const { busy, run } = useAttempt();
  const fields = { user: useRef<HTMLInputElement>(null), password: useRef<HTMLInputElement>(null), key: useRef<HTMLInputElement>(null) };
  const user = login.user.trim();

  const enter = async (guest: boolean) => {
    if (busy) return;
    if (!guest && !user) return fields.user.current?.focus();
    const key = login.key === null ? null : login.key.trim();
    if (!guest && key === '') return fields.key.current?.focus();
    const { password } = login;
    try {
      await run((task) => host.logIn(task, path, guest ? { guest, user: '', password: null, key: null, save: false } : { guest, user, password, key, save }));
      answer(true);
    } catch (failed) {
      const problem = toAppError(failed);
      // 서버가 묻는 것에 답하지 않고 그만두었다.
      if (problem.code === 'cancelled') return;
      setProblem(explainConnect(problem, path));
      fields.password.current?.focus();
      fields.password.current?.select();
    }
  };

  return (
    <Dialog
      title={`${brief(name)}에 로그인`} body={path} icon={Network} start={connection.user && error.code !== 'accessDenied' ? fields.password : fields.user} keep={typed || busy} top
      onClose={() => answer(false)} onSubmit={() => void enter(false)}
      footer={
        <>
          {!isSftp && <span data-start=""><Button kind="plain" disabled={busy} onClick={() => void enter(true)}>손님으로 접속</Button></span>}
          <Button onClick={() => answer(false)}>취소</Button>
          <Button type="submit" kind="primary" disabled={busy}>{busy ? '로그인 중' : '로그인'}</Button>
        </>
      }
    >
      <LoginFields
        value={login} fields={fields} hasKey={isSftp} hints={{}} problem={problem}
        onChange={(change) => {
          setLogin((before) => ({ ...before, ...change }));
          setTyped(true);
          setProblem(null);
        }}
      />
      <div className="checks"><CheckRow checked={save} label={login.key === null ? '비밀번호 저장' : '키의 암호 저장'} onChange={setSave} /></div>
    </Dialog>
  );
}
