//! 압축 파일의 이름으로 종류를 알아보고, 안에 적힌 이름을 읽는다.
//!
//! 이름을 어떤 글자표로 적었는지는 zip마다 다르다. 새 프로그램은 UTF-8이라고 표시해 두지만, 한글 Windows의 압축 폴더와
//! 옛 프로그램은 표시 없이 CP949로 적고, 맥은 표시 없이 UTF-8로 적는다. 그래서 표시가 없는 이름은 한 zip에 든 것을
//! 모두 보고 정한다.

use crate::{
    error::{AppError, Result},
    model::Encoding,
    paths,
};
use unicode_normalization::UnicodeNormalization;

/// 풀 수 있는 압축 파일의 확장자
const EXTS: [&str; 13] = ["zip", "7z", "rar", "alz", "egg", "tar", "tgz", "tbz", "tbz2", "txz", "gz", "bz2", "xz"];
/// tar를 누른 것을 한 번에 적은 확장자
const TARS: [&str; 4] = ["tgz", "tbz", "tbz2", "txz"];
/// 파일 하나만 누르는 것
const SINGLES: [&str; 3] = ["gz", "bz2", "xz"];
/// 아무 데서나 잘라 `.001`부터 번호를 붙인 것은 이어 붙이기만 하면 된다. rar, alz, egg는 저마다 다르게 나눈다.
const ALONE: [&str; 3] = ["rar", "alz", "egg"];

/// 이름을 마지막 점에서 나눈다. 점으로 시작하기만 하는 이름에는 확장자가 없다.
fn cut(name: &str) -> Option<(&str, &str)> {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())
}

fn is_one_of(ext: &str, exts: &[&str]) -> bool {
    exts.iter().any(|known| ext.eq_ignore_ascii_case(known))
}

/// `자료.zip.001`처럼 잘라 놓은 것이면 자르기 전의 이름과 번호
pub fn numbered(name: &str) -> Option<(&str, u32)> {
    let (stem, number) = cut(name)?;
    let is_number = (3..=6).contains(&number.len()) && number.bytes().all(|digit| digit.is_ascii_digit());
    let (_, ext) = cut(stem).filter(|_| is_number)?;
    let is_known = is_one_of(ext, &EXTS) && !is_one_of(ext, &ALONE);
    Some((stem, number.parse().ok().filter(|_| is_known)?))
}

/// 여러 개로 나눈 zip의 마지막이 아닌 것(`자료.z01`)이면 확장자를 뗀 이름
pub fn spanned(name: &str) -> Option<&str> {
    let (stem, ext) = cut(name)?;
    let number = ext.strip_prefix(['z', 'Z'])?;
    (number.len() >= 2 && number.bytes().all(|digit| digit.is_ascii_digit())).then_some(stem)
}

/// 이 앱이 풀 수 있는 압축 파일의 이름인지
pub fn is_archive(name: &str) -> bool {
    cut(name).is_some_and(|(_, ext)| is_one_of(ext, &EXTS)) || numbered(name).is_some() || spanned(name).is_some()
}

/// 끝까지 풀어 보아야 무엇이 들었는지 아는 것의 이름인지
pub fn is_pressed(name: &str) -> bool {
    let name = numbered(name).map_or(name, |(stem, _)| stem);
    cut(name).is_some_and(|(_, ext)| is_one_of(ext, &TARS) || is_one_of(ext, &SINGLES))
}

/// 이름을 보면 tar인지
pub fn is_tar(name: &str) -> bool {
    let name = numbered(name).map_or(name, |(stem, _)| stem);
    let Some((stem, ext)) = cut(name) else { return false };
    let is_plain = |ext: &str| ext.eq_ignore_ascii_case("tar");
    let is_inside = || cut(stem).is_some_and(|(_, ext)| is_plain(ext));
    is_one_of(ext, &TARS) || is_plain(ext) || is_one_of(ext, &SINGLES) && is_inside()
}

/// 압축 파일의 이름에서 압축한 표시를 모두 뗀 것. `자료.tar.gz`도 `자료.zip.001`도 `자료`다.
pub fn stem(name: &str) -> &str {
    let whole = numbered(name).map_or(name, |(stem, _)| stem);
    let (stem, ext) = cut(whole).unwrap_or((whole, ""));
    match cut(stem) {
        Some((inside, tar)) if tar.eq_ignore_ascii_case("tar") && is_one_of(ext, &SINGLES) => inside,
        _ => stem,
    }
}

/// 파일 하나만 누른 것을 풀면 갖는 이름. `자료.txt.gz`는 `자료.txt`다.
pub fn inside_single(name: &str) -> String {
    let whole = numbered(name).map_or(name, |(stem, _)| stem);
    match cut(whole) {
        Some((stem, ext)) if is_one_of(ext, &TARS) => format!("{stem}.tar"),
        Some((stem, _)) => stem.into(),
        None => whole.into(),
    }
}

/// 여러 개로 나눈 것이면 모두 같고, 다른 것과는 다른 글. `key`는 [`paths::key`]로 만든 것이다.
pub fn set_of(key: &str) -> String {
    if let Some((stem, _)) = numbered(key) {
        return format!("{stem}/001");
    }
    if let Some(stem) = spanned(key) {
        return format!("{stem}.zip");
    }
    let part = key.strip_suffix(".rar").and_then(|stem| stem.rsplit_once(".part"));
    match part.filter(|(_, number)| !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())) {
        Some((stem, _)) => format!("{stem}/part.rar"),
        None => key.to_string(),
    }
}

/// 표시 없이 적힌 이름을 읽을 글자표
#[derive(Clone, Copy, Debug)]
pub struct Charset {
    fits_utf8: bool,
    /// UTF-8이 아니고서는 이렇게 읽힐 수 없는 이름을 보았는지
    is_utf8: bool,
}

impl Default for Charset {
    fn default() -> Self {
        Self { fits_utf8: true, is_utf8: false }
    }
}

impl Charset {
    /// 표시 없이 적힌 이름 하나를 본다. `by_unix`는 맥이나 Linux에서 적은 것인지다.
    pub fn see(&mut self, raw: &[u8], by_unix: bool) {
        if raw.is_ascii() {
            return;
        }
        match std::str::from_utf8(raw) {
            Ok(name) => self.is_utf8 |= by_unix || is_sure(name),
            Err(_) => self.fits_utf8 = false,
        }
    }

    /// 이름을 읽는다. 폴더는 `/`로 나누고, 맥이 자음과 모음으로 풀어 적은 한글은 붙인다.
    pub fn read(self, raw: &[u8], says_utf8: bool) -> String {
        let is_utf8 = says_utf8 || raw.is_ascii() || self.fits_utf8 && self.is_utf8;
        let name = match std::str::from_utf8(raw) {
            Ok(name) if is_utf8 || is_sure(name) => name.into(),
            _ => Encoding::Cp949.decode(raw),
        };
        // 구분자를 `\`로 적는 프로그램도 있다.
        name.nfc().map(|c| if c == '\\' { '/' } else { c }).collect()
    }
}

/// CP949의 두 바이트가 UTF-8의 라틴 글자로 읽히기도 한다. ‘카트’는 ‘īƮ’로도 읽힌다. 세 바이트로 적는 한글과 한자가 UTF-8로
/// 읽히면 틀림없이 UTF-8이다.
fn is_sure(name: &str) -> bool {
    name.chars().any(|c| c >= '\u{800}')
}

/// 이름을 폴더마다 나누고, 하나하나 Windows에서 쓸 수 있게 고친다. 푸는 자리 밖을 가리키는 이름은 받지 않는다.
pub fn parts(name: &str) -> Result<Vec<String>> {
    /// 이보다 깊으면 지우기도 어려운 폴더가 된다.
    const DEEPEST: usize = 200;
    let mut parts = Vec::new();
    for (index, part) in name.split('/').enumerate() {
        match part.as_bytes() {
            b"" | b"." => {}
            b".." => return Err(AppError::unsupported("푸는 자리 밖을 가리키는 이름이라 풀지 않았습니다")),
            // `C:\폴더`처럼 온전한 경로로 적은 것. 드라이브를 떼고 그 안의 자리만 쓴다.
            [drive, b':'] if index == 0 && drive.is_ascii_alphabetic() => {}
            _ => parts.push(paths::usable_name(part)),
        }
    }
    if parts.len() > DEEPEST {
        return Err(AppError::unsupported("폴더가 너무 깊게 겹쳐 있어 풀지 않았습니다"));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoding_rs::EUC_KR;

    fn read(raw: &[&[u8]], by_unix: bool) -> Vec<String> {
        let mut charset = Charset::default();
        raw.iter().for_each(|raw| charset.see(raw, by_unix));
        raw.iter().map(|raw| charset.read(raw, false)).collect()
    }

    #[test]
    fn korean_names_are_read_whoever_wrote_them() {
        let old = |name| EUC_KR.encode(name).0.into_owned();
        let names = ["readme.txt", "사진/바다.jpg", "카트.txt", "똠방각하.hwp"];
        let by_windows: Vec<_> = names.map(old).into();
        assert_eq!(read(&by_windows.iter().map(Vec::as_slice).collect::<Vec<_>>(), false), names);
        // 이것만 있으면 UTF-8의 라틴 글자로도 읽힌다.
        assert_eq!(read(&[&old("카트.txt")], false), ["카트.txt"]);
        assert_eq!(read(&names.map(str::as_bytes), false), names);
        let by_mac = names.map(|name| name.nfd().collect::<String>());
        assert_eq!(read(&by_mac.each_ref().map(|name| name.as_bytes()), true), names);
        assert_eq!(read(&["Übersicht.pdf".as_bytes()], true), ["Übersicht.pdf"]);
        // UTF-8이라고 표시한 이름은 다른 이름과 상관없이 그대로 읽는다.
        assert_eq!(Charset { fits_utf8: false, is_utf8: false }.read("Ü/가".as_bytes(), true), "Ü/가");
    }

    #[test]
    fn a_name_tells_what_is_packed() {
        for (name, base) in [
            ("자료.zip", "자료"),
            ("자료.tar", "자료"),
            ("자료.tar.gz", "자료"),
            ("자료.TAR.XZ", "자료"),
            ("자료.tgz", "자료"),
            ("자료.v1.2.tbz2", "자료.v1.2"),
            ("보고서.pdf.gz", "보고서.pdf"),
            ("자료.zip.001", "자료"),
            ("자료.7z.012", "자료"),
            ("자료.tar.gz.003", "자료"),
            ("자료.z01", "자료"),
            ("자료.Z100", "자료"),
            ("tar.gz", "tar"),
        ] {
            assert!(is_archive(name), "{name}");
            assert_eq!(stem(name), base, "{name}");
        }
        for name in [
            ".zip",
            ".gz",
            "자료",
            "자료.txt",
            "자료.001",
            "자료.txt.001",
            "자료.rar.001",
            "자료.zip.01",
            "자료.z1",
            "자료.zoo",
            "자료.zip.0000001",
        ] {
            assert!(!is_archive(name), "{name}");
        }
        assert!(["a.tar", "a.tgz", "a.tar.bz2", "a.tar.gz.002"].into_iter().all(is_tar));
        assert!(!["a.gz", "a.txt.gz", "tar.gz", "a.zip"].into_iter().any(is_tar));
        assert!(["a.tgz", "a.gz", "a.tar.xz.001"].into_iter().all(is_pressed));
        assert!(!["a.tar", "a.zip", "a.7z.001", "a.z01"].into_iter().any(is_pressed));
        assert_eq!(
            ["일.txt.gz", "일.tgz", "일.tar.gz", "일.sql.xz.001"].map(inside_single),
            ["일.txt", "일.tar", "일.tar", "일.sql"]
        );
        // 나눈 것은 어느 것을 보아도 한 묶음이다.
        for same in
            [&["일.zip.001", "일.zip.002"][..], &["일.z01", "일.z02", "일.zip"], &["일.part1.rar", "일.part2.rar"]]
        {
            assert!(same.iter().all(|name| set_of(name) == set_of(same[0])), "{same:?}");
        }
        for (one, other) in
            [("일.zip", "일.zip.001"), ("일.zip", "이.zip"), ("일.part1.rar", "일.rar"), ("일.zip", "일.7z")]
        {
            assert_ne!(set_of(one), set_of(other));
        }
    }

    #[test]
    fn a_name_never_points_outside() {
        let of = |name: &str| parts(name).ok().map(|parts| parts.join("|"));
        for (name, wanted) in [
            ("사진/바다.jpg", "사진|바다.jpg"),
            ("/etc/passwd", "etc|passwd"),
            ("C:/Windows/a.dll", "Windows|a.dll"),
            ("//server/share/a", "server|share|a"),
            ("./a//b/", "a|b"),
            ("a/D:/b", "a|D_|b"),
            ("a.txt:stream", "a.txt_stream"),
            ("con/nul.txt", "_con|_nul.txt"),
            ("끝. /what?.txt", "끝|what_.txt"),
            (".. /a", "_|a"),
            (".../a", "_|a"),
            ("", ""),
        ] {
            assert_eq!(of(name).as_deref(), Some(wanted), "{name}");
        }
        for name in ["..", "../a", "a/../../b", "/..", "C:/../a"] {
            assert_eq!(of(name), None, "{name}");
        }
        assert!(of(&"a/".repeat(200)).is_some());
        assert_eq!(of(&"a/".repeat(201)), None);
    }
}
