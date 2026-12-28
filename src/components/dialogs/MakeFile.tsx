/** 새 파일의 이름과 만들 곳을 묻는 창이 함께 쓰는 것 */

import type { PackPlan } from '../../bindings/core';
import { toAppError } from '../../lib/host';
import { core, placeName } from '../../state/core';
import { openDialog, report, useUi, type Dialog as Open } from '../../state/ui';
import { isClosed } from '../../zip';
import { Fold } from '../Fold';
import { Button } from '../parts';

/** 창에서 고쳐 적으면 되는 문제. 그 밖의 것은 창을 닫고 알린다. */
export function toFix(error: unknown): { at: 'name' | 'dest'; text: string } | null {
  const { code, message } = toAppError(error);
  if (code === 'invalidName' || code === 'alreadyExists') return { at: 'name', text: message };
  return isClosed(code) ? { at: 'dest', text: '이 폴더에는 쓸 수 없습니다' } : null;
}

/** 만들 곳을 고르게 하고, 적던 창으로 돌아온다. 고치지 않은 이름은 그 폴더에서 쓸 수 있는 것으로 바꾼다. */
export function askPlace(dialog: Open & { kind: 'pack' | 'merge' }, plan: (paths: string[], dest: string) => Promise<PackPlan>) {
  const back = (dest: string) => openDialog({ ...dialog, plan: { ...dialog.plan, dest } });
  openDialog({
    kind: 'pickFolder', title: '어디에 만들까요?', action: '선택', start: dialog.plan.dest, back: () => back(dialog.plan.dest),
    done: (dest) => {
      back(dest);
      void plan(dialog.paths, dest).then(
        (found) => useUi.setState(({ dialog: now }) => (now?.kind === dialog.kind && now.paths === dialog.paths && now.plan.dest === dest ? { dialog: { ...now, plan: found } } : {})),
        report,
      );
    },
  });
}

export function MakePlace({ dest, problem, onMove }: { dest: string; problem: string | null; onMove: () => void }) {
  return (
    <>
      <h3>만들 곳</h3>
      <div className="setting">
        <div>
          <span className="cut" data-tip={dest}>{placeName(core(), dest)}</span>
          <small className="cut" data-tip={dest}>{dest}</small>
        </div>
        <Button onClick={onMove}>바꾸기</Button>
      </div>
      <Fold open={problem !== null}><p className="problem" role="alert">{problem}</p></Fold>
    </>
  );
}
