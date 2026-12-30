//! 경로와 이름 규칙.

use crate::{
    error::{AppError, ErrorCode, Result},
    platform,
    remote::Spot,
};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// 같은 경로인지 비교할 때 쓰는 값. Windows는 대소문자를 가리지 않는다.
pub fn key(path: &Path) -> String {
    let text = display(path);
    // 서버는 대부분 대소문자를 가린다.
    if is_remote(path) {
        return text;
    }
    let trimmed = text.trim_end_matches(['/', '\\']);
    let base = if trimmed.is_empty() { "/" } else { trimmed };
    if cfg!(windows) {
        base.replace('/', "\\").to_lowercase()
    } else {
        base.to_string()
    }
}

/// 파일이 정말로 있는 자리. 다른 폴더로 이어진 길이면 그 폴더의 경로로 바꾼다. 파일 자신이 링크면 링크의 자리다.
pub fn real(path: &Path) -> PathBuf {
    let dir = path.parent().and_then(|dir| dir.canonicalize().ok());
    dir.zip(path.file_name()).map_or_else(|| path.to_path_buf(), |(dir, name)| dir.join(name))
}

/// SFTP, FTP, WebDAV 서버 안의 자리인지. `sftp://서버/폴더`
///
/// 디스크가 아니라서 `std::fs`로는 아무것도 할 수 없다. 서버와는 `connections`를 거쳐서만 이야기한다.
pub fn is_remote(path: &Path) -> bool {
    Spot::of(path).is_some()
}

/// 어디에서 보아도 같은 곳을 가리키는 경로인지
pub fn is_full(path: &Path) -> bool {
    path.is_absolute() || is_remote(path)
}

/// 사용자가 적은 경로. `%`로 묶은 말과 `~`를 풀고, 서버의 주소는 한 가지 모양으로 적는다.
pub fn expand(text: &str) -> PathBuf {
    let typed = text.trim().trim_matches('"').trim();
    Spot::read(typed).map_or_else(|| platform::expand(text), |spot| spot.text().into())
}

/// 경로 입력칸에 적은 것이 서버를 가리키면 그 자리. 서버를 보고 있었으면 `base` 안에서 찾고, `/`로 시작하면 그 서버의 맨 위에서 찾는다.
pub fn typed_remote(text: &str, base: Option<&Path>) -> Option<PathBuf> {
    let typed = text.trim().trim_matches('"').trim();
    if let Some(spot) = Spot::read(typed) {
        return Some(spot.text().into());
    }
    let base = base.and_then(Spot::of)?;
    // `C:\자료`와 `\\서버\폴더`는 서버를 보고 있었어도 이 컴퓨터에서 본 것이다.
    let is_near = [r"\\", "//", "~", "%"].iter().any(|start| typed.starts_with(start)) || typed.contains(':');
    if typed.is_empty() || is_near {
        return None;
    }
    let start = if typed.starts_with(['/', '\\']) { base.root() } else { base.text() };
    Spot::read(&format!("{start}/{typed}")).map(|spot| spot.text().into())
}

pub fn same(a: &Path, b: &Path) -> bool {
    key(a) == key(b)
}

/// `child`가 `parent` 자신이거나 그 안에 있는지.
pub fn is_inside(child: &Path, parent: &Path) -> bool {
    let sep = if is_remote(parent) { '/' } else { std::path::MAIN_SEPARATOR };
    let (child, parent) = (key(child), key(parent));
    child == parent || child.starts_with(&format!("{}{sep}", parent.trim_end_matches(sep)))
}

/// 폴더에 든 것의 자리.
///
/// 서버에는 `Q: 답.txt` 같은 이름도 있다. `Path::join`은 이것을 드라이브로 읽고, 서버가 아니라 이 컴퓨터의 자리를 돌려준다.
pub fn child(dir: &Path, name: impl AsRef<Path>) -> PathBuf {
    if !is_remote(dir) {
        return dir.join(name);
    }
    let mut text = dir.as_os_str().to_os_string();
    if !text.to_string_lossy().ends_with(['/', '\\']) {
        text.push("/");
    }
    text.push(name.as_ref());
    text.into()
}

/// `from`이 `to`로 옮겨졌을 때 그 안에 있던 `path`의 새 자리. `from` 안의 것이 아니면 `None`
pub fn rebase(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    if !is_inside(path, from) {
        return None;
    }
    let inside = path.components().skip(from.components().count());
    Some(inside.fold(to.components().collect(), |dir: PathBuf, part| child(&dir, part)))
}

/// 화면에 보이는 경로. 긴 경로용 접두사(`\\?\`)를 뗀다.
pub fn display(path: &Path) -> String {
    // Windows가 `\`로 이어 붙인 서버의 주소도 `/`로 적는다.
    if let Some(spot) = Spot::of(path) {
        return spot.text();
    }
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.into_owned()
    }
}

/// 디스크나 서버의 맨 위(`C:\`, `/`, `sftp://서버`)인지.
pub fn is_root(path: &Path) -> bool {
    path.parent().is_none() || Spot::of(path).is_some_and(|spot| spot.path == "/")
}

pub fn file_name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => display(path),
    }
}

/// `\\서버`에서 서버의 이름. 네트워크 전체를 뜻하는 `\\`면 빈 글자다.
/// 여기에는 파일이 아니라 컴퓨터나 공유 폴더가 들어 있어서 목록을 보는 것만 할 수 있다.
pub fn server(path: &Path) -> Option<&str> {
    let name = path.to_str()?.strip_prefix(r"\\")?.trim_end_matches('\\');
    (!name.contains(['\\', '/']) && !matches!(name, "?" | ".")).then_some(name)
}

/// 이 컴퓨터의 Linux로 이어진 주소. `\\`로 시작해도 다른 컴퓨터가 아니다.
fn is_linux(server: &str) -> bool {
    ["wsl.localhost", "wsl$"].iter().any(|name| server.eq_ignore_ascii_case(name))
}

/// 접속하는 단위. `\\서버\폴더\안쪽`이면 `\\서버\폴더`, `\\서버`면 그대로다.
/// 다른 컴퓨터의 주소가 아니면 `None`
pub fn share(path: &Path) -> Option<PathBuf> {
    let shown = display(path);
    let mut parts = shown.strip_prefix(r"\\")?.split('\\').filter(|part| !part.is_empty());
    let server = parts.next().filter(|name| !matches!(*name, "?" | ".") && !is_linux(name))?;
    Some(PathBuf::from(match parts.next() {
        Some(folder) => format!(r"\\{server}\{folder}"),
        None => format!(r"\\{server}"),
    }))
}

/// 주소를 짧게 부르는 이름. `\\서버\폴더\안쪽`이면 `안쪽 (서버)`
pub fn address_name(path: &Path) -> String {
    if let Some(spot) = Spot::of(path) {
        return match spot.path.rsplit('/').next().filter(|name| !name.is_empty()) {
            Some(name) => format!("{name} ({})", spot.address()),
            None => spot.address().to_string(),
        };
    }
    let shown = display(path);
    let Some(rest) = shown.strip_prefix(r"\\") else { return file_name(path) };
    match rest.trim_end_matches('\\').split_once('\\') {
        Some((server, folder)) => format!("{} ({server})", folder.rsplit('\\').next().unwrap_or(folder)),
        None => rest.trim_end_matches('\\').to_string(),
    }
}

/// `..`과 `.`을 정리한다. 파일이 없어도 되고, 링크를 따라가지 않는다.
pub fn normalize(path: &Path) -> PathBuf {
    if let Some(spot) = Spot::of(path) {
        return spot.text().into();
    }
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(out.components().next_back(), None | Some(Component::RootDir | Component::Prefix(_))) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 이름과 확장자로 나눈다. 폴더와 `.gitignore`는 통째로 이름이다.
pub fn split_name(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    }
}

/// Windows가 이름에 쓰지 못하게 하는 글자인지
fn is_forbidden(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
}

/// `CON.txt`처럼 Windows가 장치를 부를 때 쓰는 이름인지
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        let mut rest = stem.strip_prefix(prefix).unwrap_or_default().chars();
        matches!((rest.next(), rest.next()), (Some('1'..='9' | '¹' | '²' | '³'), None))
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// 다른 컴퓨터에서 온 이름을 Windows에서 쓸 수 있게 고친다. 이미 쓸 수 있는 이름은 그대로 둔다.
pub fn usable_name(name: &str) -> String {
    /// 뒤에 번호가 붙을 자리를 남겨 둔다.
    const LONGEST: usize = 240;
    let length = |text: &str| text.encode_utf16().count();
    let clean: String = name.chars().map(|c| if is_forbidden(c) { '_' } else { c }).collect();
    let mut clean = clean.trim_end_matches(['.', ' ']).to_string();
    if length(&clean) > LONGEST {
        let (stem, ext) = split_name(&clean, false);
        let ext = if length(ext) <= 20 { ext } else { "" };
        let mut room = LONGEST - length(ext);
        let fits = |c: &char| room.checked_sub(c.len_utf16()).map(|left| room = left).is_some();
        let short: String = stem.chars().take_while(fits).collect();
        clean = format!("{}{ext}", short.trim_end_matches(['.', ' ']));
    }
    if clean.trim().is_empty() {
        return "_".to_string();
    }
    if is_device(&clean) {
        clean.insert(0, '_');
    }
    clean
}

/// Windows에서 쓸 수 있는 이름인지. 다른 운영체제에서도 같은 규칙을 쓴다.
pub fn validate_name(name: &str) -> Result<()> {
    let bad = |message: &str| Err(AppError::new(ErrorCode::InvalidName, message));
    if name.trim().is_empty() {
        return bad("이름을 입력해 주세요");
    }
    if name == "." || name == ".." {
        return bad("쓸 수 없는 이름입니다");
    }
    if name.chars().any(is_forbidden) {
        return bad("이름에 \\ / : * ? \" < > | 문자는 쓸 수 없습니다");
    }
    if name.ends_with(['.', ' ']) {
        return bad("이름은 마침표나 빈칸으로 끝날 수 없습니다");
    }
    if name.encode_utf16().count() > 255 {
        return bad("이름이 너무 깁니다");
    }
    if is_device(name) {
        return bad("Windows가 쓰는 이름이라 사용할 수 없습니다");
    }
    Ok(())
}

/// 폴더에 바로 든 것. 읽을 수 없으면 비어 있고, 읽다가 막히면 거기까지다.
/// 읽는 사이에 디스크나 네트워크가 끊기면 Windows는 같은 오류를 끝없이 돌려주므로, 오류를 건너뛰며 더 읽지 않는다.
pub fn items(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().map_while(std::result::Result::ok)
}

/// 파일이나 링크가 있는지. 깨진 링크도 있는 것으로 본다.
pub fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// `dir` 안에서 비어 있는 이름을 찾는다. `이름.txt` → `이름 (2).txt`
pub fn free_name(dir: &Path, name: &str, is_dir: bool, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    let first = child(dir, name);
    if !exists(&first) && !taken(&first) {
        return first;
    }
    let (stem, ext) = split_name(name, is_dir);
    (2..).map(|n| child(dir, format!("{stem} ({n}){ext}"))).find(|p| !exists(p) && !taken(p)).unwrap()
}

/// 같은 폴더에 복사할 때의 이름. `이름 - 복사본.txt`, `이름 - 복사본 (2).txt`
pub fn copy_name(dir: &Path, name: &str, is_dir: bool, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    let (stem, ext) = split_name(name, is_dir);
    free_name(dir, &format!("{stem} - 복사본{ext}"), is_dir, taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_split_at_the_last_dot() {
        assert_eq!(split_name("기획안.docx", false), ("기획안", ".docx"));
        assert_eq!(split_name("a.tar.gz", false), ("a.tar", ".gz"));
        assert_eq!(split_name(".gitignore", false), (".gitignore", ""));
        assert_eq!(split_name("v1.2", true), ("v1.2", ""));
    }

    #[test]
    fn what_is_typed_while_looking_at_a_server_stays_there() {
        let at = |text: &str| typed_remote(text, Some(Path::new("sftp://nas/home/사진"))).map(|path| display(&path));
        let is = |text: &str| Some(text.to_string());
        assert_eq!(at("제주"), is("sftp://nas/home/사진/제주"));
        assert_eq!(at("../문서/"), is("sftp://nas/home/문서"));
        assert_eq!(at("/etc"), is("sftp://nas/etc"));
        assert_eq!(at("ftp://other:2121/a"), is("ftp://other:2121/a"));
        for near in [r"C:\자료", r"\\nas\자료", "//nas/자료", "%APPDATA%", "~", "  "] {
            assert_eq!(at(near), None, "{near}");
        }
        assert_eq!(typed_remote("제주", Some(Path::new(r"C:\자료"))), None);
        assert_eq!(typed_remote("\"SFTP://NAS/a\"", None).map(|path| display(&path)), is("sftp://nas/a"));
    }

    #[test]
    fn any_name_can_be_made_usable() {
        let long = |ext: &str| format!("{}{ext}", "가".repeat(300));
        for (from, to) in [
            ("기획안.docx", "기획안.docx".to_string()),
            (".gitignore", ".gitignore".to_string()),
            (" 앞의 빈칸.txt", " 앞의 빈칸.txt".to_string()),
            ("회의: 1차?.txt", "회의_ 1차_.txt".to_string()),
            ("a/b\\c", "a_b_c".to_string()),
            ("탭\t줄\n.txt", "탭_줄_.txt".to_string()),
            ("끝... ", "끝".to_string()),
            ("CON.txt", "_CON.txt".to_string()),
            ("com1", "_com1".to_string()),
            ("", "_".to_string()),
            ("...", "_".to_string()),
            ("   ", "_".to_string()),
            (&long(".docx"), format!("{}.docx", "가".repeat(235))),
            (&long(&format!(".{}", "x".repeat(40))), "가".repeat(240)),
            (&format!("{}.txt", "😀".repeat(200)), format!("{}.txt", "😀".repeat(118))),
        ] {
            let usable = usable_name(from);
            assert_eq!(usable, to, "{from:?}");
            assert!(validate_name(&usable).is_ok(), "{from:?}");
            assert_eq!(usable_name(&usable), usable, "{from:?}");
        }
    }

    #[test]
    fn names_windows_cannot_use_are_rejected() {
        for bad in ["", "  ", "a/b", "a:b", "con", "CON.txt", "com1", "끝.", "끝 ", "..", "a\tb"] {
            assert!(validate_name(bad).is_err(), "{bad:?}");
        }
        for good in ["기획안.docx", "com", "com10", "console.log", "a.b.c", ".gitignore", "COM0"] {
            assert!(validate_name(good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn a_sibling_with_the_same_prefix_is_not_inside() {
        let root = if cfg!(windows) { r"C:\a" } else { "/a" };
        let root = Path::new(root);
        assert!(is_inside(&root.join("b").join("c"), &root.join("b")));
        assert!(is_inside(&root.join("b"), &root.join("b")));
        assert!(!is_inside(&root.join("bc"), &root.join("b")));
        assert!(is_inside(&root.join("b"), root.ancestors().last().unwrap()));
    }

    #[test]
    fn computers_are_told_apart_from_their_shared_folders() {
        let server = |text: &str| server(Path::new(text)).map(str::to_string);
        assert_eq!(server(r"\\").as_deref(), Some(""));
        assert_eq!(server(r"\\nas").as_deref(), Some("nas"));
        assert_eq!(server(r"\\192.168.0.10\").as_deref(), Some("192.168.0.10"));
        for folder in [r"\\nas\자료", r"\\?\C:\a", r"\\?", r"\\.", r"C:\", "/home", ""] {
            assert_eq!(server(folder), None, "{folder}");
        }
    }

    #[test]
    fn addresses_are_split_into_what_is_logged_in_to() {
        let share = |text: &str| share(Path::new(text)).map(|share| display(&share));
        assert_eq!(share(r"\\nas\자료\사진\2026").as_deref(), Some(r"\\nas\자료"));
        assert_eq!(share(r"\\nas\자료\").as_deref(), Some(r"\\nas\자료"));
        assert_eq!(share(r"\\?\UNC\nas\자료\사진").as_deref(), Some(r"\\nas\자료"));
        assert_eq!(share(r"\\192.168.0.10").as_deref(), Some(r"\\192.168.0.10"));
        for local in
            [r"\\", r"\\?\C:\a", r"\\.\C:", r"\\wsl.localhost\Ubuntu\home", r"\\wsl$\Ubuntu", r"C:\a", "/home/a", ""]
        {
            assert_eq!(share(local), None, "{local}");
        }
        assert_eq!(address_name(Path::new(r"\\nas\자료\사진")), "사진 (nas)");
        assert_eq!(address_name(Path::new(r"\\192.168.0.10\자료")), "자료 (192.168.0.10)");
        assert_eq!(address_name(Path::new(r"\\nas")), "nas");
    }

    #[test]
    fn places_on_a_server_are_paths_too() {
        let home = Path::new("sftp://Nas.example/home/Minji");
        assert_eq!(display(&home.join("사진").join("a.jpg")), "sftp://nas.example/home/Minji/사진/a.jpg");
        assert_eq!(display(home.parent().unwrap()), "sftp://nas.example/home");
        assert_eq!(file_name(&home.join("사진")), "사진");
        assert!(is_inside(&home.join("사진"), home) && is_inside(home, Path::new("sftp://nas.example")));
        assert!(!is_inside(Path::new("sftp://nas.example/home/Minji2"), home));
        assert!(!is_inside(Path::new("sftp://nas.example/home/minji"), home), "대소문자를 가린다");
        assert!(!is_inside(Path::new("ftp://nas.example/home/Minji"), home));
        assert_eq!(display(&normalize(&home.join("../가/./나"))), "sftp://nas.example/home/가/나");
        assert!(is_root(Path::new("ftp://a:2121")) && !is_root(home));
        assert_eq!(address_name(home), "Minji (nas.example)");
        assert_eq!(address_name(Path::new("https://a.example:5006")), "a.example");
        assert_eq!(display(&expand(" \"SFTP://NAS:22/a b/\" ")), "sftp://nas/a b");
        // 드라이브처럼 생긴 이름도 서버 안에 머문다.
        let odd = child(&home.join("사진"), "Q: 답.txt");
        assert_eq!(display(&odd), "sftp://nas.example/home/Minji/사진/Q: 답.txt");
        assert_eq!((file_name(&odd), odd.parent()), ("Q: 답.txt".to_string(), Some(home.join("사진").as_path())));
        let moved = rebase(&odd, &home.join("사진"), Path::new("ftp://b/그림")).unwrap();
        assert_eq!(display(&moved), "ftp://b/그림/Q: 답.txt");
        assert_eq!(
            display(&free_name(home, "Q: 답.txt", false, &|_| false)),
            "sftp://nas.example/home/Minji/Q: 답.txt"
        );
        let moved = rebase(&home.join("사진/a.jpg"), &home.join("사진"), Path::new("ftp://b/그림")).unwrap();
        assert_eq!(display(&moved), "ftp://b/그림/a.jpg");
        assert!(is_full(home) && !is_full(Path::new("home")));
    }

    #[test]
    fn dots_are_resolved_without_leaving_the_root() {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let root = Path::new(root);
        assert_eq!(normalize(&root.join("a/../b/./c")), root.join("b").join("c"));
        assert_eq!(normalize(&root.join("../../a")), root.join("a"));
    }

    #[cfg(windows)]
    #[test]
    fn long_path_prefixes_are_hidden() {
        assert_eq!(display(Path::new(r"\\?\C:\a")), r"C:\a");
        assert_eq!(display(Path::new(r"\\?\UNC\nas\자료")), r"\\nas\자료");
        assert!(same(Path::new(r"C:\Users\A\"), Path::new(r"c:\users\a")));
    }
}
