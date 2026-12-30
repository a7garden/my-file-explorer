/** 단축키 안내에 적는 것. 자주 쓰는 키만 할 일별로 모았다. keys.ts에 키를 더하면 여기에도 적는다. */

export interface Shortcut {
  /** 할 일 */
  what: string;
  /** 누를 것. 두 가지를 함께 적을 때는 나란히 놓는다. */
  keys: string[];
  /** keys.ts에서 부르는 이름. 표가 아니라 따로 다루는 키에는 없다. */
  codes?: string[];
}

const one = (what: string, key: string, ...codes: string[]): Shortcut => ({ what, keys: [key], codes });

export const SHORTCUTS: { title: string; items: Shortcut[] }[] = [
  { title: '찾고 다니기', items: [
    one('이름으로 가기', 'Ctrl+K', 'Ctrl+KeyK'),
    one('찾기', 'Ctrl+F', 'Ctrl+KeyF'),
    one('컴퓨터 전체에서 찾기', 'Ctrl+Enter'),
    one('뒤로', 'Alt+←', 'Alt+ArrowLeft'),
    one('앞으로', 'Alt+→', 'Alt+ArrowRight'),
    one('상위 폴더', 'Alt+↑', 'Alt+ArrowUp'),
    one('즐겨찾기 바로 열기', 'Alt+1~9'),
    one('경로 적기', 'Ctrl+L', 'Ctrl+KeyL'),
    one('새로 고침', 'F5', 'F5'),
  ] },
  { title: '열고 고르기', items: [
    one('크게 미리보기', 'Space'),
    one('열기', 'Enter', 'Enter'),
    one('모두 선택', 'Ctrl+A', 'Ctrl+KeyA'),
    one('메뉴', 'Shift+F10', 'Shift+F10'),
    one('경로 복사', 'Ctrl+Shift+C', 'Ctrl+Shift+KeyC'),
    one('속성', 'Alt+Enter', 'Alt+Enter'),
  ] },
  { title: '옮기고 고치기', items: [
    one('복사', 'Ctrl+C', 'Ctrl+KeyC'),
    one('잘라내기', 'Ctrl+X', 'Ctrl+KeyX'),
    one('붙여넣기', 'Ctrl+V', 'Ctrl+KeyV'),
    one('모아 두기', 'Ctrl+B', 'Ctrl+KeyB'),
    one('실행 취소', 'Ctrl+Z', 'Ctrl+KeyZ'),
    one('다시 실행', 'Ctrl+Y', 'Ctrl+KeyY'),
    one('이름 변경', 'F2', 'F2'),
    one('새 폴더', 'Ctrl+Shift+N', 'Ctrl+Shift+KeyN'),
    one('고른 것으로 새 폴더', 'Ctrl+G', 'Ctrl+KeyG'),
    one('휴지통으로 이동', 'Delete', 'Delete'),
    one('완전 삭제', 'Shift+Delete', 'Shift+Delete'),
  ] },
  { title: '탭과 창', items: [
    one('새 탭', 'Ctrl+T', 'Ctrl+KeyT'),
    one('탭 닫기', 'Ctrl+W', 'Ctrl+KeyW'),
    one('닫은 탭 다시 열기', 'Ctrl+Shift+T', 'Ctrl+Shift+KeyT'),
    one('다음 탭', 'Ctrl+Tab', 'Ctrl+Tab'),
    one('몇 번째 탭', 'Ctrl+1~9'),
    one('새 창', 'Ctrl+N', 'Ctrl+KeyN'),
    one('전체 화면', 'F11', 'F11'),
  ] },
  { title: '보기', items: [
    one('보기 방식', 'Ctrl+Shift+1~0'),
    one('아이콘 크기', 'Ctrl+휠'),
    one('보기 설정', 'Alt+V', 'Alt+KeyV'),
    one('하위 폴더까지 보기', 'Ctrl+Shift+H', 'Ctrl+Shift+KeyH'),
    one('패널에 미리보기', 'Alt+P', 'Alt+KeyP'),
    one('패널에 파일 정보', 'Alt+Shift+P', 'Alt+Shift+KeyP'),
    { what: '트리 펼치기, 접기', keys: ['→', '←'] },
    one('폴더 트리 모두 펼치기', 'Ctrl+Shift+E', 'Ctrl+Shift+KeyE'),
  ] },
];

/** 다른 프로그램이나 원래 탐색기의 손버릇대로 눌러도 되게 둔 키. 같은 일을 하는 키가 안내에 있거나, 안내를 여는 키다. */
export const ALIASES = [
  'Ctrl+F4', 'Ctrl+KeyE', 'F3', 'Alt+KeyD', 'F4', 'Ctrl+KeyR', 'Ctrl+Shift+Tab', 'F6', 'Shift+F6', 'F1', 'Ctrl+Insert', 'Shift+Insert', 'Ctrl+Shift+KeyZ',
  'Ctrl+KeyD', 'Backspace', 'Escape', 'ContextMenu',
];
