//! 앱의 폴더에 잠깐 꺼내 둔 것을 치우는 일.
//!
//! 꺼내 둔 파일을 다른 프로그램으로 열고 ‘다른 이름으로 저장’을 누르면 앱의 폴더가 먼저 나온다. 거기에 저장한 것까지 치우면
//! 사용자의 것을 잃는다. 그런 것은 남겨 두었다가 다음에 켤 때 사용자가 찾을 수 있는 폴더로 옮긴다.

use super::transfer;
use crate::{
    error::{At, Result},
    paths, platform,
};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// 앱이 꺼내 둔 파일인지
pub(crate) type IsOurs<'a> = &'a dyn Fn(&Path, &fs::Metadata) -> bool;

/// 사람이 저장한 것으로 보이는 이름인지. 프로그램은 일하는 동안 `~$보고서.docx`나 `보고서.tmp` 같은 것을 만들었다가 지운다.
fn is_saved_name(name: &str) -> bool {
    const PASSING: [&str; 12] =
        [".tmp", ".temp", ".bak", ".wbk", ".asd", ".asv", ".lock", ".lck", ".dwl", ".dwl2", ".swp", ".part"];
    let (stem, ext) = paths::split_name(name, false);
    // 엑셀은 저장하는 동안 `5A3F7000` 같은 이름을 쓴다.
    let is_code = ext.is_empty() && stem.len() == 8 && stem.bytes().all(|byte| byte.is_ascii_hexdigit());
    !name.starts_with(['~', '.', '$'])
        && !name.ends_with(['~', '#'])
        && !PASSING.contains(&ext.to_lowercase().as_str())
        && !["thumbs.db", "desktop.ini"].contains(&name.to_lowercase().as_str())
        && !is_code
}

/// `dir`에 든 것 가운데 사용자가 저장한 것. 폴더에 든 것이 모두 그러면 폴더째 적는다.
pub(crate) fn saved_in(dir: &Path, is_ours: IsOurs) -> Vec<PathBuf> {
    /// 앱이 꺼내 둔 것이 하나라도 있었는지 돌려준다.
    fn look(dir: &Path, is_ours: IsOurs, out: &mut Vec<PathBuf>) -> bool {
        let mut has_ours = false;
        for item in paths::items(dir) {
            let path = item.path();
            let Ok(about) = item.metadata() else { continue };
            if about.is_dir() {
                let mut inside = Vec::new();
                let is_mixed = look(&path, is_ours, &mut inside);
                has_ours |= is_mixed;
                if is_mixed || inside.is_empty() {
                    out.extend(inside);
                } else {
                    out.push(path);
                }
            } else if is_ours(&path, &about) {
                has_ours = true;
            } else if is_saved_name(&item.file_name().to_string_lossy()) {
                out.push(path);
            }
        }
        has_ours
    }
    let mut out = Vec::new();
    look(dir, is_ours, &mut out);
    out
}

/// 폴더째 치운다. 다른 프로그램이 쓰고 있는 것은 남는다.
pub(crate) fn clear(dir: &Path) {
    clear_but(dir, &[]);
}

/// `kept`만 남기고 치운다.
pub(crate) fn clear_but(dir: &Path, kept: &[PathBuf]) {
    for item in paths::items(dir) {
        let path = item.path();
        if kept.contains(&path) {
            continue;
        }
        match item.file_type() {
            Ok(kind) if kind.is_dir() => clear_but(&path, kept),
            _ => _ = platform::remove_file(&path),
        }
    }
    let _ = platform::remove_dir(dir);
}

/// 사용자가 저장해 둔 것을 `dir`로 옮기고, 옮긴 자리를 돌려준다. 아직 쓰고 있어서 옮기지 못한 것은 그 자리에 남는다.
pub fn bring_out(saved: &[PathBuf], dir: &Path) -> Vec<PathBuf> {
    saved.iter().filter_map(|from| carry(from, dir).ok()).collect()
}

fn carry(from: &Path, dir: &Path) -> Result<PathBuf> {
    let is_dir = from.is_dir();
    let to = paths::free_name(dir, &paths::file_name(from), is_dir, &|_| false);
    match platform::rename(from, &to) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
        done => return done.at(from).map(|()| to),
    }
    // 다른 디스크면 복사한 다음에 지운다.
    if is_dir {
        fs::create_dir(&to).at(&to)?;
        paths::items(from).try_for_each(|item| carry(&item.path(), &to).map(drop))?;
        let _ = platform::remove_dir(from);
        return Ok(to);
    }
    transfer::copy_file(from, &to, false, true, &mut |_| true)?;
    if let Err(error) = platform::remove_file(from) {
        // 원본이 남으면 켤 때마다 하나씩 늘어난다.
        let _ = platform::remove_file(&to);
        return Err(error).at(from);
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_programs_leave_for_a_moment_is_not_what_people_saved() {
        for name in ["보고서 (2).docx", "사진.JPG", "Makefile", "2026 일지.txt", "자료.db", "설정.ini"] {
            assert!(is_saved_name(name), "{name}");
        }
        let passing = [
            "~$보고서.docx",
            "~WRL0001.tmp",
            ".~lock.표.ods#",
            "5A3F7000",
            "도면.dwl2",
            "글.txt~",
            "Thumbs.db",
            "도면.BAK",
        ];
        for name in passing {
            assert!(!is_saved_name(name), "{name}");
        }
    }

    #[test]
    fn what_was_saved_is_brought_out_and_the_rest_is_cleared() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, out) = (tmp.path().join("1"), tmp.path().join("다운로드"));
        for name in [
            "보고서.docx",
            "보고서 (2).docx",
            "~$보고서.docx",
            "새 폴더/표.xlsx",
            "새 폴더/그림/1.png",
            "안/원본.txt",
            "안/고침.txt",
        ] {
            let path = name.split('/').fold(dir.clone(), |dir, part| dir.join(part));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        fs::create_dir_all(dir.join("빈 폴더")).unwrap();
        fs::create_dir(&out).unwrap();
        fs::write(out.join("보고서 (2).docx"), "다른 것").unwrap();

        let ours = ["보고서.docx", "원본.txt"];
        let mut saved = saved_in(&dir, &|path, _| ours.contains(&paths::file_name(path).as_str()));
        saved.sort();
        // 모두 저장한 것이면 폴더째다.
        assert_eq!(saved, [dir.join("보고서 (2).docx"), dir.join("새 폴더"), dir.join("안").join("고침.txt")]);
        clear_but(&dir, &saved);
        assert!(!dir.join("보고서.docx").exists() && !dir.join("빈 폴더").exists() && dir.join("안").exists());

        let mut names: Vec<_> = bring_out(&saved, &out).iter().map(|path| paths::file_name(path)).collect();
        names.sort();
        assert_eq!(names, ["고침.txt", "보고서 (2) (2).docx", "새 폴더"]);
        assert_eq!(fs::read(out.join("보고서 (2) (2).docx")).unwrap(), "보고서 (2).docx".as_bytes());
        assert!(out.join("새 폴더").join("그림").join("1.png").exists());
        clear(&dir);
        assert!(!dir.exists());
    }
}
