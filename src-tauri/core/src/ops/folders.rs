//! 새 프로젝트를 시작할 때 늘 만드는 폴더들을 한 번에 만든다.

use super::{engine::Engine, history::Action};
use crate::{
    error::{AppError, At, ErrorCode, Result},
    model::FolderTree,
    paths, platform,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

/// 구성을 가져올 때 이보다 많은 폴더는 보지 않는다. 사람이 나눈 것이면 이만큼 되지 않는다
const MOST: usize = 200;
/// 프로그램이 스스로 받아 두는 것. 사람이 나눈 폴더가 아니다
const NOT_MINE: [&str; 2] = ["node_modules", "__pycache__"];

impl Engine {
    /// `dir`에 `name` 폴더를 만들고 그 안에 `inside`의 폴더들을 만든다. 안쪽 폴더는 `계약/견적서`처럼 적는다.
    /// 하나라도 만들 수 없으면 아무것도 남기지 않는다.
    pub fn new_folders(&self, dir: &Path, name: &str, inside: &[String]) -> Result<PathBuf> {
        let name = name.trim();
        paths::validate_name(name)?;
        let branches = branches(inside)?;
        let top = paths::child(dir, name);
        if self.free_in(dir, name, true)? != top {
            return Err(AppError::new(ErrorCode::AlreadyExists, "같은 이름이 이미 있습니다").at(&top));
        }
        let is_far = paths::is_remote(dir);
        let mut made = Vec::new();
        let result = std::iter::once(Vec::new()).chain(branches).try_for_each(|parts| {
            let path = parts.iter().fold(top.clone(), |dir, part| paths::child(&dir, part));
            if is_far {
                self.far_make_dir(&path)?;
            } else {
                fs::create_dir(&path).at(&path)?;
            }
            made.push(path);
            Ok(())
        });
        if let Err(error) = result {
            for path in made.iter().rev() {
                let _ = if is_far { self.far_remove_dir(path) } else { platform::remove_dir(path).at(path) };
            }
            return Err(error);
        }
        self.record("새 프로젝트 폴더", made.into_iter().map(Action::FolderMade).collect());
        Ok(top)
    }
}

/// 적은 것을 만들 차례대로 늘어놓는다. 윗폴더를 따로 적지 않았으면 채워 넣고, 두 번 적은 것은 하나로 친다.
fn branches(inside: &[String]) -> Result<Vec<Vec<String>>> {
    let mut seen = HashSet::new();
    let mut branches = Vec::new();
    for line in inside {
        let parts: Vec<String> =
            line.split(['/', '\\']).map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect();
        for length in 1..=parts.len() {
            paths::validate_name(&parts[length - 1])?;
            if seen.insert(parts[..length].join("/").to_lowercase()) {
                branches.push(parts[..length].to_vec());
            }
        }
    }
    Ok(branches)
}

/// `dir` 안에 든 폴더의 이름들. 윗단계부터 적고, 안쪽 폴더는 `계약/견적서`처럼 적는다. 파일은 가져오지 않는다.
pub fn folder_tree(dir: &Path) -> Result<FolderTree> {
    fs::read_dir(dir).at(dir)?;
    let mut folders: Vec<String> = Vec::new();
    let mut level = vec![(dir.to_path_buf(), String::new())];
    while !level.is_empty() {
        let mut next = Vec::new();
        for (dir, above) in &level {
            for item in paths::items(dir) {
                let name = item.file_name().to_string_lossy().nfc().collect::<String>();
                if is_mine(&name, &item) {
                    next.push((item.path(), format!("{above}{name}/")));
                }
            }
            // 한 단계를 다 가져오지 못하면 어떤 폴더의 안은 있고 어떤 폴더의 안은 없게 된다.
            if folders.len() + next.len() > MOST {
                if folders.is_empty() {
                    next.truncate(MOST);
                    folders = next.into_iter().map(|(_, name)| name).collect();
                }
                return Ok(FolderTree { folders: trimmed(folders), is_cut: true });
            }
        }
        folders.extend(next.iter().map(|(_, name)| name.clone()));
        level = next;
    }
    Ok(FolderTree { folders: trimmed(folders), is_cut: false })
}

fn trimmed(folders: Vec<String>) -> Vec<String> {
    folders.into_iter().map(|name| name.trim_end_matches('/').to_string()).collect()
}

/// 사람이 만든 폴더인지. 다른 곳으로 이어지는 링크와 숨긴 폴더, 프로그램이 만든 폴더는 뺀다.
fn is_mine(name: &str, item: &fs::DirEntry) -> bool {
    // 링크를 따라가지 않고 그 자리의 것을 본다.
    let Ok(meta) = item.metadata() else { return false };
    meta.is_dir()
        && !meta.is_symlink()
        && !platform::flags(name, &meta).hidden
        && !name.starts_with('.')
        && !NOT_MINE.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_folders_above_are_filled_in() {
        let of = |lines: &[&str]| {
            let lines: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
            branches(&lines).map(|list| list.iter().map(|parts| parts.join("/")).collect::<Vec<_>>())
        };
        let made = of(&["계약 / 견적서", "계약", "회의록", "", " ", "회의록/2024/", "Docs\\a", "docs/B"]).unwrap();
        assert_eq!(made, ["계약", "계약/견적서", "회의록", "회의록/2024", "Docs", "Docs/a", "docs/B"]);
        assert_eq!(of(&["자료", "견적:서"]).unwrap_err().code, ErrorCode::InvalidName);
        assert_eq!(of(&["자료/.."]).unwrap_err().code, ErrorCode::InvalidName);
    }

    #[test]
    fn only_folders_that_people_made_are_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let make = |name: &str| fs::create_dir_all(tmp.path().join(name)).unwrap();
        ["계약/견적서", "계약/계약서/2024", "자료", "node_modules/lib", ".git/objects"]
            .iter()
            .for_each(|name| make(name));
        fs::write(tmp.path().join("메모.txt"), "x").unwrap();
        let tree = folder_tree(tmp.path()).unwrap();
        let mut folders = tree.folders.clone();
        folders.sort();
        assert_eq!(folders, ["계약", "계약/견적서", "계약/계약서", "계약/계약서/2024", "자료"]);
        assert!(!tree.is_cut && tree.folders[..2].iter().all(|name| !name.contains('/')), "윗단계부터 적는다");
        assert_eq!(folder_tree(&tmp.path().join("없음")).unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn too_many_folders_are_taken_by_whole_levels() {
        let tmp = tempfile::tempdir().unwrap();
        for top in 0..3 {
            for inside in 0..70 {
                fs::create_dir_all(tmp.path().join(format!("{top}/{inside}"))).unwrap();
            }
        }
        let tree = folder_tree(tmp.path()).unwrap();
        assert_eq!((tree.folders.len(), tree.is_cut), (3, true));
        for more in 3..300 {
            fs::create_dir(tmp.path().join(more.to_string())).unwrap();
        }
        let tree = folder_tree(tmp.path()).unwrap();
        assert_eq!((tree.folders.len(), tree.is_cut), (MOST, true));
    }
}
