/** PDF에서 빼낼 쪽을 고르는 창. 그림을 누르거나 쪽 번호를 적는다. 적은 글이 곧 고른 쪽이라 둘은 늘 같다. */

import { useEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type MouseEvent } from 'react';
import { flushSync } from 'react-dom';
import type { Entry } from '../../bindings/core';
import { openPages, whyNoPages } from '../../convert';
import { brief, count as many } from '../../lib/format';
import { host } from '../../lib/host';
import type { Paged, PageSize } from '../../lib/paged';
import { pagesName, readPages, writePages } from '../../lib/pages';
import { splitName } from '../../lib/paths';
import { grow, useScale } from '../../state/scale';
import { closeDialog, report, type Dialog as Open } from '../../state/ui';
import { Button, CheckBox, useLate } from '../parts';
import { PAGE_WIDTH, SmallPage, useSmallPages } from '../preview/SmallPages';
import { evenly, scrollToSee, useInView } from '../useInView';
import { useSize } from '../useSize';
import { Cancel, Dialog } from './Dialog';
import { Field } from './Field';
import { askPlace, MakePlace, toFix } from './MakeFile';

type Opened = { doc: Paged; size: PageSize } | { problem: string } | null;

/** 쪽을 보여 줄 문서. 여는 동안에는 null이다. */
function usePaper(entry: Entry): Opened {
  const [opened, setOpened] = useState<Opened>(null);
  useEffect(() => {
    const stop = new AbortController();
    const fail = (error: unknown) => stop.signal.aborted || setOpened({ problem: whyNoPages(error) });
    void (async () => {
      const doc = await openPages(entry, stop.signal, fail);
      const size = await doc.size(0);
      if (!stop.signal.aborted) setOpened({ doc, size });
    })().catch(fail);
    return () => stop.abort();
  }, [entry]);
  return opened;
}

/** 맨 끝에 적은 쪽 */
const lastOf = (text: string) => Number(/(\d+)\D*$/.exec(text.normalize('NFKC'))?.[1] ?? 0) || null;

export function PagesDialog(dialog: Open & { kind: 'extract' }) {
  const { entry, plan } = dialog;
  const [text, setText] = useState(dialog.pages);
  const [typed, setTyped] = useState(dialog.name);
  const [problem, setProblem] = useState<{ at: 'pages' | 'name' | 'dest'; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  /** 문서를 읽는 동안 빼내기를 눌렀다. 다 읽으면 이어서 한다. */
  const [asked, setAsked] = useState(false);
  /** 방금 적은 쪽. 그 쪽이 보이게 그림을 굴린다. */
  const [see, setSee] = useState(() => lastOf(dialog.pages));
  const first = useRef<HTMLInputElement>(null);
  const second = useRef<HTMLInputElement>(null);
  const paper = usePaper(entry);
  const late = useLate(paper === null);
  const doc = paper && 'doc' in paper ? paper.doc : null;
  const count = doc?.progress.count ?? 0;
  const { pages, problem: wrong } = useMemo(() => (doc ? readPages(text, count) : { pages: [], problem: null }), [text, doc]);
  const picked = useMemo(() => new Set(pages), [pages]);
  const name = typed ?? pagesName(splitName(entry.name.normalize('NFC'), false)[0], pages);
  const at = (place: 'pages' | 'name' | 'dest') => (problem?.at === place ? problem.text : null);

  const pick = (some: number[], on: boolean) => {
    const next = new Set(picked);
    for (const page of some) if (on) next.add(page); else next.delete(page);
    setText(writePages(next));
    setProblem(null);
  };
  const type = (value: string) => {
    setText(value);
    setProblem(null);
    setAsked(false);
    setSee(lastOf(value));
  };
  const submit = async () => {
    if (busy) return;
    if (!doc) return setAsked(true);
    if (wrong || !pages.length) {
      if (!wrong) setProblem({ at: 'pages', text: '빼낼 쪽을 골라 주세요' });
      return first.current?.focus();
    }
    setBusy(true);
    try {
      await host.extractPages(entry.path, pages, plan.dest, name, typed === null);
      closeDialog();
    } catch (error) {
      setBusy(false);
      const found = toFix(error);
      setProblem(found);
      if (found?.at === 'name') second.current?.focus();
      if (found) return;
      closeDialog();
      report(error);
    }
  };
  useEffect(() => {
    if (!doc || !asked) return;
    setAsked(false);
    void submit();
  }, [doc]);
  return (
    <Dialog
      wide title={`‘${brief(entry.name, 24)}’에서 쪽 빼내기`} body="고른 쪽만 새 PDF로 만들고 원본은 그대로 둡니다" start={first}
      keep={text !== '' || typed !== null || busy} onSubmit={() => void submit()}
      footer={<><Cancel /><Button type="submit" kind="primary" disabled={busy || asked || (paper !== null && !doc)}>빼내기</Button></>}
    >
      {paper && 'doc' in paper ? <Leaves {...paper} picked={picked} see={see} onPick={pick} /> : (
        <div className="leaves" data-empty="" role={paper ? 'alert' : undefined}>{paper?.problem ?? (late && '쪽을 읽는 중')}</div>
      )}
      <div className="entry-pair">
        <Field
          ref={first} label="쪽" value={text} placeholder="1-3, 5" problem={at('pages') ?? wrong} onChange={type}
          aside={doc ? (pages.length ? `${many(count)}쪽 가운데 ${many(pages.length)}쪽` : `모두 ${many(count)}쪽`) : undefined}
        />
        <Field
          ref={second} label="이름" value={name} problem={at('name')} onChange={(value) => { setTyped(value); setProblem(null); setAsked(false); }}
          onFocus={(event) => event.target.setSelectionRange(0, splitName(name, false)[0].length)}
        />
      </div>
      <MakePlace dest={plan.dest} problem={at('dest')} onMove={() => askPlace({ ...dialog, pages: text, name: typed }, host.planMerge)} />
    </Dialog>
  );
}

/** 그림 사이와 가장자리의 빈자리 */
const GAP = 12;
/** 아주 긴 쪽은 이보다 길게 그리지 않는다. 너비에 견준 것이다. */
const TALLEST = 1.5;

interface LeavesProps {
  doc: Paged;
  /** 첫 쪽의 크기. 보통 모두 같다. */
  size: PageSize;
  /** 고른 쪽. 1부터 센다. */
  picked: ReadonlySet<number>;
  /** 이 쪽이 보이게 굴린다. */
  see: number | null;
  onPick: (pages: number[], on: boolean) => void;
}

/** 쪽마다 그림 하나. 누르면 고르고, 다시 누르면 뺀다. */
function Leaves({ doc, size, picked, see, onPick }: LeavesProps) {
  const box = useRef<HTMLDivElement>(null);
  const { count, edition } = doc.progress;
  const draw = useSmallPages(doc, edition);
  const scale = useScale((state) => state.value);
  const { width, height: room } = useSize(box);
  const columns = Math.max(1, Math.floor((width - GAP) / (PAGE_WIDTH + GAP)));
  const height = Math.round(PAGE_WIDTH * Math.min(size.height / size.width, TALLEST));
  const each = height + grow(16, 20, scale);
  const rows = Math.ceil(count / columns);
  const starts = useMemo(() => evenly(rows, each), [rows, each]);
  const total = GAP + starts.at(-1)!;
  const long = { starts, lead: GAP, room, most: Math.max(total - room, 0) };
  const [[from, to], look] = useInView(long);
  /** Tab을 눌렀을 때 들어가는 쪽. 여기서부터는 0부터 센다. */
  const [at, setAt] = useState(0);
  /** 마지막으로 누른 쪽. Shift와 함께 누르면 거기부터 고른다. */
  const anchor = useRef(0);
  const last = count - 1;
  const lineOf = (page: number) => Math.floor(page / columns);
  const show = (page: number) => {
    const area = box.current!;
    area.scrollTop = scrollToSee(long, lineOf(page), area.scrollTop);
    look(area.scrollTop);
  };
  useEffect(() => {
    if (room && see !== null && see <= count) show(see - 1);
  }, [see, room > 0]);

  const run = (page: number) => {
    const [low, high] = [Math.min(anchor.current, page), Math.max(anchor.current, page)];
    return Array.from({ length: high - low + 1 }, (_, i) => low + i + 1);
  };
  const press = (event: MouseEvent, page: number) => {
    if (event.shiftKey) onPick(run(page), true);
    else onPick([page + 1], !picked.has(page + 1));
    anchor.current = page;
    setAt(page);
  };
  const keys = (event: KeyboardEvent) => {
    if (event.key === 'Enter') {
      event.preventDefault();
      return box.current!.closest('form')!.requestSubmit();
    }
    const moves: Record<string, number> = {
      ArrowLeft: Math.max(at - 1, 0), ArrowRight: Math.min(at + 1, last), Home: 0, End: last,
      ArrowUp: at < columns ? at : at - columns, ArrowDown: lineOf(at) < lineOf(last) ? Math.min(at + columns, last) : at,
    };
    const next = moves[event.key];
    if (next === undefined) return;
    event.preventDefault();
    show(next);
    flushSync(() => setAt(next));
    box.current!.querySelector<HTMLElement>(`[data-page="${next}"]`)?.focus({ preventScroll: true });
    if (event.shiftKey) onPick(run(next), true);
    else anchor.current = next;
  };
  return (
    <div ref={box} className="leaves" role="group" aria-label="빼낼 쪽" onScroll={({ currentTarget }) => look(currentTarget.scrollTop)} onKeyDown={keys}>
      <div style={{ height: total, '--columns': columns } as CSSProperties}>
        {Array.from({ length: to - from }, (_, i) => from + i).map((row) => (
          <div key={row} style={{ top: GAP + starts[row]! }}>
            {Array.from({ length: Math.min(columns, count - row * columns) }, (_, i) => row * columns + i).map((page) => (
              <button
                key={page} type="button" role="checkbox" className="leaf" data-page={page} tabIndex={page === at ? 0 : -1}
                aria-checked={picked.has(page + 1)} aria-label={`${page + 1}쪽`} onClick={(event) => press(event, page)}
              >
                <SmallPage page={page} edition={edition} height={height} draw={draw} />
                <CheckBox checked={picked.has(page + 1)} />
                <small>{page + 1}</small>
              </button>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
