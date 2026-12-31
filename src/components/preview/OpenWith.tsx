import { ChevronDown } from 'lucide-react';
import { useEffect, useRef } from 'react';
import * as act from '../../actions';
import { toward } from '../../lib/format';
import { isProgram, isShortcut, isArchive } from '../../lib/kinds';
import { useSoftWidth } from '../../lib/motion';
import { extOf, nameOf, onServer } from '../../lib/paths';
import { programChoices } from '../../menus';
import { useCore } from '../../state/core';
import { isOwnArchive, programsOf, useProgramNames } from '../../state/places';
import { activePane } from '../../state/tabs';
import { openMenuWith, under } from '../../state/ui';

/**
 * ‘엑셀로 열기’. 옆의 화살표를 누르면 다른 프로그램이 나옴
 * 미리보기의 주요 버튼. 압축 파일에서는 바로 아래의 ‘압축 풀기’가 주요 버튼
 */
export function OpenWith({ path }: { path: string }) {
  const name = nameOf(path);
  const own = isProgram(name) || isShortcut(name);
  const onWindows = useCore((state) => state.onWindows);
  const found = useProgramNames((names) => names[extOf(name)]);
  useEffect(() => {
    if (!own) void programsOf(path);
  }, [path, own]);

  const kind = isArchive(name) ? undefined : 'primary';
  // 여는 프로그램이 따로 없는 압축 파일이면 이 앱에서 폴더처럼 열기
  const here = found !== undefined && isOwnArchive(name, found.default) && !onServer(path);
  const none = onWindows && !own && !here && found?.default === null;
  // 처음 보는 종류면 여는 프로그램을 알 때까지 앞의 말을 그대로 둠. 한 장면만 ‘열기’로 바뀌면 번쩍임
  const last = useRef('열기');
  const label = none ? '프로그램 고르기' : found?.default && !own && !here ? `${toward(found.default.name)} 열기` : own || here || found ? '열기' : last.current;
  last.current = label;
  const wide = useSoftWidth<HTMLButtonElement>(label);
  const open = () => (none ? act.openWith(path, null) : void act.openEntry(activePane().id, { path, name, isDir: false }));
  return (
    <div className="open-with">
      <button ref={wide} type="button" className="button" data-kind={kind} onClick={open}><span className="cut">{label}</span></button>
      {onWindows && !own && (
        <button
          type="button" className="button" data-kind={kind} aria-label="다른 프로그램" data-tip="다른 프로그램" aria-haspopup="menu"
          onClick={(event) => void openMenuWith(under(event.currentTarget), programsOf(path).then((programs) => programChoices(path, programs)))}
        >
          <ChevronDown size={16} strokeWidth={1.5} />
        </button>
      )}
    </div>
  );
}
