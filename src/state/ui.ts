/** 이 창 위에 잠깐 뜨는 것들. 메뉴, 알림, 입력 창 */

import { create } from 'zustand';
import type {
  Address, AppError, BuildGoal, BuildPlan, BundleExtras, BundlePlan, Connection, EditedFile, Entry, MaxButton, PackPlan, Project, ServerAsks,
} from '../bindings/core';
import type { MenuEntry } from '../lib/menu';
import { explain } from '../lib/messages';
import type { Obstacle } from '../lib/projects';
import { toAppError } from '../lib/host';

export interface Toast {
  id: number;
  text: string;
  /** `undoes`는 이 버튼이 되돌릴 일의 번호. 아직 모르면 null이다 */
  action?: { label: string; run: () => void; undoes?: number | null };
  /** 저절로 사라지지 않고, 띄운 쪽이 거둘 때까지 있는 것 */
  stays?: boolean;
}

/** 메뉴가 붙을 자리. 누른 점이면 너비와 높이가 없고, 버튼이면 버튼의 네모다. */
export interface At {
  x: number;
  y: number;
  width?: number;
  height?: number;
  /** 버튼의 오른쪽 끝이 아니라 왼쪽 끝에 맞춘다. 고른 것이 적힌 버튼은 적힌 말과 메뉴의 말이 나란해야 읽기 쉽다. */
  start?: boolean;
  /** 메뉴를 여는 버튼 */
  by?: Element;
}

/** 버튼의 바로 아래 */
export const under = (by: Element, start = false): At => {
  const { x, y, width, height } = by.getBoundingClientRect();
  return { x, y, width, height, start, by };
};

export interface OpenMenu {
  id: number;
  at: At;
  items: MenuEntry[];
}

/** 설정의 갈래 */
export type SettingsTab = 'view' | 'open' | 'panels' | 'records' | 'update';

export type Dialog =
  | { kind: 'confirm'; title: string; body?: string; action: string; danger?: boolean; answer: (yes: boolean) => void }
  | { kind: 'addFavorite'; path: string | null }
  | { kind: 'label'; name: string; body: string; hint: string; done: (label: string) => Promise<void> }
  | { kind: 'connect'; address: Address | null; pane: string | null }
  | { kind: 'editConnection'; connection: Connection }
  | { kind: 'relocate'; path: string }
  /** `back`이 있으면 고르지 않고 닫았을 때 보던 창으로 돌아간다. */
  | { kind: 'pickFolder'; title: string; body?: string; action: string; start: string | null; done: (path: string) => void; back?: () => void }
  | { kind: 'renameMany'; entries: Pick<Entry, 'path' | 'name' | 'isDir'>[] }
  | { kind: 'failures'; job: number }
  | { kind: 'askBuild'; plan: BuildPlan }
  /** `tries`는 다시 확인했는데도 그대로인 횟수 */
  | { kind: 'obstacle'; project: Project; goal: BuildGoal | null; obstacle: Obstacle; tries: number }
  | { kind: 'record'; job: number }
  /** 아직 살펴보는 중이면 `plan`이 없다. `task`는 그 일을 그만둘 때 쓰는 번호다. */
  | { kind: 'bundle'; task: number; name: string; plan: BundlePlan | null; extras: BundleExtras }
  /** 만들 곳을 고르고 돌아왔을 때 적던 것이 그대로 있게, 고친 이름과 건 비밀번호를 함께 둔다. */
  | { kind: 'pack'; paths: string[]; plan: PackPlan; name: string | null; password: string | null }
  | { kind: 'convert'; paths: string[] }
  /** `order`는 이을 차례, `turns`는 사진마다 오른쪽으로 돌린 횟수, `per`는 한 쪽에 놓을 사진의 수다. */
  | { kind: 'merge'; paths: string[]; order: Entry[]; turns: Record<string, number>; per: number; plan: PackPlan; name: string | null }
  /** `pages`는 빼낼 쪽을 적은 글이다. */
  | { kind: 'extract'; paths: string[]; entry: Entry; pages: string; plan: PackPlan; name: string | null }
  /** `like`는 구성을 따라 만들 폴더의 이름이다. 그 폴더에 든 것이 많아 일부만 가져왔으면 `isCut`이다. */
  | { kind: 'newFolders'; dir: string; inside: string[]; like: string | null; isCut: boolean }
  | { kind: 'shortcuts' }
  | { kind: 'settings'; tab?: SettingsTab }
  | { kind: 'notices' }
  | { kind: 'closing' };

/** 하던 일을 이어 가려면 사용자가 답해야 하는 것 */
export type Asking =
  | { kind: 'login'; connection: Connection; error: AppError }
  | { kind: 'allow'; connection: Connection }
  /** 잠긴 압축 파일의 비밀번호 */
  | { kind: 'unlock'; path: string };

interface Ui {
  toast: Toast | null;
  menu: OpenMenu | null;
  dialog: Dialog | null;
  /** 다른 입력 창이 떠 있어도 그 위에 나온다. */
  question: (Asking & { answer: (yes: boolean) => void }) | null;
  /** 접속하는 동안 서버 때문에 묻는 것. 로그인 창이나 주소를 적는 창 위에 나온다. */
  serverAsks: ServerAsks | null;
  /** 서버에서 받아 연 뒤에 고친 파일. 올릴지 하나씩 묻는다. */
  edited: EditedFile[];
  /** 창이 좁아 접혀 있던 오른쪽 패널을 잠깐 연 것 */
  panelOver: boolean;
  /** 여러 작업을 펼쳐 보는지 */
  jobsOpen: boolean;
  /** 이름을 고치는 중인 항목 */
  renaming: { pane: string; path: string } | null;
  /** 경로를 직접 적는 중인 쪽 */
  typingPath: string | null;
  /** 좁아서 아이콘만 남은 찾기 칸을 펼친 쪽 */
  searching: string | null;
  /** 보기 설정을 열어 둔 쪽 */
  viewing: string | null;
  /** 이름으로 가기를 열어 둔 것 */
  jumping: boolean;
  /** 최대화 버튼 위의 마우스. Windows가 알아보게 덮어 두면 여기로만 알 수 있다. */
  maxButton: MaxButton;
}

export const useUi = create<Ui>()(() => ({
  toast: null, menu: null, dialog: null, question: null, serverAsks: null, edited: [], panelOver: false, jobsOpen: false, renaming: null, typingPath: null, searching: null, viewing: null,
  jumping: false, maxButton: 'away',
}));

const set = useUi.setState;
let last = 0;

/** 아래쪽에 잠깐 나오는 말. 돌려주는 것을 부르면, 아직 떠 있을 때 거둔다. */
export function notify(text: string, action?: Toast['action'], stays = false): () => void {
  const toast: Toast = { id: ++last, text, action, stays };
  set({ toast });
  return () => set((state) => (state.toast === toast ? { toast: null } : state));
}

/** 지금까지 누른 횟수 */
let pressed = 0;
/** 방금 누른 것이 제가 연 메뉴를 닫았는지 */
let shut = false;
const HOLDS = ['Control', 'Shift', 'Alt', 'Meta'];
const press = () => {
  pressed++;
  shut = false;
};
addEventListener('pointerdown', press, true);
addEventListener('keydown', ({ key }) => HOLDS.includes(key) || press(), true);

export function openMenu(at: At, items: MenuEntry[]) {
  if (!shut) set({ menu: { id: ++last, at, items } });
  shut = false;
}

export const closeMenu = () => set({ menu: null });

/** 넣을 것을 물어본 다음에 여는 메뉴. 그사이에 다른 것을 누르거나 Esc를 눌렀으면, 이제 와서 그 자리에 열지 않는다. */
export async function openMenuWith(at: At, items: Promise<MenuEntry[] | null>) {
  const before = pressed;
  const ready = await items;
  if (ready && before === pressed) openMenu(at, ready);
}

/** 떠 있는 메뉴의 바깥을 눌렀다. 그 메뉴를 연 버튼이면, 누를 때 닫힌 메뉴가 손을 떼면서 다시 열리지 않게 한다. */
export function pressOutside({ by }: At, target: Element) {
  shut = by?.contains(target) ?? false;
}

export const openDialog = (dialog: Dialog) => set({ dialog, menu: null });
export const closeDialog = () => set({ dialog: null });

export function confirm(question: { title: string; body?: string; action: string; danger?: boolean }): Promise<boolean> {
  return new Promise((resolve) => {
    openDialog({
      kind: 'confirm', ...question,
      answer: (yes) => {
        closeDialog();
        resolve(yes);
      },
    });
  });
}

/** 안 된 이유를 한 줄로 알린다. 사용자가 스스로 취소한 것은 알리지 않는다. */
export function report(error: unknown) {
  const problem: AppError = toAppError(error);
  if (problem.code !== 'cancelled') notify(explain(problem));
}
