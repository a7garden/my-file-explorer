import { expect, test } from 'vitest';
import { readName } from './names';
import { groupName, groupOf, groupOfFolder, isMixed, isUnnamed, isVague, kindsIn, spelledIn, topicsOf, USE_BY_WORD, useName, useOf, usesOfFolder } from './topics';

const near = new Date(2026, 11, 20).getTime();
const words = (name: string) => readName(name, near).words.map((word) => word.toLowerCase());
const topics = (names: string[], own = '') =>
  Object.fromEntries(topicsOf(names.map((name) => ({ name, words: words(name), use: useOf(words(name)), paper: words(name).join('') })), 0, new Set(own.split(' ')), 12)
    .map(({ name, members }) => [name, members.map((item) => item.name)]));

test('종류가 같은 뜻의 폴더 이름을 알아본다', () => {
  expect(['사진', 'Photos', '이미지', '스크린샷', 'My Docs', '문서', '카페 하루'].map(groupOfFolder)).toEqual(['image', 'image', 'image', 'capture', null, 'document', null]);
  expect(['a.jpg', 'a.CR2', 'a.hwp', 'a.dwg', 'a.exe', 'a.apk', 'a.xyz', 'a', 'a.ts'].map(groupOf))
    .toEqual(['image', 'image', 'document', 'design', 'setup', 'setup', null, null, 'video']);
  expect([groupName('image', ['a.jpg', 'b.heic', 'c.png']), groupName('image', ['a.png', 'b.svg', 'c.jpg']), groupName('music', ['통화 녹음 1.m4a']), groupName('design', ['평면도.dwg'])])
    .toEqual(['사진', '이미지', '녹음', '도면']);
});

test('문서의 쓰임은 뒤에 오는 말로 정한다', () => {
  const use = (name: string) => useOf(words(name))?.name ?? null;
  expect(use('쿠팡 영수증.pdf')).toBe('영수증과 청구서');
  expect(use('12월 급여명세서.pdf')).toBe('급여와 세금');
  expect(use('여행 보험 계약서.pdf')).toBe('계약과 견적');
  expect(use('보험계약서.pdf')).toBe('계약과 견적');
  expect(use('Invoice-2026.pdf')).toBe('영수증과 청구서');
  expect(use('receipts.pdf')).toBe('영수증과 청구서');
  expect(use('주간보고.hwp')).toBe('보고서');
  for (const name of ['보고싶다.mp3', '메뉴판.pdf', 'billing address.txt', '양식장 도면.pdf', '제안서']) if (name !== '제안서') expect(use(name), name).toBe(null);
  expect(use('재난 표준 작전 절차.hwp')).toBe('지침과 매뉴얼');
  expect(use('차량운행일지 11월.xlsx')).toBe('일지와 대장');
});

test('폴더의 이름이 말하는 문서의 종류를 모두 알아본다', () => {
  const kinds = (name: string) => usesOfFolder(words(name)).map(({ kind }) => kind);
  expect(['영수증', '영수증 모음', '2026 영수증', '계약서', '계약과 견적', '영수증과 청구서', 'Receipts', '회의자료', '정의서'].map(kinds))
    .toEqual([['영수증'], ['영수증'], ['영수증'], ['계약서'], ['계약서', '견적서'], ['영수증', '청구서'], ['영수증'], ['회의록'], ['정의서와 명세서']]);
  // 다른 말이 있으면 문서의 종류로 나눈 폴더가 아니다.
  expect(['카페 하루 계약서', '여름', '양식장 도면'].map(kinds)).toEqual([[], [], []]);
  // 새로 지은 폴더의 이름은 다음에 정리할 때도 알아보아야 한다.
  for (const [word, { name, kind }] of USE_BY_WORD) {
    expect(kinds(kind).length, kind).toBeGreaterThan(0);
    expect(usesOfFolder(words(name)).every((one) => one.name === name), name).toBe(true);
    if (/^[가-힣]{2,}$/.test(word)) expect(kinds(useName([useOf([word])!, useOf([word])!])), word).toEqual([kind]);
  }
});

test('종류마다 나누되, 조금씩이면 함께 모은다', () => {
  const split = (names: string[], apart = false) => Object.fromEntries(kindsIn(names, (name) => useOf(words(name))!, apart).map(({ name, list }) => [name, list.length]));
  expect(split(['가 견적서.pdf', '나 계약서.pdf'])).toEqual({ '계약과 견적': 2 });
  expect(split(['가 견적서.pdf', '나 견적.pdf', '다 견적서.pdf', '라 계약서.pdf'])).toEqual({ 견적서: 3, 계약서: 1 });
  expect(split(['가 견적서.pdf', '나 계약서.pdf'], true)).toEqual({ 견적서: 1, 계약서: 1 });
  // 모두 같은 낱말로 적었으면 그대로 부른다.
  expect(split(['검수확인서_가.hwp', '검수확인서_나.hwp'])).toEqual({ 검수확인서: 2 });
  expect(split(['검수확인서_가.hwp', '납품확인서_나.hwp'])).toEqual({ 확인서: 2 });
});

test('뜻 없는 폴더 이름을 알아본다', () => {
  for (const name of ['새 폴더', '새 폴더 (2)', 'New folder (3)', '기타', 'ㅇㅇ', 'aaa', '1', 'temp']) expect(isVague(name), name).toBe(true);
  for (const name of ['사진', '새 학기', '2026', '카페 하루', '하하', 'IT']) expect(isVague(name), name).toBe(false);
  expect(['새 폴더 (2)', 'ㅇㅇ', '1', '기타', '백업', 'temp'].map(isUnnamed)).toEqual([true, true, true, false, false, false]);
  for (const name of ['다운로드', 'Downloads', '바탕 화면', '바탕화면', 'Desktop', '카카오톡 받은 파일', 'KakaoTalk Downloads', '네이트온 받은 파일', '기타']) expect(isMixed(name), name).toBe(true);
  for (const name of ['새 폴더', '사진', '제주 여행', '카페 하루', '받은 편지']) expect(isMixed(name), name).toBe(false);
});

test('되풀이되는 말로 모은다', () => {
  expect(topics([
    '카페 하루 메뉴판.pdf', '카페 하루 로고.png', '카페하루 견적서.xlsx', '하루 카페 인테리어.jpg', '카페 하루 계약서.pdf',
    '쿠팡 영수증.pdf', '스타벅스 영수증.pdf', '영수증 이마트.jpg', '봄 이벤트 포스터.psd', '봄 이벤트 일정.xlsx', '봄 이벤트 정산.xlsx', '강아지.jpg',
  ])).toEqual({
    '카페 하루': ['카페 하루 메뉴판.pdf', '카페 하루 로고.png', '카페하루 견적서.xlsx', '하루 카페 인테리어.jpg', '카페 하루 계약서.pdf'],
    '봄 이벤트': ['봄 이벤트 포스터.psd', '봄 이벤트 일정.xlsx', '봄 이벤트 정산.xlsx'],
    영수증: ['쿠팡 영수증.pdf', '스타벅스 영수증.pdf', '영수증 이마트.jpg'],
  });
  // 붙여 쓴 이름에서도 찾는다. 우연히 두 글자가 같은 것은 모으지 않는다.
  expect(topics(['하루카페메뉴판.pdf', '하루카페로고.png', '하루카페견적.xlsx', '대한민국지도.pdf', '대한항공.pdf', '대한통운.pdf', '고양이.jpg', '여름.jpg']))
    .toEqual({ 하루카페: ['하루카페메뉴판.pdf', '하루카페로고.png', '하루카페견적.xlsx'] });
  // 여행은 문서의 쓰임이기도 하지만, 어디인지와 함께여야 또렷하다.
  expect(Object.keys(topics(['제주 여행 일정.hwp', '제주 여행 숙소.pdf', '제주 여행 준비물.txt', '강아지.jpg', '고양이.jpg']))).toEqual(['제주 여행']);
});

test('폴더 이름은 파일 이름에 적힌 모양대로 쓴다', () => {
  expect(spelledIn('project alpha', ['Project Alpha 로고.png', 'Project_Alpha 메뉴.pdf', 'project alpha.txt'])).toBe('Project Alpha');
  expect(spelledIn('summer camp', ['summer-camp 로고.png', 'summer-camp_메뉴.pdf'])).toBe('summer-camp');
  expect(spelledIn('카페 하루', ['카페하루 로고.png'])).toBe('카페 하루');
});

test('이 폴더 이름이나 거의 모두가 가진 말, 뜻 없이 흔한 말로는 나누지 않는다', () => {
  expect(topics(['하루 메뉴.pdf', '하루 로고.png', '하루 간판.jpg', '하루 음료.pdf'])).toEqual({});
  expect(topics(['하루 메뉴.pdf', '하루 로고.png', '하루 간판.jpg', '여름.pdf', '가을.pdf', '겨울.pdf', '봄.pdf'], '카페 하루')).toEqual({});
  expect(topics(['여름 자료.pdf', '가을 자료.pdf', '겨울 자료.pdf', '최종 정리.pdf', '전체 정리.hwp', '월별 정리.hwp', '메뉴.pdf', '로고.png'])).toEqual({});
  expect(topics(['1강 공지.pdf', '2강 공지.pdf', '3강 공지.pdf', '1학기 달력.pdf', '1학기 준비물.pdf', '1학기 반편성.pdf', '메뉴.pdf', '로고.png'])).toEqual({});
});

test('쓰임이 섞이면 아우르는 이름으로 부른다', () => {
  expect(topics(['가나 계약서.pdf', '다라 계약서.pdf', '마바 계약서.pdf', '강아지.jpg', '고양이.jpg'])).toEqual({ 계약서: ['가나 계약서.pdf', '다라 계약서.pdf', '마바 계약서.pdf'] });
  expect(Object.keys(topics(['가나 계약서.pdf', '다라 견적서.pdf', '마바 발주서.pdf', '강아지.jpg', '고양이.jpg']))).toEqual(['계약과 견적']);
});
