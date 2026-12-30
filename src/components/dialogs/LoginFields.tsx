import { FolderOpen } from 'lucide-react';
import type { ReactNode, RefObject } from 'react';
import { host } from '../../lib/host';
import { report } from '../../state/ui';
import { Fold } from '../Fold';
import { IconButton } from '../parts';
import { Field } from './Field';

export interface Typed {
  user: string;
  /** 키로 들어갈 때는 키의 암호 */
  password: string;
  /** SSH 키 파일. 비밀번호로 들어가면 null */
  key: string | null;
}

interface Props {
  value: Typed;
  onChange: (change: Partial<Typed>) => void;
  fields: Record<'user' | 'password' | 'key', RefObject<HTMLInputElement | null>>;
  /** SSH 키로도 들어갈 수 있는 서버인지 */
  hasKey: boolean;
  /** 비워 두면 어떻게 되는지 */
  hints: { user?: string; password?: string };
  /** 로그인하지 못한 까닭. 칸 아래에 적는다. */
  problem: string | null;
  /** 이어서 놓을 칸. 키를 쓰면 ‘키의 암호’ 옆의 빈자리에 들어간다. */
  more?: ReactNode;
}

/** 아이디와 비밀번호를 적는 칸. SFTP에서는 비밀번호 대신 SSH 키 파일로도 들어간다. */
export function LoginFields({ value: { user, password, key }, onChange, fields, hasKey, hints, problem, more }: Props) {
  const wrong = problem !== null || undefined;
  const choose = () => void host.chooseKey().then((path) => {
    if (path !== null) onChange({ key: path });
    fields.key.current?.focus();
  }, report);
  const other = hasKey && (
    <button type="button" className="link" onClick={() => onChange({ key: key === null ? '' : null, password: '' })}>
      {key === null ? 'SSH 키로 로그인' : '비밀번호로 로그인'}
    </button>
  );
  return (
    <>
      <div className="entry-pair">
        <Field ref={fields.user} label="아이디" value={user} placeholder={hints.user} onChange={(next) => onChange({ user: next })} aria-invalid={wrong} />
        {key !== null && (
          <Field
            ref={fields.key} label="SSH 키 파일" aside={other} value={key} placeholder="~/.ssh/id_ed25519" onChange={(next) => onChange({ key: next })} aria-invalid={wrong}
            button={<IconButton icon={FolderOpen} label="키 파일 고르기" small onClick={choose} />}
          />
        )}
        <Field
          ref={fields.password} label={key === null ? '비밀번호' : '키의 암호'} aside={key === null && other} secret value={password}
          placeholder={hints.password ?? (key === null ? undefined : '없으면 비워 두세요')} onChange={(next) => onChange({ password: next })} aria-invalid={wrong}
        />
        {key !== null && more}
      </div>
      <Fold open={problem !== null}><p className="problem" role="alert">{problem}</p></Fold>
      {key === null && more}
    </>
  );
}
