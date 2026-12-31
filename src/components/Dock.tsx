import { Copy, Download, FolderInput, FolderOutput, Inbox, PackageOpen, Pause, Pencil, Play, RotateCcw, Scissors, Trash2, X } from 'lucide-react';
import { useEffect, useLayoutEffect, useMemo, useRef, useSyncExternalStore, type CSSProperties } from 'react';
import * as act from '../actions';
import type { BuildProgress, Job } from '../bindings/core';
import { showResults } from '../build';
import { useDrag } from '../drag';
import { object, quoted, remaining, spent } from '../lib/format';
import { host } from '../lib/host';
import { doing } from '../lib/messages';
import { sinkAway, useLeave, useSlide, type Slide } from '../lib/motion';
import { onServer, parentOf } from '../lib/paths';
import { GOALS, madeName, warningFor } from '../lib/projects';
import { openMoveMenu } from '../menus';
import { isPackedIn } from '../state/archives';
import { connectionOf, isRemote, useCore } from '../state/core';
import { grow, useScale } from '../state/scale';
import { activePane, isListed, isWorking, listKind, previewed, setSelection, useTabs, type Pane } from '../state/tabs';
import { openDialog, report, under, useUi } from '../state/ui';
import { create } from 'zustand';
import { useShallow } from 'zustand/react/shallow';
import { Fold } from './Fold';
import { Bar, Button, IconButton, Name, Slip, useElapsed } from './parts';
import { Shelf, ShelfZone } from './Shelf';
import { useOutside } from './useOutside';

const isOver = (job: Job) => job.phase === 'done' || job.phase === 'cancelled';

/** 이 창에서 시작한 일. 잘 끝난 것은 알림으로 대신하고, 빌드는 자리를 비우기 쉬워 볼 때까지 남김 */
const isShown = (job: Job) => !isOver(job) || job.failures.length > 0 || (job.build !== null && job.phase === 'done');
const useJobs = () => useCore(useShallow((state) => state.jobs.filter((job) => job.window === state.window && isShown(job))));

/** 고른 것에 할 일을 아래에 늘어놓을 화면. 휴지통에서는 두 번 눌러 열 수 없어 하나만 골라도 나옴 */
const useMany = () =>
  useTabs((state) => {
    const pane = state.tabs.length ? activePane(state) : null;
    if (!pane) return null;
    const kind = listKind(pane);
    // 정리하는 화면에서 고른 것은 바뀔 이름이나 지울 것이라 파일을 옮기는 버튼을 두지 않음
    return !['home', 'network'].includes(kind) && !isWorking(pane) && pane.selected.size > (kind === 'trash' ? 0 : 1) ? pane : null;
  });

/** 아래에 떠 있는 막대가 마지막 줄을 가리지 않게 남길 높이 */
export function useDockRoom(): number {
  const jobs = useJobs().length > 0;
  const many = useMany() !== null;
  const shelf = useCore((state) => state.shelf.length > 0);
  const scale = useScale((state) => state.value);
  const pills = Number(jobs) + Number(many) + Number(shelf);
  return pills ? 24 + pills * grow(28, 20, scale) : 0;
}

/**
 * 크게 미리 볼 때 도구막대가 들어올 자리와, 맨 아래의 것을 가리지 않게 띄우는 높이
 * `foot`은 미리보기 뒤에 있는 화면의 것. `slide`는 막대가 들고 날 때 위에 뜬 것들을 비켜 세움
 */
export const useDockSlot = create<{ element: HTMLElement | null; lift: number; foot: number; slide: Slide | null }>()(() => ({ element: null, lift: 0, foot: 0, slide: null }));
const setSlot = (element: HTMLElement | null) => useDockSlot.setState({ element });

/** 시트 탭이나 발표자 노트처럼 맨 아래에 붙은 것이 있는 동안 막대를 그 높이(`by`)만큼 띄움 */
export function useLift(by: number, under: 'lift' | 'foot' = 'lift') {
  useEffect(() => {
    if (!by) return;
    useDockSlot.setState({ [under]: by });
    return () => useDockSlot.setState({ [under]: 0 });
  }, [by, under]);
}

export function Dock() {
  const jobs = useJobs();
  const many = useMany();
  const previewing = useTabs((state) => previewed(state) !== null);
  const holds = useCore((state) => state.shelf.length > 0);
  const lift = useDockSlot((state) => (previewing ? state.lift : state.foot));
  // 끄는 동안에는 버튼을 누를 수 없으므로 담을 자리가 대신 나옴
  const dragging = useDrag(({ payload, outside }) => payload?.kind === 'files' && !payload.shelf && !outside && !isPackedIn(payload.paths));
  const through = useDrag(({ payload }) => payload !== null);
  // 아래에 새 막대가 나오면 위에 있던 것들이 자리를 비켜 올라감
  const dock = useRef<HTMLDivElement>(null);
  const slide = useSlide(dock, '.pill, .toast', 'y', [jobs.length > 0, previewing, dragging, holds, many !== null].join());
  useLayoutEffect(() => useDockSlot.setState({ slide }), []);
  return (
    <div ref={dock} className="dock" data-low={previewing || undefined} data-through={through || undefined} style={{ '--lift': `${lift}px` } as CSSProperties}>
      <ToastView />
      {jobs.length > 0 && <Jobs jobs={jobs} />}
      <div ref={setSlot} className="dock-slot" />
      {!previewing && dragging && <ShelfZone />}
      {!previewing && !dragging && holds && <Shelf small={many !== null} />}
      {!previewing && !dragging && many && <Tools pane={many} />}
    </div>
  );
}

function Jobs({ jobs }: { jobs: Job[] }) {
  const open = useUi((state) => state.jobsOpen);
  const [first, ...rest] = jobs;
  const spread = open && rest.length > 0;
  const box = useLeave<HTMLDivElement>();
  useOutside(box, () => spread && useUi.setState({ jobsOpen: false }));
  // 다 끝나 막대가 사라졌으면, 다음 일은 접힌 채로 시작함
  useEffect(() => () => useUi.setState({ jobsOpen: false }), []);
  return (
    <div ref={box} className="pill jobs" role="status">
      <JobLine job={first!} more={spread ? -1 : rest.length} />
      <Fold open={spread}>{rest.map((job) => <JobLine key={job.id} job={job} more={0} />)}</Fold>
    </div>
  );
}

interface LineProps {
  job: Job;
  /** 접혀 있는 나머지 작업 수. 음수면 펼쳐져 있다는 뜻 */
  more: number;
}

const JobLine = ({ job, more }: LineProps) => (job.build ? <BuildLine job={job} build={job.build} more={more} /> : <FileLine job={job} more={more} />);

/** 다른 작업을 펴고 접는 버튼. 들고 날 때 옆으로 펴지고 접혀, 남은 시간이 한 번에 밀리지 않음 */
function More({ more }: { more: number }) {
  const last = useRef(0);
  if (more) last.current = more;
  const label = last.current > 0 ? `외 ${last.current}건` : '접기';
  return <Slip open={more !== 0}>{last.current !== 0 && <Button kind="plain" onClick={() => useUi.setState({ jobsOpen: more > 0 })}>{label}</Button>}</Slip>;
}

const dismiss = ({ id }: Job) => void host.dismissJob(id);

function FileLine({ job, more }: LineProps) {
  const percent = Math.floor(job.progress * 100);
  const stopped = job.phase === 'paused' || job.phase === 'diskFull';
  const moving = job.phase === 'running' || stopped;
  const [what, text] = doing(job);
  return (
    <div className="job" data-full={job.phase === 'diskFull' || undefined}>
      <span className="job-text">{what && <Name text={what} />}{' '}<span className="cut" data-tip={text}>{text}</span></span>
      {moving && <Bar value={job.progress} label="진행률" />}
      {moving && (
        <small>
          {percent}%{job.phase === 'running' && job.etaSecs !== null && ` · ${remaining(job.etaSecs)}`}
        </small>
      )}
      <div>
        <More more={more} />
        {job.phase === 'diskFull' && (
          <Button kind="plain" onClick={act.showDisks}>저장 공간 보기</Button>
        )}
        {isOver(job) ? (
          <>
            <Button kind="plain" onClick={() => openDialog({ kind: 'failures', job: job.id })}>자세히</Button>
            <IconButton icon={X} label="닫기" small onClick={() => dismiss(job)} />
          </>
        ) : (
          <>
            {moving && (
              <IconButton
                icon={stopped ? Play : Pause} label={stopped ? '계속' : '일시 정지'} small
                onClick={() => void host.pauseJob(job.id, !stopped).catch(report)}
              />
            )}
            <IconButton icon={X} label="취소" small onClick={() => void host.cancelJob(job.id).catch(report)} />
          </>
        )}
      </div>
    </div>
  );
}

/** 만든 파일이 있는 폴더를 보고 있으면 이만큼 뒤에 알림을 거둠 */
const SEEN = 6000;

const watchFocus = (tell: () => void) => {
  for (const type of ['focus', 'blur']) addEventListener(type, tell);
  return () => {
    for (const type of ['focus', 'blur']) removeEventListener(type, tell);
  };
};

/** 빌드 하나. 얼마나 남았는지는 빌드 도구도 모르므로, 지난 시간과 방금 적은 줄을 보여 줌 */
function BuildLine({ job, build: { goal, since, line, caution }, more }: LineProps & { build: BuildProgress }) {
  const over = isOver(job);
  const failed = job.failures.length > 0;
  const waiting = job.phase === 'waiting';
  const elapsed = useElapsed(since, !over && !waiting);
  const dir = parentOf(job.results[0] ?? '');
  const isInView = useTabs((state) => dir !== null && state.tabs.length > 0 && isListed(activePane(state), dir));
  const isAtHand = useSyncExternalStore(watchFocus, () => document.hasFocus());
  // 만든 파일을 보고 있으면 더 알리지 않음. 쓰기 전에 알아야 할 것이 있으면 닫을 때까지 둠
  const seen = over && isInView && isAtHand && caution === null;
  useEffect(() => {
    if (!seen) return;
    const timer = setTimeout(() => dismiss(job), SEEN);
    return () => clearTimeout(timer);
  }, [seen, job.id]);

  const what = GOALS[goal].name;
  const [made, others] = madeName(job);
  const [first, second] =
    waiting ? ['차례를 기다리는 중', what]
    : !over ? [`${object(what)} 만드는 중 · ${spent(elapsed)}`, line || '준비하는 중']
    : failed ? [`${object(what)} 만들지 못했습니다`, job.failures[0]!.error.message.split('\n')[0]!]
    : !dir ? ['만든 파일을 찾지 못했습니다', '기록에서 어디에 만들었는지 확인해 주세요']
    : [`${others ? `‘${made}’${others}를` : quoted(made, object)} 만들었습니다`, caution ? warningFor(caution, goal) : dir];
  const record = () => openDialog({ kind: 'record', job: job.id });
  return (
    <div className="job" data-build="">
      <div className="build-text">
        <p>{!over && <Name text={job.firstName.normalize('NFC')} isDir />}<span className="cut" data-tip={first}>{first}</span></p>
        <small className="cut" data-warns={(over && caution !== null) || undefined} data-tip={second}>{second}</small>
      </div>
      <div>
        <More more={more} />
        {over && !failed && dir && !caution
          ? <Button kind="plain" onClick={() => { showResults(job); dismiss(job); }}>폴더에서 보기</Button>
          : <Button kind="plain" onClick={record}>{over && (failed || caution) ? '자세히' : '기록 보기'}</Button>}
        {over
          ? <IconButton icon={X} label="닫기" small onClick={() => dismiss(job)} />
          : <IconButton icon={X} label="빌드 그만두기" small onClick={() => void host.cancelJob(job.id).catch(report)} />}
      </div>
    </div>
  );
}

/** 여러 개를 고르면 나오는 버튼들. 개수와 크기는 맨 아래 줄에 있음 */
function Tools({ pane }: { pane: Pane }) {
  const paths = [...pane.selected];
  const connection = useCore((state) => connectionOf(state, paths[0]!));
  const locked = useCore((state) => act.isLocked(paths[0]!, state));
  const packed = isPackedIn(paths);
  const shelf = useCore((state) => state.shelf);
  const shelved = useMemo(() => act.isShelved([...pane.selected]), [shelf, pane.selected]);
  const tool = (
    label: string, Icon: typeof Copy, run: (event: React.MouseEvent<HTMLElement>) => void,
    { keys, on, plain }: { keys?: string; on?: boolean; plain?: boolean } = {},
  ) => (
    <button
      type="button" className="button" aria-label={label} aria-pressed={on} data-plain={plain || undefined}
      data-tip={keys ? `${label} (${keys})` : label} onClick={run}
    >
      <Icon size={16} strokeWidth={1.5} /><span>{label}</span>
    </button>
  );
  return (
    <div ref={sinkAway} className="pill" data-tools="" role="toolbar" aria-label="고른 항목">
      {listKind(pane) === 'trash' ? (
        <>
          {tool('복원', RotateCcw, () => void host.restore(paths).catch(report))}
          {tool('완전 삭제', Trash2, () => void act.purgeTrash(paths, paths.length))}
        </>
      ) : (
        <>
          {connection && !packed && tool('내려받기', Download, () => act.download(paths))}
          {packed && tool('꺼내기', PackageOpen, (event) => void openMoveMenu(paths, under(event.currentTarget)))}
          {!locked && tool('잘라내기', Scissors, () => act.copyFiles(paths, true), { plain: true })}
          {tool('복사', Copy, () => act.copyFiles(paths, false), { plain: true })}
          {!locked && tool('다른 폴더로', FolderOutput, (event) => void openMoveMenu(paths, under(event.currentTarget)))}
          {!packed && tool('모아 두기', Inbox, () => void act.toggleShelf(paths), { keys: 'Ctrl+B', on: shelved })}
          {!locked && tool('새 폴더로', FolderInput, () => void act.newFolderWith(paths), { keys: 'Ctrl+G' })}
          {!locked && !paths.some(onServer) && tool('이름 변경', Pencil, () => void act.renameSelected(pane))}
          {!locked && tool(paths.some(isRemote) ? '삭제' : '휴지통으로 이동', Trash2, () => act.trashFiles(paths))}
        </>
      )}
      <IconButton icon={X} label="선택 해제" keys="Esc" onClick={() => setSelection(pane.id, [])} />
    </div>
  );
}

/** 한 줄로 3초. 되돌릴 수 있으면 6초 */
function ToastView() {
  const toast = useUi((state) => state.toast);
  useEffect(() => {
    if (!toast || toast.stays) return;
    const timer = setTimeout(() => useUi.setState((state) => (state.toast === toast ? { toast: null } : state)), toast.action ? 6000 : 3000);
    return () => clearTimeout(timer);
  }, [toast]);
  if (!toast) return null;
  return (
    <div key={toast.id} ref={sinkAway} className="toast" role="status">
      <span>{toast.text}</span>
      {toast.action && (
        <button
          type="button"
          onClick={() => {
            toast.action!.run();
            useUi.setState({ toast: null });
          }}
        >
          {toast.action.label}
        </button>
      )}
    </div>
  );
}
