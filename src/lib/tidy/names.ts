/** 파일 이름을 뜻이 있는 조각으로 나누고, 고른 모양으로 다시 짓는다. */

import { splitName } from '../paths';
import { findDay, writeDay, type DateShape, type Day, type Found } from './dates';
import { groupOf } from './topics';

/** 낱말이나 조각을 잇는 글자 */
export type Gap = ' ' | '_' | '-';

export interface Style {
  shape: DateShape;
  place: 'front' | 'back';
  /** 날짜와 제목을 잇는 글자 */
  gap: Gap;
  /** 제목 안의 낱말 사이를 맞출 글자. null이면 적은 대로 둔다. */
  inner: Gap | null;
}

export const PLAIN: Style = { shape: 'dash', place: 'front', gap: ' ', inner: null };

interface Span {
  from: number;
  to: number;
}

/** 사람이 아니라 기계가 지은 이름. 무엇이 지었는지에 따라 새 이름의 뒤에 붙일 말이 다르다. */
export type Maker = 'photo' | 'chat' | 'capture' | 'record' | 'scan';

export interface Name {
  /** 깨진 글자를 바로잡은 이름. 확장자는 `ext`에 있다. */
  text: string;
  ext: string;
  /** 바로잡은 데가 있는지 */
  mended: boolean;
  day: Found | null;
  /** `v3`. `v1.2`처럼 잘게 나눈 것은 차례를 새로 매기지 않는다. */
  version: (Span & { number: number; fine: boolean }) | null;
  /** ‘최종’, ‘수정본’처럼 판을 뜻하는 말. `rank`가 클수록 나중 것이다. */
  marks: (Span & { rank: number })[];
  /** `(1)`, ‘ - 복사본’. 겹친 이름을 피하려고 붙은 것. `loose`면 이름에 쓰는 말이기도 해서, 원본이 곁에 있어야 복사본이다. */
  tail: (Span & { number: number; loose: boolean }) | null;
  made: { by: Maker; label: string } | null;
  /** ‘문서1’, ‘제목 없음’처럼 아무 뜻이 없는 이름인지 */
  blank: boolean;
  /** 날짜, 판, 복사본 표시를 뺀 낱말들 */
  words: string[];
  /** 낱말마다의 자리 */
  spans: Span[];
}

// ── 깨진 글자 ─────────────────────────────────────────────────

/** 옛 한글 프로그램이 적은 이름을 서유럽 글자로 읽으면 이렇게 보인다. 0x80부터 0x9F까지의 글자 */
const WEST = '€\x81‚ƒ„…†‡ˆ‰Š‹Œ\x8dŽ\x8f\x90‘’“”•–—˜™š›œ\x9džŸ';

/** 바이트를 하나씩 서유럽 글자로 읽은 것이면 그 바이트들 */
function bytesOf(text: string): Uint8Array | null {
  const bytes: number[] = [];
  for (const char of text) {
    const code = char.codePointAt(0)!;
    const west = WEST.indexOf(char);
    if (code > 0xff && west < 0) return null;
    bytes.push(west < 0 ? code : 0x80 + west);
  }
  return bytes.some((byte) => byte >= 0x80) ? new Uint8Array(bytes) : null;
}

/**
 * 옛 한글 방식으로 적은 것인지. 한 글자가 바이트 둘이고, 흔히 쓰는 글자는 둘 다 0xA1 이상이다. `Today’s`의 ’s나 `25°C`의 °C도 드문 한글 하나로 읽히므로
 * 흔한 글자가 더 많아야 한다. `AÇÃO`처럼 서유럽 글자 둘이 나란한 낱말도 있어서, 한글이 두 자 이어지거나 낱말에 쓰지 않는 부호가 섞여야 한다.
 */
function isOldKorean(bytes: Uint8Array): boolean {
  let [common, rare, long, odd] = [0, 0, false, false];
  for (let at = 0, last = -1; at < bytes.length; at += 1) {
    const [one, two] = [bytes[at]!, bytes[at + 1] ?? 0];
    if (one < 0x80) continue;
    if (one >= 0xa1 && two >= 0xa1) common += 1;
    else rare += 1;
    long ||= last === at - 2;
    odd ||= (one >= 0xa1 && one < 0xc0) || (two >= 0xa1 && two < 0xc0);
    last = at;
    at += 1;
  }
  return common > rare && (long || odd);
}

function decode(bytes: Uint8Array): string | null {
  for (const encoding of isOldKorean(bytes) ? ['utf-8', 'euc-kr'] : ['utf-8']) {
    try {
      const text = new TextDecoder(encoding, { fatal: true }).decode(bytes);
      // 우연히 맞은 것이 아니라 정말 한글인지 본다.
      if (/[가-힣]/.test(text) && !/[^\x20-\x7e가-힣ㄱ-ㅣ·…‘’“”]/.test(text)) return text;
    } catch {
      // 이 방식으로 적은 것이 아니다.
    }
  }
  return null;
}

/** `%EC%98%81`처럼 인터넷 주소에 쓰는 글자를 되돌린다. */
function unescaped(text: string): string {
  if (!/%[\da-f]{2}/i.test(text)) return text;
  const spaced = text.includes('%20') ? text : text.replaceAll('+', ' ');
  try {
    return decodeURIComponent(spaced);
  } catch {
    // 사람이 적은 글자가 섞여 있으면 주소가 아니다.
    if (/[^\x20-\x7e]/.test(spaced)) return text;
    const bytes = [...spaced.matchAll(/%([\da-f]{2})|([\x20-\x7e])/gi)].map((m) => (m[1] ? parseInt(m[1], 16) : m[2]!.charCodeAt(0)));
    return decode(new Uint8Array(bytes)) ?? text;
  }
}

/** 이름에 쓸 수 없는 글자 */
export const FORBIDDEN = /[<>:"/\\|?*\x00-\x1f\x7f-\x9f]/g;

/** 맥에서 온 풀린 글자, 주소에 쓰는 글자, 잘못 읽은 옛 한글을 바로잡고 보이지 않는 글자를 뺀다. */
export function mend(text: string): string {
  const read = unescaped(text);
  const bytes = bytesOf(read);
  return ((bytes && decode(bytes)) ?? read)
    .normalize('NFC').replace(/[\u00a0\u2000-\u200a\u202f\u3000]/g, ' ').replace(/[\u200b-\u200f\u2060\ufeff]/g, '').replace(FORBIDDEN, ' ');
}

// ── 조각 ──────────────────────────────────────────────────────

/** 이름과 확장자. `.tar.gz`는 둘이 한 묶음이라, 가운데를 이름으로 보면 `자료 tar.gz`처럼 찢어진다. */
export function splitExt(name: string): [string, string] {
  const at = name.search(/(?<=.)\.tar\.[a-z\d]{1,4}$/i);
  return at < 0 ? splitName(name, false) : [name.slice(0, at), name.slice(at)];
}

/** `passport copy`는 여권 사본이고, 곁에 `passport`가 있으면 맥에서 복사한 것이다. */
const LOOSE = /[\s_]copy(?:\s?(\d+))?$/i;
/** 이름의 끝에 붙은 복사본 표시. 여러 번 붙기도 한다. ‘통장 사본’처럼 띄어 쓴 ‘사본’은 무슨 문서인지 말하는 것이다. */
const TAILS = [
  /\s*\((\d{1,3})\)$/, /\s*-\s*복사본(?:\s*\((\d+)\))?$/, /\s*의 사본(?:\s*\((\d+)\)|\s\d+)?$/, /[\s_-]+복사본\s?(\d*)$/, /\s*-\s*Copy(?:\s*\((\d+)\))?$/i, LOOSE,
];
const COPY_OF = /^(?:copy of|복사본)\s+/i;

function tailOf(text: string): Name['tail'] {
  let [from, number, loose] = [text.length, 0, true];
  for (let found = true; found;) {
    found = TAILS.some((re) => {
      const match = re.exec(text.slice(0, from));
      // 이름이 통째로 복사본 표시인 것은 그대로 둔다.
      if (!match || match.index === 0) return false;
      from = match.index;
      number = Math.max(number, Number(match[1] ?? 0) || 1);
      loose &&= re === LOOSE;
      return true;
    });
  }
  return number ? { from, to: text.length, number, loose } : null;
}

/** 폴더 이름에서 ‘ (2)’나 ‘ - 복사본’을 뗀 것 */
export function withoutCopy(text: string): string {
  const tail = tailOf(text);
  return tail ? text.slice(0, tail.from) : text;
}

const VERSION = /(?<![a-z\d])(?:version|ver|rev|v|버전)[ ._]?(\d{1,3})((?:\.\d{1,3})+)?(?![a-z\d]|\.\d)/i;

const STRONG = '(?:진짜|찐|진|최|정말|완전|really|real|true|very)';
const MARK = new RegExp(
  `^(?:(${STRONG}*(?:최종|final)*?)(?:(최종|마지막|final|fin|last|latest)[ _-]?(수정|편집|보완|rev|edit)?|(재|초|\\d차)?(수정|편집|보완|revised|edited|modified)[ _-]?(최종|final)?|(완성|완료|확정|마감))(?:본|안|판)?|(초안|draft|초본(?=\\d)))[ _-]?(\\d{0,2})$`, 'i');

/** 판을 뜻하는 말이면 얼마나 나중 것인지. 아무 표시도 없는 것은 1이다. */
function rankOf(word: string): number | null {
  const [all, strong, last, lastEdited, , edited, editedLast, done, draft, number] = MARK.exec(word) ?? [];
  if (all === undefined) return null;
  const more = Number(number || 0) / 100;
  if (draft) return 0 + more;
  if (done) return 4 + more;
  // ‘최종최종’처럼 거듭 적기도 한다.
  const times = (strong ?? '').match(new RegExp(`${STRONG}|최종|final`, 'gi'))?.length ?? 0;
  if (last) return 5 + (lastEdited ? 1 : 0) + times * 2 + more;
  return edited ? (editedLast ? 6 : 2) + times * 2 + more : null;
}

/** ‘보고서최종’처럼 붙여 쓴 것 */
const JOINED = new RegExp(`^(.*?[가-힣]{2})(${STRONG}*(?:최종)*?(?:최종|수정|완성|확정)(?:수정|최종)?(?:본|안|판)?\\d{0,2})$`, 'i');

const WORD = /[^\s_\-.,()[\]{}（）【】「」『』~+&]+/g;

/** ‘하루카페invoice’, ‘summer사진’처럼 한글과 영문이 붙은 자리 */
const SEAM = /(?<=[가-힣]{2})(?=[a-z]{2})|(?<=[a-z]{2})(?=[가-힣]{2})(?!에서|으로|까지|부터|에게|이나|하고)/gi;

/** 낱말과 자리. 날짜와 복사본 표시처럼 따로 읽은 자리는 건너뛴다. */
function wordsIn(text: string, taken: Span[]): (Span & { word: string })[] {
  return [...text.matchAll(WORD)].flatMap((match) => {
    let at = match.index;
    return match[0].split(SEAM).map((word) => ({ word, from: at, to: (at += word.length) }));
  })
    .filter(({ from, to }) => !taken.some((span) => from < span.to && to > span.from));
}

/** 앞에 적은 문서의 종류를 맨 뒤로 옮긴다. ‘견적서_카페하루 v2’를 ‘카페하루_견적서 v2’로. 옮길 것이 없으면 null */
export function kindLast({ text, words, spans }: Name, kind: string): string | null {
  const [first, last] = [spans[0], spans.at(-1)];
  if (!first || !last || first === last || words[0] !== kind) return null;
  const after = text.slice(first.to);
  const gap = /^_/.test(after) ? '_' : /^-/.test(after) ? '-' : ' ';
  // ‘견적서(카페하루)’처럼 나머지를 통째로 묶었으면 괄호도 뗀다.
  const [open, close] = [/^\s*[([{（【]/.exec(after)?.[0].length ?? 0, /^[)\]}）】]+/.exec(text.slice(last.to))?.[0].length ?? 0];
  const wraps = open > 0 && close === 1 && !/[([{（【)\]}）】]/.test(text.slice(first.to + open, last.to));
  const [end, rest] = [text.slice(0, wraps ? last.to : last.to + close), text.slice(last.to + close)];
  // ‘영수증 카페하루최종’처럼 뒤에 붙여 쓴 것과 이어지지 않게 띄운다.
  return without(`${end}${gap}${kind}${/^[\p{L}\p{N}]/u.test(rest) ? gap : ''}${rest}`, [{ from: first.from, to: first.to + (wraps ? open : 0) }], gap);
}

// ── 기계가 지은 이름 ──────────────────────────────────────────

/** 넷째 칸이 참이면 낱말로도 쓰는 이름이라, 때나 긴 번호가 함께 적혀 있어야 한다. `C2`나 `snow 1`은 사람이 지은 것이다. */
const MAKERS: [RegExp, Maker, string, true?][] = [
  [/^(?:kakaotalk|카카오톡|카톡)(?: ?(?:photo|video|사진|동영상|파일))?$/, 'chat', '카톡'],
  [/^(?:whatsapp|왓츠앱)(?: ?(?:image|video|audio|ptt))?$|^(?:img|vid|aud|ptt) wa$/, 'chat', '왓츠앱'],
  [/^(?:telegram|텔레그램)(?: ?(?:photo|video|image))?$/, 'chat', '텔레그램'],
  [/^(?:fb img|received|messenger)$/, 'chat', '페이스북', true],
  [/^(?:instagram|인스타그램|insta)$/, 'chat', '인스타그램'],
  [/^(?:snapchat|snow|line (?:p|movie|album))$/, 'chat', '메신저', true],
  [/^(?:screen ?shot|스크린 ?샷|화면 ?캡[처쳐]|캡[처쳐](?: ?화면)?|스크린 ?캡[처쳐]|snipaste|capture)(?<app> .+)?$/, 'capture', '화면 캡처'],
  [/^(?:screen ?record(?:ing|er)?|화면 ?(?:녹화|기록)|xrecorder)(?<app> .+)?$/, 'record', '화면 녹화'],
  [/^(?:scan(?:ned)?(?: ?(?:document|image|doc))?|스캔(?: ?(?:문서|이미지))?|camscanner|adobe scan|vflat)$/, 'scan', '스캔'],
  [/^(?:img|dsc[fn]?|pxl|mvimg|cimg|vid|mov|mvi|gopr|g[hxp]|dji|mah|mg|capture \d+)$/, 'photo', ''], [/^[pc]$/, 'photo', '', true],
];
/** 카메라와 메신저가 이름을 짓는 것 */
const MEDIA = new Set<ReturnType<typeof groupOf>>(['image', 'video', 'music']);
/** 무엇인지만 말하는 이름. 때가 함께 적혀 있으면 앱이 지은 것이고, 아니면 아무 뜻이 없는 이름이다. */
const PLAIN_MEDIA = /^(?:image|photo|picture|pic|video|(?<own>사진|이미지|그림|동영상|영상|녹음|음성))$/;
/** 사진 이름의 뒤에 카메라가 덧붙이는 말 */
const EXTRAS = /(?:^| )(?:ios|hdr|portrait|night|burst|cover|mp|top|edit(?:ed)?|e|\d{1,3})(?= |$)/g;

/** `rest`는 날짜와 복사본 표시를 뺀 나머지다. 사진도 소리도 아니면 ‘라인1’이나 ‘캡처 방법’은 그냥 낱말이고, 기계가 이름을 짓는 것은 스캔한 문서뿐이다. */
function madeBy(rest: string, dated: boolean, isMedia: boolean): Name['made'] {
  const plain = rest.toLowerCase().replace(/[\s_-]+/g, ' ').trim();
  // 이름이 날짜와 시각뿐이면 카메라가 지은 것이다.
  const bare = plain.replace(EXTRAS, ' ').replace(/\s+/g, ' ').trim();
  if (!bare) return dated ? { by: 'photo', label: '' } : null;
  // 아이폰에서 고친 사진은 번호 앞에 E가 붙는다.
  const words = bare.replace(/(?<=[a-z가-힣])\d{1,8}$| e?\d+(?= |$)/g, '').trim();
  const isLong = dated || /\d{4}/.test(bare);
  const media = isMedia && PLAIN_MEDIA.exec(words);
  if (media) return isLong ? { by: 'photo', label: media.groups!.own ?? '' } : null;
  for (const [re, by, label, loose] of MAKERS) {
    const match = (isMedia || by === 'scan') && (!loose || isLong) && re.exec(words);
    if (!match) continue;
    // 어느 앱을 찍은 것인지 적혀 있으면 적힌 그대로 남긴다.
    const app = match.groups?.app?.trim();
    const kept = app && rest.slice(rest.toLowerCase().lastIndexOf(app.split(' ')[0]!)).replaceAll('_', ' ').trim();
    return { by, label: [label, kept].filter(Boolean).join(' ') };
  }
  return null;
}

const BLANK = new Set(`
  문서 새문서 빈문서 새텍스트문서 새워드문서 새엑셀문서 새한글문서 새한컴오피스한글문서 새microsoftword문서 새microsoftexcel워크시트
  새microsoftpowerpoint프레젠테이션 새microsoftpowerpoint프리젠테이션 새한컴오피스한셀통합문서 새한컴오피스한쇼프레젠테이션 새서식있는텍스트
  새비트맵이미지 새압축zip폴더 통합문서 새통합문서 새워크시트 프레젠테이션 새프레젠테이션 프리젠테이션 제목없음 제목없는문서 제목없는프레젠테이션
  제목없는스프레드시트 무제 이름없음 파일 새파일 첨부 첨부파일 다운로드 임시 임시파일 테스트 연습 스캔 그림 이미지 사진 녹음 새로운녹음 음성 동영상 비디오
  document newdocument newtextdocument newworddocument newmicrosoftworddocument newmicrosoftexcelworksheet newmicrosoftpowerpointpresentation
  doc book workbook sheet spreadsheet presentation slides untitled untitleddocument untitledpresentation untitledspreadsheet noname unnamed unknown
  file download downloadfile attachment image img photo picture print output export temp tmp test new asdf asdfasdf qwer qwerty zxcv abc aaa pdf
  scan scanneddocument voice recording audio video clip clipboard
`.trim().split(/\s+/));

/** 뜻 없는 이름인지. 아무렇게나 친 것과, 서버가 붙인 긴 번호도 들어간다. */
function isBlank(rest: string): boolean {
  const plain = rest.toLowerCase().replace(/[\s_\-.,()[\]]+/g, '');
  const letters = plain.replace(/\d+$/, '');
  if (!plain) return false;
  return BLANK.has(letters) || BLANK.has(plain)
    || /^[ㄱ-ㅎㅏ-ㅣ]+\d*$/.test(plain) || /^(.)\1{1,}$/.test(plain) && !/^\d+$/.test(plain)
    || /^\d{9,}$/.test(plain) || (/^[\da-f]{12,}$/.test(plain) && /\d/.test(plain) && /[a-f]/.test(plain))
    || (/^[\da-z]{20,}$/.test(plain) && /\d.*[a-z].*\d|[a-z].*\d.*[a-z].*\d/.test(plain));
}

/** 밀리초나 초로 적은 때. 인터넷에서 받은 사진의 이름에 흔하다. */
function sinceEpoch(rest: string): number | null {
  const digits = /(?<!\d)(1[2-9]\d{8}|1[2-9]\d{11})(?!\d)/.exec(rest)?.[1];
  return digits ? Number(digits) * (digits.length === 10 ? 1000 : 1) : null;
}

/** `near`는 파일을 고친 때다. 연도가 빠진 날짜를 읽을 때 쓴다. */
export function readName(name: string, near: number): Name & { epoch: number | null } {
  const [stem, ext] = splitExt(name);
  const mended = mend(stem);
  const text = mended.trim() || stem;
  const tail = tailOf(text);
  const body = tail ? text.slice(0, tail.from) : text;
  const front = COPY_OF.exec(body)?.[0].length ?? 0;
  const found = findDay(body, near);
  const day = found === 'many' ? null : found;
  const taken: Span[] = [...(tail ? [tail] : []), ...(front ? [{ from: 0, to: front }] : []), ...(day ? [day] : [])];

  const v = VERSION.exec(body);
  const version = v && !taken.some((span) => v.index < span.to && v.index + v[0].length > span.from)
    ? { from: v.index, to: v.index + v[0].length, number: Number(v[1]), fine: v[2] !== undefined } : null;
  if (version) taken.push(version);

  const marks: Name['marks'] = [];
  const words: string[] = [];
  const spans: Span[] = [];
  for (const { word, from, to } of wordsIn(text, taken)) {
    const rank = rankOf(word);
    const [, head, end] = rank === null ? (JOINED.exec(word) ?? []) : [];
    if (rank !== null) marks.push({ from, to, rank });
    else if (head !== undefined && rankOf(end!) !== null) {
      marks.push({ from: from + head.length, to, rank: rankOf(end!)! });
      words.push(head);
      spans.push({ from, to: from + head.length });
    } else {
      words.push(word);
      spans.push({ from, to });
    }
  }
  const rest = without(body, day ? [day] : [], ' ');
  const made = madeBy(rest, day?.time !== undefined, MEDIA.has(groupOf(name)));
  return {
    text, ext, day, version, marks, tail: tail ?? (front ? { from: 0, to: front, number: 1, loose: false } : null), made, words, spans,
    mended: text !== stem.normalize('NFC') || stem !== stem.normalize('NFC'),
    blank: !made && !version && isBlank(rest), epoch: made || isBlank(rest) ? sinceEpoch(rest) : null,
  };
}

// ── 다시 짓기 ─────────────────────────────────────────────────

/** 이 자리들을 빼고, 빠진 자리에 남은 괄호와 줄표를 치운다. `gap`이 null이면 그 자리에 쓰던 것으로 잇는다. */
export function without(text: string, spans: Span[], gap: Gap | null): string {
  if (!spans.length) return text;
  const joint = (run: string) => `\0${gap ?? (run.includes('_') ? '_' : /\s/.test(run) ? ' ' : run.includes('-') ? '-' : ownGap(text) ?? ' ')}`;
  let [out, at] = ['', 0];
  for (const { from, to } of [...spans].sort((a, b) => a.from - b.from)) {
    out += `${text.slice(at, Math.max(from, at))}\0`;
    at = Math.max(at, to);
  }
  return (out + text.slice(at))
    .replace(/[([{（【]\s*(?:\0[\s\0.,_-]*)+[)\]}）】]/g, '\0')
    .replace(/[\s_.,~+-]*(?:\0[\s_.,~+-]*)+/g, joint)
    .replace(/^\0.|\0.$|(?<=[([{（【])\0.|\0.(?=[)\]}）】])/g, '').replaceAll('\0', '');
}

/** 낱말 사이를 고른 것으로 맞춘다. 낱말 안의 붙임표(`e-ticket`)는 그대로 둔다. 고른 것이 없으면 겹친 칸만 줄인다. */
export function spaced(text: string, gap: Gap | null): string {
  const trimmed = text.replace(/^[\s_]+|[\s_]+$/g, '');
  if (gap === null) return trimmed.replace(/[\s_]{2,}/g, (run) => (run.includes('_') ? '_' : ' '));
  return gap === ' ' ? trimmed.replace(/[\s_]+/g, ' ') : trimmed.replace(/\s+-\s+|[\s_]+/g, gap);
}

export interface Making {
  title: string;
  day?: Day & { time?: string; turn?: number };
  version?: string;
  /** 판의 번호를 제목에 잇는 글자. 없으면 날짜와 같다. */
  joint?: Gap;
  /** 고른 것 대신 날짜를 이을 글자. 띄어쓰기를 맞추지 않기로 했으면 그 이름에 쓰던 것이다. */
  gap?: Gap;
}

const ONLY_NUMBER = /^\d+$/;

/** 고른 모양대로 잇는다. */
export function writeName({ title, day, version, joint, gap: own }: Making, { shape, place, gap: chosen }: Style): string {
  const gap = own ?? chosen;
  const time = day?.time && `${gap}${day.time}${day.turn ? `-${day.turn}` : ''}`;
  const date = day && `${writeDay(day, shape)}${time ?? ''}`;
  // 번호만 남은 이름은 날짜를 뒤에 두면 ‘2 20260206’처럼 알아보기 어렵다.
  const isFront = place === 'front' || ONLY_NUMBER.test(title);
  const head = (isFront ? [date, title] : [title, date]).filter(Boolean).join(gap);
  return [head, version].filter(Boolean).join(date && !isFront ? gap : (joint ?? gap));
}

/** 이 이름의 날짜가 이미 고른 모양과 자리에 있는지 */
export const fits = ({ text, day, tail, version, marks }: Name, { shape, place }: Style): boolean => {
  if (!day) return true;
  const written = text.slice(day.from, day.to);
  const right = written === writeDay(day, shape) || (day.time !== undefined && day.shape === shape);
  // 판과 복사본 표시는 날짜보다 뒤에 온다.
  const ends = [tail?.from ?? text.length, version?.from, ...marks.map((mark) => mark.from)].filter((at) => at !== undefined);
  return right && (place === 'front' ? day.from === 0 : ends.some((end) => /^[\s_()[\]-]*$/.test(text.slice(day.to, end)) && day.to <= end));
};

// ── 가장 많이 쓴 모양 ─────────────────────────────────────────

/** 모두 같거나, 세 개가 넘고 열에 여섯이 넘어야 그 폴더의 모양으로 본다. 섞어 쓰고 있었으면 권하는 모양이 낫다. */
function winner<T extends string>(votes: T[], plain: T): T {
  const counts = new Map<T, number>();
  for (const vote of votes) counts.set(vote, (counts.get(vote) ?? 0) + 1);
  const [best, most] = [...counts].reduce((a, b) => (b[1] > a[1] ? b : a), [plain, 0]);
  return most === votes.length || (most >= 3 && most / votes.length >= 0.6) ? best : plain;
}

/** 이 글들의 낱말 사이에 쓴 것. 섞어 썼으면 ‘mixed’, 낱말이 하나씩뿐이면 null */
function gapsIn(pieces: string[]): Gap | 'mixed' | null {
  const has = (re: RegExp) => pieces.some((piece) => re.test(piece));
  const used: Gap[] = [...(has(/[^\s_]\s+[^\s_-]/) ? [' ' as const] : []), ...(has(/[^\s_]_[^\s_]/) ? ['_' as const] : [])];
  if (!used.length) return has(/[^\s_\d-]-[^\s_\d-]/) ? '-' : null;
  return used.length > 1 ? 'mixed' : used[0]!;
}
const single = (gap: Gap | 'mixed' | null): Gap | null => (gap === 'mixed' ? null : gap);
/** 한 가지로만 썼으면 그것 */
const ownGap = (text: string) => single(gapsIn([text]));

/** 제목의 낱말 사이에 쓴 것. 날짜와 판, 이름을 여는 프로젝트 이름의 곁은 제목이 아니라서 보지 않는다. */
export function innerOf({ text, day, version, marks, tail }: Name, lead: Span | null = null): Gap | 'mixed' | null {
  // ‘봄 이벤트_기획안’에서 ‘봄 이벤트’의 안쪽은 본다.
  const pieces = lead ? [text.slice(lead.from, lead.to)] : [];
  let at = 0;
  for (const { from, to } of [day, version, tail, lead, ...marks].filter((span) => span !== null).sort((a, b) => a.from - b.from)) {
    pieces.push(text.slice(at, Math.max(at, from)));
    at = Math.max(at, to);
  }
  return gapsIn([...pieces, text.slice(at)]);
}

const isGap = (char: string | undefined): char is Gap => char === ' ' || char === '_' || char === '-';
/** 판의 번호나 ‘최종’ 바로 앞에 쓴 것 */
export const besideVersion = ({ text, version, marks }: Name): Gap | null => {
  const [span] = version ? [version] : marks;
  const char = span && text[span.from - 1];
  return isGap(char) ? char : null;
};

/** 날짜의 바로 곁에 쓴 것. `20261203_142233`처럼 때뿐인 이름이면 날짜와 시각 사이다. */
export const besideDay = ({ text, day }: Name): Gap | null => {
  const char = day ? (day.from === 0 ? text[day.to] ?? /(?<=\d)[ _-](?=\d{6})/.exec(text)?.[0] : text[day.from - 1]) : undefined;
  return isGap(char) ? char : null;
};

/** 가장 많은 것. 수가 같으면 `first`나 띄어 쓴 쪽이다. */
export function mostly(gaps: (Gap | null)[], first: Gap | null = null): Gap | null {
  const count = (gap: Gap) => gaps.filter((one) => one === gap).length;
  const [best] = ([' ', '_', '-'] as const).filter(count).sort((a, b) => count(b) - count(a) || Number(b === first) - Number(a === first));
  return best ?? null;
}

/** 여러 이름을 똑같이 여는 말의 자리. ‘카페 하루_견적서’와 ‘카페 하루_로고’에서 ‘카페 하루’다. */
function leadsIn(names: Name[]): Map<Name, Span> {
  const groups = new Map<string, Name[]>();
  for (const name of names) if (name.words.length > 1) groups.set(name.words[0]!.toLowerCase(), [...(groups.get(name.words[0]!.toLowerCase()) ?? []), name]);
  return new Map([...groups.values()].filter(({ length }) => length > 1).flatMap((group) => {
    let size = 1;
    while (group.every(({ words }) => words.length > size + 1 && words[size]!.toLowerCase() === group[0]!.words[size]!.toLowerCase())) size += 1;
    return group.map((name) => [name, { from: name.spans[0]!.from, to: name.spans[size - 1]!.to }] as const);
  }));
}

/**
 * 이름들에서 가장 많이 쓴 모양. 쓰던 모양이 없으면 권하는 모양(`PLAIN`)이다. 제목 안의 낱말 사이는 거의 한 가지로 써 왔을 때만 맞춘다.
 * `leads`면 이름을 프로젝트 이름으로 시작하게 하는 것이라, 쓰던 것이 없으면 ‘AI_기획안_20261203’처럼 짓는다.
 */
export function styleOf(names: Name[], leads = false): Style {
  const dated = names.filter(({ day, made }) => day && (!made || day.from === 0));
  const shapes = dated.flatMap(({ day }) => day!.shape ?? []);
  const own = names.filter(({ made, blank }) => !made && !blank);
  const places = dated.filter(({ made }) => !made).map(({ day }) => (day!.from === 0 ? 'front' as const : 'back' as const));
  const led = leads ? leadsIn(own) : new Map<Name, Span>();
  const inners = own.map((name) => innerOf(name, led.get(name))).filter((gap) => gap !== null);
  const inner = single(winner<Gap | 'mixed'>(inners, 'mixed'));
  return {
    shape: winner(shapes, PLAIN.shape), place: winner(places, leads ? 'back' : PLAIN.place), inner,
    gap: leads
      ? winner<Gap>([...[...led].map(([{ text }, { to }]) => text[to]), ...own.map(besideDay)].filter((char) => isGap(char ?? undefined)) as Gap[], '_')
      : mostly(own.map(besideDay), inner) ?? mostly(dated.map(besideDay), inner) ?? mostly(own.map(besideVersion)) ?? mostly(inners.map(single)) ?? PLAIN.gap,
  };
}
