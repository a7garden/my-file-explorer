/**
 * 말로 고치기. ‘영수증은 따로 모아 줘’ 같은 말을 정해 둔 부탁으로 알아들음
 * 엉뚱한 일을 하지 않도록, 모르는 말이 남으면 알아듳지 못한 것으로 침
 */

import { finalSound, object, quoted, topic, toward } from '../format';
import { FORM_SAYS, type Form } from './forms';
import { isKnownKind, measureOf } from './items';
import { patternOf, renaming, styled, unjoined } from './looks';
import type { Gap, Style } from './names';
import type { Split } from './place';
import type { Scope, Wish } from './plan';
import { isStill, NAMING, type Rule } from './rename';
import { pickOnly, WAYS, withWay } from './ways';

/** 줄로 남아 하나씩 거둘 수 있는 부탁 */
export type Ask =
  /** ‘회의’를 ‘미팅’으로. `to`가 비었으면 그 말을 뺌 */
  | { kind: 'swap'; from: string; to: string }
  /** `what`에 맞는 파일을 `folder`로 모음. `by`가 있으면 그 안에서 달이나 해로 나눔 */
  | { kind: 'collect'; what: string; folder: string; by?: 'month' | 'year' | 'event' }
  /** 같은 문서의 이전 버전을 `folder`에 따로 둠 */
  | { kind: 'older'; folder: string }
  | { kind: 'leave'; what: string }
  /** `what`은 프로젝트의 이름. 그 이름이 든 파일을 그 폴더로 모음 */
  | { kind: 'section'; what: string }
  /** 폴더 이름을 바꾸거나 다른 폴더에 합침. `to`가 비었으면 그 폴더를 만들지 않음 */
  | { kind: 'folder'; from: string; to: string };

/** 화면에 있는 칸을 바꾸는 부탁 */
interface Setting {
  /** 정리법을 고르는 것과 같음. 어울리는 이름의 짜임도 함께 켜짐 */
  split?: Split;
  scope?: Scope;
  deep?: boolean;
  stamp?: boolean;
  style?: Partial<Style>;
  /** 이름을 이 폴더에서 쓰던 모양으로 되돌림 */
  usual?: boolean;
  /** 이름의 짜임마다 할지 말지 */
  forms?: Partial<Record<Form, boolean>>;
  on?: Rule[];
  off?: Rule[];
}

/** 알아들은 것 */
interface Heard {
  asks: Ask[];
  set: Setting;
  /** 모두 거두고 처음으로 */
  reset: boolean;
}

// ── 문장 ──────────────────────────────────────────────────────

/** 따옴표 안의 빈칸과, 따옴표가 끝난 자리. 따옴표 안의 글자는 조사로 읽지 않음 */
const [HOLD, END] = ['\u0001', '\u0002'];
const QUOTED = /[‘'“"「『<]([^‘’'“”"「」『』<>]+)[’'”"」』>]/g;
const bare = (text: string) => text.replaceAll(HOLD, ' ').replaceAll(END, '').replace(/\s+/g, ' ').trim();

/** ‘해 줘’, ‘주세요’, ‘줄래?’를 떼고 띄어쓰기를 고르게 함 */
function plainly(text: string): string {
  let out = text.normalize('NFC').replace(QUOTED, (_, inner: string) => inner.trim().replace(/\s+/g, HOLD) + END).replace(/\s+/g, ' ');
  for (let before = ''; before !== out;) {
    before = out;
    out = out.replace(/[\s.!?~…,]+$/, '').replace(/(?:^|\s)(?:좀|제발|부탁(?:해|드려|합니다|드립니다)?요?)$/, '').replace(/(?<=[가-힣])(?:요|용)$/, '')
      .replace(/(?<=[가-힣])\s?(?:줘|주세|줄래|주라|주십시오|달라고|다오|줄 ?수 ?있(?:어|나|니|을까)|줬으면 ?(?:좋겠어|해)|주면 ?(?:좋겠어|돼))$/, '');
  }
  return out.replace(/^(?:그리고|그럼|또|혹시|이거|이것)\s/, '').trim();
}

/** 조사가 앞말의 받침에 맞는지. ‘가을 사진’의 ‘을’은 조사가 아님 */
function suits(word: string, particle: string): boolean {
  const last = word.at(-1)!;
  // 따옴표로 묶었으면 어디까지가 이름인지 분명함
  if (!/[가-힣]/.test(last)) return true;
  const { any, rieul } = finalSound(last);
  if (['을', '은', '과', '이랑', '이'].includes(particle)) return any;
  if (['를', '는', '와', '랑', '가'].includes(particle)) return !any;
  if (particle === '으로') return any && !rieul;
  if (particle === '로') return !any || rieul;
  return true;
}

function strip(word: string, particles: string[]): string | null {
  const found = particles.find((one) => word.length > one.length && word.endsWith(one) && suits(word.slice(0, -one.length), one));
  return found ? word.slice(0, -found.length) : null;
}

const OBJECT = ['을', '를', '은', '는', '만', '도'];
const TO = ['에다가', '에다', '으로', '로', '에'];

/** 이름에 쓰지 않고 문장을 잇는 데만 쓰는 말. 이런 말이 남았으면 잘못 나눈 것 */
const GRAMMAR = /(?:^| )(?:그|이|저|이런|그런|나머지|다|전부|모두|안|안에서?|그대로?|한|따로|같이|함께|있는|없는|큰|작은|새|빈|오래된|최근|똑같은|같은|중복된?|관련된?|[가-힣]*(?:두|빼|말|없애|만들|나누|모으|넣|옮기)고|[가-힣]+지)(?= |$)/;
/** 하나의 이름으로 읽히는지. 따옴표로 묶은 것은 무엇이든 이름 */
function isName(text: string): boolean {
  const words = text.split(' ').filter((word) => word && !word.endsWith(END));
  return bare(text) !== '' && !GRAMMAR.test(words.join(' ')) && (text.split(' ').length === 1 || !words.some((word) => strip(word, ['은', '는', '을', '를', '에서', '으로', '로', '까지'])));
}

/**
 * 문장을 조사에서 둘로 나눔. ‘가을 사진을 여행으로’는 ‘가을 사진’과 ‘여행으로’
 * 뒤에 있는 조사부터 보고, 앞뒤가 모두 이름으로 읽히는 것을 고름
 */
function cut(text: string, particles: string[], read = (rest: string) => rest): [string, string] | null {
  const words = text.split(' ');
  const cuts: [string, string][] = [];
  for (let at = words.length - 2; at >= 0; at -= 1) {
    const word = strip(words[at]!, particles);
    if (word) cuts.push([[...words.slice(0, at), word].join(' '), words.slice(at + 1).join(' ')]);
  }
  // 모두 붙여 쓰기도 함
  if (words.length === 1) {
    for (let at = text.length - 2; at > 0; at -= 1) {
      const word = strip(text.slice(0, at + 1), particles);
      if (word) cuts.push([word, text.slice(at + 1)]);
    }
  }
  return cuts.find(([head, tail]) => isName(head) && isName(read(tail))) ?? null;
}

/** 문장 끝의 말을 뗀 나머지. 그 말로 끝나지 않으면 null */
const before = (text: string, ending: string) => new RegExp(`^(.*?)\\s*(?:${ending})$`).exec(text)?.[1] ?? null;

/** 뜻을 바꾸지 않는 말 */
const FILLER = /^(?:다|모두|전부|전체|모든|그냥|싹|좀|이|그|저|여기|이거|것|거|파일|파일들|폴더|폴더들|이름|폴더로|폴더에|깔끔하게|깨끗하게|보기|좋게|알맞게|새로|다시)(?:[을를은는도만의]|들을?)?$/;
const isFiller = (text: string) => text.split(' ').every((word) => !word || FILLER.test(word));

const SPLIT = '(?:나눠|묶어)서 ?(?:모아|정리(?:해)?|넣어|담아)|나눠|나누어|나누기|나누자|나눌래|분류(?:해|하기|하자)?|구분(?:해|하기)?|정리(?:해|하기|하자)?|묶어|묶기|모아|모으기|담아|넣어|해|만들어';
const GATHER = '모아|모으기|모으자|묶어|묶기|묶자|정리(?:해|하기|하자)?|분류(?:해|하기)?|분리(?:해|하기)?|담아|담기|나눠|두기|둬|빼|빼기|빼 ?둬|합쳐|해';
const PUT = '넣어|넣기|넣자|옮겨|옮기기|옮기자|이동(?:해|하기|시켜)?|보내|보내기|담아|담기|모아|모으기|묶어|정리(?:해|하기)?|합쳐|합치기|가게 ?해';
const DO = '정리(?:해|하기)?|고쳐|고치기|바꿔|바꾸기|맞춰|맞추기|통일(?:해|하기|시켜)?|합쳐|줄여|지어|처리(?:해)?|(?:다시 ?)?(?:켜|켜기)';
const CHANGE = '바꿔|바꾸어|바꾸기|바꾸자|변경(?:해|하기)?|고쳐|고치기|수정(?:해|하기)?|통일(?:해|하기|시켜)?|맞춰|맞추기|적어|적기|써|쓰기|표시(?:해|하기)?|표기(?:해|하기)?|해|하기';
const DROP = '빼|빼기|빼자|빼 ?버려|지워|지우기|없애|없애기|제거(?:해|하기)?|삭제(?:해|하기)?|떼|떼기|떼어';
const REST = '(?: ?(?:(?:다|전부|모두|나머지(?:만|는|를)?) ?)?(?:정리(?:해)?|나눠|해)?)?';
const LEAVE = `그대로(?: ?(?:둬|두기|놔 ?둬|해))?|(?:건드리|건들|바꾸|옮기|정리하|지우|없애|떼|고치|맞추|붙이|만들|나누|합치|모으|묶|하)지 ?(?:마(?:라|세)?|말고${REST})|놔 ?둬|내버려 ?둬|냅둬|제외(?:해|하고|하기)?${REST}|(?:빼|말|빼놓|제외하)고${REST}`;

/** ‘영수증이랑 계약서’를 둘로 나누고, 뜻을 더하지 않는 말을 뗌 */
function things(text: string): string[] {
  const list: string[] = [];
  let word = '';
  for (const part of text.replace(/[,·/]/g, ' , ').split(' ').filter(Boolean)) {
    if (['그리고', '및', '하고', ',', '또는'].includes(part)) {
      if (word) list.push(word);
      word = '';
      continue;
    }
    const joined = strip(part, ['이랑', '랑', '하고', '와', '과']);
    word = [word, joined ?? part].filter(Boolean).join(' ');
    if (joined) {
      list.push(word);
      word = '';
    }
  }
  return [...list, word].map((one) => bare(one.replace(/^(?:모든|전부|모두|다른)\s/, '')
    .replace(/(?:이|가)?\s?(?:들어 ?간|들어 ?있는|포함된|적힌|붙은|라고 ?된|이라고 ?된)(?= |$)/, '').replace(/\s?(?:파일들?|것들?|거|들)$/, '').trim() || one)).filter(Boolean);
}

/** ‘회의라는 말을’은 ‘회의’를 따옴표로 묶은 것과 같음 */
const quoting = (text: string) => text.replace(/^(.+?)(?:이라는|라는) ?(?:말|글자|낱말|단어)(?=[을를은는] )/, (_, word: string) => word.replaceAll(' ', HOLD) + END);

const found = (more: Partial<Heard>): Heard => ({ asks: [], set: {}, reset: false, ...more });
const asked = (asks: Ask[]) => (asks.length && asks.every((ask) => Object.values(ask).every((value) => value.length <= 40)) ? found({ asks }) : null);
/** 모을 폴더의 이름을 말하지 않았으면 부른 말로 지음 */
const folderOf = (what: string) => ({ age: '오래된 파일', size: '큰 파일' })[measureOf(what)!] ?? (/^(?:압축|설치)$/.test(what) ? `${what} 파일` : what);
const collected = (what: string, folder?: string) => (isName(what) ? asked(things(what).map((one) => ({ kind: 'collect', what: one, folder: folder ?? folderOf(one) }))) : null);

// ── 하나씩 ────────────────────────────────────────────────────

const RESET = /^(?:다|모두|전부)? ?(?:원래(?:대로|\s?상태로|\s?추천대로)|처음(?:부터|으로|처럼|\s?상태로)|초기화|리셋|되돌려|취소)(?: ?(?:돌려|되돌려|돌아가|다시|해|하기|시작(?:해)?|놔|놓기))*$/;

function scoped(text: string): Heard | null {
  if (!/폴더|꺼내|흩어진|여기/.test(text)) return null;
  if (/꺼내(?:서|고)?(?: ?(?:다시 ?)?(?:나눠|정리(?:해)?|분류(?:해)?))?$/.test(text)) return found({ set: { scope: 'all' } });
  if (/^(?:하위|안쪽|속) ?폴더(?:는|들은|는요)? ?(?:그대로(?: ?둬)?|빼(?:고(?: 정리(?:해)?)?)?|제외(?:해)?|건드리지 ?마|말고)$|^(?:흩어진|여기 ?있는|바깥에? ?있는) ?(?:것|거|파일들?)만(?: ?(?:정리(?:해)?|해))?$/.test(text)) return found({ set: { scope: 'here' } });
  return /^안에 ?있는 ?폴더(?:까지|도)(?: ?(?:맞춰|정리(?:해)?|바꿔|해))?$|^(?:하위|안쪽|속) ?폴더(?:에 ?(?:있는|든|들어 ?있는))? ?(?:것|거|파일들?|이름)?(?:들)?(?:까지|도|포함(?:해서?)?)(?: ?(?:다|모두|전부|같이|함께))?(?: ?(?:맞춰|정리(?:해)?|바꿔|고쳐|해|포함(?:해)?))?$|^폴더 ?안(?:에)? ?(?:있는|든)? ?(?:것|거|파일들?)?(?:까지|도)(?: ?(?:다|모두|전부))?(?: ?(?:맞춰|정리(?:해)?|바꿔|해))?$/
    .test(text) ? found({ set: { scope: 'names' } }) : null;
}

const LAYERED = [
  /^(?:폴더|그) ?(?:안|속)에(?:서|다)? ?(?:폴더(?:를|도)? ?)?(?:또|다시|한 ?번 ?더|더)(?: ?폴더(?:를|도)?)? ?(?:나눠|나누어|만들어|분류(?:해)?)$/,
  /^폴더 ?(?:안|속)에 ?폴더(?:를|도)?(?: ?(?:또|더|다시))? ?(?:나눠|만들어)$/, /^(?:더 ?)?(?:잘게|세세하게|촘촘하게|꼼꼼하게) ?(?:나눠|분류(?:해)?|정리(?:해)?)$/,
  /^(?:많으면|많이 ?모이면) ?(?:그 ?안에서? ?)?(?:또|더|다시) ?(?:나눠|나누기|만들어)$/,
];
const FLAT = [
  /^(?:폴더(?:는|를)? ?)?한 ?(?:겹|단계|층)(?:으로)?만(?: ?(?:나눠|만들어|해))?$/, /^(?:폴더 ?안에(?:서|는)? ?)?(?:폴더(?:를|는)? ?)?(?:또|더|다시) ?(?:폴더(?:를|는)? ?)?(?:만들지|나누지) ?(?:마|말아|말고|않게 ?해)$/,
  /^폴더 ?안에(?:는)? ?폴더(?:를|는)? ?(?:만들지|두지) ?(?:마|말아|말고|않게 ?해)$/, /^(?=많이|그|폴더|안|속)(?:많이 ?모여도 ?)?(?:(?:(?:그|폴더) ?)?(?:안|속)에서(?:는)? ?)?(?:(?:또|더|다시) ?)?나누지 ?(?:마|말아|않게 ?해)$/,
];

/** ‘폴더 안에 또 나눠 줘’, ‘한 겹으로만 나눠 줘’ */
function layered(text: string): Heard | null {
  const deep = LAYERED.some((re) => re.test(text));
  return deep || FLAT.some((re) => re.test(text)) ? found({ set: { deep } }) : null;
}

const CALLED: [string, readonly Rule[]][] = [
  ['(?:이름이? ?)?(?:똑같은|같은|중복된?|나뉜|겹치는) ?(?:이름의? ?)?폴더', ['merge']], ['(?:똑같은|같은|중복된?|중복) ?(?:파일|것|거)?', ['same']], ['빈 ?폴더', ['empty']], ['겹친 ?폴더', ['nested']], ['(?:뜻|의미) ?없는 ?폴더(?: ?이름)?|(?:새 ?)?폴더 ?이름', ['vague']],
  ['복사본 ?표시', ['copy']], ['복사본', ['copy', 'same']], ['(?:판|버전)(?: ?(?:번호|표시|이름))?|고친 ?차례|(?:최종|수정)(?:본|판)?을 ?(?:v ?\\d*|번호|버전)(?:으)?로', ['version']], ['(?:사진|카메라) ?이름|찍은 ?(?:때|날짜)', ['camera']], ['깨진 ?(?:글자|이름)', ['mend']],
  ['문서 ?첫 ?줄|첫 ?줄', ['title']], ['날짜(?: ?(?:모양|형식))?', ['date']], ['띄어쓰기', ['gap']], ['(?:파일 ?)?이름(?: ?규칙)?', NAMING],
];

function ruled(text: string): Heard | null {
  for (const [names, rules] of CALLED) {
    const [, rest] = new RegExp(`^(?:${names})(?:[은는을를도]|들은)? ?(.+)$`).exec(text) ?? [];
    if (!rest) continue;
    // 날짜와 띄어쓰기를 없애 달라는 말은 할 수 없는 부탁
    if (new RegExp(`^(?:${DO}${/date|gap/.test(rules[0]!) ? '' : `|${DROP}`})$`).test(rest)) return found({ set: { on: [...rules] } });
    // ‘날짜 붙이지 마’는 날짜가 없는 이름을 두라는 말
    if (rules[0] === 'date' && /^(?:붙이|넣|적)지 ?마(?:라|세)?$/.test(rest)) return found({ set: { stamp: false } });
    if (new RegExp(`^(?:${LEAVE}|꺼|끄기)$`).test(rest) && !/고(?: |$)/.test(rest)) return found({ set: { off: [...rules] } });
  }
  return null;
}

/** 고른 모양으로 적은 본보기 */
const SAMPLES: [RegExp, Style['shape']][] = [
  [/(?:19|20)\d\d-\d\d-\d\d|yyyy-mm-dd/i, 'dash'], [/(?:19|20)\d\d\.\d\d\.\d\d|yyyy\.mm\.dd/i, 'dot'], [/(?<!\d)(?:19|20)\d{6}(?!\d)|yyyymmdd|(?:여덟|8) ?(?:자리|글자)|숫자만/i, 'plain'],
  [/(?<!\d)\d{6}(?!\d)|yymmdd|(?:여섯|6) ?(?:자리|글자)|짧게/i, 'short'], [/\d{2,4}년 ?\d{1,2}월(?: ?\d{1,2}일)?|년 ?월 ?일|한글로/, 'korean'], [/점으로|점 ?찍어/, 'dot'], [/(?:붙임표|하이픈)으로/, 'dash'],
];

/** 이름 규칙을 그대로 적은 모양. ‘20261203_제목으로 지어 줘’, ‘제목_날짜로’ */
function patterned(text: string): Heard | null {
  const named = /^(?:파일 ?)?이름(?:은|을|도)? /;
  const rest = text.replace(named, '').replace(new RegExp(` ?(?:${CHANGE}|지어|짓기)$`), '').replace(/(?: ?(?:모양|형식|규칙))? ?(?:으로|로|처럼|대로)?$/, '');
  // ‘이름은’ 없이 ‘하던 대로’라고만 하면 폴더를 나누는 말
  const isNaming = named.test(text) && /^(?:(?:지금까지|원래|늘) ?)?하던$|^(?:지금(?: ?까지)?|평소)$/.test(rest);
  if (isNaming || /^(?:원래 ?)?(?:쓰던|적던)$/.test(rest)) return found({ set: { usual: true } });
  const [, front, before, after, back] = /^(?:(.+)([ _-])(?:제목|이름|파일명)|(?:제목|이름|파일명)([ _-])(.+))$/.exec(rest) ?? [];
  const day = front ?? back;
  const shape = SAMPLES.find(([re]) => day && new RegExp(`^(?:${re.source})$`, 'i').test(day))?.[1];
  return shape || day === '날짜' ? found({ set: { style: { ...(shape ? { shape } : {}), place: front ? 'front' : 'back', gap: (before ?? after) as Gap } } }) : null;
}

function dated(said: string): Heard | null {
  // 붙일 수 있는 날짜는 고친 날뿐
  const text = said.replace(/(?:마지막(?:으로)? ?)?(?:고친|수정한|바꾼|저장한) ?(?:날짜|날|때)|수정 ?(?:날짜|일자|일)/, '날짜');
  if (!/날짜/.test(text) && !SAMPLES.some(([re]) => new RegExp(`^(?:${re.source}) ?(?:으로|로|처럼|형식으로|모양으로)`, 'i').test(text))) return null;
  const style: Partial<Style> = {};
  let rest = text;
  for (const [re, shape] of SAMPLES) {
    if (!style.shape && re.test(rest)) {
      style.shape = shape;
      rest = rest.replace(re, ' ');
    }
  }
  const place = /(?:맨 ?)?(앞|처음|뒤|끝)(?:쪽)?(?:에다?가?|으로|로)?/.exec(rest);
  if (place) {
    style.place = /[앞처]/.test(place[1]!) ? 'front' : 'back';
    rest = rest.replace(place[0], ' ');
  }
  // ‘날짜 붙여 줘’는 날짜가 없는 이름에 고친 날짜를 붙이라는 말
  const adds = /붙여|붙이기|넣어|넣기|추가(?:해|하기)?|달아/.test(rest);
  rest = rest.replace(new RegExp(`(?:이름(?:에|의)?|파일(?:에|들에)?)(?= |$)|(?:없는|안 ?적힌) ?(?:것|거|이름|파일)?(?:에도?|에다|도)?|(?:없으면|없을 ?때(?:는|만)?)|날짜(?:들)?[을를은는도가]?|형식|모양|표기|(?:으로|로|처럼|에|을|를|은|는)(?= |$)|붙여|붙이기|넣어|넣기|추가(?:해|하기)?|달아|옮겨|오게|두기|둬|${CHANGE}`, 'g'), ' ');
  if (!isFiller(rest.replace(/\s+/g, ' ').trim())) return null;
  const stamp = adds && (!style.shape || !!place);
  if (!style.shape && !style.place && !stamp) return null;
  return found({ set: { ...(Object.keys(style).length ? { style } : {}), ...(stamp ? { stamp } : {}) } });
}

const GAPS: [RegExp, Gap][] = [[/밑줄|언더 ?바|언더 ?스코어|_/g, '_'], [/붙임표|하이픈|대시|줄표|(?<= |^)-(?=$| |으로|로)/g, '-'], [/띄어 ?쓰기|빈 ?칸|공백|스페이스|띄어서?/g, ' ']];

function gapped(text: string): Heard | null {
  const at = GAPS.flatMap(([re, gap]) => [...text.matchAll(re)].map((match) => ({ gap, from: match.index, to: match.index + match[0].length }))).sort((a, b) => a.from - b.from);
  if (!at.length) return null;
  let rest = text;
  for (const { from, to } of at.toReversed()) rest = `${rest.slice(0, from)} ${rest.slice(to)}`;
  rest = rest.replace(new RegExp(`(?:낱말|단어|글자) ?사이(?:는|를|에|마다)?|말고|대신(?:에)?|(?:^| )(?:으로|로|에|을|를|은|는)(?= |$)|${CHANGE}|${DROP}|넣어`, 'g'), ' ');
  if (!isFiller(rest.replace(/\s+/g, ' ').trim())) return null;
  const after = ({ to }: (typeof at)[number]) => text.slice(to);
  // ‘밑줄 없애 줘’는 밑줄을 칸으로 바꾸라는 말
  if (at.length === 1 && new RegExp(`^(?:[을를은는]|들을?)? ?(?:${DROP})$`).test(after(at[0]!))) return found({ set: { style: gapsOf(at[0]!.gap === ' ' ? '_' : ' ') } });
  const wanted = at.findLast((one) => /^(?:으로|로)/.test(after(one))) ?? at.findLast((one) => !/^ ?(?:말고|대신|[을를])/.test(after(one)));
  return wanted ? found({ set: { style: gapsOf(wanted.gap) } }) : null;
}
/** 낱말 사이를 고르면 날짜 옆도 같은 것으로 이음 */
const gapsOf = (gap: Gap): Partial<Style> => ({ gap, inner: gap });

const BY = '(?:별|대로|마다|끼리|에 ?따라)(?:로|으로)?';
const SPLITS: [RegExp, Split][] = [
  [new RegExp(`(?:(?:파일|문서)의? ?)?(?:확장자|형식|유형|타입|포맷)${BY}|파일 ?종류${BY}`), 'kind'], [new RegExp(`(?:(?:문서|서류)의? ?)?(?:종류|쓰임|용도)${BY}`), 'use'],
  [/(?:월|달|개월)(?:별|마다)(?:로)?|매월|매달/, 'month'], [/(?:연도|년도|년|해|연)(?:별|마다)(?:로)?|매년/, 'year'],
  [/(?:행사|이벤트|여행|사건)(?:별|마다)(?:로)?|(?:(?:이어서|같은 ?날) ?)?찍은 ?(?:것|날)?(?:끼리|마다|별로?)/, 'event'],
  [/(?:날짜|일자|시기|시간)(?:별|순|대로|마다|에 ?따라)(?:로|으로)?/, 'date'], [/(?:주제|내용|과목|일)(?:별|마다)(?:로)?/, 'topic'],
  [/(?:(?:지금까지|전에|원래|늘|평소) ?)?(?:하던|나누던|정리하던|나눠 ?온) ?대로|(?:지금(?: ?까지)?|평소) ?(?:처럼|대로)|관례(?:대로|로)?/, 'habit'], [/알아서|추천(?:대로|해)?|이름별(?:로)?|비슷한 ?것끼리/, 'auto'],
];

function divided(text: string): Heard | null {
  if (/^(?:새 ?)?폴더(?:는|를|은|로)? ?(?:(?:나누|만들|옮기|바꾸)지 ?마(?:라|세)?|그대로(?: ?둬)?)$|^(?:나누|옮기)지 ?마(?:라|세)?$|^이름만(?: ?(?:바꿔|고쳐|정리(?:해)?|맞춰|맞추기|해))?$|^나머지는? ?그대로(?: ?둬)?$/.test(text)) return found({ set: { split: 'keep' } });
  if (/^폴더만(?: ?(?:나눠|만들어|정리(?:해)?|해))?$/.test(text)) return found({ set: { off: [...NAMING] } });
  for (const [re, split] of SPLITS) {
    const match = re.exec(text);
    if (!match) continue;
    const [head, tail] = [text.slice(0, match.index).trim(), text.slice(match.index + match[0].length).trim()];
    // ‘이름은 지금처럼’은 나누는 말이 아님
    if (split === 'habit' && head.includes('이름')) return null;
    if (!isFiller(tail.replace(new RegExp(`(?:${SPLIT})$`), '').trim())) return null;
    // 행사마다 나누는 것은 사진뿐
    if (isFiller(head) || (split === 'event' && /^(?:사진|동영상|영상|사진(?:이랑|과|하고) ?(?:동)?영상)(?:들)?(?:은|는|을|를)?$/.test(head))) return found({ set: { split } });
    // ‘사진은 월별로 나눠 줘’
    const what = strip(head, OBJECT) ?? head;
    return isName(what) && (split === 'month' || split === 'year' || split === 'event') ? asked(things(what).map((one) => ({ kind: 'collect', what: one, folder: one, by: split }))) : null;
  }
  return null;
}

/** ‘보관’, ‘보관 폴더’, ‘보관 폴더 안’ */
const folderIn = (text: string) => bare(text.replace(/\s?폴더(?: ?안)?$/, ''));

const OLDER = '이전 버전';
/** ‘이전 버전은 따로 모아 줘’, ‘최신 버전만 남겨 줘’ */
function older(text: string): Heard | null {
  const [, rest] = /^(?:문서의? ?)?(?:(?:이전|옛날?|예전|지난|구) ?(?:판|버전|버젼)|최종 ?(?:아닌|말고) ?것)(?:들)?(?:은|는|을|를|만)? (.+)$/.exec(text) ?? [];
  if (rest) {
    if (new RegExp(`^따로(?: ?(?:${GATHER}))?$|^(?:모아|모으기|한 ?곳에 ?모아)$`).test(rest)) return asked([{ kind: 'older', folder: OLDER }]);
    const target = strip(before(rest, PUT) ?? rest, TO);
    return target && / ?폴더$|^[^ ]+$/.test(target) && isName(target.replace(/\s?폴더$/, '')) ? asked([{ kind: 'older', folder: folderIn(target) }]) : null;
  }
  return /^(?:가장 ?)?(?:최신|마지막|새|최종|최근) ?(?:판|버전|버젼|본|것|거)?만 ?(?:남겨|남기기|남기자|두기|둬|남기고 ?(?:나머지는? ?)?(?:따로(?: ?(?:모아|둬|빼|정리해))?|정리해))$/.test(text)
    ? asked([{ kind: 'older', folder: OLDER }]) : null;
}

function foldered(text: string): Heard | null {
  const at = /^(.+?)\s?폴더(?:들)?(?:의)?(?: ?이름)?(이랑|랑|하고|와|을|를|은|는|에|로)?(?: (.*))?$/.exec(text);
  if (!at || !isName(at[1]!)) return null;
  const [from, rest] = [bare(at[1]!), at[3] ?? ''];
  // ‘영수증 폴더로’, ‘영수증 폴더 만들어 줘’
  if (/^(?:만들어|만들기|만들자|새로 ?만들어|추가(?:해)?)$/.test(rest) || (/^[에로]$/.test(at[2] ?? '') && new RegExp(`^(?:${GATHER}|${PUT})?$`).test(rest))) return collected(at[1]!);
  if (new RegExp(`^(?:만들지 ?마(?:라|세)?|필요 ?없어|${DROP})$`).test(rest)) return asked([{ kind: 'folder', from, to: '' }]);
  const joined = before(rest, '합쳐|합치기|합치자');
  const to = joined ?? before(rest, CHANGE);
  if (!to) return null;
  const name = strip(to, [...TO, '이랑', '랑', '와', '과', '하고']) ?? (joined === null ? null : to);
  return name && isName(name.replace(/\s?폴더$/, '')) ? asked([{ kind: 'folder', from, to: folderIn(name) }]) : null;
}

function moved(text: string): Heard | null {
  const verb = before(text, PUT);
  const rest = verb ?? text;
  // ‘따로’와 ‘그대로’의 ‘로’는 조사가 아님
  const target = /(?:따로|그대로)$/.test(rest) ? null : (strip(rest, TO) ?? (/ 폴더$/.test(rest) ? rest : null));
  if (target) {
    // ‘지도는 지도 폴더로’의 ‘도’처럼 이름의 끝일 수도 있는 것은 나중에 봄
    const parts = cut(target, OBJECT.slice(0, 4), folderIn) ?? cut(target, OBJECT.slice(4), folderIn);
    const topical = parts && /[은는]$/.test(target.slice(0, target.length - parts[1].length).trim());
    if (!parts || (verb === null && !/폴더$/.test(target) && !topical) || /^(?:한 ?곳|앞|뒤)$/.test(folderIn(parts[1]))) return null;
    // ‘이름에 회의가 든 것은’의 ‘이름에’는 뜻을 더하지 않음
    return collected(parts[0].replace(/^이름에 /, ''), folderIn(parts[1]));
  }
  // ‘지출 폴더에 영수증도 넣어 줘’
  const turned = verb === null ? null : cut(rest, TO, (tail) => strip(tail, OBJECT) ?? tail);
  return turned && /폴더$/.test(turned[0]) ? collected(strip(turned[1], OBJECT) ?? turned[1], folderIn(turned[0])) : null;
}

function swapped(text: string): Heard | null {
  const verb = before(text, CHANGE);
  const rest = quoting((verb ?? text).replace(/^이름(?:에서|의|에 ?있는) /, ''));
  const [, from, to] = /^(.+?) ?(?:말고 |대신에? |→ ?|-> ?)(.+)$/.exec(rest) ?? [];
  if (from) {
    const [old, next] = [strip(from, ['은', '는', '을', '를']) ?? from, strip(to!, ['으로', '로', '을', '를']) ?? to!];
    return isName(old) && isName(next) ? asked([{ kind: 'swap', from: bare(old), to: bare(next) }]) : null;
  }
  const target = /그대로$/.test(rest) ? null : strip(rest, ['으로', '로']);
  const parts = target && cut(target, OBJECT.slice(0, 4));
  return parts ? asked([{ kind: 'swap', from: bare(parts[0]), to: bare(parts[1]) }]) : null;
}

/** 이름에서 골라 뺄 줄 모르는 것 */
const UNABLE = /^(?:날짜|시각|시간|연도|숫자|번호|괄호|영어|영문|한글|특수 ?문자|기호|이모지|이모티콘|확장자|공백|글자)$/;

function dropped(text: string): Heard | null {
  const rest = before(text, DROP);
  if (!rest || isFiller(rest)) return null;
  const inName = /^이름(?:에서|에 ?있는) /.test(rest);
  const word = rest.replace(/^이름(?:에서|에 ?있는) /, '').replace(/ ?(?:이라는|라는)? ?(?:말|글자|낱말|단어|표시|문구|부분)(?:들)?[을를은는]?$/, '');
  const what = strip(word, OBJECT) ?? word;
  if (!isName(what) || UNABLE.test(what)) return null;
  if (word !== rest) return asked(things(what).map((from) => ({ kind: 'swap', from, to: '' })));
  const topical = strip(rest, ['은', '는']);
  const list = things(what);
  // 파일은 지우지 않음. ‘영수증은 지워 줘’를 그대로 두라는 말로 알아듣지도 않음
  if (!inName && !/(?:빼|빼기|빼자|제거해?|제거하기)$/.test(text) && list.every(isKnownKind)) return null;
  // ‘사진은 빼 줘’는 사진을 그대로 두라는 말, ‘최종을 빼 줘’는 이름에서 그 말을 빼라는 말
  return asked(list.map((one) => (!inName && (topical || isKnownKind(one)) ? { kind: 'leave', what: one } : { kind: 'swap', from: one, to: '' })));
}

function left(text: string): Heard | null {
  const rest = before(text, LEAVE);
  const what = rest && (strip(rest, OBJECT) ?? rest);
  return what && !isFiller(what) && isName(what) ? asked(things(what).map((one) => ({ kind: 'leave', what: one }))) : null;
}

function gathered(text: string): Heard | null {
  const rest = before(text, GATHER) ?? text;
  const apart = /^(.*?) ?(따로따로|따로|한 ?곳에|한 ?데|한 ?폴더(?:에|로)|같이|함께|끼리(?:만)?)$/.exec(rest);
  // ‘빼’와 ‘해’는 ‘따로’가 있을 때만 모으라는 말
  if (!apart && (rest === text || (/(?:빼|빼기|해|둬|두기)$/.test(text) && !/정리해$|분류해$|분리해$/.test(text)))) return null;
  const what = apart ? apart[1]! : rest;
  const all = strip(what, OBJECT) ?? what;
  if (isFiller(all) || !isName(all)) return null;
  const list = things(all);
  const isOne = list.length > 1 && (apart ? /같이|함께|한/.test(apart[2]!) : /합쳐$/.test(text));
  return collected(all, isOne ? list.join(', ') : undefined);
}

/** 사람마다 달리 부르는 말. 화면에는 모두 ‘프로젝트’라고 적음 */
const SECTION = '(?:프로젝트|사업|섹션|부문|부서|팀|분야|거래처|업체|협력사|고객사?|회사|클라이언트)';

const at = (where: string) => `(?:(?:파일 ?)?이름(?:의)? ?)?(?:맨 ?)?${where}(?:쪽)?(?:에다?가?|으로|로)`;
const FIT = '(?: ?(?:붙여|붙이기|적어|적기|넣어|넣기|써|쓰기|둬|두기|옮겨|옮기기|지어|짓기|해|하기|맞춰|맞추기|바꿔|바꾸기|통일(?:해|하기)?))?';
const UNFIT = ' ?(?:붙이|적|넣|쓰|두|옮기|짓|바꾸|맞추|하)지 ?마(?:라|세)?';
const [LEAD, KIND, TURN, SHOTS] = [`${SECTION} ?(?:이름|명)?[은는을를도]?`, '(?:(?:문서|서류)의? ?)?종류[은는을를도]?', '(?:차례|주차|차시|회차)(?: ?(?:번호|숫자))?[은는을를도]? ?(?:두|2) ?자리(?:로)?', '사진(?:들)?(?:의? ?이름)?[은는을를에도]? ?(?:폴더 ?이름(?:과|이랑|하고) ?)?(?:차례대로 ?)?번호(?:를|로)?'];
/** 고르는 칸이 없는 이름의 짜임. 하라는 말과 하지 말라는 말 */
const FORMED: [Form, on: string, off: string][] = [
  ['lead', `(?:${LEAD} ?${at('앞')}|${at('앞')} ?${LEAD})${FIT}`, `(?:${at('앞')} ?)?${LEAD} ?(?:${at('앞')})?(?:${UNFIT}| ?(?:빼|떼))`],
  ['kind', `(?:${KIND} ?${at('[뒤끝]')}|${at('[뒤끝]')} ?${KIND})${FIT}`, `(?:${KIND} ?${at('[뒤끝]')}|${at('[뒤끝]')} ?${KIND})${UNFIT}`],
  ['pad', `${TURN}${FIT}`, `${TURN}${UNFIT}`],
  ['serial', `${SHOTS}${FIT}`, `${SHOTS}${UNFIT}`],
];

function formedBy(text: string): Heard | null {
  for (const [form, ...says] of FORMED) {
    const turn = says.findIndex((one) => new RegExp(`^(?:${one})$`).test(text));
    if (turn >= 0) return found({ set: { forms: { [form]: turn === 0 } } });
  }
  return null;
}

/** ‘프로젝트별로 나눠 줘’, ‘프로젝트는 AI, 교육, 컨설팅’ */
function sectioned(text: string): Heard | null {
  if (new RegExp(`^(?:(?:폴더|파일)(?:들)?(?:를|을|은|는)? ?)?${SECTION}(?:별|마다)(?:로|대로)?(?: ?폴더(?:를|로)?)?(?: ?(?:${SPLIT}))?$`).test(text)) return found({ set: { split: 'section' } });
  const [, names] = new RegExp(`^(?:우리 ?)?${SECTION} ?(?:이름)?(?:은|는|이|이름은) (.+?)(?:(?:이 ?|가 ?)?있어|이야|야|이다|이고)?$`).exec(before(text, SPLIT) ?? text) ?? [];
  // ‘회사는 보관 폴더로’는 이름을 말해 주는 것이 아님
  if (!names || /폴더(?:로|에)?$/.test(names)) return null;
  const list = things(names);
  // 맨 끝에만 ‘컨설팅으로’처럼 조사가 붙음
  const last = list.at(-1);
  if (last) list[list.length - 1] = strip(last, ['으로', '로']) ?? last;
  return list.length && list.every((one) => isName(one) && one.length <= 16) ? { ...asked(list.map((what) => ({ kind: 'section', what })))!, set: { split: 'section' } } : null;
}

/** ‘문서 종류별 정리법으로’, ‘월별 정리법으로 바꿔 줘’ */
function wayed(text: string): Heard | null {
  const [, name] = new RegExp(`^(.+?) ?(?:정리법|정리 ?방법|정리 ?방식)(?:으로|로)?(?: ?(?:${DO}|해))?$`).exec(text) ?? [];
  const heard = name && (sectioned(name) ?? divided(name));
  return heard && heard.set.split ? heard : null;
}

const HEAR = [wayed, formedBy, sectioned, layered, scoped, older, ruled, patterned, dated, gapped, divided, foldered, moved, left, gathered, swapped, dropped];

function clause(text: string): Heard | null {
  const plain = plainly(text);
  if (!plain) return null;
  if (RESET.test(plain)) return found({ reset: true });
  for (const one of HEAR) {
    const heard = one(plain);
    if (heard) return heard;
    // ‘영수증을 종류별로’처럼 나누는 말은 알아도 할 수 없는 부탁이면 다른 뜻으로 넘겨짚지 않음
    if (one === divided && SPLITS.some(([re]) => re.test(plain))) return null;
  }
  return null;
}

/** 이어서 부탁한 말. ‘영수증은 따로 모으고 사진은 월별로 나눠 줘’ */
const JOINTS: [RegExp, string][] = [[/모으고|모아 ?주고/, '모아'], [/나누고|나눠 ?주고/, '나눠'], [/바꾸고|바꿔 ?주고/, '바꿔'], [/넣고|넣어 ?주고/, '넣어'], [/옮기고|옮겨 ?주고/, '옮겨'], [/그대로 두고/, '그대로 둬'], [/붙이고|붙여 ?주고/, '붙여'], [/적고|적어 ?주고/, '적어'], [/맞추고|맞춰 ?주고/, '맞춰'], [/하고(?= )/, '해']];

const AMOUNT = '(?:\\d+|한|두|세|네) ?(?:년|달|개월|주일|주|일)(?:이|간)? ?(?:넘은|넘게 지난|지난|이상 ?(?:된|지난))|\\d+(?:\\.\\d+)? ?(?:kb|mb|gb|킬로|메가|기가)(?:바이트)?(?:가|이|를|보다|이상)? ?(?:넘는|넘은|큰|이상인|인|작은|안 되는|이하인|미만인)';
const MEASURED = new RegExp(`(${AMOUNT}|오래된|큰)(?: ?(?:(것|거|파일)(?:들)?|([가-힣a-z]+?)))(?=(?:은|는|을|를|만|도) )`, 'gi');
/**
 * ‘1년 넘은 사진은 보관 폴더로’에서 ‘1년 넘은 사진’을 하나의 이름처럼 묶음
 * ‘오래된 것’은 한 해가 넘은 것, ‘큰 파일’은 100MB가 넘는 것
 */
const measuring = (text: string) => text.replace(MEASURED, (_, amount: string, thing: string | undefined, what: string | undefined) =>
  `‘${amount === '오래된' ? '1년 넘은' : amount === '큰' ? '100MB 넘는' : amount} ${thing ? '것' : what}’`);

const DATED_INSIDE = new RegExp(`(${SECTION}(?:별|마다)(?:로)?)(?: ?(?:폴더를? )?(?:나누고|나눠서?|나눈 ?(?:다음|뒤)에?|정리하고|정리해서|만들고|하고))?,? ?(?:그|각|각각|폴더)? ?(?:안|속)(?:에서?|에는|에다|은)? ?(?:또|다시)? ?(?:날짜|일자|월|달)(?:별|마다)(?:로)?(?: ?폴더(?:를|도)?)?(?: ?(?:또|다시))?`);

/** ‘연도별로 나누고 그 안에서 월별로’. 월별로 나누면 여러 해에 걸친 것은 해마다의 폴더 안에 들어감 */
const MONTHS_INSIDE = /(?:연도|년도|해|연|년)(?:별|마다)(?:로)?(?: ?(?:나누고|나눠서?|정리하고|정리해서|하고))?,? ?(?:(?:그|각|각각|폴더)? ?(?:안|속)(?:에서?|에는|에다|은)? ?)?(?:(?:또|다시) ?)?(?=(?:월|달)(?:별|마다))/;

/** 적은 말에서 부탁을 알아들음. 하나라도 모르는 말이 있으면 null */
export function hear(text: string, now = new Date()): Heard | null {
  const year = now.getFullYear();
  // 언제 다시 셈해도 같은 뜻이도록 ‘작년’은 그해로 적어 둠
  const said = text.replace(/작년|지난해/g, `${year - 1}년`).replace(/올해|금년/g, `${year}년`)
    .replace(/(?:지난|저번) ?달/g, () => {
      const month = new Date(year, now.getMonth() - 1, 1);
      return `${month.getFullYear()}년 ${month.getMonth() + 1}월`;
    }).replace(/이번 ?달/g, `${year}년 ${now.getMonth() + 1}월`);
  // 프로젝트별로 나누면 그 안은 늘 날짜로 나눔
  const dated = said.replace(DATED_INSIDE, '$1').replace(MONTHS_INSIDE, '');
  const known = dated.search(QUOTED) < 0 ? measuring(dated) : dated;
  let parts = known;
  for (const [re, to] of JOINTS) parts = parts.replace(new RegExp(`(?:${re.source}),?(?=\\s*\\S)`, 'g'), `${to}\n`);
  // 쉼표는 ‘영수증, 계약서’처럼 이름을 잇기도 함. 나눈 것이 모두 부탁일 때만 나눔
  for (const mark of [/\n|;|,/, /\n|;/]) {
    const list = parts.split(mark).map((part) => part.trim()).filter(Boolean);
    const all = list.length > 1 ? list.map(clause) : [];
    if (all.length && all.every((one) => one !== null)) {
      return found({
        asks: all.flatMap(({ asks }) => asks), reset: all.some(({ reset }) => reset),
        set: all.reduce<Setting>((sum, { set }) => ({
          ...sum, ...set, ...(sum.style || set.style ? { style: { ...sum.style, ...set.style } } : {}), ...(sum.off || set.off ? { off: [...new Set([...(sum.off ?? []), ...(set.off ?? [])])] } : {}),
          ...(sum.on || set.on ? { on: [...new Set([...(sum.on ?? []), ...(set.on ?? [])])] } : {}), ...(sum.forms || set.forms ? { forms: { ...sum.forms, ...set.forms } } : {}),
        }), {}),
      });
    }
  }
  return clause(known);
}

// ── 알아들은 뜻을 적기 ────────────────────────────────────────

const BY_SAYS = { month: '달', year: '해', event: '행사' };

/** 부탁 하나를 짧게. 줄로 남을 때도 이렇게 적음 */
export function sayAsk(ask: Ask): string {
  switch (ask.kind) {
    case 'swap': return ask.to ? `${quoted(ask.from, object)} ${quoted(ask.to, toward)}` : `이름에서 ‘${ask.from}’ 빼기`;
    case 'collect': return `${quoted(ask.what, topic)} ‘${ask.folder}’ 폴더로${ask.by ? `, ${BY_SAYS[ask.by]}마다 나눠` : ''}`;
    case 'older': return `최신 버전만 두고 나머지는 ‘${ask.folder}’ 폴더로`;
    case 'leave': return `${quoted(ask.what, topic)} 그대로`;
    case 'section': return `‘${ask.what}’ 프로젝트`;
    case 'folder': return ask.to ? `‘${ask.from}’ 폴더를 ${quoted(ask.to, toward)}` : `‘${ask.from}’ 폴더는 만들지 않기`;
  }
}

function saySplit(split: Split): string {
  switch (split) {
    case 'auto': case 'habit': return `${WAYS[split].label} 나누기`;
    case 'event': return '사진은 찍은 날끼리 나누기';
    case 'keep': return '폴더는 그대로 두고 이름만 맞추기';
    default: return `${WAYS[split].label}로 나누기`;
  }
}
export const SCOPE_SAYS: Record<Scope, string> = { here: '흩어진 파일만', names: '하위 폴더에 든 파일의 이름까지', all: '하위 폴더에 든 것도 꺼내서 다시 나누기' };
export const DEEP_SAYS = '많이 모이면 그 안에서 또 나누기';
export const SHAPE_SAYS: Record<Style['shape'], string> = { dash: '2026-12-03', plain: '20261203', short: '261203', dot: '2026.12.03', korean: '2026년 12월 3일' };
const GAP_SAYS: Record<Gap, string> = { ' ': '띄어쓰기로', _: '밑줄(_)로', '-': '붙임표(-)로' };
/** 규칙마다 무엇을 고치는지. 하나씩 끄는 곳에 적음 */
export const RULE_SAYS: Record<Rule, string> = {
  date: '날짜 모양', gap: '띄어쓰기', version: '최종과 수정본', copy: '복사본 표시', camera: '사진과 캡처 이름', title: '뜻 없는 이름', mend: '깨진 글자', same: '똑같은 파일', empty: '빈 폴더', nested: '겹친 폴더', merge: '이름이 같은 폴더', vague: '뜻 없는 폴더 이름',
};

function sayStyle({ shape, place, gap, inner }: Partial<Style>): string[] {
  // 이름의 모양을 통째로 적은 것이면 그렇게 지은 이름을 보여 줌
  const whole = place && gap && !inner ? (shape ? patternOf({ shape, place, gap, inner: null }) : place === 'front' ? `날짜${gap}제목` : `제목${gap}날짜`) : null;
  if (whole) return [`이름은 ${quoted(whole, toward)}`];
  return [
    ...(shape ? [`날짜는 ${quoted(SHAPE_SAYS[shape], toward)}`] : []), ...(place ? [`날짜는 이름 ${place === 'front' ? '앞' : '뒤'}에`] : []), ...(gap ? [`낱말 사이는 ${GAP_SAYS[gap]}`] : []),
  ];
}

/** 알아들은 뜻. 치는 동안 보여 줌 */
export function sayHeard({ asks, set, reset }: Heard): string[] {
  const rules = (list: Rule[], what: string) => `${list.length === NAMING.length ? '파일 이름' : list.map((rule) => `‘${RULE_SAYS[rule]}’`).join(', ')} ${what}`;
  return [
    ...(reset ? ['고친 것을 모두 거두고 처음으로'] : []), ...asks.map(sayAsk),
    ...(set.split ? [saySplit(set.split)] : []), ...(set.scope ? [SCOPE_SAYS[set.scope]] : []),
    ...(set.deep === undefined ? [] : [set.deep ? DEEP_SAYS : '폴더 안에서는 더 나누지 않기']),
    ...(set.usual ? ['이름은 쓰던 모양으로'] : []), ...(set.style ? sayStyle(set.style) : []), ...(set.stamp === undefined ? [] : [set.stamp ? '날짜가 없는 이름에도 날짜 붙이기' : '날짜가 없는 이름은 그대로']),
    ...Object.entries(set.forms ?? {}).map(([form, on]) => FORM_SAYS[form as Form][on ? 0 : 1]),
    ...(set.off ? [rules(set.off, '그대로 두기')] : []), ...(set.on ? [rules(set.on, '고치기')] : []),
  ];
}

const same = (a: Ask, b: Ask) => JSON.stringify(a) === JSON.stringify(b);

/** 알아들은 것을 바라는 것에 더함. 같은 것을 두고 다르게 부탁하면 나중 것을 따름 */
export function grant(wish: Wish, { asks, set, reset }: Heard, first: Wish): Wish {
  // 고른 것만 정리하고 있었으면 처음으로 돌아가도 그것만 봄
  const now = reset ? pickOnly(first, wish.only, wish.scope !== 'here') : wish;
  const start = set.usual ? styled(now, {}) : now;
  // 이름을 그대로 두고 있었어도, 이름을 어떻게 지으라고 하면 그 말을 따름
  const named = set.style || set.stamp || Object.values(set.forms ?? {}).includes(true) ? renaming(start) : start;
  const from = set.split ? withWay(named, set.split) : named;
  const subjectOf = (ask: Ask) => (ask.kind === 'swap' || ask.kind === 'folder' ? `${ask.kind} ${ask.from}` : ask.kind === 'older' ? ask.kind : ask.kind === 'section' ? `${ask.kind} ${ask.what}` : ask.what);
  const kept = from.asks.filter((old) => !asks.some((ask) => same(ask, old) || subjectOf(ask) === subjectOf(old)));
  const off = new Set([...from.off, ...(set.off ?? [])]);
  for (const rule of set.on ?? []) off.delete(rule);
  return {
    ...from, asks: [...kept, ...asks], off: [...off], scope: set.scope ?? from.scope, widened: from.widened && !set.scope, deep: set.deep ?? from.deep, stamp: set.stamp ?? from.stamp, style: { ...from.style, ...set.style },
    forms: FORMS.filter((form) => set.forms?.[form] ?? from.forms.includes(form)),
  };
}
const FORMS = Object.keys(FORM_SAYS) as Form[];

/** 말로 부탁한 것 가운데 고르는 칸에 보이지 않는 것을 하나씩. `drop`은 그것만 거둠 */
export function askedFor({ asks, off, style: { inner }, forms, split }: Wish): { says: string; drop: (now: Wish) => Wish }[] {
  const still = isStill(off);
  const usual = WAYS[split].forms;
  return [
    ...asks.map((ask) => ({ says: sayAsk(ask), drop: (now: Wish) => ({ ...now, asks: now.asks.filter((one) => one !== ask) }) })),
    // 이름을 그대로 두는 동안에는 이름을 짓는 법은 쓰지 않음
    ...(inner && !still ? [{ says: `낱말 사이는 ${GAP_SAYS[inner]}`, drop: unjoined }] : []),
    ...(still ? [] : FORMS).filter((form) => forms.includes(form) !== usual.includes(form)).map((form) => ({
      says: FORM_SAYS[form][forms.includes(form) ? 0 : 1],
      drop: (now: Wish) => ({ ...now, forms: FORMS.filter((one) => (one === form ? usual : now.forms).includes(one)) }),
    })),
    ...off.filter((rule) => !still || !NAMING.includes(rule)).map((rule) => ({ says: `‘${RULE_SAYS[rule]}’ 그대로 두기`, drop: (now: Wish) => ({ ...now, off: now.off.filter((one) => one !== rule) }) })),
  ];
}

/** 할 수 있는 말의 본보기. 고르는 칸에 없는 것만 적음 */
export const EXAMPLES = ['영수증은 따로 모아 줘', '이전 버전은 따로 모아 줘', '1년 넘은 것은 보관 폴더로', '회의를 미팅으로 바꿔 줘', '엑셀은 그대로 둬', '프로젝트는 AI, 교육, 컨설팅'];
