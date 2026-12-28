/** 사진 변환과 PDF 합치기. 늘 새 파일을 만들고 원본은 그대로 둔다. */

import type { PictureFormat } from './bindings/core';
import { host } from './lib/host';
import { openDialog, report } from './state/ui';
import { besideOr } from './zip';

export interface PictureWish {
  format: PictureFormat;
  /** 긴 쪽의 길이. 없으면 원래 크기다. */
  longest: number | null;
}

export const convertPictures = (paths: string[], { format, longest }: PictureWish) =>
  besideOr(paths, null, { body: '바꾼 사진을 둘 폴더를 골라 주세요', action: '변환' }, (dest) => host.convertPictures(paths, format, longest, dest));

/** 이름과 만들 곳을 미리 적은 창을 띄운다. */
export async function askMerge(paths: string[]) {
  try {
    openDialog({ kind: 'merge', paths, order: paths, plan: await host.planMerge(paths, null), name: null });
  } catch (error) {
    report(error);
  }
}
