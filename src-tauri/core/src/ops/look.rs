//! 디스크에 있는 것과 서버에 있는 것을 같은 눈으로 본다.

use super::engine::Volumes;
use crate::{
    error::{AppError, At, ErrorCode, Result},
    listing::millis,
    model::{Entry, FileBrief},
    paths,
    remote::{self, Server},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    File,
    Dir,
    /// 디스크에 있으면 무엇을 가리키는지는 아직 모른다. 서버에 있으면 파일을 가리킨다
    Link,
    /// 폴더를 가리키는 링크
    DirLink,
}

#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub what: What,
    pub size: u64,
    pub modified: i64,
}

impl About {
    pub fn is_dir(&self) -> bool {
        self.what == What::Dir
    }

    pub fn looks_dir(&self) -> bool {
        matches!(self.what, What::Dir | What::DirLink)
    }

    fn near(meta: &fs::Metadata) -> Self {
        let what = match meta {
            meta if meta.is_symlink() => What::Link,
            meta if meta.is_dir() => What::Dir,
            _ => What::File,
        };
        Self { what, size: meta.len(), modified: millis(meta.modified()) }
    }

    fn far(item: &remote::Item) -> Self {
        let what = match (item.is_dir, item.is_link) {
            (true, false) => What::Dir,
            (true, true) => What::DirLink,
            (false, true) => What::Link,
            (false, false) => What::File,
        };
        Self { what, size: item.size, modified: item.modified }
    }

    pub fn brief(&self, path: &Path) -> FileBrief {
        FileBrief {
            path: paths::display(path),
            name: paths::file_name(path),
            is_dir: self.looks_dir(),
            size: if self.looks_dir() { 0 } else { self.size },
            modified: self.modified,
        }
    }
}

/// 서버에 바로 묻는다. 쉬는 동안 끊겼으면 다시 접속해서 한 번 더 묻는다.
pub fn ask<T>(volumes: &dyn Volumes, path: &Path, work: impl Fn(&dyn Server, &str) -> Result<T>) -> Result<T> {
    let once = || {
        let (server, place) = volumes.server(path)?;
        work(&*server, &place).map_err(|error| volumes.noticed(path, error.at(path)))
    };
    match once() {
        Err(error) if error.code == ErrorCode::Disconnected && volumes.alive(&volumes.of(path)) => once(),
        told => told,
    }
}

pub fn far_entry(volumes: &dyn Volumes, path: &Path) -> Result<Entry> {
    ask(volumes, path, |server, place| server.stat(place).map(|item| item.entry(path)))
}

type Names = HashMap<String, About>;

/// 할 일을 적는 동안 쓰는 눈. 서버의 폴더는 한 번만 묻는다.
pub struct Eyes<'a> {
    volumes: &'a dyn Volumes,
    quit: &'a dyn Fn() -> bool,
    /// 읽어 본 서버의 폴더. 없는 폴더면 `None`
    dirs: RefCell<HashMap<String, Option<Names>>>,
}

impl<'a> Eyes<'a> {
    pub fn new(volumes: &'a dyn Volumes, quit: &'a dyn Fn() -> bool) -> Self {
        Self { volumes, quit, dirs: RefCell::default() }
    }

    /// 없으면 `NotFound`
    pub fn about(&self, path: &Path) -> Result<About> {
        if !paths::is_remote(path) {
            return path.symlink_metadata().map(|meta| About::near(&meta)).at(path);
        }
        if paths::is_root(path) {
            return Ok(About { what: What::Dir, size: 0, modified: 0 });
        }
        if path.parent().is_some_and(|dir| self.dirs.borrow().contains_key(&paths::key(dir))) {
            let found = self.there(path)?;
            return found.ok_or_else(|| AppError::new(ErrorCode::NotFound, "서버에 없습니다").at(path));
        }
        ask(self.volumes, path, |server, place| server.stat(place).map(|item| About::far(&item)))
    }

    /// 디스크의 링크가 가리키는 것. 서버와 주고받을 때는 링크를 그대로 옮길 수 없다.
    pub fn follow(&self, path: &Path, about: About) -> About {
        if about.what != What::Link || paths::is_remote(path) {
            return about;
        }
        match fs::metadata(path) {
            Ok(meta) if meta.is_dir() => About { what: What::DirLink, ..about },
            Ok(meta) => About { what: What::Link, ..About::near(&meta) },
            Err(_) => about,
        }
    }

    /// 그 자리에 있는 것. 서버면 그 폴더를 통째로 읽어 두고 거기에서 찾는다.
    pub fn there(&self, path: &Path) -> Result<Option<About>> {
        if !paths::is_remote(path) {
            return Ok(path.symlink_metadata().ok().map(|meta| About::near(&meta)));
        }
        let Some(dir) = path.parent().filter(|_| !paths::is_root(path)) else {
            return self.about(path).map(Some);
        };
        let key = paths::key(dir);
        if !self.dirs.borrow().contains_key(&key) {
            let names = self.names(dir)?;
            self.dirs.borrow_mut().insert(key.clone(), names);
        }
        let name = paths::file_name(path);
        let found = match self.dirs.borrow().get(&key) {
            Some(Some(names)) => names.get(&name).cloned(),
            _ => return Ok(None),
        };
        if found.is_some() || !name.starts_with('.') {
            return Ok(found);
        }
        // 점으로 시작하는 이름은 목록에 적어 주지 않는 서버가 있다.
        let look = |server: &dyn Server, place: &str| match server.hides_names() {
            true => server.stat(place).map(|item| Some(About::far(&item))),
            false => Ok(None),
        };
        let found = match ask(self.volumes, path, look) {
            Err(error) if error.code == ErrorCode::NotFound => None,
            told => told?,
        };
        if let (Some(about), Some(Some(names))) = (&found, self.dirs.borrow_mut().get_mut(&key)) {
            names.insert(name, about.clone());
        }
        Ok(found)
    }

    fn names(&self, dir: &Path) -> Result<Option<Names>> {
        // 이제 만들 폴더인지는 그것이 들어갈 폴더를 이미 읽었으면 묻지 않아도 안다.
        let above = dir.parent().filter(|_| !paths::is_root(dir)).map(paths::key);
        let is_new = above.is_some_and(|above| match self.dirs.borrow().get(&above) {
            Some(Some(names)) => !names.contains_key(&paths::file_name(dir)),
            Some(None) => true,
            None => false,
        });
        if is_new {
            return Ok(None);
        }
        match self.list(dir) {
            Ok(items) => Ok(Some(items.iter().map(|item| (item.name.clone(), About::far(item))).collect())),
            Err(error) if error.code == ErrorCode::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn list(&self, dir: &Path) -> Result<Vec<remote::Item>> {
        ask(self.volumes, dir, |server, place| server.list(place, self.quit))
    }

    /// 서버의 그 자리에 무엇이 있는지. 물어볼 수 없으면 없는 것으로 친다. 있는 것을 덮어쓰지 않는 일은 서버가 맡는다.
    pub fn is_there(&self, path: &Path) -> bool {
        paths::is_remote(path) && self.there(path).is_ok_and(|there| there.is_some())
    }

    /// 폴더에 든 것과, 그것이 `to` 안에서 놓일 자리. 이름순이고, 같은 이름을 물을 때도 이 차례로 나온다.
    pub fn inside(&self, from: &Path, to: &Path) -> Result<Vec<(PathBuf, PathBuf, About)>> {
        let mut out = Vec::new();
        if paths::is_remote(from) {
            out.extend(self.list(from)?.iter().map(|item| (paths::child(from, &item.name), About::far(item))));
        } else {
            for item in fs::read_dir(from).at(from)? {
                let item = item.at(from)?;
                out.push((item.path(), About::near(&item.metadata().at(item.path())?)));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        let lands = paths::is_remote(from) && !paths::is_remote(to);
        let mut used = HashSet::new();
        let place = |(path, about): (PathBuf, About)| {
            let to = if lands {
                to.join(landing(&paths::file_name(&path), about.looks_dir(), &mut used))
            } else {
                paths::child(to, path.file_name().unwrap_or_default())
            };
            (path, to, about)
        };
        Ok(out.into_iter().map(place).collect())
    }
}

/// 서버에 있던 이름을 이 컴퓨터에서 쓸 수 있게 고친다.
pub fn near_name(name: &str) -> String {
    paths::usable_name(&name.replace(remote::BACKSLASH, "_"))
}

/// 서버에서는 `a.txt`와 `A.txt`가 다른 파일이다. 한 폴더에 받을 때 겹치면 번호를 붙인다.
fn landing(name: &str, is_dir: bool, used: &mut HashSet<String>) -> String {
    let name = near_name(name);
    let (stem, ext) = paths::split_name(&name, is_dir);
    let numbered = (2..).map(|n| format!("{stem} ({n}){ext}"));
    [name.clone()].into_iter().chain(numbered).find(|name| used.insert(name.to_lowercase())).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_a_server_never_meet_in_one_folder() {
        let mut used = HashSet::new();
        let mut land = |name: &str, is_dir| landing(name, is_dir, &mut used);
        assert_eq!(land("A.txt", false), "A.txt");
        assert_eq!(land("a.txt", false), "a (2).txt");
        assert_eq!(land("a (2).txt", false), "a (2) (2).txt");
        assert_eq!(land("회의 12:30?.txt", false), "회의 12_30_.txt");
        assert_eq!(land("a\u{f05c}b", true), "a_b");
        assert_eq!(land("v1.2", true), "v1.2");
        assert_eq!(land("V1.2", true), "V1.2 (2)");
    }
}
