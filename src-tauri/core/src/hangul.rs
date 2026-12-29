//! 한글 이름을 찾는 방법. 화면에서 목록을 거를 때(`src/lib/hangul.ts`)와 똑같이 찾는다.
//!
//! 쓰는 중인 글자(`호`, `홈`)도 앞에서부터 맞춰 보고, `ㄷㅇㄹㄷ`처럼 초성만 쳐도 찾는다.

use crate::listing::fold;

const LEAD: [char; 19] =
    ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
/// 겹친 모음과 받침은 치는 순서대로 푼다.
const VOWEL: [&str; 21] = [
    "ㅏ", "ㅐ", "ㅑ", "ㅒ", "ㅓ", "ㅔ", "ㅕ", "ㅖ", "ㅗ", "ㅗㅏ", "ㅗㅐ", "ㅗㅣ", "ㅛ", "ㅜ", "ㅜㅓ", "ㅜㅔ", "ㅜㅣ",
    "ㅠ", "ㅡ", "ㅡㅣ", "ㅣ",
];
const TAIL: [&str; 28] = [
    "", "ㄱ", "ㄲ", "ㄱㅅ", "ㄴ", "ㄴㅈ", "ㄴㅎ", "ㄷ", "ㄹ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ",
    "ㅁ", "ㅂ", "ㅂㅅ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ",
];

/// 이름의 한 글자. 한글이면 첫소리부터 받침까지 푼 것이다.
#[derive(Clone, Copy, PartialEq)]
struct Letter {
    parts: [char; 5],
    count: usize,
}

impl Letter {
    fn parts(&self) -> &[char] {
        &self.parts[..self.count]
    }

    fn of(c: char) -> Self {
        let mut letter = Self { parts: ['\0'; 5], count: 0 };
        let mut push = |c: char| {
            letter.parts[letter.count] = c;
            letter.count += 1;
        };
        match (c as usize).checked_sub('가' as usize).filter(|at| *at < 11_172) {
            Some(at) => {
                push(LEAD[at / 588]);
                VOWEL[at % 588 / 28].chars().chain(TAIL[at % 28].chars()).for_each(push);
            }
            None => split(c).for_each(push),
        }
        letter
    }

    /// 낱말 사이에 넣는 것. 초성만 칠 때는 치지 않아도 된다.
    fn is_gap(&self) -> bool {
        self.count == 1 && (self.parts[0].is_whitespace() || "_.,()[]-".contains(self.parts[0]))
    }
}

/// `ㄱㅅ`을 이어 치면 `ㄳ`으로 묶이기도 한다. 홀로 적힌 겹친 글자를 푼다.
fn split(c: char) -> impl Iterator<Item = char> {
    let whole = VOWEL.iter().chain(&TAIL).find(|parts| parts.chars().count() == 2 && joined(parts) == Some(c));
    let parts = whole.map_or([c, '\0'], |parts| {
        let mut parts = parts.chars();
        [parts.next().unwrap_or(c), parts.next().unwrap_or('\0')]
    });
    parts.into_iter().filter(|c| *c != '\0')
}

/// 겹친 글자 하나로 적은 것
fn joined(parts: &str) -> Option<char> {
    let whole = match parts {
        "ㅗㅏ" => 'ㅘ',
        "ㅗㅐ" => 'ㅙ',
        "ㅗㅣ" => 'ㅚ',
        "ㅜㅓ" => 'ㅝ',
        "ㅜㅔ" => 'ㅞ',
        "ㅜㅣ" => 'ㅟ',
        "ㅡㅣ" => 'ㅢ',
        "ㄱㅅ" => 'ㄳ',
        "ㄴㅈ" => 'ㄵ',
        "ㄴㅎ" => 'ㄶ',
        "ㄹㄱ" => 'ㄺ',
        "ㄹㅁ" => 'ㄻ',
        "ㄹㅂ" => 'ㄼ',
        "ㄹㅅ" => 'ㄽ',
        "ㄹㅌ" => 'ㄾ',
        "ㄹㅍ" => 'ㄿ',
        "ㄹㅎ" => 'ㅀ',
        "ㅂㅅ" => 'ㅄ',
        _ => return None,
    };
    Some(whole)
}

const fn is_consonant(c: char) -> bool {
    matches!(c, 'ㄱ'..='ㅎ')
}

/// 찾는 말
#[derive(Default)]
pub struct Wanted {
    /// 크고 작은 글자를 가리지 않게 바꾼 것
    text: String,
    how: How,
}

#[derive(Default)]
enum How {
    /// 한글이 없으면 적은 그대로 들었는지만 본다
    #[default]
    Plain,
    /// 자음과 모음으로 푼 것
    Spelled(Vec<char>),
    /// 초성만 친 글자가 섞여 있다
    Initials(Vec<Letter>),
}

impl Wanted {
    pub fn new(text: &str) -> Self {
        let text = fold(text.trim());
        let typed = || {
            text.chars().flat_map(|c| {
                is_consonant(c).then(|| split(c)).into_iter().flatten().chain((!is_consonant(c)).then_some(c))
            })
        };
        let how = if text.chars().any(is_consonant) {
            How::Initials(typed().map(Letter::of).collect())
        } else if text.chars().any(|c| matches!(c, '가'..='힣' | 'ㅏ'..='ㅣ')) {
            How::Spelled(spelled(&text))
        } else {
            How::Plain
        };
        Self { text, how }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// 적은 글자가 그대로 든 이름만 찾는 데(Windows의 검색 색인)에 물어도 되는지
    pub fn is_plain(&self) -> bool {
        matches!(self.how, How::Plain)
    }

    pub fn has_initials(&self) -> bool {
        matches!(self.how, How::Initials(_))
    }

    /// 이름에 이 말이 들었는지
    pub fn is_in(&self, name: &str) -> bool {
        let name = fold(name);
        match &self.how {
            How::Plain => name.contains(&self.text),
            How::Spelled(wanted) => {
                name.contains(&self.text) || spelled(&name).windows(wanted.len()).any(|part| part == wanted)
            }
            How::Initials(wanted) => {
                let name: Vec<Letter> = name.chars().map(Letter::of).collect();
                (0..name.len()).any(|at| begins(&name[at..], wanted, false))
            }
        }
    }
}

fn spelled(text: &str) -> Vec<char> {
    text.chars().flat_map(|c| Letter::of(c).parts().to_vec()).collect()
}

/// `name`이 `wanted`로 시작하는지. `after`는 바로 앞에 초성만 친 글자가 있었는지다.
fn begins(name: &[Letter], wanted: &[Letter], after: bool) -> bool {
    let Some((first, rest)) = wanted.split_first() else { return true };
    let initial = |letter: &Letter| letter.count == 1 && is_consonant(letter.parts[0]);
    let is_initial = initial(first);
    // 사이의 빈칸은 치지 않아도 된다. 쳤으면 친 대로 맞춘다.
    if (is_initial || after) && name.first().is_some_and(Letter::is_gap) && begins(&name[1..], wanted, after) {
        return true;
    }
    let Some((letter, left)) = name.split_first() else { return false };
    if is_initial {
        return letter.parts[0] == first.parts[0] && begins(left, rest, true);
    }
    let is_last = rest.is_empty();
    let is_loose = is_last || initial(&rest[0]);
    let whole = if is_last { letter.parts().starts_with(first.parts()) } else { letter == first };
    if whole && begins(left, rest, false) {
        return true;
    }
    // ‘다ㅇ’을 이어 치면 ‘당’이 된다. 받침은 다음 글자의 초성일 수도 있다.
    let Some((tail, body)) = first.parts().split_last().filter(|(tail, body)| body.len() > 1 && is_consonant(**tail))
    else {
        return false;
    };
    let follows = |name: &[Letter]| {
        let at = name.iter().position(|letter| !letter.is_gap()).unwrap_or(0);
        name.get(at).is_some_and(|next| next.parts[0] == *tail) && begins(&name[at + 1..], rest, true)
    };
    is_loose && letter.parts() == body && follows(left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;

    fn finds(name: &str, text: &str) -> bool {
        Wanted::new(text).is_in(name)
    }

    #[test]
    fn half_typed_letters_match_from_the_front() {
        for text in ["보고서", "보곳", "보고", "봌", "고서", "2026", "PDF", "서.p"] {
            assert_eq!(finds("2026 보고서.pdf", text), text != "봌", "{text}");
        }
        assert!(finds(&"가족 사진.jpg".nfd().collect::<String>(), "사진"));
        assert!(!finds("홈페이지", "하"));
    }

    #[test]
    fn initials_match_the_start_of_each_letter() {
        for text in
            ["ㄷㅇㄹㄷ", "ㄷㅇ", "다ㅇㄹㄷ", "당ㄹㄷ", "다운ㄹㄷ", "다운ㄹ", "ㄷ운", "ㄷ운로", "ㅇㄹㄷ", "ㅇㅇㄹㄷ"]
        {
            assert_eq!(finds("새 이미지 다운로드", text), text != "ㅇㅇㄹㄷ", "{text}");
        }
        for text in ["ㅋㅍㅎㄹ", "카페ㅎㄹ", "ㅋㅍ ㅎㄹ", "ㅋ펳", "ㅎㄹㄱㅈㅅ", "ㅎㄹㄱㅈㅅ.p", "ㄱㅈㅅ.PDF"]
        {
            assert!(finds("2026_카페 하루-견적서.pdf", text), "{text}");
        }
        assert!(!finds("견적서.pdf", "ㄳ"));
        assert!(finds("감사 인사.hwp", "ㄳㅇㅅ"));
        assert!(finds("ㅋㅋㅋ.jpg", "ㅋㅋ"));
        assert!(finds(&"다운로드".nfd().collect::<String>(), "ㄷㅇㄹㄷ"));
        // 받침은 초성이 아니고, 다 친 글자는 적은 그대로 맞아야 한다.
        for (name, text) in [("목록.txt", "ㄱ"), ("달력.txt", "다ㄹ"), ("가을남자.txt", "강남")] {
            assert!(!finds(name, text), "{text}");
        }
    }
}
