import { expect, test } from 'vitest';
import type { KeptFolder } from '../../bindings/core';
import { grant, hear } from './ask';
import { withLook } from './looks';
import { apply, DAY, factsOf, START, tree, wish, type Made } from './made';
import type { Style } from './names';
import type { Split } from './place';
import { FIRST_WISH, NO_HAND, plan, type Hand, type Wish } from './plan';
import { rowsOf } from './rows';
import { USE_BY_WORD } from './topics';
import { WAYS, waysFor, withWay } from './ways';

/** 정리한 뒤의 경로들. 한 번 더 정리해도 바뀔 것이 없는지 함께 본다. */
function tidied(list: Parameters<typeof tree>[0], more: Partial<Wish> = {}, name?: string, twice = true): string[] {
  const before = tree(list);
  const after = apply(before, plan(factsOf(before, name), wish(more)).steps);
  if (!twice) return [...after.keys()].sort();
  const again = plan(factsOf(after, name), wish(more));
  expect(again.steps, '다시 정리해도 그대로다').toEqual({ copies: [], folders: [], moves: [], lifted: [], emptied: [], renames: [] });
  return [...after.keys()].sort();
}

test('다운로드 폴더를 정리한다', () => {
  expect(tidied([
    '카페하루_메뉴판_최종.pdf', '카페 하루 메뉴판.pdf', '카페 하루 메뉴판 진짜최종.pdf', '카페 하루 로고.png', '카페_하루_견적서_20261103.xlsx',
    '쿠팡 영수증 (1).pdf', '스타벅스 영수증 2026.11.05.pdf', '20261106 이마트 영수증.jpg',
    'KakaoTalk_20261107_142233512.jpg', 'KakaoTalk_20261107_142233512_01.jpg', ['IMG_1234.JPG', { detail: { taken: '2026-11-08T10:20:30' } }],
    'ChromeSetup.exe', 'ChromeSetup (1).exe', 'KakaoTalk_Setup.exe',
    ['문서1.docx', { detail: { title: '2026년 마케팅 계획' } }], '집 계약서.pdf', '노래.mp3', '바로 가기.lnk',
  ], {}, '다운로드')).toEqual([
    '노래.mp3', '문서/2026년 마케팅 계획.docx', '문서/집 계약서.pdf', '바로 가기.lnk',
    '사진/2026-11-07 142233 카톡.jpg', '사진/2026-11-07 142233-2 카톡.jpg', '사진/2026-11-08 102030.jpg',
    '설치 파일/ChromeSetup 2.exe', '설치 파일/ChromeSetup.exe', '설치 파일/KakaoTalk_Setup.exe',
    '영수증/2026-11-05 스타벅스 영수증.pdf', '영수증/2026-11-06 이마트 영수증.jpg', '영수증/쿠팡 영수증.pdf',
    '카페 하루/2026-11-03 카페 하루 견적서.xlsx', '카페 하루/카페 하루 로고.png', '카페 하루/카페 하루 메뉴판 v2.pdf', '카페 하루/카페 하루 메뉴판 v3.pdf', '카페 하루/카페 하루 메뉴판 v1.pdf',
  ].sort());
});

/** 한 폴더에 모인 이름들이 어떻게 바뀌는지만 본다. */
const renamed = (list: Parameters<typeof tree>[0], more: Partial<Wish> = {}) => tidied(list, { split: 'keep', ...more });

test('날짜와 띄어쓰기를 많이 쓴 모양으로 맞춘다', () => {
  expect(renamed(['20261103_회의록.hwp', '20261104_회의록.hwp', '20261105_회의록.hwp', '2026.11.06_회의록.hwp', '회의록(261107).hwp', '메뉴 정리.xlsx']))
    .toEqual(['20261103_회의록.hwp', '20261104_회의록.hwp', '20261105_회의록.hwp', '20261106_회의록.hwp', '20261107_회의록.hwp', '메뉴 정리.xlsx']);
  const style: Partial<Style> = { shape: 'short', place: 'back', gap: '-', inner: '-' };
  expect(renamed(['20261103_회의록.hwp', '회의록 2026년 11월.hwp', '카페 e-ticket.pdf'], { style })).toEqual(['카페-e-ticket.pdf', '회의록-2026-11.hwp', '회의록-261103.hwp']);
  // 날짜를 뒤에 두어도, 번호만 남은 이름은 날짜가 먼저다.
  expect(renamed(['IMG_20260903_100985.jpg', 'IMG_20260903_100990.jpg', '20261103_회의록.hwp'], { style })).toEqual(['260903-2.jpg', '260903.jpg', '회의록-261103.hwp']);
  // 기간은 어느 날인지 알 수 없고, 차례를 매긴 이름은 차례가 먼저다.
  expect(renamed(['12월 1일~5일 일정.hwp', '01. 20261103 개요.hwp', '02. 회의_11월4일정리.hwp', '2026-11-03 회의.hwp']))
    .toEqual(['01. 2026-11-03 개요.hwp', '02. 회의 2026-11-04 정리.hwp', '12월 1일~5일 일정.hwp', '2026-11-03 회의.hwp']);
  expect(renamed(['20261103_회의록.hwp', '2026-11-04 회의록.hwp'], { off: ['date'] })).toEqual(['2026-11-04 회의록.hwp', '20261103_회의록.hwp']);
  expect(renamed(['20261103_회의록_카페.hwp', '2026-11-04 회의록.hwp'], { off: ['gap'] })).toEqual(['2026-11-03_회의록_카페.hwp', '2026-11-04 회의록.hwp']);
});

test('풀어 놓고 쓰는 프로그램과, 자리가 정해진 파일은 옮기지 않는다', () => {
  const programs = ['ChromeSetup.exe', 'KakaoTalk_Setup.exe', 'viewer.exe', '메일.pst', '윈도우 11.vhdx'];
  expect(tidied([...programs, '메모.txt'], { split: 'kind' })).toEqual(['메일.pst', '설치 파일/ChromeSetup.exe', '설치 파일/KakaoTalk_Setup.exe', '설치 파일/viewer.exe', '윈도우 11.vhdx', '텍스트/메모.txt']);
  expect(tidied([...programs, 'viewer.dll'], { split: 'kind' })).toEqual([...programs, 'viewer.dll'].sort());
});

test('띄어 쓰기도 하고 붙여 쓰기도 한 말은 한 가지로 적는다', () => {
  // 어떻게 나누든 같다. 셋에 하나만 띄어 썼어도 띄어 쓴 쪽을 따른다.
  const cafe = ['카페 하루 간판.png', '카페하루 견적서.xlsx', '카페하루_메뉴판.pdf', '카페 하루 로고.png', '카페하루정산.xlsx', '카페하루에서 쓸 것.txt'];
  const spaced = ['카페 하루 간판.png', '카페 하루 견적서.xlsx', '카페 하루 로고.png', '카페 하루 메뉴판.pdf', '카페 하루 정산.xlsx', '카페 하루에서 쓸 것.txt'];
  expect(renamed(cafe)).toEqual([...spaced].sort());
  expect(tidied(cafe.slice(0, 3), { split: 'month' })).toEqual(['2026-11/카페 하루 간판.png', '2026-11/카페 하루 견적서.xlsx', '2026-11/카페 하루_메뉴판.pdf']);
  // 붙여 쓴 것이 훨씬 많거나, 사람이 지은 폴더 이름이 붙여 쓴 것이면 붙여 쓴다.
  expect(renamed(['주간회의 1조.hwp', '주간회의 2조.hwp', '주간회의 3조.hwp', '주간 회의 4조.hwp'])).toContain('주간회의 4조.hwp');
  expect(tidied(['우리학교/시간표.xlsx', '우리 학교 급식표.pdf', '우리 학교 가정통신문.pdf'])).toEqual(['우리학교/시간표.xlsx', '우리학교/우리학교 가정통신문.pdf', '우리학교/우리학교 급식표.pdf']);
  // 뜻이 달라질 수 있는 짧은 말과, 끈 규칙은 건드리지 않는다.
  expect(renamed(['이 사진.jpg', '이사진 명단.hwp'])).toEqual(['이 사진.jpg', '이사진 명단.hwp']);
  expect(renamed(cafe, { off: ['gap'] })).toEqual([...cafe].sort());
  // 고친 이름을 보고 자리를 정한다.
  expect(tidied(['로고/카페 로고.png', '로고/서점 로고.png', '우리집로고.png', '우리집 사진첩.pdf', '우리집 로고 시안.png'])).toContain('로고/우리집 로고.png');
});

test('이름을 바꾸는 까닭을 빠뜨리지 않는다', () => {
  const whyOf = (list: string[], more: Partial<Wish> = {}) => [...plan(factsOf(tree(list)), wish({ split: 'keep', ...more })).changes.values()].map(({ name, why }) => [name, why]);
  expect(whyOf(['주간회의 2026-11-03.docx'], { style: { place: 'front' } })).toEqual([['2026-11-03 주간회의.docx', ['date']]]);
  expect(whyOf(['2026-11-03_주간회의.docx'], { style: { gap: ' ' } })).toEqual([['2026-11-03 주간회의.docx', ['gap']]]);
});

test('최종과 수정본은 고친 차례대로 번호를 받는다', () => {
  expect(renamed(['보고서.hwp', '보고서_수정.hwp', '보고서 최종.hwp', '보고서_진짜최종.hwp', '보고서_진짜최종.pdf']))
    .toEqual(['보고서_v1.hwp', '보고서_v2.hwp', '보고서_v3.hwp', '보고서_v4.hwp', '보고서_v4.pdf']);
  // 이미 있는 번호는 지키고, 하나뿐인 최종은 그대로 둔다. 잘게 나눈 판은 건드리지 않는다.
  expect(renamed(['제안서 v2.pptx', '제안서 최종.pptx', '제안서 ver.4.pptx', '계획서_최종.hwp', '설계 v1.2.hwp', '설계 최종.hwp']))
    .toEqual(['계획서_최종.hwp', '설계 v1.2.hwp', '설계 최종.hwp', '제안서 v2.pptx', '제안서 v3.pptx', '제안서 v4.pptx']);
  expect(renamed(['보고서.hwp', '보고서_최종.hwp'], { off: ['version'] })).toEqual(['보고서.hwp', '보고서_최종.hwp']);
});

test('복사본 표시를 떼고, 이름이 같아지면 고친 날짜로 나눈다', () => {
  expect(renamed(['메뉴판.pdf', '견적서 (1).xlsx', '로고.png', '메뉴판 - 복사본.pdf'])).toEqual(['2026-11-02 메뉴판.pdf', '2026-11-04 메뉴판.pdf', '견적서.xlsx', '로고.png']);
  const once = { modified: START };
  expect(renamed([['메뉴판.pdf', once], ['메뉴판 (1).pdf', once], ['메뉴판 (2).pdf', once]])).toEqual(['메뉴판 2.pdf', '메뉴판 3.pdf', '메뉴판.pdf']);
  // 번호로만 나눈 것은 복사본이 아니다.
  expect(renamed(['여행 (1).jpg', '여행 (2).jpg', '여행 (3).jpg'])).toEqual(['여행 (1).jpg', '여행 (2).jpg', '여행 (3).jpg']);
  expect(renamed(['여행 (2).jpg', '여행 - 복사본.jpg'])).toEqual(['2026-11-02 여행.jpg', '2026-11-03 여행.jpg']);
  // 똑같은 파일은 하나만 남는다.
  expect(renamed([['메뉴판 (1).pdf', { size: 5 }], ['메뉴판.pdf', { size: 5 }], ['로고.png', { size: 6 }]].map(([name, made]) => [name, { ...(made as Made), modified: START }] as [string, Made]))).toEqual(['로고.png', '메뉴판.pdf']);
  expect(renamed([['메뉴판 (1).pdf', { size: 5 }], ['메뉴판.pdf', { size: 5 }]], { off: ['same', 'copy'] })).toEqual(['메뉴판 (1).pdf', '메뉴판.pdf']);
});

test('‘사본’이나 copy까지가 이름인 문서는 그대로 둔다', () => {
  const papers = ['계약서 사본 2.pdf', '신분증_사본.jpg', '통장 사본.pdf', 'passport copy.pdf'];
  expect(renamed(papers)).toEqual([...papers].sort());
  // 원본이 곁에 있으면 복사본이다.
  expect(renamed(['Report.docx', 'Report copy.docx', 'Report copy 2.docx'])).toEqual(['2026-11-02 Report.docx', '2026-11-03 Report 2.docx', '2026-11-03 Report.docx']);
});

test('`.tar.gz`는 한 묶음의 확장자다', () => {
  const list = ['홈페이지 백업 20261203.tar.gz', '홈페이지.tar.gz', '홈페이지 최종.tar.gz', '서버 자료 (1).TAR.XZ'];
  expect(renamed(list)).toEqual(['서버 자료.tar.xz', '홈페이지 v1.tar.gz', '홈페이지 v2.tar.gz', '홈페이지 백업 20261203.tar.gz']);
});

test('문서의 이름에 든 말을 앱의 이름으로 잘못 보고 지우지 않는다', () => {
  expect(renamed(['라인1_20261203.xlsx', '라인2_20261203.xlsx', 'P1_20261204.xlsx', 'C2_20261204.hwp'])).toEqual(['C2_20261204.hwp', 'P1_20261204.xlsx', '라인1_20261203.xlsx', '라인2_20261203.xlsx']);
});

test('지은 이름은 언제나 Windows에서 쓸 수 있다', () => {
  const names = (list: string[], asks: Wish['asks'] = []) => renamed(list, { asks });
  expect(names(['AUX (1).jpg', 'con - 복사본.hwp', '20261203 nul.hwp'])).toEqual(['AUX (1).jpg', 'con - 복사본.hwp', '20261203 nul.hwp'].sort());
  expect(names(['수리 접수증.hwp', '수리.hwp'], [{ kind: 'swap', from: '수리', to: 'A/S' }])).toEqual(['A S 접수증.hwp', 'A S.hwp']);
  expect(names(['장치.hwp'], [{ kind: 'swap', from: '장치', to: 'prn' }])).toEqual(['장치.hwp']);
  // 새로 만드는 폴더의 이름도 같다.
  expect(tidied(['CON_계획.hwp', 'CON_예산.xlsx', 'CON_제안서.pptx', '메모.txt'], way('section')).map((path) => path.split('/')[0])).toEqual(['CON_', 'CON_', 'CON_', '메모.txt']);
});

test('이름을 그대로 두기로 했으면 보이지 않는 글자도 고치지 않는다', () => {
  const list = ['영수증 모음.hwp'.normalize('NFD'), '%EC%98%81%EC%88%98%EC%A6%9D.pdf', '견적\u00a0서.xlsx', '회의록  정리.hwp'];
  expect([...plan(factsOf(tree(list)), withLook(wish({ split: 'keep' }), 'still')).changes.values()].map(({ name }) => name)).toEqual([]);
  // 옮기기만 한다.
  expect(tidied(['영수증 모음.hwp'.normalize('NFD'), '영수증/a.pdf'], withLook(wish(), 'still'))).toEqual([`영수증/${'영수증 모음.hwp'.normalize('NFD')}`, '영수증/a.pdf'].sort());
});

test('카메라와 앱이 지은 이름은 찍은 때로 바꾼다', () => {
  const taken = (time: string) => ({ detail: { taken: time } });
  expect(renamed([
    ['IMG_1234.HEIC', taken('2026-11-08T10:20:30')], ['IMG_1234.MOV', { detail: { filmed: 1 } }], ['IMG_1235.JPG', taken('2026-11-08T10:20:30')], 'IMG_1236.JPG',
    ['DSC_0001.NEF', taken('2026-11-09T08:00:00')], ['DSC_0001.JPG', taken('2026-11-09T08:00:00')],
    'Screenshot_20261110_111213_KakaoTalk.jpg', ['캡처.PNG', { modified: new Date(2026, 10, 11, 12, 13, 14).getTime() }], 'IMG-20261112-WA0001.jpg', 'IMG-20261112-WA0002.jpg',
    'FB_IMG_1762900000000.jpg', ['Scan0001.pdf', { modified: new Date(2026, 10, 13, 1, 2, 3).getTime() }],
  ])).toEqual([
    '2025-11-12 072640 페이스북.jpg', '2026-11-08 102030-2.jpg', '2026-11-08 102030.heic', '2026-11-08 102030.mov', '2026-11-09 080000.jpg', '2026-11-09 080000.nef',
    '2026-11-10 111213 화면 캡처 KakaoTalk.jpg', '2026-11-11 121314 화면 캡처.png', '2026-11-12 왓츠앱 2.jpg', '2026-11-12 왓츠앱.jpg', '2026-11-13 010203 스캔.pdf', 'IMG_1236.JPG',
  ].map((name) => (new Date().getTimezoneOffset() === -540 ? name : name.replace('2025-11-12 072640', stamp(1_762_900_000_000)))).sort());
  expect(renamed(['20261103_142233.jpg', '20261103_142234.jpg', '20261103_142235.jpg'])).toEqual(['20261103_142233.jpg', '20261103_142234.jpg', '20261103_142235.jpg']);
  expect(renamed(['KakaoTalk_20261107_142233512.jpg'], { off: ['camera'] })).toEqual(['KakaoTalk_20261107_142233512.jpg']);
});

test('뜻 없는 이름은 문서의 첫 줄로 짓는다', () => {
  const title = (text: string): Made => ({ detail: { title: text } });
  expect(renamed([
    ['문서1.docx', title('2026년 11월 3일 정기 회의록')], ['문서2.docx', title('ㅇㅇ')], ['새 텍스트 문서.txt', title('장보기: 우유/달걀')],
    ['제목 없음.hwp', title('카페 하루가 처음 문을 여는 날까지 우리가 함께 준비해야 하는 일들을 모두 적은 목록')], '통합 문서1.xlsx',
    ['download.png', { modified: new Date(2026, 10, 4, 5, 6, 7).getTime() }],
  ])).toEqual(['2026-11-03 정기 회의록.docx', '2026-11-04 050607 그림.png', '문서2.docx', '장보기 우유 달걀.txt', '카페 하루가 처음 문을 여는 날까지 우리가 함께 준비해야 하는 일들을.hwp', '통합 문서1.xlsx']);
});

const stamp = (time: number) => {
  const date = new Date(time);
  const two = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}${two(date.getMinutes())}${two(date.getSeconds())}`;
};

test('이름만으로 모르는 문서는 안에 적힌 것을 보고 이름과 폴더를 정한다', () => {
  const holds = (lead: string, modified = new Date(2026, 10, 5, 9).getTime()): Made => ({ modified, detail: { title: lead.split('\n')[0]!, lead } });
  expect(tidied([
    ['스캔0001.pdf', holds('공급자 하루 상사\n세 금 계 산 서\n작성일자 2026-11-02')], ['스캔0002.pdf', holds('거래명세서(공급받는자 보관용)\n하루 상사')],
    ['20261103_142233.pdf', holds('1 / 1\n【영수증】')], ['문서1.docx', holds('하루 상사\n견적서')], ['자료 최종.docx', holds('자료\n표준근로계약서')],
    ['asdf.pdf', holds('봄맞이 대청소 안내\n모두 함께해요')], ['스캔0003.pdf', holds('아무 뜻 없는 글\n다음 줄')],
  ], { style: { shape: 'dash', gap: ' ' } })).toEqual([
    '계약과 견적/자료 최종.docx', '계약과 견적/하루 상사 견적서.docx', '2026-11-05 090000 스캔.pdf', '봄맞이 대청소 안내.pdf',
    '영수증과 청구서/2026-11-02 세금계산서.pdf', '영수증과 청구서/2026-11-03 영수증.pdf', '영수증과 청구서/2026-11-05 거래명세서.pdf',
  ].sort());
  // 이름을 그대로 두라고 했어도 어느 폴더에 넣을지는 안을 보고 정한다.
  expect(tidied([['문서1.docx', holds('견적서')], ['문서2.docx', holds('계약서')], '사진.png', '노래.mp3', '그림.png'], { off: ['title'] }))
    .toEqual(['계약과 견적/문서1.docx', '계약과 견적/문서2.docx', '노래.mp3', '이미지/그림.png', '이미지/사진.png']);
});

test('자막과 만든 곳에서 지은 이름은 따로 바꾸지 않는다', () => {
  expect(renamed(['여행_영상.mp4', '여행_영상.srt', 'node_v20.1.0_x64.msi', 'My_Font_Regular.ttf', 'Artist_Song (1).mp3', 'data_backup.zip', '영%EC%88%98%EC%A6%9D.zip'], { style: { inner: ' ' } }))
    .toEqual(['Artist_Song.mp3', 'My_Font_Regular.ttf', 'data_backup.zip', 'node_v20.1.0_x64.msi', '여행 영상.mp4', '여행 영상.srt', '영수증.zip'].sort());
});

test('나눈 압축 파일의 조각은 이름을 바꾸지 않고 함께 옮긴다', () => {
  const parts = ['여행_사진.zip.001', '여행_사진.zip.002', '백업_최종.z01', '백업_최종.zip', '영상 (1).part1.rar', '영상 (1).part2.rar'];
  // 내용이 똑같은 조각이 있어도 버리지 않는다.
  const list = parts.map((name, n): [string, Made] => [name, { size: n < 2 ? 700 : 800 + n, modified: START + n * 40 * DAY }]);
  expect(tidied(list, { split: 'month', stamp: true })).toEqual(['2026-11/여행_사진.zip.001', '2026-11/여행_사진.zip.002', '2027-01/백업_최종.z01', '2027-01/백업_최종.zip', '2027-04/영상 (1).part1.rar', '2027-04/영상 (1).part2.rar'].sort());
});

test('있던 폴더를 먼저 쓴다', () => {
  // ‘이미지’가 있으면 ‘사진’을 새로 만들지 않고, 하나뿐인 것도 맞는 폴더가 있으면 넣는다.
  expect(tidied(['이미지/', '카페 하루/', 'Receipts/', '강아지.jpg', '고양이.jpg', '카페하루 메뉴.pdf', '쿠팡 영수증.pdf', '메모.txt']))
    .toEqual(['Receipts/쿠팡 영수증.pdf', '메모.txt', '이미지/강아지.jpg', '이미지/고양이.jpg', '카페 하루/카페 하루 메뉴.pdf']);
  // 번호를 붙여 왔으면 다음 번호로 짓는다.
  expect(tidied(['01_기획/a.hwp', '02_디자인/b.hwp', '강아지.jpg', '고양이.jpg', '바다.mp4', '하늘.mp4', '정리.hwp']))
    .toEqual(['01_기획/a.hwp', '02_디자인/b.hwp', '03_동영상/바다.mp4', '03_동영상/하늘.mp4', '04_사진/강아지.jpg', '04_사진/고양이.jpg', '정리.hwp']);
  // 달을 적은 폴더에도 번호를 붙여 왔을 수 있다.
  expect(tidied(['01_2026-09/a.pdf', '02_2026-10/b.pdf', '20261003 회의록.hwp', '2026.11.03 회의록.hwp']))
    .toEqual(['01_2026-09/a.pdf', '02_2026-10/2026-10-03 회의록.hwp', '02_2026-10/b.pdf', '03_2026-11/2026-11-03 회의록.hwp']);
  // 달마다 나눠 온 곳이면 이어서 나눈다.
  expect(tidied(['2026-09/a.pdf', '2026-10/b.pdf', '20261003 회의록.hwp', '2026.11.03 회의록.hwp']))
    .toEqual(['2026-09/a.pdf', '2026-10/2026-10-03 회의록.hwp', '2026-10/b.pdf', '2026-11/2026-11-03 회의록.hwp']);
  expect(tidied(['사진/2026-09/a.jpg', '사진/2026-10/b.jpg', 'IMG_20261003_142233.jpg', 'IMG_20261103_142233.jpg', '메모.txt']))
    .toEqual(['메모.txt', '사진/2026-09/a.jpg', '사진/2026-10/2026-10-03 142233.jpg', '사진/2026-10/b.jpg', '사진/2026-11/2026-11-03 142233.jpg']);
  // 프로그램이나 가리키는 폴더는 이름이 맞아도 쓰지 않는다.
  expect(tidied([['사진/', 'link'], ['문서/', 'project'], '강아지.jpg', '고양이.jpg', '메뉴.pdf', '일정.pdf']))
    .toEqual(['문서 2/메뉴.pdf', '문서 2/일정.pdf', '문서/', '사진 2/강아지.jpg', '사진 2/고양이.jpg', '사진/']);
});

test('거의 다 같은 종류면 폴더를 만들지 않는다', () => {
  const photos = Array.from({ length: 20 }, (_, n) => `바다 ${String.fromCharCode(0xac00 + n * 28)}.jpg`);
  expect(tidied([...photos, '메모.txt'])).toEqual([...photos, '메모.txt'].sort());
  // 여러 달에 걸친 사진이 많으면 달마다 나눈다.
  const many = Array.from({ length: 90 }, (_, n) => `IMG_2026${String(8 + Math.floor(n / 30)).padStart(2, '0')}${String((n % 30) + 1).padStart(2, '0')}_101010.jpg`);
  const after = tidied(many);
  expect([after.length, after[0], after[45], after[89]]).toEqual([90, '2026-08/2026-08-01 101010.jpg', '2026-09/2026-09-16 101010.jpg', '2026-10/2026-10-30 101010.jpg']);
});

test('다운로드와 바탕 화면에서는 거의 다 사진이어도 사진 폴더로 모은다', () => {
  const photos = Array.from({ length: 30 }, (_, n) => `IMG_202610${String((n % 28) + 1).padStart(2, '0')}_1010${n + 10}.jpg`);
  const folders = (list: string[], name: string) => [...new Set(tidied(list, {}, name).map((path) => path.slice(0, Math.max(0, path.lastIndexOf('/')))))];
  for (const name of ['다운로드', '카카오톡 받은 파일']) expect(folders([...photos, '메모.txt'], name), name).toEqual(['', '사진']);
  expect(folders([...photos, '메모.txt'], '제주 여행')).toEqual(['']);
  expect(folders(photos, '다운로드')).toEqual(['']);
  // 바로 가기는 옮기지 않지만, 옆에 있으니 남은 것이 모두 같은 말로 시작해도 폴더로 모은다.
  const desk = ['크롬.lnk', '한글.lnk', '엑셀.lnk', '카페 하루 견적서.xlsx', '카페 하루 계약서.pdf', '카페 하루 메뉴판.hwp'];
  expect(tidied(desk, {}, '바탕 화면')).toEqual(['엑셀.lnk', '카페 하루/카페 하루 견적서.xlsx', '카페 하루/카페 하루 계약서.pdf', '카페 하루/카페 하루 메뉴판.hwp', '크롬.lnk', '한글.lnk']);
  expect(folders([...desk.slice(0, 3), ...photos], '바탕 화면')).toEqual(['사진', '']);
});

test('파일 형식별과 날짜별은 모든 파일에 자리를 준다', () => {
  const list = ['강아지 20261003.jpg', '2026-11-03 회의록.hwp', '회의록 (2026.11.04).hwp', '노래.mp3', '모름.xyz'];
  expect(tidied(list, { split: 'kind' })).toEqual(['모름.xyz', '사진/2026-10-03 강아지.jpg', '음악/노래.mp3', '한글/2026-11-03 회의록.hwp', '한글/2026-11-04 회의록.hwp']);
  expect(tidied(list, { split: 'date' })).toEqual(['2026-10/2026-10-03 강아지.jpg', '2026-11/2026-11-03 회의록.hwp', '2026-11/2026-11-04 회의록.hwp', '2026-11/노래.mp3', '2026-11/모름.xyz']);
  expect(tidied(['20230103 가.hwp', '20240103 나.hwp', '20260103 다.hwp'], { split: 'date', style: { shape: 'korean' } }))
    .toEqual(['2023년/2023년 1월 3일 가.hwp', '2024년/2024년 1월 3일 나.hwp', '2026년/2026년 1월 3일 다.hwp']);
});

test('부탁한 대로 모으고, 바꾸고, 그대로 둔다', () => {
  const list = ['쿠팡 영수증.pdf', '회의 자료.hwp', '정기 회의.hwp', '2025-10-03 강아지.jpg', '2026-11-03 고양이.jpg', '예산.xlsx', '메모.txt'];
  const said = (...texts: string[]) => tidied(list, texts.reduce((wish, text) => grant(wish, hear(text)!, FIRST_WISH), FIRST_WISH));
  expect(said('영수증은 지출 폴더로', '회의를 미팅으로', '엑셀은 그대로 둬')).toEqual([
    '메모.txt', '미팅/미팅 자료.hwp', '미팅/정기 미팅.hwp', '사진/2025-10-03 강아지.jpg', '사진/2026-11-03 고양이.jpg', '예산.xlsx', '지출/쿠팡 영수증.pdf',
  ]);
  expect(said('사진은 연도별로 나눠 줘', '나머지는 그대로 둬')).toEqual(['메모.txt', '사진/2025/2025-10-03 강아지.jpg', '사진/2026/2026-11-03 고양이.jpg', '예산.xlsx', '정기 회의.hwp', '쿠팡 영수증.pdf', '회의 자료.hwp']);
  expect(said('연도별로 나눠 줘')).toContain('2025/2025-10-03 강아지.jpg');
  expect(said('월별로 나눠 줘')).toContain('2025-10/2025-10-03 강아지.jpg');
  expect(said('2025년 사진은 따로 모아 줘')).toContain('2025년 사진/2025-10-03 강아지.jpg');
  // 새로 만들 폴더의 이름을 바꾸거나, 합치거나, 만들지 않는다.
  expect(said('사진 폴더를 우리 집으로 바꿔 줘')).toContain('우리 집/2025-10-03 강아지.jpg');
  expect(said('사진 폴더를 회의 폴더에 합쳐 줘')).toContain('회의/2025-10-03 강아지.jpg');
  expect(said('사진 폴더는 만들지 마')).toContain('2025-10-03 강아지.jpg');
});

test('뜻 없는 폴더와 빈 폴더, 겹친 폴더를 정리한다', () => {
  expect(tidied([
    '새 폴더/쿠팡 영수증.pdf', '새 폴더/이마트 영수증.pdf', '새 폴더 (2)/a/', '새 폴더 (3)/desktop.ini', '빈 것/', 'ㅇㅇ/IMG_20261103_101010.jpg', 'ㅇㅇ/IMG_20261104_101010.jpg',
    '여행 사진 (1)/여행 사진/a.jpg', '여행 사진 (1)/여행 사진/새 폴더/b.jpg', '자료/제주/c.hwp', '새 폴더 (4)/메모/d.txt', '기타/e.pdf',
  ], { scope: 'names' })).toEqual([
    '2026-11 사진/2026-11-03 101010.jpg', '2026-11 사진/2026-11-04 101010.jpg', '기타/e.pdf', '메모/d.txt', '여행 사진/a.jpg', '여행 사진/새 폴더/b.jpg', '영수증/이마트 영수증.pdf', '영수증/쿠팡 영수증.pdf', '자료/제주/c.hwp',
  ]);
  expect(tidied(['새 폴더/가/나.txt', '빈 것/', '겹침/겹침/다.txt'], { off: ['empty', 'nested', 'vague'] })).toEqual(['겹침/겹침/다.txt', '빈 것/', '새 폴더/가/나.txt']);
  // 겹친 폴더로 새 파일이 들어가면 안쪽 폴더에 담긴 다음 하나로 준다.
  expect(tidied(['카페 하루/카페 하루/메뉴.pdf', '카페 하루 로고.png', '메모.txt'])).toEqual(['메모.txt', '카페 하루/메뉴.pdf', '카페 하루/카페 하루 로고.png']);
  // 안쪽 이름을 다른 폴더가 쓰고 있으면 하나로 줄이지 않는다. 그 폴더가 비어서 없어질 것이면 이름을 물려받는다.
  expect(tidied(['새 폴더/디자인/a.psd', '디자인/b.psd'])).toEqual(['디자인/b.psd', '새 폴더/디자인/a.psd']);
  expect(tidied(['새 폴더/디자인/a.psd', '디자인/'])).toEqual(['디자인/a.psd']);
  // 폴더의 깨진 이름도 바로잡는다.
  expect(tidied([`${'사진첩'.normalize('NFD')}/a.jpg`])).toEqual(['사진첩/a.jpg']);
});

test('그대로 두는 폴더가 안에 있으면 바깥 폴더의 이름도 자리도 바꾸지 않는다', () => {
  const steps = (kept: KeptFolder) => plan(factsOf(tree([
    ['새 폴더/게임/', kept], '새 폴더/IMG_20261103_101010.jpg', '새 폴더/IMG_20261104_101010.jpg', ['2026.09/안/게임/', kept], '2026-10/b.jpg', '2026-11/c.jpg',
    ['자료/자료/게임/', kept], [`${'사진첩'.normalize('NFD')}/게임/`, kept],
  ])), wish()).steps;
  for (const kept of ['program', 'project', 'place', 'link', 'unread', 'hidden'] as const) expect(steps(kept), kept).toMatchObject({ renames: [], lifted: [] });
  // 웹 페이지는 딸린 것을 가까운 자리로 찾으므로 폴더째 옮겨도 열린다.
  expect(steps('web').renames.map(({ to }) => to).sort()).toEqual(['2026-09', '2026-11 사진', '사진첩']);
  expect(steps('web').lifted).toEqual([{ from: '자료/자료', to: '자료' }]);
});

test('이름이 같은 뜻인 폴더는 하나로 합친다', () => {
  expect(tidied([
    ['사진/a.jpg', { size: 1 }], ['사진/b.jpg', { size: 2 }], ['사진/2025/x.jpg', { size: 3 }], ['사진 (2)/b.jpg', { size: 4 }], ['사진 (2)/똑같은 것.jpg', { size: 1 }], ['사진 (2)/2025/y.jpg', { size: 5 }],
    ['사진 (2)/desktop.ini', { size: 6, hidden: true }], '카페 하루/메뉴.pdf', '카페하루/로고.png', '카페 하루 - 복사본/간판.png',
  ])).toEqual(['사진/2025/x.jpg', '사진/2025/y.jpg', '사진/a.jpg', '사진/b 2.jpg', '사진/b.jpg', '카페 하루/간판.png', '카페 하루/로고.png', '카페 하루/메뉴.pdf']);
  // 앞의 것에 없는 폴더나 그대로 둘 파일이 들어 있으면 합치지 않는다. 뜻 없는 이름과, 번호로만 나눈 것도 합치지 않는다.
  const apart = [
    '사진/a.jpg', '사진 (2)/원본/b.jpg', '문서/a.hwp', '문서 (2)/실행.bat', '새 폴더/a.xyz', '새 폴더 (2)/b.xyz', '여행 (1)/a.jpg', '여행 (2)/b.jpg', '1.2/a.txt', '12/b.txt',
  ];
  expect(tidied(apart, { off: ['vague'] })).toEqual([...apart].sort());
  const pair = ['사진/a.jpg', '사진 (2)/b.jpg'];
  expect(tidied(pair, { off: ['merge'] })).toEqual([...pair].sort());
  expect(tidied(pair, { hand: { ...NO_HAND, out: ['사진 (2)'] } })).toEqual([...pair].sort());
  expect(tidied(pair, { hand: { ...NO_HAND, folders: { '사진 (2)': { name: '여름 사진' } } } }, undefined, false)).toEqual(['사진/a.jpg', '여름 사진/b.jpg']);
  // 안쪽의 폴더가 비고 나서야 합칠 수 있는 것도 한 번에 한다.
  expect(tidied(['영수증/a 영수증.pdf', '영수증 (2)/사진들/b.jpg', '영수증 (2)/c 영수증.pdf', '사진/d.jpg'], { scope: 'all' })).toEqual(['사진/b.jpg', '사진/d.jpg', '영수증/a 영수증.pdf', '영수증/c 영수증.pdf']);
  const before = tree(['사진/a.jpg', '사진 (2)/b.jpg']);
  const [facts, made] = [factsOf(before), plan(factsOf(before), wish())];
  expect(made.counts).toEqual({ merge: 1 });
  expect(rowsOf(facts, made, []).flatMap(({ title, rows }) => rows.map(({ path, name, note }) => [title, path, name, note]))).toEqual([
    ['사진', '사진 (2)/b.jpg', 'b.jpg', ''], ['바뀌는 폴더', '사진 (2)', null, '‘사진’에 합침'],
  ]);
});

test('달을 적은 폴더의 이름을 한 가지 모양으로 맞춘다', () => {
  expect(tidied(['2026.09/a.jpg', '2026-10/b.jpg', '2026-11/c.jpg', '2026년 8월/d.jpg'])).toEqual(['2026-08/d.jpg', '2026-09/a.jpg', '2026-10/b.jpg', '2026-11/c.jpg']);
  expect(tidied(['2026.09/a.jpg', '2026-10/b.jpg'], { off: ['date'] })).toEqual(['2026-10/b.jpg', '2026.09/a.jpg']);
  expect(tidied(['2026-09/a.jpg', '2026-10/b.jpg'], { style: { shape: 'korean' } })).toEqual(['2026년 10월/b.jpg', '2026년 9월/a.jpg']);
});

test('사진은 많이 찍은 날끼리 모으고, 나머지는 달마다 나눈다', () => {
  const shots = (day: string, count: number): [string, Made][] => Array.from({ length: count }, (_, i) => [`IMG_${day.replaceAll('-', '')}_1000${String(i).padStart(2, '0')}.jpg`, {}]);
  const folders = (list: string[]) => [...new Set(list.map((path) => path.slice(0, path.indexOf('/'))))].map((dir) => `${dir} ${list.filter((path) => path.startsWith(`${dir}/`)).length}`);
  const taken = [...shots('2026-08-11', 2), ...shots('2026-08-12', 20), ...shots('2026-08-14', 9), ...shots('2026-08-20', 3), ...shots('2026-09-05', 12), ...shots('2026-09-07', 1), ...shots('2026-09-09', 1)];
  const dated = [...taken, '여행 일정.hwp', '여행 경비.xlsx'] as Parameters<typeof tree>[0];
  for (const scope of ['here', 'all'] as const) expect(folders(tidied(dated, { split: 'event', scope }))).toEqual(['2026-08-11~14 31', '2026-08 3', '2026-09-05 12', '2026-09 2', '여행 2']);
  expect(folders(tidied(dated, { split: 'event', scope: 'all', style: { shape: 'dot' } }))).toContain('2026.08.11~14 31');
  // 있던 폴더의 날에 드는 사진은 거기에 넣는다.
  expect(tidied(['2026-08-10~15 제주/a.jpg', ...shots('2026-08-12', 1)], { split: 'event' })).toEqual(['2026-08-10~15 제주/2026-08-12 100000.jpg', '2026-08-10~15 제주/a.jpg']);
  expect(tidied(taken, { asks: hear('사진은 따로 모아 줘')!.asks, split: 'event' }).every((path) => path.startsWith('사진/'))).toBe(true);
});

test('말을 바꿔 달라는 부탁은 바꾼 말에 또 하지 않고, 영어 낱말의 속은 건드리지 않는다', () => {
  const said = (list: string[], text: string) => tidied(list, { split: 'keep', asks: hear(text)!.asks });
  expect(said(['카페 하루 견적.xlsx', '빵집 견적서.xlsx'], '견적을 견적서로 바꿔 줘')).toEqual(['빵집 견적서.xlsx', '카페 하루 견적서.xlsx']);
  expect(said(['보고서.hwp', '주간_보고서_정리.hwp'], '보고서를 주간 보고서로 바꿔 줘')).toEqual(['주간_보고서.hwp', '주간_보고서_정리.hwp']);
  expect(said(['AI 계획.hwp', 'AI사업 안내.hwp', 'daily report.xlsx', 'OpenAI 요금.pdf'], 'AI를 인공지능으로 바꿔 줘')).toEqual(['OpenAI 요금.pdf', 'daily report.xlsx', '인공지능 계획.hwp', '인공지능사업 안내.hwp']);
});

test('이전 버전을 따로 모으면 가장 새것만 남는다', () => {
  const asks = hear('이전 버전은 따로 모아 줘')!.asks;
  const list: Parameters<typeof tree>[0] = ['보고서.hwp', '보고서 수정.hwp', '보고서 최종.hwp', '보고서 최종.pdf', '카페 하루 메뉴판 v1.pdf', '카페 하루 메뉴판 v2.pdf', '카페 하루 로고.png', '카페 하루 견적서.xlsx', '노래.mp3'];
  for (const scope of ['here', 'all'] as const) {
    expect(tidied(list, { asks, scope })).toEqual([
      '노래.mp3', '보고서 최종.hwp', '보고서 최종.pdf', '이전 버전/보고서 v1.hwp', '이전 버전/보고서 v2.hwp', '카페 하루/이전 버전/카페 하루 메뉴판 v1.pdf', '카페 하루/카페 하루 견적서.xlsx', '카페 하루/카페 하루 로고.png', '카페 하루/카페 하루 메뉴판 v2.pdf',
    ]);
  }
  // 나누지 않아도 되고, 있던 폴더가 있으면 거기에 넣는다. 새 판과 똑같은 것은 하나만 남긴다.
  expect(tidied([['계획 v1.hwp', { size: 1 }], ['계획 v2.hwp', { size: 2 }], ['계획 v3.hwp', { size: 3 }], ['계획 v0.hwp', { size: 3 }], '이전 버전/x.hwp'], { asks, split: 'keep' }))
    .toEqual(['계획 v3.hwp', '이전 버전/x.hwp', '이전 버전/계획 v1.hwp', '이전 버전/계획 v2.hwp']);
});

test('오래된 것과 큰 것을 골라 모은다', () => {
  const now = Date.now();
  const list: Parameters<typeof tree>[0] = [['옛 계획.hwp', { modified: now - 400 * DAY }], ['새 계획.hwp', { modified: now - 10 * DAY }], ['옛 사진.jpg', { modified: now - 500 * DAY }], ['큰 영상.mp4', { size: 3 * 2 ** 30, modified: now }]];
  const asked = (text: string) => tidied(list, { split: 'keep', asks: hear(text)!.asks });
  expect(asked('1년 넘은 것은 보관 폴더로')).toEqual(['보관/옛 계획.hwp', '보관/옛 사진.jpg', '새 계획.hwp', '큰 영상.mp4']);
  expect(asked('1년 넘은 사진은 보관 폴더로')).toEqual(['보관/옛 사진.jpg', '새 계획.hwp', '옛 계획.hwp', '큰 영상.mp4']);
  expect(asked('1GB 넘는 파일은 따로 모아 줘')).toEqual(['새 계획.hwp', '옛 계획.hwp', '옛 사진.jpg', '큰 파일/큰 영상.mp4']);
});

test('고른 것만 정리하면 나머지는 그대로다', () => {
  const list: Parameters<typeof tree>[0] = ['a 영수증 (1).pdf', 'b 영수증.pdf', 'c 영수증 (1).pdf', '새 폴더/d (1).pdf', '새 폴더/e (1).pdf', '빈 폴더/', '사진/a.jpg', '사진 (2)/b.jpg'];
  expect(tidied(list, { only: ['a 영수증 (1).pdf', 'b 영수증.pdf'] })).toEqual(['c 영수증 (1).pdf', '빈 폴더/', '사진 (2)/b.jpg', '사진/a.jpg', '새 폴더/d (1).pdf', '새 폴더/e (1).pdf', '영수증/a 영수증.pdf', '영수증/b 영수증.pdf']);
  expect(tidied(list, { only: ['새 폴더'], scope: 'names', off: ['vague'] })).toEqual(['a 영수증 (1).pdf', 'b 영수증.pdf', 'c 영수증 (1).pdf', '빈 폴더/', '사진 (2)/b.jpg', '사진/a.jpg', '새 폴더/d.pdf', '새 폴더/e.pdf']);
  const before = tree(list);
  const [facts, only] = [factsOf(before), ['a 영수증 (1).pdf', 'b 영수증.pdf']];
  expect(rowsOf(facts, plan(facts, wish({ only })), []).flatMap(({ rows }) => rows.map(({ path }) => path))).toEqual(only);
});

const way = (split: Split, more: Partial<Wish> = {}) => withWay(wish(more), split);
/** 이름마다 날짜를 맨 앞에 붙이고, 문서의 종류는 끝에 적는다. */
const DATED: Partial<Wish> = { style: { shape: 'dash', place: 'front', gap: ' ' }, stamp: true, forms: ['kind'] };

test('이름은 날짜, 무엇에 관한 것, 문서의 종류, 판의 차례로 짓는다', () => {
  expect(tidied([
    '견적서_카페하루_최종.xlsx', '카페 하루 견적서.xlsx', '계약서(카페 하루).pdf', '견적서 요청 메일.eml', '20261103 회의록 - 카페 하루.hwp', '회의록 봄 행사 2026.11.05.hwp', '봄 행사 제안서.pptx', '봄 행사 예산.xlsx',
  ], way('topic', DATED))).toEqual([
    '봄 행사/2026-11-05 봄 행사 회의록.hwp', '봄 행사/2026-11-06 봄 행사 제안서.pptx', '봄 행사/2026-11-07 봄 행사 예산.xlsx',
    '카페 하루/2026-11-02 카페 하루 견적서 v1.xlsx', '카페 하루/2026-11-03 카페 하루 견적서 v2.xlsx', '카페 하루/2026-11-03 카페 하루 계약서.pdf', '카페 하루/2026-11-03 카페 하루 회의록.hwp',
    '2026-11-04 견적서 요청 메일.eml',
  ].sort());
});

test('프로젝트별로 나누면 이름도 프로젝트 이름으로 시작하게 한다', () => {
  const list = [
    'AI_서비스 기획안.pptx', 'AI 챗봇 견적서 최종.xlsx', '[AI] 로드맵.xlsx', '서비스 소개 AI.pptx', '교육_강사 명단.xlsx', '교육 일정표.hwp', '교육-만족도 조사.docx', '교육 AI 활용안.hwp', '사무실 임대 계약서.pdf', '메모.txt',
  ];
  const after = [
    'AI/AI_로드맵.xlsx', 'AI/AI_서비스 기획안.pptx', 'AI/AI_서비스 소개.pptx', 'AI/AI_챗봇 견적서 최종.xlsx', '교육/교육_AI 활용안.hwp', '교육/교육_강사 명단.xlsx', '교육/교육_일정표.hwp', '교육/교육_만족도 조사.docx',
    '메모.txt', '사무실 임대 계약서.pdf',
  ].sort();
  expect(tidied(list, way('section'))).toEqual(after);
  // 이미 있는 폴더를 먼저 쓴다. 하나뿐이어도 그 프로젝트의 폴더로 간다.
  expect(tidied(['01_AI사업/킥오프 회의록.hwp', '02_교육사업/강의안.pptx', 'AI_제안서.pptx', '강사 계약 교육사업.hwp', '컨설팅 AI 1차.pdf'], way('section', { scope: 'names' }))).toEqual([
    '01_AI사업/AI_제안서.pptx', '01_AI사업/AI_컨설팅 1차.pdf', '01_AI사업/AI_킥오프 회의록.hwp', '02_교육사업/교육_강의안.pptx', '02_교육사업/교육사업_강사 계약.hwp',
  ]);
  // 말해 준 프로젝트는 하나뿐이어도 폴더를 만든다.
  expect(tidied(['컨설팅 제안서.pptx', 'AI 제안서.pptx', '로고.ai', '메모.txt'], grant(wish(), hear('프로젝트는 AI, 컨설팅')!, FIRST_WISH))).toEqual(['AI/AI_제안서.pptx', '로고.ai', '메모.txt', '컨설팅/컨설팅_제안서.pptx']);
});

test('프로젝트 이름은 끊어 읽는 자리가 분명하면 둘만 모여도 폴더를 만든다', () => {
  const list = ['봄 이벤트 기획안.hwp', '봄 이벤트 예산.xlsx', '컨설팅_제안서.pptx', '컨설팅_계약서.pdf', 'Moon_계획.hwp', 'Moon-River_명세.xlsx', '메모.txt'];
  expect(tidied(list, way('section'))).toEqual([
    'Moon-River_명세.xlsx', 'Moon_계획.hwp', '메모.txt', '봄 이벤트/봄 이벤트_기획안.hwp', '봄 이벤트/봄 이벤트_예산.xlsx', '컨설팅/컨설팅_계약서.pdf', '컨설팅/컨설팅_제안서.pptx',
  ]);
  // 고르지 않았으면 셋은 모여야 한다.
  expect(tidied(list).filter((path) => /^(?:봄 이벤트|컨설팅)\//.test(path))).toEqual([]);
});

test('두 낱말로 된 폴더에는 그 이름이 다 적힌 것만 넣는다', () => {
  expect(tidied(['봄 이벤트/포스터.psd', '봄 이벤트 예산.xlsx', '가을 이벤트 예산.xlsx', '이벤트 안내.hwp'])).toEqual(['가을 이벤트 예산.xlsx', '봄 이벤트/봄 이벤트 예산.xlsx', '봄 이벤트/포스터.psd', '이벤트 안내.hwp']);
});

test('이미 한 가지로 모아 둔 곳은 폴더를 또 만들지 않는다', () => {
  // 여행 한 번의 사진과, 문서를 모아 둔 곳
  const trip = Array.from({ length: 30 }, (_, n): [string, Made] => [`IMG_${2000 + n}.JPG`, { size: 5000 + n, detail: { taken: `2026-08-${12 + (n % 5)}T10:${10 + n}:00` } }]);
  expect(tidied(trip, {}, '제주 여행').filter((path) => path.includes('/'))).toEqual([]);
  expect(tidied(['업무 분장.hwp', '사무실 배치.xlsx', '비품 목록.xlsx', '자리 배정.hwp', '행사 사진.jpg'], {}, '업무').filter((path) => path.includes('/'))).toEqual([]);
});

test('종류별로 나누면 어떤 문서든 한 번에 자리를 찾는다', () => {
  for (const [word] of USE_BY_WORD) tidied([`카페 ${word}.hwp`, `서점 ${word}.pdf`, `${word} 20261103.xlsx`, '메모.txt', `${word}(1).hwp`], { split: 'use' });
});

test('프로젝트 폴더에 많이 모이면 달마다 나누고, 쓰던 방법이 있으면 그대로 따른다', () => {
  const at = (name: string, month: number, day: number): [string, Made] => [name, { size: month * 100 + day, modified: new Date(2026, month - 1, day, 9).getTime() }];
  const many = Array.from({ length: 12 }, (_, n) => at(`AI_${'가나다라마바사아자차카타'[n]}안.hwp`, 1 + (n % 3), 1 + n));
  const others = [at('교육_명단.xlsx', 1, 20), at('교육_일정.hwp', 2, 21), at('교육_교재.pdf', 3, 22)];
  const dirs = (paths: string[]) => [...new Set(paths.map((path) => path.slice(0, Math.max(0, path.lastIndexOf('/')))))].sort();
  expect(dirs(tidied([...many, ...others], way('section')))).toEqual(['AI/2026-01', 'AI/2026-02', 'AI/2026-03', '교육']);
  // 프로젝트 하나의 폴더를 정리하면 바로 달마다 나눈다.
  const inside = tidied([...many, at('회의록.hwp', 2, 25)], way('section'), 'AI사업');
  expect(dirs(inside)).toEqual(['2026-01', '2026-02', '2026-03']);
  expect(inside).toContain('2026-02/AI_회의록.hwp');
  // 하루마다 폴더를 만들어 왔으면 새것도 그렇게 한다.
  expect(tidied([at('AI사업/20260105/AI_가안.hwp', 1, 5), at('AI사업/20260112/AI_나안.hwp', 1, 12), ['AI_다안 2026-01-12.hwp', { size: 7 }], at('AI_라안.hwp', 1, 19)], way('section'))).toEqual([
    'AI사업/20260105/AI_가안.hwp', 'AI사업/20260112/AI_나안.hwp', 'AI사업/20260112/AI_다안_2026-01-12.hwp', 'AI사업/20260119/AI_라안.hwp',
  ]);
});

test('찍은 날끼리 나누면 폴더의 이름과 번호로 짓고, 나중에 넣은 사진은 그다음 번호를 받는다', () => {
  const shot = (n: number, day = 12): [string, Made] => [`IMG_${1000 + n}.JPG`, { size: 5000 + n, detail: { taken: `2026-08-${day}T1${n % 10}:00:00` } }];
  const list = [...Array.from({ length: 8 }, (_, n) => shot(n)), ['수아 생일 케이크.jpg', { size: 77, modified: new Date(2026, 7, 12, 9).getTime() }] as [string, Made]];
  const after = tidied(list, way('event'), '제주 여행 2026');
  expect(after.slice(0, 2)).toEqual(['2026-08-12/2026-08-12 제주 여행 001.jpg', '2026-08-12/2026-08-12 제주 여행 002.jpg']);
  expect(after).toContain('2026-08-12/수아 생일 케이크.jpg');
  const more = tidied([...after.map((path, n): [string, Made] => [path, { size: 100 + n }]), shot(30)], way('event'), '제주 여행 2026');
  expect(more).toContain('2026-08-12/2026-08-12 제주 여행 009.jpg');
  // 폴더의 이름이 날짜나 ‘사진’뿐이면 찍은 때로 짓는다.
  expect(tidied(list, way('event'), '카메라')).toContain('2026-08-12/2026-08-12 100000.jpg');
  // 있던 폴더가 무엇에 관한 것이면 그 이름을 쓴다.
  expect(tidied(['가족 모임/IMG_2001.JPG', '가족 모임/IMG_2002.JPG'], way('event', { scope: 'names' })).map((path) => path.slice(6))).toEqual(['2026-11-02 가족 모임 001.jpg', '2026-11-03 가족 모임 002.jpg']);
});

test('차례는 두 자리로 맞춘다', () => {
  expect(tidied(['선형대수 3주차 과제.hwp', '과제 선형대수 12주차.hwp', '선형대수 10주차 강의.pdf', '알고리즘 week 4 lecture.pdf', '알고리즘 필기.txt', '알고리즘 실습.zip'], way('topic', { forms: ['kind', 'pad'] }))).toEqual([
    '선형대수/선형대수 03주차 과제.hwp', '선형대수/선형대수 10주차 강의.pdf', '선형대수/선형대수 12주차 과제.hwp', '알고리즘/알고리즘 week 04 lecture.pdf', '알고리즘/알고리즘 실습.zip', '알고리즘/알고리즘 필기.txt',
  ]);
});

test('한 가지 것이 대부분이어도 따로 모으고, 그 안에서 문서의 종류로 또 나눈다', () => {
  const names = [
    '견적서_카페하루 20261103.xlsx', '카페 하루 계약서.pdf', '카페 하루 견적서 최종.xlsx', '카페 하루 메뉴판.hwp', '카페 하루 로고.png', '카페 하루 간판 시안.png', '카페 하루 매장 사진.jpg', '회의록 카페 하루 11월 20일.hwp',
    '카페 하루 회의록 2026.12.01.hwp', '카페하루 회의록 1202.hwp', '봄 이벤트 기획안.pptx', '봄 이벤트 예산.xlsx', '봄 이벤트 보고서.docx', '세금계산서 2026-11.pdf',
  ];
  const { steps } = plan(factsOf(tree(names)), way('topic', DATED));
  expect(steps.folders.toSorted()).toEqual(['봄 이벤트', '카페 하루', '카페 하루/계약과 견적', '카페 하루/이미지', '카페 하루/회의록']);
});

test('한 폴더에 많이 모이면 그 안에서 또 나눈다', () => {
  const all = (name: string, count: number, ext: string) => Array.from({ length: count }, (_, n) => `${name} ${'가나다라마바사아자차카타'[n]}동${ext}`);
  const list = [...all('카페 하루 견적서', 5, '.xlsx'), ...all('카페 하루 회의록', 4, '.hwp'), '카페 하루 메뉴판.pdf', ...all('봄 행사 포스터', 6, '.png'), '메모.txt'];
  const after = tidied(list, way('topic', { ...DATED, scope: 'all' }));
  const foldersIn = (paths: string[]) => [...new Set(paths.map((path) => path.slice(0, Math.max(0, path.lastIndexOf('/')))))].sort();
  expect(foldersIn(after)).toEqual(['', '봄 행사 포스터', '카페 하루', '카페 하루/견적서', '카페 하루/회의록']);
  // 안에 맞는 폴더가 있으면 하나뿐이어도 거기에 넣는다.
  const more = tidied([...after.map((path, n): [string, Made] => [path, { size: 100 + n }]), '카페 하루 견적서 새로.xlsx', '카페 하루 일정.txt'], way('topic', DATED));
  expect(more.filter((path) => /새로|일정/.test(path)).map((path) => path.slice(0, path.lastIndexOf('/'))).sort()).toEqual(['카페 하루', '카페 하루/견적서']);
  expect(foldersIn(tidied(list, way('topic', { ...DATED, deep: false })))).toEqual(['', '봄 행사 포스터', '카페 하루']);
  // 여러 해의 영수증은 해마다, 그 안에서 달마다 나눈다. 한 달 것뿐인 해는 더 나누지 않는다.
  const bills = [[2024, 5], [2025, 1], [2025, 2], [2025, 3], [2025, 4], [2025, 8], [2026, 1], [2026, 2]].map(([year, month], n): [string, Made] => [`상점${n} 영수증.pdf`, { modified: new Date(year!, month! - 1, 9).getTime(), size: 10 + n }]);
  expect(foldersIn(tidied(bills, way('month', { ...DATED, scope: 'all' })))).toEqual(['2024', ...[1, 2, 3, 4, 8].map((n) => `2025/2025-0${n}`), '2026/2026-01', '2026/2026-02']);
  expect(foldersIn(tidied(bills.slice(6), way('month', DATED)))).toEqual(['2026-01', '2026-02']);
  // 해마다 나누면 그 안에서 무엇에 관한 것인지로 나눈다.
  const past = [...all('카페 하루 견적서', 5, '.xlsx'), ...all('봄 행사 포스터', 6, '.png')].map((name, n): [string, Made] => [name, { modified: new Date(2025, n % 5, 3).getTime(), size: 10 + n }]);
  expect(foldersIn(tidied(past, way('year', { ...DATED, asks: hear('이전 버전은 따로 모아 줘')!.asks, scope: 'all' })))).toEqual(['2025/봄 행사 포스터', '2025/카페 하루']);
});

test('정리법을 바꾸면 거기에 맞는 이름의 짜임까지 함께 바뀌고, 따로 고른 것은 남는다', () => {
  const [asks, style] = [hear('엑셀은 그대로 둬')!.asks, { shape: 'plain' } as const];
  const led = way('section', { asks, style, forms: ['pad'], off: ['copy'] });
  expect(led).toEqual(wish({ asks, style, off: ['copy'], split: 'section', forms: ['pad', 'lead'] }));
  expect(withWay(led, 'use')).toEqual(wish({ asks, style, off: ['copy'], split: 'use', forms: ['pad'] }));
  expect(grant(wish(), hear('프로젝트별 정리법으로')!, FIRST_WISH)).toEqual(way('section'));
});

test('정리법은 누구나 쓸 만한 몇 가지만 보여 준다', () => {
  const shown = (list: string[], now: Split = 'auto') => waysFor(plan(factsOf(tree(list)), wish()).items, now).map((split) => WAYS[split].label);
  const always = ['알아서', '이 폴더 관례', '문서 종류별', '프로젝트별', '월별', '연도별', '파일 형식별'];
  expect(shown(['메모.txt'])).toEqual([...always, '이름만 맞추기']);
  // 말로 부탁한 것은 고른 동안에만 보이고, ‘찍은 날끼리’는 사진이 많을 때만 보인다.
  expect(shown(['메모.txt'], 'topic')).toContain('주제별');
  expect(shown(Array.from({ length: 20 }, (_, n) => `IMG_${1000 + n}.JPG`))).toEqual([...always, '찍은 날끼리', '이름만 맞추기']);
});

test('처음에는 흩어진 파일만 다루고, 고르면 하위 폴더까지 다룬다', () => {
  const list = ['모음/20261103_회의록.hwp', '모음/IMG_20261104_101010.jpg', '새 폴더/강아지.jpg', '새 폴더/쿠팡 영수증.pdf', '카페 하루/메뉴/a_b.pdf', '사진/바다.jpg', '사진/일정표.hwp', '이마트 영수증.pdf', '고양이.jpg'];
  expect(tidied(list)).toEqual(['모음/20261103_회의록.hwp', '모음/IMG_20261104_101010.jpg', '사진/고양이.jpg', '사진/바다.jpg', '사진/일정표.hwp', '새 폴더/강아지.jpg', '새 폴더/쿠팡 영수증.pdf', '이마트 영수증.pdf', '카페 하루/메뉴/a_b.pdf']);
  expect(tidied(list, { scope: 'names' })).toEqual([
    '모음/20261103_회의록.hwp', '모음/20261104_101010.jpg', '사진/고양이.jpg', '사진/바다.jpg', '사진/일정표.hwp', '새 폴더/강아지.jpg', '새 폴더/쿠팡 영수증.pdf', '이마트 영수증.pdf', '카페 하루/메뉴/a_b.pdf',
  ]);
  // 뜻 있는 폴더에 든 것은 그 자리에 두고, 뜻 없는 폴더에 든 것과 종류가 다른 것만 꺼낸다.
  expect(tidied(list, { scope: 'all' })).toEqual([
    '모음/20261103_회의록.hwp', '모음/20261104_101010.jpg', '사진/강아지.jpg', '사진/고양이.jpg', '사진/바다.jpg', '사진/일정표.hwp', '영수증/이마트 영수증.pdf', '영수증/쿠팡 영수증.pdf', '카페 하루/메뉴/a_b.pdf',
  ]);
  expect(tidied(['가/a.jpg', '나/b.hwp', '나/다/c.jpg'], { scope: 'all', split: 'kind' })).toEqual(['사진/a.jpg', '사진/c.jpg', '한글/b.hwp']);
  // 뜻이 같은 폴더는 많이 든 쪽으로 합친다.
  expect(tidied(['사진/a.jpg', '이미지/b.jpg', '이미지/c.jpg', '이미지/여행/d.jpg', '메모/e.txt'], { scope: 'all' }))
    .toEqual(['메모/e.txt', '이미지/a.jpg', '이미지/b.jpg', '이미지/c.jpg', '이미지/여행/d.jpg']);
});

test('손으로 고친 것은 규칙보다 먼저다', () => {
  const list = ['강아지.jpg', '고양이.jpg', '가을 메뉴.hwp', '겨울 메모.hwp', '바로 가기.lnk'];
  const hand = (more: Partial<Hand>): Hand => ({ ...NO_HAND, ...more });
  const box = { key: '+hand:보관', name: '보관', parent: '' };
  expect(tidied(list, { hand: hand({ names: { '강아지.jpg': '우리 집 콩이.jpg' }, places: { '가을 메뉴.hwp': box, '바로 가기.lnk': box }, out: ['고양이.jpg'] }) }, undefined, false))
    .toEqual(['겨울 메모.hwp', '고양이.jpg', '보관/가을 메뉴.hwp', '보관/바로 가기.lnk', '우리 집 콩이.jpg']);
  // 새 폴더의 이름을 바꾸거나, 다른 폴더에 합치거나, 만들지 않는다.
  expect(tidied(list, { hand: hand({ folders: { '+image': { name: '우리 집' } } }) }, undefined, false)).toEqual(['문서/가을 메뉴.hwp', '문서/겨울 메모.hwp', '바로 가기.lnk', '우리 집/강아지.jpg', '우리 집/고양이.jpg']);
  expect(tidied(list, { hand: hand({ folders: { '+image': { into: '+document' } } }) }, undefined, false)).toEqual(['문서/가을 메뉴.hwp', '문서/강아지.jpg', '문서/겨울 메모.hwp', '문서/고양이.jpg', '바로 가기.lnk']);
  expect(tidied(list, { hand: hand({ folders: { '+image': { into: '' }, '+document': { into: '+image' } } }) }, undefined, false).length).toBe(5);
  // 규칙이 바뀌어 없어진 폴더로 옮겨 두었어도 그 폴더는 남는다.
  expect(tidied(list, { split: 'date', hand: hand({ places: { '강아지.jpg': { key: '+image', name: '사진', parent: '' } } }) }, undefined, false)).toContain('사진/강아지.jpg');
  // 그대로 두라고 부탁한 것도 직접 고친 것은 고친 대로 한다.
  expect(tidied(list, { asks: hear('사진은 그대로 둬')!.asks, hand: hand({ names: { '강아지.jpg': '콩이.jpg' } }) }, undefined, false).filter((path) => path.endsWith('.jpg'))).toEqual(['고양이.jpg', '콩이.jpg']);
  // 이름만 고쳤으면 추천한 폴더로 그대로 간다.
  const pets = [...list, '토끼.jpg'];
  expect(tidied(pets, {}, undefined, false).filter((path) => path.startsWith('사진/'))).toEqual(['사진/강아지.jpg', '사진/고양이.jpg', '사진/토끼.jpg']);
  expect(tidied(pets, { hand: hand({ names: { '강아지.jpg': '콩이.jpg' } }) }, undefined, false).filter((path) => path.startsWith('사진/'))).toEqual(['사진/고양이.jpg', '사진/콩이.jpg', '사진/토끼.jpg']);
  // 이미 있는 이름으로 고치면 그 폴더에 들어간다. 파일끼리 겹치면 번호가 붙는다.
  expect(tidied(['사진첩/고양이.jpg', ...list], { off: ['same'], hand: hand({ folders: { '+image': { name: '사진첩' } } }) }, undefined, false)).toContain('사진첩/고양이 2.jpg');
});

test('빼 둔 폴더는 안에 든 것까지 그대로다', () => {
  const list = ['새 폴더/IMG_20261103_101010.jpg', '새 폴더/안/IMG_20261104_101010.jpg', '새 폴더/빈 것/', '새 폴더 (2)/IMG_20261105_101010.jpg', '사진/바다.jpg'];
  const out = (more: Partial<Hand>) => tidied(list, { scope: 'all', hand: { ...NO_HAND, out: ['새 폴더'], ...more } }, undefined, false);
  expect(out({})).toEqual(['사진/2026-11-05 101010.jpg', '사진/바다.jpg', '새 폴더/IMG_20261103_101010.jpg', '새 폴더/빈 것/', '새 폴더/안/IMG_20261104_101010.jpg']);
  // 그 안의 것이라도 직접 고친 것은 고친 대로 한다.
  expect(out({ names: { '새 폴더/IMG_20261103_101010.jpg': '콩이.jpg' } })).toContain('새 폴더/콩이.jpg');
  // 겹친 폴더의 안쪽을 빼 두어도 꺼내지 않는다.
  for (const one of ['겹침', '겹침/겹침']) expect(tidied(['겹침/겹침/다.txt'], { hand: { ...NO_HAND, out: [one] } }), one).toEqual(['겹침/겹침/다.txt']);
  const facts = factsOf(tree(list));
  const left = rowsOf(facts, plan(facts, wish({ scope: 'all', hand: { ...NO_HAND, out: ['새 폴더'] } })), ['새 폴더']).find(({ key }) => key === '#left')!;
  expect(left.rows.map(({ path, note }) => [path, note])).toEqual([['새 폴더', '빼 둠'], ['사진/바다.jpg', '이미 가지런함']]);
});

test('짝이 있는 파일은 하나만 빼거나 골라도 함께 다닌다', () => {
  const list = ['강의 (1).mp4', '강의 (1).srt', '자료.zip.001', '자료.zip.002', '메모 (1).txt', '바다.mp4', '산.zip'];
  const after = (more: Partial<Wish>) => tidied(list, { split: 'kind', ...more }, undefined, false);
  expect(after({})).toEqual(['동영상/강의.mp4', '동영상/강의.srt', '동영상/바다.mp4', '압축 파일/산.zip', '압축 파일/자료.zip.001', '압축 파일/자료.zip.002', '텍스트/메모.txt']);
  for (const one of ['강의 (1).mp4', '강의 (1).srt']) expect(after({ hand: { ...NO_HAND, out: [one] } }).filter((path) => path.includes('강의')), one).toEqual(['강의 (1).mp4', '강의 (1).srt']);
  for (const one of ['자료.zip.001', '자료.zip.002']) {
    expect(after({ hand: { ...NO_HAND, out: [one] } }).filter((path) => path.includes('자료')), one).toEqual(['자료.zip.001', '자료.zip.002']);
    expect(after({ only: [one] }).filter((path) => path.includes('/')), one).toEqual(['압축 파일/자료.zip.001', '압축 파일/자료.zip.002']);
  }
  expect(after({ asks: hear('동영상은 그대로 둬')!.asks }).filter((path) => path.includes('강의'))).toEqual(['강의 (1).mp4', '강의 (1).srt']);
  // 자막만 고친 때가 달라도 영상과 다른 달로 갈라지지 않는다.
  const [nov, oct] = [{ modified: new Date(2026, 10, 5).getTime() }, { modified: new Date(2026, 9, 5).getTime() }];
  expect(tidied([['2026-10/강의.mp4', nov], ['2026-10/강의.srt', oct], ['2026-11/메모.txt', nov]], { split: 'month', scope: 'all' })).toEqual(['2026-11/강의.mp4', '2026-11/강의.srt', '2026-11/메모.txt']);
});

test('손으로 고쳐도 폴더끼리 이름이나 열쇠가 겹치지 않는다', () => {
  const hand = (more: Partial<Hand>): Hand => ({ ...NO_HAND, ...more });
  // 비어 있던 ‘문서’에 파일이 들어가면, 그 이름은 다른 폴더가 가져갈 수 없다.
  const list = ['카페/메뉴.txt', '문서/', '가을 계획.hwp', '겨울 계획.hwp'];
  expect(tidied(list, { split: 'kind' })).toEqual(['문서/가을 계획.hwp', '문서/겨울 계획.hwp', '카페/메뉴.txt']);
  expect(tidied(list, { split: 'kind', hand: hand({ folders: { 카페: { name: '문서' } } }) }, undefined, false)).toEqual(['문서/가을 계획.hwp', '문서/겨울 계획.hwp', '카페/메뉴.txt']);
  // 아무것도 넣지 않으면 없어질 폴더라서 이름을 물려받는다.
  expect(tidied(list, { split: 'keep', hand: hand({ folders: { 카페: { name: '문서' } } }) }, undefined, false)).toEqual(['가을 계획.hwp', '겨울 계획.hwp', '문서/메뉴.txt']);
  // 겹친 폴더를 줄이면서, 비어서 없어질 폴더와 이름이 같은 것이 그 곁으로 와도 둘을 헷갈리지 않는다.
  const facts = factsOf(tree(['새 폴더/기획/a.txt', '새 폴더/2026-10/기획/b.txt', '새 폴더/2026-10/메모/c.txt']));
  const made = plan(facts, wish({ hand: hand({ places: { '새 폴더/기획/a.txt': { key: '+hand:1', name: '보관', parent: '' } } }) }));
  const keys = made.places.map(({ key }) => key);
  expect(new Set(keys).size).toBe(keys.length);
  expect(made.places.flatMap(({ items }) => items).length).toBe(3);
});

test('거래처마다 폴더를 만들어 온 큰 폴더도 오래 걸리지 않는다', () => {
  // 파일마다 모든 폴더를 견주면 여기서 5초를 넘긴다.
  const letters = '가나다라마바사아자차카타파하거너더러머버서어저처커터퍼허고노도로모보소오조초코토포호';
  const client = (i: number) => [i, Math.floor(i / 42), i * 5 + 3, i * 11 + 7].map((at) => letters[at % 42]).join('');
  const facts = factsOf(tree([
    ...Array.from({ length: 5000 }, (_, i) => `${client(Math.floor(i / 3))} ${['견적서', '계약서', '메모', '도면'][i % 4]} 2026${10 + (i % 3)}${10 + (i % 18)}.xlsx`),
    ...Array.from({ length: 1700 }, (_, i) => `${client(i)}/${client(i)} 도면.pdf`),
  ]));
  for (const asked of [wish(), wish({ scope: 'all' }), way('section'), { ...way('use'), scope: 'all' as const }]) {
    const from = performance.now();
    plan(facts, asked);
    expect(performance.now() - from, asked.split).toBeLessThan(4000);
  }
}, 60_000);
