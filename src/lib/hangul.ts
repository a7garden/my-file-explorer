/** 한글 이름을 찾는 방법. 쓰는 중인 글자(`ㅎ`, `호`, `홈`)도 앞에서부터 맞춰 본다. */

const LEAD = 'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ';
const VOWEL = 'ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ';
const TAIL = ' ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ';

/** 겹친 모음과 받침은 치는 순서대로 푼다. */
const SPLIT: Record<string, string> = {
  ㅘ: 'ㅗㅏ', ㅙ: 'ㅗㅐ', ㅚ: 'ㅗㅣ', ㅝ: 'ㅜㅓ', ㅞ: 'ㅜㅔ', ㅟ: 'ㅜㅣ', ㅢ: 'ㅡㅣ',
  ㄳ: 'ㄱㅅ', ㄵ: 'ㄴㅈ', ㄶ: 'ㄴㅎ', ㄺ: 'ㄹㄱ', ㄻ: 'ㄹㅁ', ㄼ: 'ㄹㅂ', ㄽ: 'ㄹㅅ', ㄾ: 'ㄹㅌ', ㄿ: 'ㄹㅍ', ㅀ: 'ㄹㅎ', ㅄ: 'ㅂㅅ',
};

/** 자음과 모음으로 푼다. macOS에서 만든 풀린 이름도 같은 결과가 된다. */
export function jamo(text: string): string {
  let out = '';
  for (const char of text.normalize('NFC').toLowerCase()) {
    const code = char.charCodeAt(0) - 0xac00;
    if (code < 0 || code >= 11172) {
      out += SPLIT[char] ?? char;
      continue;
    }
    const vowel = VOWEL[Math.floor((code % 588) / 28)]!;
    const tail = TAIL[code % 28]!;
    out += LEAD[Math.floor(code / 588)]! + (SPLIT[vowel] ?? vowel);
    if (tail !== ' ') out += SPLIT[tail] ?? tail;
  }
  return out;
}

/** 이름을 풀어 둔 것을 기억한다. 큰 폴더에서 글자를 칠 때마다 다시 풀지 않는다. */
function remembered(spell: (name: string) => string) {
  const known = new Map<string, string>();
  return (name: string): string => {
    let value = known.get(name);
    if (value === undefined) {
      if (known.size > 50_000) known.clear();
      known.set(name, (value = spell(name)));
    }
    return value;
  };
}

const jamoOfName = remembered(jamo);

/** 글자가 시작하는 자리마다 넣는 표시. 이름에는 쓸 수 없는 글자다. */
const START = '\u0001';
const lettersOf = remembered((name) => [...name.normalize('NFC')].map((char) => START + jamo(char)).join(''));

const CONSONANT = /^[ㄱ-ㅎ]$/;
/** 낱말 사이에 넣는 것. 초성만 칠 때는 치지 않아도 된다. */
const GAP = `(?:${START}[\\s_.,()[\\]-])*`;
const literal = (text: string) => text.replace(/[.*+?^${}()|[\]\\-]/g, '\\$&');

/** 초성만 친 글자가 있으면, 초성은 그 글자의 첫소리에 맞추고 나머지는 적은 그대로 맞추는 법. 없으면 null */
function initialsIn(query: string): RegExp | null {
  // ‘ㄱㅅ’을 이어 치면 ‘ㄳ’으로 묶이기도 한다.
  const typed = [...query.normalize('NFC').toLowerCase()].flatMap((char) => (CONSONANT.test(char) ? [...(SPLIT[char] ?? char)] : char));
  const isInitial = (char: string | undefined) => char !== undefined && CONSONANT.test(char);
  if (!typed.some(isInitial)) return null;
  const REST = `[^${START}]*`;
  return new RegExp(typed.map((char, at) => {
    const [before, next] = [typed[at - 1], typed[at + 1]];
    const gap = before !== undefined && (isInitial(before) || isInitial(char)) ? GAP : '';
    if (isInitial(char)) return `${gap}${START}${char}${next === undefined ? '' : REST}`;
    const all = jamo(char);
    // ‘다ㅇ’을 이어 치면 ‘당’이 된다. 받침은 다음 글자의 초성일 수도 있다.
    const tail = all.length > 2 && (next === undefined || isInitial(next)) && CONSONANT.test(all.at(-1)!) ? all.at(-1)! : '';
    return `${gap}${START}${literal(tail ? all.slice(0, -1) : all)}${tail && `(?:${tail}|${GAP}${START}${tail}${next === undefined ? '' : REST})`}`;
  }).join(''));
}

let last: { query: string; initials: RegExp | null } = { query: '', initials: null };

/** 이름에 그 말이 들었는지. ‘ㄷㅇㄹㄷ’나 ‘다ㅇㄹㄷ’처럼 초성만 쳐도 된다. */
export function matches(name: string, query: string): boolean {
  if (last.query !== query) last = { query, initials: initialsIn(query.trim()) };
  return last.initials ? last.initials.test(lettersOf(name)) : jamoOfName(name).includes(jamo(query.trim()));
}

export const startsWith = (name: string, typed: string) => jamoOfName(name).startsWith(jamo(typed));
