import { CircleArrowUp, Eye, FolderOpen, History, PanelLeft, X, type LucideIcon } from 'lucide-react';
import { Tabs } from 'radix-ui';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { Settings, SidebarSectionId, Theme } from '../../bindings/core';
import { host } from '../../lib/host';
import { useMark, useSoftChange } from '../../lib/motion';
import { changeSettings, core, placeName, useCore, viewEverywhere } from '../../state/core';
import { activePane, paneView } from '../../state/tabs';
import { closeDialog, confirm, notify, openDialog, report, type SettingsTab } from '../../state/ui';
import { Fold } from '../Fold';
import { Button, CheckRow, IconButton, Segmented } from '../parts';
import { UpdateSettings } from '../Update';
import { Dialog } from './Dialog';

type Toggle = { [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings];

const SECTIONS: Record<SidebarSectionId, string> = { favorites: '즐겨찾기', connections: '연결', places: '위치' };

const THEMES: { value: Theme; label: string }[] = [
  { value: 'system', label: '시스템' }, { value: 'light', label: '밝게' }, { value: 'dark', label: '어둡게' },
];

/** 한 갈래가 몇 줄을 넘지 않아, 굴리지 않고 다 보인다. */
const TABS: { id: SettingsTab; name: string; icon: LucideIcon }[] = [
  { id: 'view', name: '보기', icon: Eye },
  { id: 'open', name: '열기', icon: FolderOpen },
  { id: 'panels', name: '패널', icon: PanelLeft },
  { id: 'records', name: '기록', icon: History },
  { id: 'update', name: '업데이트', icon: CircleArrowUp },
];

export function SettingsDialog({ start = 'view' }: { start?: SettingsTab }) {
  const state = useCore();
  const { settings } = state;
  const [tab, setTab] = useState(start);
  const list = useRef<HTMLDivElement>(null);
  const page = useRef<HTMLDivElement>(null);
  const mark = useMark(list, '[data-state="active"]', [tab], true);
  useSoftChange(page, tab);
  /** 폴더를 고르거나 다시 묻고 나면 보던 갈래로 돌아온다. */
  const back = () => openDialog({ kind: 'settings', tab });
  const [excluded, setExcluded] = useState<string[]>([]);
  const [allowed, setAllowed] = useState(0);
  const [isDefault, setDefault] = useState(false);
  const reload = () => void host.excludedFolders().then(setExcluded, () => {});
  const recount = () => void host.allowedBuilds().then((projects) => setAllowed(projects.length), () => {});
  const askDefault = () => void host.defaultExplorer().then(setDefault, () => {});
  useEffect(() => {
    reload();
    recount();
    askDefault();
  }, []);
  const makeDefault = (on: boolean) => {
    setDefault(on);
    // 바꾸지 못했으면 스위치도 있던 대로 돌아간다.
    host.setDefaultExplorer(on).catch(report).finally(askDefault);
  };

  const toggle = (key: Toggle, label: string, hint?: string) => (
    <CheckRow checked={settings[key]} label={label} hint={hint} onChange={(on) => changeSettings({ [key]: on })} />
  );
  const pick = (title: string, action: string, done: (path: string) => void | Promise<void>) =>
    openDialog({
      kind: 'pickFolder', title, action, start: null, back,
      done: (path) => void Promise.resolve(done(path)).catch(report).then(back),
    });
  const ask = async (question: Parameters<typeof confirm>[0], work: () => Promise<void> | void, done: string) => {
    if (await confirm(question)) {
      try {
        await work();
        notify(done);
      } catch (error) {
        report(error);
      }
    }
    back();
  };
  const applyToAll = () => {
    const view = paneView(core(), activePane());
    return ask(
      { title: '모든 폴더에 지금 폴더의 보기를 적용합니다', body: '폴더마다 정해 둔 보기는 지워집니다', action: '적용' },
      () => viewEverywhere(view), '모든 폴더에 적용했습니다',
    );
  };
  const reset = () => ask(
    { title: '설정과 폴더 보기를 처음 상태로 되돌립니다', body: '즐겨찾기와 최근 기록은 그대로 둡니다', action: '되돌리기' },
    async () => {
      await changeSettings(core().defaults);
      await viewEverywhere(core().defaults.defaultView);
      if (isDefault) await host.setDefaultExplorer(false);
    },
    '처음 상태로 되돌렸습니다',
  );

  const pages: Record<SettingsTab, ReactNode> = {
    view: (
      <>
        <div className="setting">
          <div>화면 색{settings.theme === 'system' && <small>Windows의 설정을 따릅니다</small>}</div>
          <Segmented label="화면 색" value={settings.theme} options={THEMES} onChange={(theme) => changeSettings({ theme })} />
        </div>
        {toggle('showExtensions', '파일 확장자 보기')}
        {toggle('showHidden', '숨긴 항목 보기')}
        <Fold open={settings.showHidden}>
          {toggle('showProtected', '보호된 시스템 파일 보기', '지우거나 바꾸면 컴퓨터가 켜지지 않을 수 있습니다')}
        </Fold>
        {toggle('showCheckboxes', '선택 확인란')}
        {toggle('compact', '간단히 보기', '목록의 줄 사이를 좁힙니다')}
        {toggle('motion', '부드럽게 움직이기', '끄면 메뉴와 창이 바로 열리고 닫힙니다')}
        <div className="setting">
          <div>모든 폴더에 같은 보기 적용<small>지금 보는 폴더의 보기를 씁니다</small></div>
          <Button onClick={() => void applyToAll()}>적용</Button>
        </div>
      </>
    ),
    open: (
      <>
        {state.onWindows && (
          <CheckRow checked={isDefault} label="기본 탐색기로 지정" hint="Win+E와 바탕화면의 폴더를 이 앱으로 엽니다" onChange={makeDefault} />
        )}
        {toggle('singleClick', '한 번 눌러 열기')}
        {toggle('restoreWindows', '앱을 켤 때 지난번 창과 탭 되살리기')}
        <div className="setting">
          <div>
            새 창에서 먼저 보일 위치
            <small className="cut" data-tip={settings.startFolder ?? undefined}>{settings.startFolder ? placeName(state, settings.startFolder) : '홈'}</small>
          </div>
          {settings.startFolder && <Button onClick={() => changeSettings({ startFolder: null })}>홈으로</Button>}
          <Button onClick={() => pick('새 창에서 먼저 보일 위치', '지정', (path) => changeSettings({ startFolder: path }))}>폴더 고르기</Button>
        </div>
      </>
    ),
    panels: (
      <>
        <h3>사이드바</h3>
        {settings.sidebar.map((section) => (
          <CheckRow
            key={section.id} checked={!section.hidden} label={SECTIONS[section.id]}
            onChange={(on) => changeSettings({ sidebar: settings.sidebar.map((other) => (other === section ? { ...other, hidden: !on } : other)) })}
          />
        ))}
        <h3>오른쪽 패널</h3>
        {toggle('panelPreview', '파일 미리보기')}
        {toggle('panelInfo', '파일 정보')}
      </>
    ),
    records: (
      <>
        <div className="setting">
          <div>최근 기록<small>최근 파일과 찾은 말. 파일 자체는 지워지지 않습니다</small></div>
          <Button
            onClick={() => void ask(
              { title: '최근 파일과 찾은 말을 모두 잊습니다', body: '파일 자체는 지워지지 않습니다', action: '기록 지우기' },
              () => host.hideRecent(null), '최근 기록을 지웠습니다',
            )}
          >
            모두 지우기
          </Button>
        </div>
        <div className="setting">
          <div>
            빌드 허락
            <small>{allowed ? `프로젝트 ${allowed}개는 묻지 않고 빌드합니다` : '프로젝트마다 처음 한 번 묻습니다'}</small>
          </div>
          <Button disabled={!allowed} onClick={() => void host.forgetBuilds().then(recount, report)}>모두 다시 묻기</Button>
        </div>
        <div className="setting">
          <div>기록하지 않을 폴더<small>{excluded.length ? '이 폴더의 파일은 홈에 나오지 않습니다' : '지정한 폴더가 없습니다'}</small></div>
          <Button onClick={() => pick('기록하지 않을 폴더', '추가', (path) => host.excludeFolder(path, true))}>추가</Button>
        </div>
        {excluded.map((path) => (
          <div key={path} className="setting">
            <span className="cut" data-tip={path}>{path}</span>
            <IconButton icon={X} label="다시 기록하기" small onClick={() => void host.excludeFolder(path, false).then(reload, report)} />
          </div>
        ))}
      </>
    ),
    update: (
      <>
        <UpdateSettings />
        <div className="setting">
          <div>오픈 소스 고지<small>이 앱에 든 프로그램과 글꼴의 사용 조건</small></div>
          <Button onClick={() => openDialog({ kind: 'notices' })}>보기</Button>
        </div>
      </>
    ),
  };

  return (
    <Dialog title="설정" footer={<><span data-start=""><Button onClick={() => void reset()}>기본값으로 되돌리기</Button></span><Button onClick={closeDialog}>닫기</Button></>}>
      <Tabs.Root className="settings" orientation="vertical" value={tab} onValueChange={(to) => setTab(to as SettingsTab)}>
        <Tabs.List ref={list} className="settings-tabs" aria-label="설정의 갈래">
          {mark && <i className="settings-mark" {...mark} />}
          {TABS.map(({ id, name, icon: Icon }) => (
            <Tabs.Trigger key={id} type="button" value={id}><Icon size={16} strokeWidth={1.5} />{name}</Tabs.Trigger>
          ))}
        </Tabs.List>
        <Tabs.Content ref={page} value={tab} tabIndex={-1}>{pages[tab]}</Tabs.Content>
      </Tabs.Root>
    </Dialog>
  );
}
