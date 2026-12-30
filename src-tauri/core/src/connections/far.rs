//! 서버에 있는 것을 보는 일. 디스크를 볼 때 `listing`과 `search`가 하는 일을 서버에 물어서 한다.

use super::Connections;
use crate::{
    error::{AppError, ErrorCode, Result},
    model::{Asked, Entry, FolderSize, Resolved},
    ops::is_partial_name,
    paths,
    remote::{walk, Item},
    search::{self, Finds},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn entries(dir: &Path, items: Vec<Item>) -> impl Iterator<Item = Entry> + '_ {
    // 올리는 중인 것은 다 될 때까지 보이지 않게 한다.
    let done = items.into_iter().filter(|item| !is_partial_name(&item.name));
    done.map(|item| item.entry(&paths::child(dir, &item.name)))
}

/// 서버 안의 자리 `inner`를 화면에서 쓰는 경로로 바꾼다. `path`는 `place`에 있다.
fn shown(path: &Path, place: &str, inner: &str) -> PathBuf {
    let parts = inner[place.len()..].split('/').filter(|part| !part.is_empty());
    parts.fold(path.to_path_buf(), |dir, part| paths::child(&dir, part))
}

impl Connections {
    pub fn far_list(&self, dir: &Path, quit: &dyn Fn() -> bool) -> Result<Vec<Entry>> {
        let items = self.on_server(dir, |server, place| server.list(place, quit))?;
        Ok(entries(dir, items).collect())
    }

    pub fn far_entry(&self, path: &Path) -> Result<Entry> {
        self.on_server(path, |server, place| server.stat(place).map(|item| item.entry(path)))
    }

    /// 주소가 폴더인지 파일인지 알아본다.
    pub fn far_resolve(&self, path: &Path) -> Result<Resolved> {
        let shown = paths::display(path);
        match self.far_entry(path) {
            Ok(entry) if entry.is_dir => Ok(Resolved::Folder { path: shown }),
            Ok(_) => Ok(Resolved::File { folder: path.parent().map(paths::display).unwrap_or_default(), path: shown }),
            Err(error) if error.code == ErrorCode::NotFound => Ok(Resolved::Missing { path: shown }),
            Err(error) => Err(error),
        }
    }

    /// 폴더 안의 모든 파일 크기를 더한다. 링크로 이어진 폴더에는 들어가지 않는다.
    pub fn far_size(
        &self,
        id: u64,
        dir: &Path,
        quit: &dyn Fn() -> bool,
        tell: &mut dyn FnMut(&FolderSize),
    ) -> Result<()> {
        let empty = FolderSize { id, bytes: 0, files: 0, folders: 0, done: false };
        let mut sum = empty.clone();
        let mut sent = Instant::now();
        self.on_server(dir, |server, place| {
            // 끊겼다가 다시 하면 처음부터 센다.
            sum = empty.clone();
            walk(server, place, quit, &mut |_, items| {
                for item in items {
                    if item.is_dir {
                        sum.folders += u64::from(!item.is_link);
                    } else {
                        sum.files += 1;
                        sum.bytes += item.size;
                    }
                }
                if sent.elapsed() >= Duration::from_millis(200) {
                    tell(&sum);
                    sent = Instant::now();
                }
                true
            })
        })?;
        sum.done = true;
        tell(&sum);
        Ok(())
    }

    /// 이름과 조건으로 찾아 `finds`에 담는다. 안의 글은 모두 받아 보아야 해서 찾지 않는다.
    pub fn far_search(
        &self,
        root: &Path,
        asked: Option<&Asked>,
        include_hidden: bool,
        quit: &(dyn Fn() -> bool + Sync),
        finds: &Finds,
    ) {
        let is_tucked = |inner: &str| !include_hidden && inner.split('/').any(|part| part.starts_with('.'));
        search::fed(asked, quit, finds, &mut |take| {
            let mut seen = 0;
            let _ = self.on_server(root, |server, place| {
                // 끊겼다가 다시 하면 이미 본 폴더는 건너뛴다.
                let mut nth = 0;
                walk(server, place, quit, &mut |dir, items| {
                    nth += 1;
                    if nth <= seen {
                        return true;
                    }
                    seen = nth;
                    if is_tucked(&dir[place.len()..]) {
                        return true;
                    }
                    let dir = shown(root, place, dir);
                    take(entries(&dir, items).filter(|entry| include_hidden || !entry.hidden).collect())
                })
            });
        });
    }

    /// 찾기를 시작하기 전에, 할 수 있는 것인지 본다.
    pub fn check_far_search(&self, root: &Path, asked: Option<&Asked>) -> Result<()> {
        if asked.is_some_and(|asked| !asked.inside.trim().is_empty()) {
            return Err(AppError::unsupported("서버에서는 문서 안의 글을 찾을 수 없습니다").at(root));
        }
        self.reach(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connections::{tests::with_servers::added, Peek},
        remote::samples::{Kind, KINDS},
    };

    fn names(mut list: Vec<Entry>) -> Vec<String> {
        list.sort_by(|a, b| a.path.cmp(&b.path));
        list.into_iter().map(|entry| entry.name).collect()
    }

    #[test]
    fn a_server_is_looked_through_like_a_disk() {
        for kind in KINDS {
            let (host, connections, root) = added(kind);
            host.put("사진/제주/바다.jpg", "1234");
            host.put("사진/메모.txt", "12");
            host.put("바다 이야기.txt", "1");
            host.put("~moving-다른 앱.txt", "1");
            let list = connections.far_list(&root, &|| false).unwrap();
            assert_eq!(names(list.clone()), ["~moving-다른 앱.txt", "바다 이야기.txt", "사진"], "{kind:?}");
            let photo = list.iter().find(|entry| entry.name == "사진").unwrap();
            assert_eq!((photo.is_dir, &photo.path), (true, &paths::display(&root.join("사진"))));
            assert_eq!(connections.far_entry(&root.join("사진").join("메모.txt")).unwrap().size, 2);

            let resolve = |path: &Path| connections.far_resolve(path).unwrap();
            let there = root.join("사진");
            assert_eq!(resolve(&there), Resolved::Folder { path: paths::display(&there) }, "{kind:?}");
            let file = there.join("메모.txt");
            assert_eq!(resolve(&file), Resolved::File { folder: paths::display(&there), path: paths::display(&file) });
            assert!(matches!(resolve(&root.join("없음")), Resolved::Missing { .. }), "{kind:?}");

            let mut sums = Vec::new();
            connections.far_size(7, &root, &|| false, &mut |sum| sums.push(sum.clone())).unwrap();
            assert_eq!(
                sums.last(),
                Some(&FolderSize { id: 7, bytes: 8, files: 4, folders: 2, done: true }),
                "{kind:?}"
            );
        }
    }

    /// 서버가 적어 보낸 이름을 그대로 이어 붙이면 이 컴퓨터의 파일을 가리키게 되기도 한다. 그것을 열거나 지우면 안 된다.
    #[test]
    fn no_name_from_a_server_leads_out_of_its_folder() {
        for kind in KINDS {
            let (host, connections, root) = added(kind);
            host.put("a.txt", "1");
            *host.ways.odd_names.lock() = vec!["..", "../밖.txt", "C:/Windows/win.ini", "/etc/passwd", "Q: 답.txt"];
            let list = connections.far_list(&root, &|| false).unwrap();
            for entry in &list {
                assert!(!entry.name.contains('/') && entry.name != "..", "{kind:?}: {entry:?}");
                assert_eq!(entry.path, format!("{}/{}", paths::display(&root), entry.name), "{kind:?}");
            }
            assert!(list.iter().any(|entry| entry.name == "Q: 답.txt"), "{kind:?}: {list:?}");
        }
    }

    #[test]
    fn names_are_searched_even_when_the_line_drops() {
        let (host, connections, root) = added(Kind::Ftp);
        host.put("사진/제주/바다.jpg", "1234");
        host.put("바다 이야기.txt", "1");
        host.put("다른 것.txt", "1");
        host.put(".숨김/바다.txt", "1");
        connections.server(&root).unwrap().0.close();
        let find_with = |name: &str, include_hidden| {
            let (finds, asked) = (Finds::default(), Asked { name: name.into(), ..Default::default() });
            connections.far_search(&root, (!name.is_empty()).then_some(&asked), include_hidden, &|| false, &finds);
            let mut found = Vec::new();
            loop {
                let part = finds.take();
                found.extend(part.entries);
                if part.done {
                    return names(found);
                }
            }
        };
        let find = |name: &str| find_with(name, false);
        assert_eq!(find_with("바다", true).len(), 3);
        assert_eq!(find("바다"), ["바다 이야기.txt", "바다.jpg"]);
        assert_eq!(find("ㅂㄷ"), ["바다 이야기.txt", "바다.jpg"]);
        assert_eq!(find(""), ["다른 것.txt", "바다 이야기.txt", "바다.jpg"]);
        let deep = Asked { inside: "글".into(), ..Default::default() };
        assert_eq!(connections.check_far_search(&root, Some(&deep)).unwrap_err().code, ErrorCode::Unsupported);
        assert_eq!(connections.peek(&root), Peek::Now);
    }
}
