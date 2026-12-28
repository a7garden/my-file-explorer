import { ChevronDown } from 'lucide-react';
import { useEffect } from 'react';
import * as act from '../../actions';
import { toward } from '../../lib/format';
import { host } from '../../lib/host';
import { isProgram, isShortcut, isArchive } from '../../lib/kinds';
import { extOf, nameOf } from '../../lib/paths';
import { programChoices } from '../../menus';
import { useCore } from '../../state/core';
import { isOwnArchive, programsOf, useProgramNames } from '../../state/places';
import { activePane } from '../../state/tabs';
import { openMenuWith, report, under } from '../../state/ui';

/** ‘엑셀로 열기’. 옆의 화살표를 누르면 다른 프로그램이 나온다. 미리보기의 주요 버튼인데, 압축 파일에서는 바로 아래의 ‘압축 풀기’가 그렇다. */
export function OpenWith({ path }: { path: string }) {
  const name = nameOf(path);
  const own = isProgram(name) || isShortcut(name);
  const onWindows = useCore((state) => state.onWindows);
  const found = useProgramNames((names) => names[extOf(name)]);
  useEffect(() => {
    if (!own) void programsOf(path);
  }, [path, own]);

  const kind = isArchive(name) ? undefined : 'primary';
  // 압축 파일을 여는 프로그램을 따로 정해 두지 않았으면 이 앱에서 폴더처럼 연다.
  const here = found !== undefined && isOwnArchive(name, found.default);
  const none = onWindows && !own && !here && found?.default === null;
  const open = () => (none ? void host.openWith(path, null).catch(report) : void act.openEntry(activePane().id, { path, name, isDir: false }));
  return (
    <div className="open-with">
      <button type="button" className="button" data-kind={kind} onClick={open}>
        <span className="cut">{none ? '프로그램 고르기' : found?.default && !own && !here ? `${toward(found.default.name)} 열기` : '열기'}</span>
      </button>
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
