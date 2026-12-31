import { expect, test } from 'vitest';
import { apply, factsOf, tree, wish } from './made';
import { conventionOf, type Split } from './place';
import { plan } from './plan';
import { waysFor, withWay } from './ways';

/** 하던 대로 정리한 뒤의 경로들. 앱처럼 따른 정리법으로 다시 열어도 바꿀 것이 없는지 함께 봄 */
function tidied(list: string[], split: Split = 'habit'): string[] {
  const before = tree(list);
  const made = plan(factsOf(before), wish({ split }));
  const after = apply(before, made.steps);
  expect(Object.values(plan(factsOf(after), wish({ split: made.split })).steps).flat(), '다시 정리해도 그대로다').toEqual([]);
  return [...after.keys()].filter((path) => !path.endsWith('/')).sort();
}

const found = (...folders: string[]) => conventionOf(factsOf(tree(folders.map((name) => `${name}/`))).look);

test('문서의 종류로 나눠 온 폴더는 그 종류를 이어서 나눈다', () => {
  expect(tidied(['계약서/', '회의록/', '임대 계약서.pdf', '임원 회의록.hwp', '하늘상사 영수증.pdf', '바다물산 영수증.pdf', '부품 사진.jpg'])).toEqual([
    '계약서/임대 계약서.pdf', '사진/부품 사진.jpg', '영수증/바다물산 영수증.pdf', '영수증/하늘상사 영수증.pdf', '회의록/임원 회의록.hwp',
  ]);
});

test('형식으로 나눠 온 폴더는 그 형식을 이어서 나눈다', () => {
  expect(tidied(['사진/', '음악/', '여행 사진 1.jpg', '여행 사진 2.png', '좋은 노래.mp3', '회의록.hwp'])).toEqual([
    '사진/여행 사진 1.jpg', '사진/여행 사진 2.png', '음악/좋은 노래.mp3', '한글/회의록.hwp',
  ]);
});

test('달로 나눠 온 폴더는 달을 이어서 나눈다', () => {
  expect(tidied(['2026-10/', '2026-11/', '2026-10-05 회의.pdf', '2026-12-20 보고서.pdf'])).toEqual(['2026-10/2026-10-05 회의.pdf', '2026-12/2026-12-20 보고서.pdf']);
  expect(tidied(['2025년/', '2026년/', '2025-10-05 회의.pdf'])).toEqual(['2025년/2025-10-05 회의.pdf']);
});

test('프로젝트나 거래처로 나눠 온 폴더는 있던 폴더에 넣고, 새 이름도 이어서 나눈다', () => {
  expect(tidied(['01_AI사업/', '02_교육/', 'AI_기획안.hwp', '교육_일정표.pdf', '메모.txt'])).toEqual(['01_AI사업/AI_기획안.hwp', '02_교육/교육_일정표.pdf', '메모.txt']);
  expect(tidied(['하늘상사/', '바다물산/', '하늘상사 견적서.pdf', '세금계산서 바다물산.pdf', '새별전자 견적서.pdf', '새별전자 계약서.pdf'])).toEqual([
    '바다물산/세금계산서 바다물산.pdf', '새별전자/새별전자 견적서.pdf', '새별전자/새별전자 계약서.pdf', '하늘상사/하늘상사 견적서.pdf',
  ]);
  // ‘제주 여행 사진’은 형식이 아니라 무엇을 찍었는지로 나눈 폴더
  expect(tidied(['제주 여행 사진/', '돌잔치 사진/', '제주 여행 사진 3.jpg', '돌잔치 사진 1.jpg'])).toEqual(['돌잔치 사진/돌잔치 사진 1.jpg', '제주 여행 사진/제주 여행 사진 3.jpg']);
});

test('나눠 온 방법이 뚜렷하지 않으면 알아서와 같고, 고르는 곳에도 나오지 않는다', () => {
  const loose = ['IMG_20261101_100000.jpg', 'IMG_20261102_100000.jpg', '보고서.docx', '발표자료.pptx', '하늘상사 영수증.pdf', '바다물산 영수증.pdf'];
  for (const folders of [[], ['새 폴더/', 'ㅇㅇ/'], ['계약서/', '회의록/', '사진/', '음악/']]) {
    const list = [...folders, ...loose];
    expect(tidied(list)).toEqual(tidied(list, 'auto'));
    expect(waysFor(factsOf(tree(list)).look, 'auto')).not.toContain('habit');
  }
  expect(waysFor(factsOf(tree(['계약서/', '회의록/', ...loose])).look, 'auto')).toContain('habit');
  // 말로 골랐으면 고른 동안에는 나옴
  expect(waysFor(factsOf(tree(loose)).look, 'habit')).toContain('habit');
});

test('있던 폴더로 무엇으로 나눠 왔는지 따진다', () => {
  expect(found('계약서', '회의록', '견적서')).toBe('use');
  expect(found('사진', '음악', '한글')).toBe('kind');
  expect(found('카페 하루', '제주 여행', '봄 이벤트')).toBe('section');
  expect(found('2026-10', '2026-11', '2026-12')).toBe('month');
  expect(found('2025', '2026')).toBe('year');
  // 뜻 없는 이름, 복사본, 이전 버전의 폴더는 세지 않음
  expect(found('사진', '문서', '새 폴더', 'ㅇㅇ')).toBe('kind');
  expect(found('계약서', '계약서 (2)', '보고서', '이전판')).toBe('use');
  expect(found('사진', '사진 (2)')).toBe('auto');
  // 하나뿐이거나 반이 넘지 않으면 뚜렷하지 않음
  expect(found()).toBe('auto');
  expect(found('계약서')).toBe('auto');
  expect(found('계약서', '회의록', '카페 하루', '제주 여행')).toBe('auto');
  expect(found('계약서', '회의록', '카페 하루', '사진', '음악')).toBe('auto');
  // 안쪽 폴더는 보지 않음
  expect(found('카페 하루', '카페 하루/계약서', '카페 하루/회의록')).toBe('auto');
});

test('따른 정리법을 적어 두고, 이름의 짜임은 바꾸지 않는다', () => {
  const made = (split: Split, ...list: string[]) => plan(factsOf(tree(list)), wish({ split })).split;
  expect(made('habit', '계약서/', '회의록/', '임대 계약서.pdf')).toBe('use');
  expect(made('habit', '보고서.docx')).toBe('auto');
  expect(made('month', '계약서/', '회의록/', '임대 계약서.pdf')).toBe('month');
  expect(withWay(wish({ forms: ['kind'] }), 'habit').forms).toEqual(['kind']);
});
