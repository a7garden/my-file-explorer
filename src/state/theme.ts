/** 밝은 화면과 어두운 화면. 색은 styles/tokens.css에 있고, 여기에서는 어느 것을 쓸지만 정한다. */

import { core, useCore } from './core';

const night = matchMedia('(prefers-color-scheme: dark)');

const show = (dark: boolean) => document.documentElement.toggleAttribute('data-dark', dark);

/** 설정에서 고른 대로 보이고, 고르지 않았으면 Windows를 따라 바로 바뀐다. */
export function followTheme() {
  const follow = () => {
    const { theme } = core().settings;
    show(theme === 'system' ? night.matches : theme === 'dark');
  };
  follow();
  useCore.subscribe(follow);
  night.addEventListener('change', follow);
}

/** 설정을 모르는 창. 웹뷰에는 창을 만들 때 고른 밝기가 이미 전해져 있다. */
export function followWindow() {
  const follow = () => show(night.matches);
  follow();
  night.addEventListener('change', follow);
}
