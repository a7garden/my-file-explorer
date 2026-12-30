//! 이름 변경과 새로 만들기. 바로 끝나는 일이라 작업 목록에 올리지 않는다.

use super::{
    history::Action,
    partial_path,
    transfer::{create_file, throw},
    who_uses, Engine,
};
use crate::{
    error::{AppError, At, ErrorCode, Result},
    model::Renaming,
    paths,
    platform::{self, Elevated},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use unicode_normalization::UnicodeNormalization;

/// 고른 것의 새 자리를 고른 차례대로 정한다. 아무것도 바꾸지 않으므로, 누르기 전에 미리 보여 줄 때도 쓴다.
///
/// 확장자는 그대로 두고, 다른 파일의 이름과 겹치면 번호를 붙인다. 바뀌지 않는 것은 원래 자리가 나온다.
pub fn new_names(list: &[PathBuf], how: &Renaming) -> Result<Vec<PathBuf>> {
    match how {
        Renaming::Number { base } => numbered(list, base),
        Renaming::Replace { find, to } => replaced(list, find, to),
    }
}

/// `이름 (1).jpg`, `이름 (2).jpg`
fn numbered(list: &[PathBuf], base: &str) -> Result<Vec<PathBuf>> {
    paths::validate_name(base)?;
    let sources: HashSet<String> = list.iter().map(|p| paths::key(p)).collect();
    let mut number = 0;
    let place = |from: &PathBuf| {
        let name = paths::file_name(from);
        let is_dir = from.symlink_metadata().at(from)?.is_dir();
        let (_, ext) = paths::split_name(&name, is_dir);
        Ok(loop {
            number += 1;
            let to = from.with_file_name(format!("{base} ({number}){ext}"));
            // 고르지 않은 파일의 이름은 건너뛴다.
            if !paths::exists(&to) || sources.contains(&paths::key(&to)) {
                break to;
            }
        })
    };
    list.iter().map(place).collect()
}

fn replaced(list: &[PathBuf], find: &str, to: &str) -> Result<Vec<PathBuf>> {
    // 맥에서 온 이름은 자음과 모음이 풀려 있어, 붙여 적은 다음에 찾는다.
    let find: Vec<char> = find.nfc().collect();
    let wanted = |from: &PathBuf| -> Result<Option<(String, bool)>> {
        let name: String = paths::file_name(from).nfc().collect();
        let is_dir = from.symlink_metadata().at(from)?.is_dir();
        let (stem, ext) = paths::split_name(&name, is_dir);
        let Some(changed) = replace_all(stem, &find, to) else { return Ok(None) };
        let changed = changed.trim();
        if changed.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidName, "이름이 모두 지워지는 것이 있습니다").at(from));
        }
        let changed = format!("{changed}{ext}");
        paths::validate_name(&changed).map_err(|e| e.at(from))?;
        Ok((changed != name).then_some((changed, is_dir)))
    };
    let wanted = list.iter().map(wanted).collect::<Result<Vec<_>>>()?;
    // 이름을 내놓고 떠나는 것의 자리에는 다른 것이 와도 된다.
    let leaving: HashSet<String> =
        list.iter().zip(&wanted).filter(|(_, to)| to.is_some()).map(|(from, _)| paths::key(from)).collect();
    let mut taken = HashSet::new();
    let mut place = |(from, wanted): (&PathBuf, Option<(String, bool)>)| {
        let Some((name, is_dir)) = wanted else { return from.clone() };
        let (stem, ext) = paths::split_name(&name, is_dir);
        let numbered = (2..).map(|n| format!("{stem} ({n}){ext}"));
        let free = |to: &PathBuf| {
            let key = paths::key(to);
            !taken.contains(&key) && (leaving.contains(&key) || !paths::exists(to))
        };
        let to = [name.clone()].into_iter().chain(numbered).map(|name| from.with_file_name(name)).find(free).unwrap();
        taken.insert(paths::key(&to));
        to
    };
    Ok(list.iter().zip(wanted).map(&mut place).collect())
}

/// `find`를 모두 `to`로 바꾼다. 영문자는 크기가 달라도 찾는다. 들어 있지 않으면 `None`
fn replace_all(text: &str, find: &[char], to: &str) -> Option<String> {
    let letters: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    let mut found = false;
    while at < letters.len() {
        let here = letters.get(at..at + find.len()).filter(|_| !find.is_empty());
        if here.is_some_and(|here| here.iter().zip(find).all(|(a, b)| a == b || a.to_lowercase().eq(b.to_lowercase())))
        {
            out.push_str(to);
            at += find.len();
            found = true;
        } else {
            out.push(letters[at]);
            at += 1;
        }
    }
    found.then_some(out)
}

impl Engine {
    /// `admin`은 권한이 없다고 알린 뒤 사용자가 계속하기로 했을 때의 창이다. Windows의 관리자 확인 창을 거친다.
    pub fn rename(&self, path: &Path, name: &str, admin: Option<isize>) -> Result<PathBuf> {
        paths::validate_name(name).map_err(|e| e.at(path))?;
        if paths::is_root(path) {
            return Err(AppError::unsupported("디스크의 이름은 Windows 메뉴에서 바꿀 수 있습니다").at(path));
        }
        let to = path.with_file_name(name);
        if to == path {
            return Ok(to);
        }
        if paths::is_remote(path) {
            self.far_rename(path, &to)?;
            self.record("이름 변경", vec![Action::Moved { from: path.to_path_buf(), to: to.clone() }]);
            return Ok(to);
        }
        // 대소문자만 바꾸는 것은 같은 파일이므로 막지 않는다.
        if paths::exists(&to) && !paths::same(path, &to) {
            return Err(AppError::new(ErrorCode::AlreadyExists, "같은 이름이 이미 있습니다").at(&to));
        }
        {
            let _released = self.watcher().release(path);
            match admin {
                None => platform::rename(path, &to).at(path).map_err(|e| who_uses(path, e))?,
                Some(owner) => platform::elevated(&Elevated::Move(vec![(path.to_path_buf(), to.clone())]), owner)?,
            }
        }
        self.record("이름 변경", vec![Action::Moved { from: path.to_path_buf(), to: to.clone() }]);
        Ok(to)
    }

    /// 여러 개의 이름을 한꺼번에 바꾼다. 하나라도 안 되면 아무것도 바꾸지 않는다.
    pub fn rename_many(&self, list: &[PathBuf], how: &Renaming) -> Result<Vec<PathBuf>> {
        let pairs: Vec<_> = list.iter().cloned().zip(new_names(list, how)?).collect();
        let sources: HashSet<String> = list.iter().map(|p| paths::key(p)).collect();

        let mut done: Vec<Action> = Vec::new();
        let mut move_one = |from: &Path, to: &Path| -> Result<()> {
            let _released = self.watcher().release(from);
            platform::rename(from, to).at(from).map_err(|e| who_uses(from, e))?;
            done.push(Action::Moved { from: from.to_path_buf(), to: to.to_path_buf() });
            Ok(())
        };
        // 폴더와 그 안에 든 것을 함께 골랐으면 안쪽부터 바꾼다. 바깥부터 바꾸면 안에 든 것의 자리가 달라진다.
        let mut depths: BTreeMap<usize, Vec<(&PathBuf, &PathBuf)>> = BTreeMap::new();
        for (from, to) in pairs.iter().filter(|(from, to)| from != to) {
            depths.entry(from.components().count()).or_default().push((from, to));
        }
        let result = depths.values().rev().try_for_each(|pairs| {
            // 새 이름이 아직 바꾸지 않은 다른 파일과 겹치면 임시 이름을 거친다.
            if !pairs.iter().any(|(_, to)| sources.contains(&paths::key(to))) {
                return pairs.iter().try_for_each(|(from, to)| move_one(from, to));
            }
            let steps: Vec<_> =
                pairs.iter().map(|(from, to)| (from, partial_path(from.parent().unwrap_or(from)), to)).collect();
            steps.iter().try_for_each(|(from, aside, _)| move_one(from, aside))?;
            steps.iter().try_for_each(|(_, aside, to)| move_one(aside, to))
        });
        if result.is_err() {
            // 하나라도 안 되면 모두 원래대로 돌린다.
            for action in done.iter().rev() {
                if let Action::Moved { from, to } = action {
                    let _ = platform::rename(to, from);
                }
            }
            return result.map(|()| Vec::new());
        }
        if !done.is_empty() {
            self.record("이름 변경", done);
        }
        if depths.len() < 2 {
            return Ok(pairs.into_iter().map(|(_, to)| to).collect());
        }
        // 그것이 든 폴더의 이름도 바뀌었으면 바뀐 폴더 안의 자리를 알려 준다.
        let names: HashMap<String, &Path> = pairs.iter().map(|(from, to)| (paths::key(from), to.as_path())).collect();
        let now = |from: &PathBuf| {
            let mut parts: Vec<&Path> = from.ancestors().collect();
            let top = parts.pop().unwrap_or(from).to_path_buf();
            let names = parts.iter().rev().map(|part| names.get(&paths::key(part)).copied().unwrap_or(part));
            names.filter_map(Path::file_name).fold(top, |dir, name| paths::child(&dir, name))
        };
        Ok(pairs.iter().map(|(from, _)| now(from)).collect())
    }

    pub fn new_folder(&self, dir: &Path, admin: Option<isize>) -> Result<PathBuf> {
        let path = self.free_in(dir, "새 폴더", true)?;
        match admin {
            _ if paths::is_remote(dir) => self.far_make_dir(&path)?,
            None => fs::create_dir(&path).at(&path)?,
            Some(owner) => platform::elevated(&Elevated::NewFolder(path.clone()), owner)?,
        }
        self.record("새 폴더", vec![Action::FolderMade(path.clone())]);
        Ok(path)
    }

    /// `dir`에 새 폴더를 만들고 고른 것을 모두 넣는다. 하나라도 안 되면 아무것도 바꾸지 않는다.
    pub fn new_folder_with(&self, list: &[PathBuf], dir: &Path) -> Result<PathBuf> {
        if let Some(path) = list.iter().find(|path| paths::is_inside(dir, path)) {
            return Err(AppError::new(ErrorCode::IntoItself, "폴더를 그 폴더 안에 넣을 수 없습니다").at(path));
        }
        let folder = self.free_in(dir, "새 폴더", true)?;
        if paths::is_remote(dir) {
            return self.far_group(list, folder);
        }
        fs::create_dir(&folder).at(&folder)?;
        let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
        let result = list.iter().try_for_each(|from| {
            let is_dir = from.symlink_metadata().at(from)?.is_dir();
            // 찾은 것을 묶을 때는 서로 다른 폴더에 있던 같은 이름이 만나기도 한다.
            let to = paths::free_name(&folder, &paths::file_name(from), is_dir, &|_| false);
            let _released = self.watcher().release(from);
            platform::rename(from, &to).at(from).map_err(|e| who_uses(from, e))?;
            done.push((from.clone(), to));
            Ok(())
        });
        if let Err(error) = result {
            for (from, to) in done.iter().rev() {
                let _ = platform::rename(to, from);
            }
            let _ = platform::remove_dir(&folder);
            return Err(error);
        }
        let moved = done.into_iter().map(|(from, to)| Action::Moved { from, to });
        self.record("새 폴더로 묶기", [Action::FolderMade(folder.clone())].into_iter().chain(moved).collect());
        Ok(folder)
    }

    /// 서버에서는 같은 서버의 것끼리만 묶는다.
    fn far_group(&self, list: &[PathBuf], folder: PathBuf) -> Result<PathBuf> {
        let volume = self.volumes().of(&folder);
        if let Some(path) = list.iter().find(|path| self.volumes().of(path) != volume) {
            return Err(AppError::unsupported("다른 곳에 있는 것은 함께 묶을 수 없습니다").at(path));
        }
        self.far_make_dir(&folder)?;
        let mut names = HashSet::new();
        let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
        let result = list.iter().try_for_each(|from| {
            let name = paths::file_name(from);
            let to = paths::free_name(&folder, &name, false, &|path| names.contains(&paths::file_name(path)));
            names.insert(paths::file_name(&to));
            self.far_rename(from, &to)?;
            done.push((from.clone(), to));
            Ok(())
        });
        if let Err(error) = result {
            for (from, to) in done.iter().rev() {
                let _ = self.far_rename(to, from);
            }
            let _ = self.far_remove_dir(&folder);
            return Err(error);
        }
        let moved = done.into_iter().map(|(from, to)| Action::Moved { from, to });
        self.record("새 폴더로 묶기", [Action::FolderMade(folder.clone())].into_iter().chain(moved).collect());
        Ok(folder)
    }

    /// `ext`는 `.txt`처럼 점까지 적는다.
    pub fn new_file(&self, dir: &Path, ext: &str) -> Result<PathBuf> {
        let template = platform::new_templates()
            .into_iter()
            .find(|t| t.ext.eq_ignore_ascii_case(ext))
            .ok_or_else(|| AppError::unsupported("만들 수 없는 종류입니다"))?;
        let name = format!("새 {}{}", template.name, template.ext);
        if paths::is_remote(dir) {
            // 이 컴퓨터에서 만들어 올린다.
            let made = partial_path(&std::env::temp_dir());
            let content = platform::create_from_template(&template.ext, &made).and_then(|()| fs::read(&made).at(&made));
            throw(&made);
            return self.far_put(dir, "새로 만들기", &name, &content?);
        }
        let path = paths::free_name(dir, &name, false, &|_| false);
        platform::create_from_template(&template.ext, &path).map_err(|e| e.at(&path))?;
        self.record("새로 만들기", vec![Action::Created(path.clone())]);
        Ok(path)
    }

    fn far_put(&self, dir: &Path, label: &str, name: &str, content: &[u8]) -> Result<PathBuf> {
        let made = self.far_new_file(dir, name, content)?;
        self.record(label, vec![Action::Fixed(made.clone())]);
        Ok(made)
    }

    /// 복사해 둔 글자나 그림을 새 파일로 적는다. 이름은 `그림 2026-12-25 021530.png`처럼 붙여넣은 때로 짓는다.
    pub fn new_file_with(&self, dir: &Path, kind: &str, ext: &str, content: &[u8]) -> Result<PathBuf> {
        let [year, month, day, hour, minute, second] = platform::local_time(SystemTime::now()).unwrap_or_default();
        let name = format!("{kind} {year}-{month:02}-{day:02} {hour:02}{minute:02}{second:02}{ext}");
        if paths::is_remote(dir) {
            return self.far_put(dir, "붙여넣기", &name, content);
        }
        let made = create_file(dir, &name, |to| fs::write(to, content).at(dir).map(|()| true))?;
        let made = made.ok_or_else(AppError::cancelled)?;
        self.record("붙여넣기", vec![Action::Created(made.clone())]);
        Ok(made)
    }

    /// 고른 항목의 바로 가기를 `dir`에 만든다.
    pub fn link(&self, targets: &[PathBuf], dir: &Path) -> Result<Vec<PathBuf>> {
        let mut made = Vec::new();
        let mut result = Ok(());
        for target in targets {
            let name = format!("{} - 바로 가기{}", paths::file_name(target), platform::SHORTCUT_EXT);
            let path = paths::free_name(dir, &name, false, &|_| false);
            result = platform::create_shortcut(target, &path).map_err(|e| e.at(&path));
            if result.is_err() {
                break;
            }
            made.push(path);
        }
        self.record("바로 가기 만들기", made.iter().cloned().map(Action::Created).collect());
        result.map(|()| made)
    }

    /// 목록에서만 빠지고 폴더는 그대로다.
    pub fn remove_favorite(&self, id: i64) -> Result<()> {
        if let Some(removed) = self.store().remove_favorite(id)? {
            self.record("즐겨찾기 해제", vec![Action::FavoriteRemoved(removed)]);
        }
        Ok(())
    }
}
