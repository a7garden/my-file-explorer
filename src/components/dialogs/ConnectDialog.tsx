import { useEffect, useRef, useState } from 'react';
import type { Address, AppError, Connection } from '../../bindings/core';
import { host, toAppError } from '../../lib/host';
import { explainConnect } from '../../lib/messages';
import { onServer } from '../../lib/paths';
import { activePane, folder, go } from '../../state/tabs';
import { closeDialog, report } from '../../state/ui';
import { Fold } from '../Fold';
import { Button, CheckRow } from '../parts';
import { Dialog } from './Dialog';
import { Field, useAttempt } from './Field';
import { LoginFields, type Typed } from './LoginFields';

const EXAMPLE = '\\\\192.168.0.10\\자료';

/** 아이디나 비밀번호를 고치면 풀리는 문제 */
const isAboutLogin = ({ code }: AppError) =>
  ['loginNeeded', 'wrongPassword', 'loginRefused', 'loginConflict', 'accessDenied'].includes(code);

const NOTES: Record<Address['kind'], string> = {
  share: '공유 폴더(SMB)로 연결합니다', sftp: 'SFTP로 연결합니다', ftp: 'FTP로 연결합니다', dav: 'WebDAV로 연결합니다',
  website: 'WebDAV 주소면 폴더로 엽니다',
};

/** 아이디를 비워 두면 어떻게 들어가는지. SFTP는 비워 둘 수 없다. */
const BLANK: Partial<Record<Address['kind'], string>> = {
  share: '비우면 Windows 계정', ftp: '비우면 손님으로', dav: '비우면 손님으로', website: '비우면 손님으로',
};

/** 이미 등록한 주소의 종류 */
const kindAt = (path: string): Address['kind'] => (path.startsWith('sftp:') ? 'sftp' : path.startsWith('ftp') ? 'ftp' : onServer(path) ? 'dav' : 'share');

interface Props {
  /** 미리 적어 둘 주소 */
  address: Address | null;
  /** 연결한 다음 그 폴더를 열 쪽 */
  pane: string | null;
  /** 이미 등록한 것을 고칠 때 */
  connection?: Connection;
}

/** 주소 연결과 주소 편집. 실제로 연결해 보고 되면 저장한다. */
export function ConnectDialog({ address, pane, connection }: Props) {
  const [typed, setTyped] = useState(false);
  const [text, setText] = useState(connection?.path ?? address?.path ?? '');
  const [found, setFound] = useState<Address | null>(connection ? { kind: kindAt(connection.path), path: connection.path, name: '', user: null } : address);
  const [login, setLogin] = useState<Typed>({ user: connection?.user ?? address?.user ?? '', password: '', key: connection?.key ?? null });
  const [name, setName] = useState(connection?.renamed ? connection.name : '');
  const [save, setSave] = useState(connection?.user ? connection.saved : true);
  const [readOnly, setReadOnly] = useState(connection?.readOnly ?? true);
  const [guestToo, setGuestToo] = useState(connection?.guest ?? false);
  const [problem, setProblem] = useState<{ about: 'address' | 'login'; text: string } | null>(null);
  const { busy, run } = useAttempt();
  const fields = { address: useRef<HTMLInputElement>(null), user: useRef<HTMLInputElement>(null), password: useRef<HTMLInputElement>(null), key: useRef<HTMLInputElement>(null) };

  // 적는 대로 어떤 주소인지 알아본다. 접속하지는 않는다.
  useEffect(() => {
    let live = true;
    const timer = setTimeout(async () => {
      const next = await host.readAddress(text).catch(() => null);
      if (!live) return;
      setFound(next);
      if (next?.user) setLogin((before) => ({ ...before, user: before.user || next.user! }));
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [text]);

  // 인터넷 주소는 모두 웹사이트로 읽히는데, 등록해 둔 것이면 WebDAV다.
  const kind = found?.kind === 'website' && connection ? 'dav' : found?.kind;
  const isSftp = kind === 'sftp';
  const key = isSftp && login.key !== null ? login.key.trim() : null;
  const kept = connection?.user != null && login.user.trim() === connection.user && key === connection.key && login.password === '';
  const connect = async (guest: boolean) => {
    if (busy) return;
    const now = await host.readAddress(text).catch(() => null);
    setFound(now);
    if (!now) {
      setProblem({ about: 'address', text: `${EXAMPLE}처럼 적어 주세요` });
      return fields.address.current?.focus();
    }
    const user = login.user.trim();
    if (now.kind === 'sftp' && !user) return fields.user.current?.focus();
    if (key === '') return fields.key.current?.focus();
    const draft = {
      address: text, name: name.trim(), readOnly,
      login: guest ? { guest, user: '', password: null, key: null, save } : { guest, user, password: kept ? null : login.password, key, save },
    };
    try {
      const made = await run((task) => (connection ? host.editConnection(task, connection.id, draft) : host.addConnection(task, draft)));
      closeDialog();
      if (!connection) go(pane ?? activePane().id, folder(made.path));
    } catch (failed) {
      const error = toAppError(failed);
      // 서버가 묻는 것에 답하지 않고 그만두었다.
      if (error.code === 'cancelled') return;
      const about = isAboutLogin(error) ? 'login' : 'address';
      setProblem({ about, text: explainConnect(error, now.path) });
      if (about === 'login') setGuestToo(true);
      const wrong = about === 'address' ? fields.address : user ? fields.password : fields.user;
      wrong.current?.focus();
      wrong.current?.select();
    }
  };
  const edit = (set: (value: string) => void) => (value: string) => {
    set(value);
    setTyped(true);
    setProblem(null);
  };

  const web = kind === 'website';
  return (
    <Dialog
      title={connection ? '주소 편집' : '주소 연결'} start={address && !connection ? fields.user : fields.address} keep={typed || busy}
      onSubmit={() => void connect(connection?.guest === true && !login.user.trim())}
      footer={
        <>
          {web && <span data-start=""><Button kind="plain" disabled={busy} onClick={() => void host.openWebsite(found!.path).then(closeDialog, report)}>브라우저에서 열기</Button></span>}
          {guestToo && !web && !isSftp && (
            <span data-start=""><Button kind="plain" disabled={busy} onClick={() => void connect(true)}>손님으로 접속</Button></span>
          )}
          <Button onClick={closeDialog}>취소</Button>
          <Button type="submit" kind="primary" disabled={busy}>{busy ? '연결하는 중' : connection ? '저장' : '연결'}</Button>
        </>
      }
    >
      <Field
        ref={fields.address} label="주소" value={text} placeholder={EXAMPLE} onChange={edit(setText)}
        problem={problem?.about === 'address' ? problem.text : null} aside={kind && NOTES[kind]}
      />
      <Fold open={kind !== undefined}>
        <LoginFields
          value={login} fields={fields} hasKey={isSftp} problem={problem?.about === 'login' ? problem.text : null}
          hints={{ user: kind && BLANK[kind], password: kept && connection?.saved ? '저장한 비밀번호' : undefined }}
          more={<Field label="표시 이름" value={name} placeholder={found?.name} onChange={edit(setName)} />}
          onChange={(change) => {
            setLogin((before) => ({ ...before, ...change }));
            setTyped(true);
            setProblem(null);
          }}
        />
        <div className="checks">
          <CheckRow checked={save} label={key === null ? '비밀번호 저장' : '키의 암호 저장'} onChange={setSave} />
          <CheckRow checked={readOnly} label="보기 전용" onChange={setReadOnly} />
        </div>
      </Fold>
    </Dialog>
  );
}
