/** 프로젝트를 zip으로 묶기 전에, 무엇이 들어가고 빠지는지 보여 주고 묻는 창 */

import { useEffect, useRef, useState } from 'react';
import { bundle } from '../../build';
import type { Amount, BundleExtras, BundlePlan } from '../../bindings/core';
import { brief, count, fileSize } from '../../lib/format';
import { host } from '../../lib/host';
import { closeDialog, openDialog, type Dialog as Open } from '../../state/ui';
import { Fold } from '../Fold';
import { Button, CheckRow, useLate } from '../parts';
import { Cancel, Dialog } from './Dialog';
import { MakePlace } from './MakeFile';

/** 비밀 파일은 이만큼만 이름을 적는다. */
const MOST = 6;

const add = (a: Amount, b: Amount | false): Amount => (b ? { files: a.files + b.files, size: a.size + b.size } : a);

export function BundleDialog(dialog: Open & { kind: 'bundle' }) {
  const { task, name, plan } = dialog;
  const [extras, setExtras] = useState(dialog.extras);
  const late = useLate(plan === null);
  const cancel = useRef<HTMLButtonElement>(null);
  const main = useRef<HTMLButtonElement>(null);
  // 살펴보는 동안에는 누를 수 있는 것이 ‘취소’뿐이어서 커서를 거기에 둔다. 다 보고도 그대로 두면 Enter가 창을 닫는다.
  useEffect(() => {
    if (plan && document.activeElement === cancel.current) main.current?.focus();
  }, [plan]);
  const close = () => {
    closeDialog();
    if (!plan) void host.cancel(task);
  };
  const back = (more: Partial<typeof dialog> = {}) => openDialog({ ...dialog, extras, ...more });
  const change = (now: BundlePlan) => openDialog({
    kind: 'pickFolder', title: '어디에 저장할까요?', action: '선택', start: now.dest, back,
    done: (dest) => back({ plan: { ...now, dest } }),
  });
  const sum = plan && add(add(plan.contents, extras.git && plan.git), extras.secrets && plan.secret);
  return (
    <Dialog
      title={`‘${brief(name, 24)}’ 묶기`} onClose={close} onSubmit={() => plan && bundle(plan, extras)}
      body={plan || !late ? '다른 사람에게 보내기 좋게 zip 하나로 묶습니다' : '들어갈 파일을 살펴보는 중입니다'}
      start={plan ? main : cancel}
      footer={
        <>
          <span data-start="" className="note" role="status">{sum && `파일 ${count(sum.files)}개, 묶기 전 크기 ${fileSize(sum.size)}`}</span>
          <Cancel ref={cancel} onClick={close} />
          <Button ref={main} type="submit" kind="primary" disabled={!plan}>묶기</Button>
        </>
      }
    >
      <Fold open={plan !== null}>{plan && <Choice plan={plan} extras={extras} onChange={setExtras} onMove={() => change(plan)} />}</Fold>
    </Dialog>
  );
}

interface ChoiceProps {
  plan: BundlePlan;
  extras: BundleExtras;
  onChange: (extras: BundleExtras) => void;
  onMove: () => void;
}

function Choice({ plan: { leftOut, links, git, secrets, dest, file }, extras, onChange, onMove }: ChoiceProps) {
  const some = secrets.slice(0, MOST).join(', ');
  return (
    <>
      {leftOut.length > 0 && (
        <>
          <h3>빼는 것<small>받은 사람이 빌드하거나 내려받으면 다시 생깁니다</small></h3>
          <ul className="left-out">
            {leftOut.map((item) => <li key={item.name}>{item.name.normalize('NFC')}{item.count > 1 && <small>{count(item.count)}곳</small>}</li>)}
          </ul>
        </>
      )}
      {links > 0 && <p className="note">다른 곳을 가리키는 링크 {count(links)}개도 뺍니다</p>}
      {(git.files > 0 || secrets.length > 0) && <h3>더 넣을 것</h3>}
      {git.files > 0 && (
        <CheckRow
          checked={extras.git} label={`Git 기록 (${fileSize(git.size)})`} hint="예전에 지운 파일과 고친 내용도 모두 들어갑니다"
          onChange={(on) => onChange({ ...extras, git: on })}
        />
      )}
      {secrets.length > 0 && (
        <CheckRow
          checked={extras.secrets} label={`비밀번호나 열쇠가 든 것 같은 파일 ${count(secrets.length)}개`}
          hint={`${some}${secrets.length > MOST ? ` 외 ${count(secrets.length - MOST)}개` : ''}`}
          onChange={(on) => onChange({ ...extras, secrets: on })}
        />
      )}
      <MakePlace label="저장할 곳" dest={dest} file={file} onMove={onMove} />
    </>
  );
}
