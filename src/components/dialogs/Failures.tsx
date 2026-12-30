import { CircleAlert } from 'lucide-react';
import { useEffect } from 'react';
import type { Failure, Job } from '../../bindings/core';
import { count } from '../../lib/format';
import { host } from '../../lib/host';
import { isArchive } from '../../lib/kinds';
import { explain, explainPreview, isLeftAlone, linksText, notDone } from '../../lib/messages';
import { samePath } from '../../lib/paths';
import { core, isRemote, useCore } from '../../state/core';
import { closeDialog, report } from '../../state/ui';
import { Button, Name } from '../parts';
import { Dialog } from './Dialog';

const MOST = 200;
/** 관리자 권한으로 이어서 할 수 있는 일 */
const CAN_ELEVATE = ['copy', 'move', 'trash', 'delete'];
/** 다시 해도 똑같이 되지 않는 일 */
const HOPELESS = ['intoItself', 'notInBin'];

/** 압축하고 바꾸고 묶고 빼낼 때는 고른 것을, 풀 때는 zip을 읽기만 한다. 만들 곳에서 생긴 문제가 아니면 읽지 못한 것이다. */
const isUnread = (job: Job, { path, error }: Failure) =>
  ['accessDenied', 'inUse', 'notFound'].includes(error.code)
  && (['unpack', 'takeOut'].includes(job.kind) ? isArchive(path) : ['bundle', 'pack', 'convert', 'merge', 'extract'].includes(job.kind) && !samePath(path, job.dest ?? ''));

/** 다 하지 못한 일. 끝난 것과 실패한 것을 나누어 알리고, 실패한 것만 다시 시도한다. */
export function Failures({ id }: { id: number }) {
  const job = useCore((state) => state.jobs.find((other) => other.id === id));
  useEffect(() => {
    if (!job) closeDialog();
  }, [job]);
  if (!job) return null;
  const { failures } = job;
  const has = (code: string) => failures.some((failure) => failure.error.code === code);
  const run = (work: () => Promise<void>) => () => {
    closeDialog();
    void work().catch(report);
  };
  const dismiss = () => host.dismissJob(id);
  const deleteForever = async () => {
    const paths = failures.filter((failure) => failure.error.code === 'noRecycleBin').map((failure) => failure.path);
    await dismiss();
    await host.delete(paths);
  };
  const done = job.filesDone;
  // 하나라도 읽지 못하면 만들지 않으므로, 일부만 된 것이 없다.
  const packing = ['bundle', 'pack', 'merge', 'extract'].includes(job.kind);
  const unpacking = job.kind === 'unpack' || job.kind === 'takeOut';
  const isFinal = isLeftAlone(job) || failures.every((failure) => HOPELESS.includes(failure.error.code));
  const body = job.kind === 'extract' ? undefined
    : job.kind === 'merge' ? (failures.every(({ path }) => samePath(path, job.dest ?? '')) ? undefined : '넣을 수 없는 파일이 있어 만들지 않았습니다')
    : packing ? (failures.some((failure) => isUnread(job, failure)) ? '읽을 수 없는 파일이 있어 zip을 만들지 않았습니다' : undefined)
    : has('noRecycleBin') ? '휴지통이 없는 곳이라 완전히 삭제하면 되돌릴 수 없습니다'
    : unpacking ? [done > 0 && `파일 ${count(done)}개는 ${job.kind === 'unpack' ? '풀었습니다' : '꺼냈습니다'}`, job.links > 0 && linksText(job.links)].filter(Boolean).join(' · ') || undefined
    : done > 0 ? `${count(done)}개는 끝났습니다` : undefined;
  return (
    <Dialog
      title={notDone(job)}
      body={body}
      onClose={closeDialog}
      footer={isFinal ? <Button kind="primary" autoFocus onClick={run(dismiss)}>확인</Button> : (
        <>
          <Button onClick={run(dismiss)}>{packing || unpacking ? '닫기' : '건너뛰기'}</Button>
          {has('noRecycleBin') ? <Button kind="danger" onClick={run(deleteForever)}>완전히 삭제</Button>
            : has('accessDenied') && core().onWindows && CAN_ELEVATE.includes(job.kind) && !failures.some((failure) => isRemote(failure.path)) ? (
              <>
                <Button onClick={run(() => host.retryJob(id))}>다시 시도</Button>
                <Button kind="primary" autoFocus onClick={run(() => host.elevateJob(id))}>관리자 권한으로 계속</Button>
              </>
            ) : <Button kind="primary" autoFocus onClick={run(() => host.retryJob(id))}>다시 시도</Button>}
        </>
      )}
    >
      {failures.slice(0, MOST).map((failure, i) => (
        <div key={i} className="failure">
          <CircleAlert size={16} strokeWidth={1.5} />
          <div>
            <Name text={failure.name.normalize('NFC')} />
            <small>{isUnread(job, failure) ? explainPreview(failure.error) : explain(failure.error)}</small>
          </div>
        </div>
      ))}
      {failures.length > MOST && <p className="preview-names">외 {count(failures.length - MOST)}개</p>}
    </Dialog>
  );
}
