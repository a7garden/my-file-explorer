import 'pretendard/dist/web/variable/pretendardvariable.css';
import './styles/tokens.css';
import './styles/base.css';
import './styles/shell.css';
import './styles/sidebar.css';
import './styles/pane.css';
import './styles/list.css';
import './styles/home.css';
import './styles/overlay.css';
import './styles/jump.css';
import './styles/tidy.css';
import './styles/clean.css';
import './styles/preview.css';

import { createRoot } from 'react-dom/client';
import { checkShelf } from './actions';
import { App } from './App';
import { showResults } from './build';
import { Ghost } from './components/Ghost';
import { forgetDrag, listenOutsideDrops, wasDrag } from './drag';
import { catchUp, listenToCore } from './events';
import { askVisited } from './goals';
import { listenToKeys } from './keys';
import { appWindow, host } from './lib/host';
import { broughtText } from './lib/messages';
import { setStage } from './lib/motion';
import { askAhead } from './menus';
import { applyBoot, core, useCore } from './state/core';
import { watchPanel } from './state/panel';
import { applyTextScale } from './state/scale';
import { restoreTabs } from './state/tabs';
import { followTheme, followWindow } from './state/theme';
import { notify } from './state/ui';
import { watchWidths } from './state/widths';

const root = createRoot(document.getElementById('root')!);

async function start() {
  if (appWindow.label === 'ghost') {
    followWindow();
    return root.render(<Ghost />);
  }
  window.addEventListener('pointerdown', forgetDrag, true);
  // 글자나 그림을 끄는 웹뷰의 기능이 끼어들면 우리 끌기가 끊김
  window.addEventListener('dragstart', (event) => event.preventDefault(), true);
  // 골라 둔 글을 누르면 웹뷰는 끌어 옮기려고 기다림. 놓아 주어 끄는 대로 새로 고르게 함
  window.addEventListener('pointerdown', ({ button, shiftKey, target }) => {
    const selection = getSelection();
    if (button || shiftKey || selection?.type !== 'Range' || !(target instanceof HTMLElement) || target.isContentEditable) return;
    if (selection.containsNode(target, true)) selection.removeAllRanges();
  }, true);
  window.addEventListener('contextmenu', (event) => {
    // 웹뷰의 기본 메뉴는 쓰지 않음. 입력칸에서는 붙여넣기 메뉴가 필요해 남겨 둠
    if (!(event.target instanceof HTMLElement && event.target.closest('input:not(.typed)'))) event.preventDefault();
    // 오른쪽 버튼으로 끌다가 놓은 것은 메뉴를 연 것이 아님
    if (wasDrag()) event.stopPropagation();
  }, true);
  await listenToCore();
  const boot = await host.boot();
  applyBoot(boot);
  const followMotion = () => document.documentElement.toggleAttribute('data-still', !core().settings.motion);
  followMotion();
  useCore.subscribe(followMotion);
  followTheme();
  await applyTextScale(boot.textScale);
  watchWidths();
  restoreTabs(boot.tabs);
  catchUp();
  listenToKeys();
  watchPanel();
  root.render(<App onReady={() => void host.ready()} />);
  void listenOutsideDrops();
  requestIdleCallback(() => {
    setStage();
    askAhead();
    void askVisited();
    checkShelf();
  }, { timeout: 2000 });
  // 새 버전이라는 것보다 내 파일이 어디 있는지를 먼저 알림
  if (boot.brought.length) notify(broughtText(boot.brought), { label: '폴더에서 보기', run: () => showResults({ results: boot.brought }) });
  else if (boot.updated) notify(`${boot.update.version} 버전으로 업데이트했습니다`);
}

void start();
