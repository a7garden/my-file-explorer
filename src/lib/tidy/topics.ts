/** 무엇끼리 모을지 정하는 말. 파일의 종류, 문서의 쓰임, 이름에 되풀이되는 말 */

import { kindOf } from '../kinds';
import { extOf } from '../paths';

/** 견줄 때 쓰는 글자. 띄어쓰기와 대소문자는 가리지 않는다. */
export const keyOf = (text: string) => text.normalize('NFC').toLowerCase().replace(/[\s_\-.,()[\]&+~]+/g, '');

// ── 종류 ──────────────────────────────────────────────────────

export type Group = 'image' | 'capture' | 'video' | 'music' | 'document' | 'archive' | 'setup' | 'font' | 'design';

const BY_KIND: Record<string, Group> = {
  이미지: 'image', 동영상: 'video', 음악: 'music', '압축 파일': 'archive', '실행 파일': 'setup', 'Android 앱': 'setup', '디스크 이미지': 'setup',
  글꼴: 'font', '디자인 파일': 'design',
};
/** 미리 볼 수는 없어도 무엇인지 아는 것 */
const MORE: [Group, string][] = [
  ['image', 'cr2 cr3 nef arw dng raf orf rw2 pef srw'], ['document', 'epub mobi azw3 eml msg hwt nxl xps djvu html htm mht mhtml'], ['music', 'amr mid midi 3ga'], ['video', '3gp ts mts m2ts flv'],
  ['design', 'dwg dxf rvt skp 3dm stl step stp blend c4d max prproj aep clip procreate xd psb cdr'],
];
const BY_EXT = new Map(MORE.flatMap(([group, exts]) => exts.split(' ').map((ext) => [ext, group] as const)));

export function groupOf(name: string): Group | null {
  const kind = kindOf({ name, isDir: false });
  return BY_EXT.get(extOf(name)) ?? BY_KIND[kind.label] ?? (kind.group === 'document' ? 'document' : null);
}

/** 맨 앞이 새로 만들 때의 이름이다. 나머지는 이미 있는 폴더를 알아보는 데만 쓴다. */
const FOLDERS: Record<Group, string> = {
  image: '사진|이미지|그림|사진첩|앨범|사진들|카메라|갤러리|photo|photos|picture|pictures|image|images|img|pics|camera|gallery',
  capture: '화면 캡처|캡처|캡쳐|화면 캡쳐|스크린샷|캡처 이미지|screenshot|screenshots|capture|captures',
  video: '동영상|영상|비디오|영화|video|videos|movie|movies',
  music: '음악|노래|녹음|음성|소리|music|audio|sound|sounds|song|songs|recordings',
  document: '문서|서류|문서들|document|documents|doc|docs|office',
  archive: '압축 파일|압축|zip|archive|archives',
  setup: '설치 파일|프로그램|설치|설치 프로그램|앱|setup|install|installer|installers|program|programs|software|app|apps',
  font: '글꼴|폰트|font|fonts',
  design: '디자인|도면|design|designs',
};
const GROUPS = Object.keys(FOLDERS) as Group[];
const BY_FOLDER = new Map(GROUPS.flatMap((group) => FOLDERS[group].split('|').map((name) => [keyOf(name), group] as const)));

/** 이 이름의 폴더에 모으는 종류. ‘사진’과 ‘이미지’, ‘Photos’는 같은 뜻이다. */
export const groupOfFolder = (label: string): Group | null => BY_FOLDER.get(keyOf(label)) ?? null;

/** 새로 만들 폴더의 이름. 든 것을 보고 더 맞는 말을 고른다. */
export function groupName(group: Group, names: string[]): string {
  const most = (re: RegExp) => names.filter((name) => re.test(name)).length * 2 >= names.length;
  if (group === 'image' && !most(/\.(jpe?g|hei[cf]|cr[23]|nef|arw|dng|raf|orf|rw2|pef|srw)$|kakaotalk|카톡/i)) return '이미지';
  if (group === 'music' && most(/녹음|통화|음성|voice|record|memo|\.(amr|3ga)$/i)) return '녹음';
  if (group === 'design' && most(/\.(dwg|dxf|rvt)$/i)) return '도면';
  return FOLDERS[group].split('|')[0]!;
}

// ── 문서의 형식 ───────────────────────────────────────────────

/** 문서를 여는 프로그램마다. 맨 앞이 새로 만들 폴더의 이름이고, 나머지는 있던 폴더와 부탁한 말을 알아보는 데만 쓴다. */
const FORMATS: [names: string, exts: string][] = [
  ['한글|한글 문서|한글 파일|아래한글|hwp', 'hwp hwpx hwt'], ['워드|워드 문서|워드 파일|word', 'doc docx docm dotx rtf odt'], ['엑셀|엑셀 문서|엑셀 파일|excel|스프레드시트|시트', 'xls xlsx xlsm xlsb csv tsv ods cell'],
  ['PPT|파워포인트|피피티|피티|powerpoint|프레젠테이션|프리젠테이션|슬라이드', 'ppt pptx pptm ppsx odp show key'], ['PDF|pdf 문서|pdf 파일|피디에프', 'pdf'], ['텍스트|텍스트 문서|텍스트 파일|메모장', 'txt md markdown log'],
  ['웹 문서|웹 페이지', 'html htm mht mhtml'], ['메일|이메일', 'eml msg'], ['전자책|이북|ebook|ebooks', 'epub mobi azw3'],
];
const FORMAT_BY_EXT = new Map(FORMATS.flatMap(([names, exts]) => exts.split(' ').map((ext) => [ext, names.split('|')[0]!] as const)));
const FORMAT_BY_NAME = new Map(FORMATS.flatMap(([names]) => names.split('|').map((name) => [keyOf(name), names.split('|')[0]!] as const)));

/** ‘한글’, ‘엑셀’처럼 문서의 형식을 부르는 말. 문서가 아니면 null */
export const formatOf = (name: string): string | null => FORMAT_BY_EXT.get(extOf(name)) ?? null;
/** 이 말이 부르는 형식. ‘파워포인트’와 ‘피피티’는 같다. */
export const formatCalled = (label: string): string | null => FORMAT_BY_NAME.get(keyOf(label)) ?? null;
export const extsOfFormat = (format: string): string[] => FORMATS.find(([names]) => names.startsWith(`${format}|`))![1].split(' ');

// ── 문서의 쓰임 ───────────────────────────────────────────────

/**
 * 쓰임마다, 그 안의 종류를 `/`로 나눠 적는다. 종류의 맨 앞에 있는 말이 그 종류만 모을 때의 이름이다.
 * `=`이 붙은 말은 낱말이 통째로 같고, `$`가 붙은 말은 낱말의 끝에 있어야 한다. `~`가 붙은 말은 다른 쓰임이 없을 때만 본다. ‘제주 여행 일정’은 여행이다.
 * 우연히 들어 있는 것(‘상품의 특징’의 ‘품의’, ‘특수업무’의 ‘수업’)은 앞뒤의 글자로 가려낸다.
 */
const USES: [name: string, kinds: string][] = [
  ['급여와 세금', '(?<!지)급여 급여명세서 급여명세 급여대장 월급 =payroll / 세금 연말정산 원천징수 부가세 부가가치세 소득세'],
  ['영수증과 청구서', '영수증 입금증 매출전표 전표 카드명세서 이용명세서 사용명세서 이용내역 결제내역 사용내역 지출내역 =receipt / 세금계산서 계산서 / 거래명세서 거래명세표 거래명세 / 청구서 고지서 납부서 대금명세서 =invoice =bill / 정산서 정산$ 지출결의서'],
  ['계약과 견적', '계약서 계약 협약서 협약 약정서 합의서 =contract =agreement =nda / 견적서 견적 내역서 =quotation =quote =estimate / 발주서 주문서 / 납품서'],
  ['확인서와 증명서', '확인서 확인증 / 증명서 증명원 인증서 보증서 성적서 등본 초본 자격증 수료증 면허증 등록증 (?<!개)인감 신분증 여권(?!한) 통장사본 =certificate'],
  ['이력서', '이력서 자기소개서 자소서 경력기술서 입사지원서 포트폴리오 =resume =cv =portfolio'],
  ['회의록', '회의록 (?<!(?:^|[^확])대|사|국|교|학)회의 미팅 =minutes =meeting'],
  ['보고서', '보고서 보고자료 결과서 리포트 보고$ =report'],
  ['일지와 대장', '일지$ / (?<![소중부])대장$'],
  ['기획과 제안', '기획서 기획안 기획$ / 제안서 제안요청서 제안$ =proposal / 계획서 계획안 ~계획$'],
  ['발표자료', '발표 소개서 소개자료 =presentation =pitch'],
  ['정의서와 명세서', '정의서 명세서 명세$ 요구사항 =spec =specification'],
  ['설계서와 시방서', '설계서 / 시방서 규격서 사양서'],
  ['지침과 매뉴얼', '지침 규정 절차서 ~절차$ 가이드 =guide =guideline =sop =policy / 매뉴얼 메뉴얼 설명서 사용법 =manual'],
  ['공문과 안내문', '공문$ 공문서 협조전 / 공고문 공고$ / 안내문 안내장 통지서 가정통신문 =notice'],
  ['신청서와 동의서', '신청서 ~신고서 =application / 동의서 서약서 위임장'],
  ['품의와 기안', '(?<![상제작식물약용부])품의서 (?<![가-힣])품의 결의서 / 기안서 기안문 (?<!초)기안$ / 사유서 경위서 시말서'],
  ['명단과 연락처', '명단 명부 조직도 / 연락처 연락망 주소록 =contacts'],
  ['일정표', '일정표 시간표 공정표 스케줄 ~일정$ =wbs =schedule =timetable'],
  ['예산과 결산', '예산 예산서 예산안 =budget / 결산 결산서 재무제표 손익계산서 대차대조표 / 가계부'],
  ['점검표', '점검표 체크리스트 =checklist'],
  ['수업과 과제', '(?<![건한])강의 (?<!특)수업(?!무|체|종) 교재 =lecture / ~과제(?!품) 레포트 =homework =assignment / ~시험 중간고사 기말고사 모의고사 기출 =exam =quiz'],
  ['여행', '여행 항공권 탑승권 호텔 숙소 예약확인서 =itinerary =eticket'],
  ['병원과 보험', '병원 진료 처방전 진단서 건강검진 / 보험 실비(?!아) =insurance'],
  ['논문', '논문 =thesis'],
  ['양식', '템플릿 양식$ 서식$ =template =form'],
  ['데이터', '~데이터$ ~데이터셋 =dataset'],
];

/** 폴더 이름으로 쓰기에는 짧게 줄인 말 */
const CALLED: Record<string, string> = {
  계약: '계약서', 견적: '견적서', 협약: '협약서', 정산: '정산서', 보고: '보고서', 기획: '기획서', 제안: '제안서', 계획: '계획서', 발표: '발표자료', 명세: '명세서', 절차: '절차서', 공고: '공고문', 품의: '품의서', 기안: '기안서', 강의: '강의자료',
};

export interface Use {
  /** 쓰임의 이름. 여러 종류가 섞여 있을 때 쓴다. */
  name: string;
  /** 그 안의 종류. ‘견적서’와 ‘계약서’는 쓰임은 같아도 종류가 다르다. */
  kind: string;
  /** 실제로 적힌 말. 영어로 적었으면 빈 글자다. */
  word: string;
  /** 그 말이 든 낱말. ‘검수확인서’의 쓰임은 ‘확인서’다. */
  full: string;
}

/** 앞뒤의 글자를 가리는 것을 뺀 말 */
function plainOf(word: string): string {
  let out = word;
  while (/\([^()]*\)/.test(out)) out = out.replace(/\([^()]*\)/g, '');
  return out.replace(/[=~$]/g, '');
}
const KINDS = USES.flatMap(([name, all]) => {
  const kinds = all.split(' / ').map((words) => words.split(' '));
  return kinds.map((words) => ({ name, kind: kinds.length > 1 ? CALLED[plainOf(words[0]!)] ?? plainOf(words[0]!) : name, words }));
});
const ALL_WORDS = KINDS.flatMap(({ words }) => words);
/** 문서의 종류를 말하는 낱말마다, 그 쓰임과 종류 */
export const USE_BY_WORD: ReadonlyMap<string, Pick<Use, 'name' | 'kind'>> = new Map(KINDS.flatMap(({ name, kind, words }) => words.map((word) => [plainOf(word), { name, kind }] as const)));
const wordsAs = (words: string[]) => new RegExp(words.sort((a, b) => plainOf(b).length - plainOf(a).length).join('|'), 'g');
const STRONG_IN = wordsAs(ALL_WORDS.filter((word) => !/^[=~]/.test(word)));
const WEAK_IN = wordsAs(ALL_WORDS.filter((word) => word.startsWith('~')).map((word) => word.slice(1)));

/** 우리말은 뒤에 오는 낱말이 무엇인지를 말해 준다. ‘여행 보험 계약서’는 계약서다. */
export function useOf(words: string[]): Use | null {
  const find = (re: RegExp): Use | null => {
    for (let at = words.length - 1; at >= 0; at -= 1) {
      const [word, before] = [words[at]!, words[at - 1] ?? ''];
      // ‘카드 명세서’처럼 띄어 쓴 것은 붙여서도 읽어 본다. ‘확인 서류’는 확인서가 아니다.
      const joined = before && [...`${before}${word}`.matchAll(re)].find(({ index, 0: text }) => index < before.length && index + text.length === before.length + word.length && text.length > word.length)?.[0];
      const found = joined || word.match(re)?.at(-1);
      if (found) return { ...USE_BY_WORD.get(found)!, word: found, full: joined || word };
      if (re === STRONG_IN && /^[a-z]+$/.test(word)) {
        const english = USE_BY_WORD.get(word) ?? USE_BY_WORD.get(word.replace(/s$/, ''));
        if (english) return { ...english, word: '', full: '' };
      }
    }
    return null;
  };
  return find(STRONG_IN) ?? find(WEAK_IN);
}

/** 이름에 쓰임이 없어도 형식을 보면 아는 것. 문서의 종류로 나누라고 했을 때만 본다. */
export function useOfFormat(name: string): Use | null {
  const use = formatOf(name) === 'PPT' ? '발표자료' : /\.(?:csv|tsv)$/i.test(name) ? '데이터' : null;
  return use && { name: use, kind: use, word: '', full: '' };
}

/** 모두 ‘검수확인서’처럼 같은 낱말로 적었으면 그 낱말. 하나뿐이면 그 문서의 이름일 뿐이라 쓰지 않는다. */
function sharedIn(uses: (Use | null)[]): string | null {
  const [first] = uses;
  return first && uses.length > 1 && first.full !== first.word && /^[가-힣]{3,10}$/.test(first.full) && uses.every((use) => use?.full === first.full) ? first.full : null;
}

/** 모두 같은 낱말이면 그 낱말로, 종류가 같으면 열에 일곱이 쓴 말이나 종류로, 섞여 있으면 쓰임의 이름으로 부른다. */
export function useName(uses: Use[]): string {
  const shared = sharedIn(uses);
  if (shared) return shared;
  const { name, kind } = uses[0]!;
  if (uses.some((use) => use.kind !== kind)) return name;
  const counts = new Map<string, number>();
  for (const { word } of uses) counts.set(word, (counts.get(word) ?? 0) + 1);
  const [word, most] = [...counts].reduce((a, b) => (b[1] > a[1] ? b : a));
  return word && most / uses.length >= 0.7 ? (CALLED[word] ?? word) : kind;
}

/** 한 종류가 이만큼은 되어야 종류마다 따로 모은다. */
const ENOUGH = 3;

/** 쓰임이 같은 문서들을 넣을 폴더. 견적서와 계약서가 조금씩이면 ‘계약과 견적’ 하나에 모으고, 많으면 종류마다 따로 둔다. */
export function kindsIn<T>(list: readonly T[], useIn: (one: T) => Use, apart = false): { key: string; name: string; list: T[] }[] {
  const kinds = new Map<string, T[]>();
  for (const one of list) kinds.set(useIn(one).kind, [...(kinds.get(useIn(one).kind) ?? []), one]);
  const parts = [...kinds.values()];
  return (apart || parts.some(({ length }) => length >= ENOUGH) ? parts : [[...list]]).map((part) => {
    const uses = part.map(useIn);
    return { key: uses.every(({ kind }) => kind === uses[0]!.kind) ? uses[0]!.kind : uses[0]!.name, name: useName(uses), list: part };
  });
}

/** 문서의 맨 위에 제목으로 적는 말. ‘회의’나 ‘여행’은 본문에도 흔해서 빼고, 무엇인지 분명한 것만 남긴다. */
const HEADS = new RegExp(`(?:${ALL_WORDS.map(plainOf).filter((word) => /^[가-힣]{3,}$/.test(word) && /(?:서|증|표|록|본|원|내역|대장|권|리포트)$/.test(word)).sort((a, b) => b.length - a.length).join('|')})$`);
const ENGLISH = /^(?:tax |commercial |proforma )?(?:invoice|receipt|quotation|contract|agreement|certificate|resume)$/i;
/** 이만큼 안에 제목이 없으면 본문이다. */
const [TOP, LONG] = [15, 24];

/** 문서의 앞부분에서 무슨 문서인지 적은 줄. ‘견 적 서’처럼 벌려 쓴 것도 알아본다. */
export function headIn(lead: string): string | null {
  for (const line of lead.split('\n').slice(0, TOP)) {
    // ‘거래명세서(공급받는자 보관용)’, ‘[ 영수증 ]’
    const bare = line.replace(/\(주\)|㈜/g, ' ').replace(/^[\s([{<【『「*#-]+/, '').replace(/[([{<【『「)\]}>】』」].*$/, '').replace(/\s+/g, ' ').trim();
    const text = /^(?:[가-힣] )+[가-힣]$/.test(bare) ? bare.replaceAll(' ', '') : bare;
    if (text.length <= LONG && (HEADS.test(text) || ENGLISH.test(text))) return text;
  }
  return null;
}

/** 폴더 이름에서 뜻을 더하지 않는 말 */
const FILLER = new Set('모음 자료 파일 파일들 관련 서류 목록 및 과 와 보관 보관함 정리 폴더 files file and the of my 내 나의 우리'.split(' '));

/** 폴더의 이름이 문서의 종류만 말하고 있으면 그 종류들. ‘계약서와 영수증’은 둘이고, ‘카페 하루 계약서’처럼 다른 말이 있으면 없다. */
export function usesOfFolder(words: string[]): Pick<Use, 'name' | 'kind'>[] {
  const found = new Map<string, Pick<Use, 'name' | 'kind'>>();
  for (const word of words) {
    const bare = word.replace(/(?<=[가-힣]{2})[과와들]$/, '');
    // ‘회의자료’, ‘계약서류’, ‘견적파일’
    const use = [bare, bare.replace(/(?<=[가-힣]{2})(?:자료|서류|문서|파일|모음)$/, '')].map((one) => ({ one, use: useOf([one]) })).find(({ one, use }) => use && (use.word === one || !use.word))?.use;
    if (use) found.set(use.kind, { name: use.name, kind: use.kind });
    else if (!FILLER.has(word) && !/^\d+년?$/.test(word)) return [];
  }
  return [...found.values()];
}

// ── 뜻 없는 폴더 이름 ─────────────────────────────────────────

const VAGUE = new Set(`새폴더 새로만든폴더 newfolder untitledfolder 제목없는폴더 이름없는폴더 기타 기타등등 잡동사니 임시 임시폴더 정리 정리전 미분류 분류전 옮길것 temp tmp test 테스트
  misc etc other others stuff unsorted 다운로드 download downloads 백업 backup 바탕화면 바탕화면정리 desktop`.trim().split(/\s+/));

/** 무엇이 들었는지 말해 주지 않는 이름. ‘새 폴더 (2)’, ‘ㅇㅇ’, ‘1’ */
export function isVague(name: string): boolean {
  const key = keyOf(name).replace(/(?<=\D)\d+$/, '');
  return VAGUE.has(key) || /^[ㄱ-ㅎㅏ-ㅣ]+$/.test(key) || /^([a-z])\1*$/.test(key) || /^\d{1,2}$/.test(key) || /^(asdf|qwer|zxcv)/.test(key);
}

/** 이름만으로 지어 준 폴더. 뜻 없는 이름이라도 사람이 정한 자리인 ‘백업’과 ‘기타’는 바꾸지 않는다. */
export const isUnnamed = (name: string) => isVague(name) && /^(새|new|untitled|제목|이름|[ㄱ-ㅎㅏ-ㅣ]|([a-z])\2*$|\d{1,2}$|asdf|qwer|zxcv)/.test(keyOf(name).replace(/(?<=\D)\d+$/, ''));

/** 이것저것 모이는 곳의 이름. ‘다운로드’와 ‘바탕 화면’, 메신저가 받은 것을 담는 ‘카카오톡 받은 파일’ */
export const isMixed = (name: string) => (isVague(name) && !isUnnamed(name)) || /받은파일$|downloads?$|^telegramdesktop$/.test(keyOf(name));

// ── 되풀이되는 말 ─────────────────────────────────────────────

/** 여러 이름에 흔히 들어가지만 무엇에 관한 것인지는 말해 주지 않는 말 */
const COMMON = new Set(`
  파일 문서 자료 자료집 목록 리스트 정리 정리본 내용 안내 안내문 공지 공지사항 모음 원본 사본 복사본 한글 영문 국문 버전 최신 전체 신규 기타 공유 공유용 제출 제출용 인쇄 인쇄용 출력 출력용
  배포 배포용 발송 발송용 첨부 첨부파일 첨부용 작성 작성중 작업 작업중 확인 확인용 완료 진행 진행중 오늘 어제 이번 다음 지난 우리 나의 내 제 새 첫 관련 관련자료 참고 참고용 참고자료 사용 신청 및 위한 대한 등
  상반기 하반기 주간 월간 연간 일정 일정표 계획 계획서 결과 현황 요약 요약본 이름 번호 날짜 사진 이미지 그림 동영상 영상 음악 노래 녹음 캡처 화면 스크린샷 스캔 압축 설치 프로그램
  the a an of for and to in on with by from my our new old copy file files doc docs document documents page pages image images img photo photos picture video videos audio music scan
  www http https com net org kr co html pdf hwp docx xlsx pptx jpg jpeg png gif zip mp mp3 mp4 setup install installer windows win win32 win64 mac macos linux x64 x86 amd64 arm64 kor eng ko en
  version ver final latest release beta update list data info test sample report export download`.trim().split(/\s+/));

export const isCommon = (word: string) => COMMON.has(word) || word.length < 2 || !/[a-z가-힣]{2}/.test(word) || /^\d+(년|월|일|시|분|차|회|강|주차|학년|학기|분기)/.test(word);

/** 모을 파일 하나. `words`는 소문자로 바꾼 낱말이다. */
export interface Named {
  words: string[];
  use: Use | null;
  /** 같은 문서의 여러 판이면 같다. */
  paper: string;
}

/** 이 말이 든 이름인지. 우리말은 붙여 쓰기도 하고(‘카페하루메뉴’) 뒤에 조사가 붙기도 한다. */
export function speaksOf({ words }: Pick<Named, 'words'>, parts: string[]): boolean {
  const has = (part: string) => words.some((word) => word === part || (/[가-힣]{2}/.test(part) && word.startsWith(part)) || (part.length > 2 && /[가-힣]/.test(part) && word.includes(part)));
  return parts.every(has) || (parts.length > 1 && has(parts.join(''))) || (parts.length === 1 && parts[0]!.length > 2 && words.join('').includes(parts[0]!) && /[가-힣]/.test(parts[0]!));
}

/**
 * 이름에 적혔을 만한 것만 추리는 색인. `speaksOf`에 맞는 것은 모두 나오고, 차례는 그대로다.
 * 거래처마다 폴더를 만들어 온 곳에는 폴더가 천 개를 넘기도 해서, 파일마다 모든 폴더와 견주면 몇 초씩 걸린다.
 */
export function speakersOf<T extends { parts: string[] }>(all: readonly T[]): (named: Pick<Named, 'words'>) => T[] {
  const starts = new Map<string, number[]>();
  all.forEach(({ parts: [first] }, at) => {
    const list = starts.get(first!);
    if (list) list.push(at);
    else starts.set(first!, [at]);
  });
  const sizes = [...new Set([...starts.keys()].map((first) => first.length))];
  return ({ words }) => {
    const text = words.join('');
    const found = new Set<number>();
    for (let from = 0; from < text.length; from += 1) for (const size of sizes) for (const at of starts.get(text.slice(from, from + size)) ?? []) found.add(at);
    return [...found].sort((a, b) => a - b).map((at) => all[at]!);
  };
}

export interface Topic<T> {
  /** 다시 셈해도 같은 폴더인지 알아보는 열쇠 */
  key: string;
  /** 쓰임이 아니면 소문자다. 이름에 적힌 모양은 `spelledIn`으로 되돌린다. */
  name: string;
  members: T[];
  use: boolean;
}

/** 쓰임이면서, 앞말과 이어지면 무엇에 관한 것인지가 되는 말. ‘제주’보다 ‘제주 여행’이 또렷하다. */
const EVENTS = new Set(['여행']);

/** ‘주간보고’나 ‘검수확인서’처럼 무슨 문서인지만 말하는 낱말인지. ‘제주여행’은 무엇에 관한 것인지다. */
export function isPaperWord(word: string): boolean {
  const use = useOf([word]);
  return use !== null && !EVENTS.has(use.word);
}

/** ‘하루카페견적서’에서 문서의 쓰임을 뗀 ‘하루카페’ */
export function subjectOf(word: string): string {
  const use = useOf([word]);
  return use ? word.slice(0, use.word ? word.lastIndexOf(use.word) : 0) : word;
}

/** 이름 하나에서 폴더가 될 만한 말들. 값은 띄어 쓴 모양과 낱말의 수다. 낱말의 앞부분만 자른 것은 0이다. */
function phrases({ words }: Pick<Named, 'words'>, own: Set<string>): Map<string, [string, number]> {
  const found = new Map<string, [string, number]>();
  words.forEach((_, from) => {
    const span: string[] = [];
    for (const word of words.slice(from, from + 3)) {
      const subject = span.length && EVENTS.has(word) ? word : subjectOf(word);
      span.push(subject);
      // ‘새 학기’의 ‘새’처럼 홀로는 뜻이 없어도 뒤의 말과 이어지면 된다.
      const plain = !isCommon(subject);
      if (own.has(subject) || (!plain && !/^[가-힣a-z]{1,2}$/.test(subject))) break;
      if (plain) found.set(span.join(''), [span.join(' '), span.length]);
      if (subject !== word) break;
    }
    // ‘하루카페메뉴’와 ‘하루카페로고’에서 ‘하루카페’를 찾는다.
    const [first] = span;
    if (!/^[가-힣]{4,}$/.test(first!) || isCommon(first!) || own.has(first!)) return;
    for (let size = 2; size < first!.length; size += 1) {
      const start = first!.slice(0, size);
      if (!found.has(start)) found.set(start, [start, 0]);
    }
  });
  return found;
}

/** 이름들에 가장 많이 적힌 모양. `project alpha`를 ‘Project Alpha’로, `summer camp`를 ‘summer-camp’로 되돌린다. */
export function spelledIn(words: string, names: string[]): string {
  if (!/[a-z]/.test(words)) return words;
  const re = new RegExp(words.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replaceAll(' ', '[\\s_-]*'), 'i');
  const counts = new Map<string, number>();
  for (const name of names) {
    const found = re.exec(name)?.[0].replace(/[\s_]+/g, ' ');
    if (found) counts.set(found, (counts.get(found) ?? 0) + 1);
  }
  return [...counts].reduce((a, b) => (b[1] > a[1] ? b : a), [words, 0])[0];
}

/** 이름의 글을 받아, 띄어쓰기를 맞춘 글을 돌려준다. */
export type Spell = (text: string) => string;

const PART = /^[가-힣]{2,}$/;
const HANGUL = /[가-힣]+/g;
/** 앞말에 붙여 쓰는 것. ‘카페하루에서’는 ‘카페 하루에서’다. */
const CLINGS = /^(?:.$|에서|에게|으로|까지|부터|처럼|보다|마다|하고|이나|이랑|한테|들|님)/;

/** 띄어 쓴 말 하나. `joined`는 붙여 쓴 수이고, 뒤에 다른 말까지 붙인 것도 센다. */
interface Pair {
  a: string;
  b: string;
  apart: number;
  joined: number;
}

/** 띄어 쓰기도 하고 붙여 쓰기도 한 말들을 많이 쓴 쪽으로 맞추는 법. 섞어 쓴 말이 없으면 null. 숫자는 그 이름을 몇 번 쓴 것으로 칠지다. */
function mixedIn(names: readonly [name: string, weight: number][]): Spell | null {
  const pairs = new Map<string, Pair>();
  const words = new Map<string, number>();
  for (const [name, weight] of names) {
    let last = '';
    for (const word of name.split(' ')) {
      const part = PART.test(word) ? word : '';
      if (part) words.set(part, (words.get(part) ?? 0) + weight);
      if (part && last) {
        const pair = pairs.get(last + part);
        if (pair) pair.apart += weight;
        else pairs.set(last + part, { a: last, b: part, apart: weight, joined: 0 });
      }
      last = part;
    }
  }
  if (!pairs.size) return null;
  for (const [word, weight] of words) {
    for (let size = word.length; size > 3; size -= 1) {
      const pair = pairs.get(word.slice(0, size));
      if (pair) pair.joined += weight;
    }
  }
  // 이름마다 모든 법을 대 보면 파일이 많을 때 느리다. 이름에 든 말로 맞는 법을 찾아, 차례대로 그것만 쓴다.
  const [splits, joins] = [new Map<string, number>(), new Map<string, number>()];
  const rules = [...pairs].filter(([, { joined }]) => joined > 0).map(([key, { a, b, apart, joined }], at): Spell => {
    if (apart * 2 < joined) {
      joins.set(key, at);
      const re = new RegExp(`(?<![가-힣])${a}[\\s_-]+${b}(?![가-힣])`, 'g');
      return (text) => text.replace(re, key);
    }
    splits.set(key, at);
    const re = new RegExp(`(?<![가-힣])${key}([가-힣]*)`, 'g');
    return (text) => text.replace(re, (_, rest: string) => `${a} ${b}${rest && !CLINGS.test(rest) ? ' ' : ''}${rest}`);
  });
  if (!rules.length) return null;
  const nextIn = (text: string, after: number): number => {
    let next = rules.length;
    const see = (at: number | undefined) => at !== undefined && at > after && at < next && (next = at);
    let last = '';
    for (const word of text.match(HANGUL) ?? []) {
      for (let size = word.length; size > 3; size -= 1) see(splits.get(word.slice(0, size)));
      see(joins.get(last + word));
      last = word;
    }
    return next;
  };
  return (text) => {
    let out = text;
    for (let at = nextIn(out, -1); at < rules.length; at = nextIn(out, at)) out = rules[at]!(out);
    return out;
  };
}

/**
 * ‘카페 하루’와 ‘카페하루’가 섞여 있으면 많이 쓴 쪽으로 맞춘다. 띄어 쓴 이름이 알아보기 쉬워, 셋에 하나만 띄어 썼어도 그대로 따른다.
 * 사람이 지은 폴더 이름에 적혀 있으면 수와 상관없이 그대로 따른다.
 * ‘이 사진’과 ‘이사진’처럼 뜻이 달라지는 것이 있어, 두 글자가 넘는 말끼리만 본다. 이름들은 낱말 사이가 한 칸씩 띄어져 있어야 한다.
 */
export function spellOf(names: readonly string[], folders: readonly string[]): Spell {
  const rounds: Spell[] = [];
  let all: [string, number][] = [...names.map((name): [string, number] => [name, 1]), ...folders.map((name): [string, number] => [name, Infinity])];
  // 하나를 띄우고 나야 섞인 것이 보이기도 한다.
  for (let turn = 0; turn < 5; turn += 1) {
    const respell = mixedIn(all);
    if (!respell) break;
    rounds.push(respell);
    all = all.map(([name, weight]) => [respell(name), weight]);
  }
  if (!rounds.length) return (text) => text;
  const known = new Map<string, string>();
  return (text) => {
    let out = known.get(text);
    if (out === undefined) known.set(text, (out = rounds.reduce((now, respell) => respell(now), text)));
    return out;
  };
}

const [SHARE, TYPED] = [0.7, 0.6];

/** 거의 모두의 이름에 든 말. 뜻 없는 이름의 폴더에 이름을 지어 줄 때 쓴다. */
export function commonOf(items: Pick<Named, 'words'>[], own: Set<string>): string | null {
  const counts = new Map<string, [string, number]>();
  for (const item of items) for (const [key, [shape, parts]] of phrases(item, own)) if (parts) counts.set(key, [counts.get(key)?.[0] ?? shape, (counts.get(key)?.[1] ?? 0) + 1]);
  const most = [...counts.values()].filter(([, count]) => count >= 2 && count >= items.length * SHARE);
  return most.reduce<[string, number] | null>((best, one) => (!best || one[0].length > best[0].length ? one : best), null)?.[0] ?? null;
}

/** 같은 문서의 여러 판은 하나로 센다. 판이 셋이라고 폴더를 따로 만들지 않는다. */
interface Paper<T> {
  items: T[];
  found: Map<string, [string, number]>;
  use: Use | null;
}

function papersOf<T extends Named>(items: T[], own: Set<string>): Paper<T>[] {
  const papers = new Map<string, Paper<T>>();
  for (const item of items) {
    const paper = papers.get(item.paper);
    if (!paper) papers.set(item.paper, { items: [item], found: phrases(item, own), use: item.use });
    else {
      paper.items.push(item);
      // 띄어쓰기가 다르면 나뉘는 말도 다르다.
      for (const [key, value] of phrases(item, own)) if (!paper.found.get(key)?.[1]) paper.found.set(key, value);
    }
  }
  return [...papers.values()];
}

/**
 * 되풀이되는 말과 쓰임으로 모은다. 많이 되풀이되고 뜻이 또렷한 것부터 하나씩 고르고, 고른 파일은 빼고 다시 센다.
 * 거의 모두가 가진 말은 이 폴더 자체의 이야기라 나누는 데 쓰지 않는다. `others`는 함께 나누는 다른 파일의 수, `own`은 폴더 이름에 든 말이다.
 * `about`이면 되풀이되는 말을 다 고른 다음에 쓰임을 본다.
 */
export function topicsOf<T extends Named>(items: T[], others: number, own: Set<string>, most: number, about = false, { within = null, least = 2 }: { within?: string | null; least?: number } = {}): Topic<T>[] {
  const rest = new Set(papersOf(items, own));
  const all = rest.size + others;
  const counts = new Map<string, number>();
  const whole = new Set<string>();
  const uses = new Map<string, number>();
  const add = ({ found, use }: Paper<T>, by: 1 | -1) => {
    for (const [key, [, parts]] of found) {
      counts.set(key, (counts.get(key) ?? 0) + by);
      if (parts) whole.add(key);
    }
    if (use && use.name !== within) uses.set(use.name, (uses.get(use.name) ?? 0) + by);
  };
  for (const paper of rest) add(paper, 1);
  // 거의 다 무슨 문서인지 아는 폴더는 문서의 종류로 나눠야 한 가지 기준으로 나뉜다.
  const typed = !about && [...rest].filter(({ use }) => use && !EVENTS.has(use.word)).length >= all * TYPED;
  const partsOf = (name: string) => kindsIn([...rest].filter(({ use }) => use?.name === name), ({ use }) => use!)
    .filter(({ list }) => list.length >= least && list.length <= all * SHARE);

  // 주제마다 나눌 때는 한 가지 것이 많아도, 다른 것이 섞여 있으면 따로 모은다.
  const cap = about ? Math.max(all * SHARE, Math.min(all * 0.9, all - 3)) : all * SHARE;
  const topics: Topic<T>[] = [];
  while (topics.length < most) {
    let [best, score, use] = ['', 0, false];
    for (const [key, count] of counts) {
      if (count < 3 || count > cap) continue;
      // 두 글자로 자른 앞부분은 우연히 같을 때가 많다. 어디선가 낱말로 쓰인 것만 믿는다.
      if (!whole.has(key) && key.length < 3) continue;
      // 같은 수면 문서의 쓰임보다 무엇에 관한 것인지로 모은다.
      const value = count * (typed ? 0.9 : whole.has(key) ? 1.1 : 1);
      if (value > score || (value === score && key.length > best.length)) [best, score, use] = [key, value, false];
    }
    if (!about || !score) for (const [name, count] of uses) if (count >= least && count > score && partsOf(name).length) [best, score, use] = [name, count, true];
    if (!score) break;
    if (use) {
      uses.delete(best);
      for (const { key, name, list } of partsOf(best)) {
        for (const paper of list) {
          add(paper, -1);
          rest.delete(paper);
        }
        topics.push({ key: `use:${key}`, name, members: list.flatMap((paper) => paper.items), use });
      }
      uses.delete(best);
      continue;
    }
    // 거의 늘 함께 나오는 말이 있으면 이어서 쓴다. ‘카페’보다 ‘카페 하루’가 또렷하다.
    for (let longer: string | null = best; longer; longer && (best = longer)) {
      const [now, least] = [best, Math.max(3, counts.get(best)! * 0.6)];
      longer = null;
      for (const [key, count] of counts) {
        if (count < least || key.length <= now.length || !key.includes(now)) continue;
        if (!longer || count > counts.get(longer)! || (count === counts.get(longer) && key.length > longer.length)) longer = key;
      }
    }

    // 띄어 쓴 이름이 알아보기 쉽다. 셋에 하나만 띄어 썼어도 그대로 따른다.
    const shapes = new Map<string, number>();
    for (const { found } of rest) {
      const shape = found.get(best)?.[0];
      if (shape) shapes.set(shape, (shapes.get(shape) ?? 0) + (shape.includes(' ') ? 2 : 1));
    }
    const shape = [...shapes].reduce((a, b) => (b[1] > a[1] ? b : a))[0];
    const chosen = [...rest].filter((paper) => paper.found.has(best) || speaksOf(paper.items[0]!, shape.split(' ')));
    for (const paper of chosen) {
      add(paper, -1);
      rest.delete(paper);
    }
    const members = chosen.flatMap((paper) => paper.items);
    // ‘검수확인서’끼리 모인 것을 ‘검수’라고 부르면 무엇이 들었는지 모른다.
    const shared = sharedIn(chosen.map((paper) => paper.use));
    topics.push({ key: `topic:${best}`, name: shared?.startsWith(shape) ? shared : shape, members, use });
  }
  return topics;
}
