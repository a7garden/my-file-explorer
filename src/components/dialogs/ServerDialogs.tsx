import { FileUp } from 'lucide-react';
import { useRef, useState } from 'react';
import type { EditedFile, Question, ServerAsks } from '../../bindings/core';
import { brief, object, quoted } from '../../lib/format';
import { host, toAppError } from '../../lib/host';
import { explain } from '../../lib/messages';
import { report, useUi } from '../../state/ui';
import { Button } from '../parts';
import { Cancel, Dialog } from './Dialog';
import { Field } from './Field';

/** 서버를 믿을지 묻는 말 */
const DOUBTS = {
  newServer: { title: '처음 연결하는 서버입니다', body: '서버를 관리하는 사람이 알려 준 지문과 같은지 확인해 주세요' },
  changedServer: { title: '서버가 전과 다릅니다', body: '서버를 새로 설치했거나, 다른 서버가 끼어든 것일 수 있습니다' },
  unknownCertificate: { title: '확인할 수 없는 인증서입니다', body: '내 NAS처럼 아는 서버일 때만 연결해 주세요' },
};

/** 접속하는 동안 서버 때문에 묻는 것. 답하면 하던 접속이 이어지고, 닫으면 접속하지 않는다. */
export function AskServer({ task, question }: ServerAsks) {
  const answer = (text: string | null) => {
    useUi.setState({ serverAsks: null });
    void host.answerServer(task, text).catch(report);
  };
  if (question.kind === 'code') return <AskCode question={question} answer={answer} />;
  if (question.kind === 'plain') return <AskPlain canEncrypt={question.canEncrypt} answer={answer} />;
  return <AskTrust question={question} answer={answer} />;
}

type Answer = (text: string | null) => void;

function AskTrust({ question: { kind, fingerprint }, answer }: { question: Exclude<Question, { kind: 'code' | 'plain' }>; answer: Answer }) {
  // 전에 믿던 서버와 다르면, 무심코 눌러 넘기지 않게 지문을 보고 나서야 연결할 수 있다.
  const [seen, setSeen] = useState(kind !== 'changedServer');
  const no = useRef<HTMLButtonElement>(null);
  return (
    <Dialog
      {...DOUBTS[kind]} top start={no} onClose={() => answer(null)} onSubmit={() => (seen ? answer('') : setSeen(true))}
      footer={
        <>
          <Cancel ref={no} onClick={() => answer(null)} />
          <Button type="submit" kind={kind !== 'changedServer' ? 'primary' : seen ? 'danger' : undefined}>{seen ? '신뢰하고 연결' : '새 지문 확인'}</Button>
        </>
      }
    >
      {seen && <p className="fingerprint" aria-label="서버의 지문">{fingerprint}</p>}
    </Dialog>
  );
}

function AskCode({ question: { prompt, echo }, answer }: { question: Question & { kind: 'code' }; answer: Answer }) {
  const [code, setCode] = useState('');
  const input = useRef<HTMLInputElement>(null);
  const submit = () => (code.trim() ? answer(code.trim()) : input.current?.focus());
  return (
    <Dialog
      title="한 번 더 확인합니다" body="서버가 묻는 것에 답해 주세요" top start={input} keep={code !== ''} onClose={() => answer(null)} onSubmit={submit}
      footer={<><Cancel onClick={() => answer(null)} /><Button type="submit" kind="primary">확인</Button></>}
    >
      <Field ref={input} label={prompt.replace(/\s*[:：]\s*$/, '') || '확인 번호'} secret={!echo} value={code} onChange={setCode} />
    </Dialog>
  );
}

function AskPlain({ canEncrypt, answer }: { canEncrypt: boolean; answer: Answer }) {
  const first = useRef<HTMLButtonElement>(null);
  return (
    <Dialog
      title="암호화하지 않는 연결입니다" body="비밀번호와 파일을 다른 사람이 엿볼 수 있습니다" top start={first} onClose={() => answer(null)}
      onSubmit={() => answer(canEncrypt ? 'encrypt' : '')}
      footer={canEncrypt ? (
        <>
          <span data-start=""><Cancel onClick={() => answer(null)} /></span>
          <Button onClick={() => answer('')}>그대로 연결</Button>
          <Button ref={first} type="submit" kind="primary">FTPS로 연결</Button>
        </>
      ) : <><Cancel ref={first} onClick={() => answer(null)} /><Button type="submit" kind="primary">그대로 연결</Button></>}
    />
  );
}

/** 이 파일을 묻는 차례를 끝낸다. */
const next = (id: string) => useUi.setState((state) => ({ edited: state.edited.filter((file) => file.id !== id) }));

/** 서버에서 받아 연 파일을 고쳤을 때. 정하지 않고 닫으면 고친 것은 남아 있고, 앱을 다시 켤 때 또 묻는다. */
export function AskUpload({ id, name, path }: EditedFile) {
  const [clash, setClash] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const yes = useRef<HTMLButtonElement>(null);
  const send = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await host.sendEdited(id, clash);
      next(id);
    } catch (failed) {
      const error = toAppError(failed);
      setBusy(false);
      if (error.code === 'changed') {
        // Enter를 한 번 더 눌러 무심코 덮어쓰지 않게, 버튼에서 포커스를 뗀다.
        yes.current?.closest<HTMLElement>('[role="dialog"]')?.focus();
        return setClash(true);
      }
      if (error.code !== 'cancelled') setProblem(explain(error));
    }
  };
  const leave = () => {
    next(id);
    void host.leaveEdited(id).catch(report);
  };
  return (
    <Dialog
      icon={FileUp} title={clash ? '그사이 서버의 파일도 바뀌었습니다' : `${quoted(brief(name), object)} 고쳤습니다`}
      body={clash ? '올리면 서버에서 바뀐 내용은 사라집니다' : '고친 것을 서버에 올릴까요?'}
      top keep start={yes} onClose={() => next(id)} onSubmit={() => void send()}
      footer={
        <>
          <Button disabled={busy} onClick={leave}>올리지 않기</Button>
          <Button ref={yes} type="submit" kind={clash ? 'danger' : 'primary'} disabled={busy}>{clash ? '그래도 올리기' : '올리기'}</Button>
        </>
      }
    >
      <p className="address cut" data-tip={path}>{path}</p>
      {problem !== null && <p className="problem" role="alert">{problem}</p>}
    </Dialog>
  );
}
