//! 서버의 파일을 잠깐 받아 두는 곳. 미리 보거나 다른 프로그램으로 열려면 이 컴퓨터에 있는 파일이어야 한다.
//!
//! 다른 프로그램으로 연 것은 고쳤는지 지켜보다가, 고쳤으면 서버에 올릴지 묻게 한다. 아직 올리지 않은 것은 앱을 닫아도 지우지 않고
//! 다음에 켰을 때 다시 묻는다. 앱을 닫은 뒤에도 문서는 열려 있을 수 있어서, 연 것은 하루 동안 두고 지켜본다.

use super::Item;
use crate::{
    connections::Connections,
    error::{AppError, At, ErrorCode, Result},
    listing::millis,
    model::{EditedFile, Entry},
    ops::{clear, clear_but, near_name, saved_in, RUNS},
    paths, platform,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 미리 보려고 받아 둔 것이 이보다 많아지면 오래된 것부터 치운다
const ROOM: u64 = 2 << 30;
/// 다른 프로그램으로 끌 때 바로 받아서 넘기는 크기. 다 받을 때까지 마우스를 놓지 못한다
const HANDED: u64 = 20 << 20;
/// 다른 프로그램으로 연 것을 앱을 닫고도 두는 동안
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
/// 0.11.1까지 쪽지를 적던 자리. 받은 파일과 이름이 겹칠 수 있었다
const OLD_NOTE: &str = "note.json";

/// 파일의 크기와 고친 때
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    size: u64,
    modified: i64,
}

impl Mark {
    fn far(item: &Item) -> Self {
        Self { size: item.size, modified: item.modified }
    }

    fn near(path: &Path) -> Result<Self> {
        let meta = fs::metadata(path).at(path)?;
        Ok(Self { size: meta.len(), modified: millis(meta.modified()) })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Held {
    /// 서버에서의 자리
    path: PathBuf,
    file: PathBuf,
    /// 받았거나 올렸을 때 서버에 있던 것의 모습
    far: Mark,
    /// 받았거나 마지막으로 올렸거나 올리지 않기로 한 것의 모습. 지금 모습이 이와 다르면 고친 것이다
    near: Mark,
    /// 고치고 올리지 않기로 했다. 서버의 것과 달라서 다시 볼 때는 새로 받는다
    #[serde(default)]
    is_left: bool,
    /// 다른 프로그램으로 열었다. 앱이 닫힐 때까지 둔다
    #[serde(skip)]
    is_open: bool,
    /// 그것을 연 창
    #[serde(skip)]
    window: String,
    /// 이 모습으로 고친 것은 이미 물었다
    #[serde(skip)]
    asked: Option<Mark>,
    /// 지난번에 보았을 때의 모습. 저장하는 도중에 묻지 않는다
    #[serde(skip)]
    seen: Option<Mark>,
}

impl Held {
    fn dir(&self) -> &Path {
        self.file.parent().unwrap_or(&self.file)
    }

    fn is_edited(&self) -> bool {
        Mark::near(&self.file).is_ok_and(|now| now != self.near)
    }

    /// 받은 폴더의 이름. 같은 파일을 다시 받아도 다르다
    fn id(&self) -> String {
        paths::file_name(self.dir())
    }

    /// 앱이 갑자기 꺼져도 고친 것을 잃지 않게 적어 둔다.
    fn note(&self) {
        if let Ok(text) = serde_json::to_vec(self) {
            let _ = fs::write(note_of(self.dir()), text);
        }
    }
}

/// 어느 파일을 받아 둔 것인지 적는 쪽지. 받은 폴더의 옆에 둔다.
fn note_of(dir: &Path) -> PathBuf {
    dir.with_extension("json")
}

pub struct Holds {
    /// 받은 것을 두는 폴더
    dir: PathBuf,
    /// 나중에 본 것이 뒤에 있다
    kept: Mutex<Vec<Held>>,
    /// 같은 파일은 한 번에 하나씩만 받는다
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// 지난번에 연 것 옆에 사용자가 다른 이름으로 저장한 것
    saved: Mutex<Vec<PathBuf>>,
    next: AtomicU64,
}

/// 전에 다른 프로그램으로 연 것과, 그것을 마지막으로 열거나 올린 때
fn noted(dir: &Path) -> Option<(Held, SystemTime)> {
    [note_of(dir), dir.join(OLD_NOTE)].iter().find_map(|note| {
        let held: Held = serde_json::from_slice(&fs::read(note).ok()?).ok()?;
        let at = fs::metadata(note).and_then(|about| about.modified()).ok()?;
        (held.dir() == dir).then_some((Held { is_open: true, ..held }, at))
    })
}

impl Holds {
    /// `dir`은 이 앱만 쓰는 폴더여야 한다. 전에 받아 두고 치우지 못한 것부터 치운다.
    pub fn new(dir: PathBuf) -> Self {
        let (mut kept, mut saved) = (Vec::new(), Vec::new());
        for dir in paths::items(&dir).map(|item| item.path()).filter(|path| path.is_dir()) {
            let Some((held, at)) = noted(&dir) else {
                clear(&dir);
                continue;
            };
            let mine = saved_in(&dir, &|path, _| path == held.file || path == dir.join(OLD_NOTE));
            // 아직 열어 두고 쓰는 중일 수 있다. 앱이 켜지기 전에 고친 것도, 켜진 뒤에 고치는 것도 알아본다.
            let is_new = at.elapsed().is_ok_and(|age| age < KEPT);
            if !is_new && !held.is_edited() {
                clear_but(&dir, &mine);
            }
            if held.file.exists() {
                held.note();
                let _ = platform::set_modified(&note_of(&dir), at);
                kept.push(held);
            }
            saved.extend(mine);
        }
        for note in paths::items(&dir).map(|item| item.path()).filter(|path| !path.is_dir()) {
            if !note.with_extension("").is_dir() {
                let _ = platform::remove_file(&note);
            }
        }
        // 남긴 폴더와 이름이 겹치지 않게 한다.
        let next = AtomicU64::new(crate::store::now_ms() as u64);
        Self { dir, kept: Mutex::new(kept), turns: Mutex::default(), saved: Mutex::new(saved), next }
    }

    /// 지난번에 연 것 옆에 사용자가 다른 이름으로 저장한 것. 한 번 가져가면 비어 있다.
    pub fn take_saved(&self) -> Vec<PathBuf> {
        std::mem::take(&mut self.saved.lock())
    }

    /// 앱을 닫을 때 부른다. 다른 프로그램으로 연 것은 아직 쓰고 있을 수 있어, 다음에 켤 때 치운다.
    pub fn close(&self) {
        for held in self.kept.lock().drain(..).filter(|held| !held.is_open) {
            clear(held.dir());
        }
    }

    /// 서버에 있는 것을 받아 둔 것. 고치고 올리지 않기로 한 것은 서버의 것이 아니다.
    fn find<T>(&self, path: &Path, work: impl FnOnce(&mut Held) -> T) -> Option<T> {
        let key = paths::key(path);
        self.kept.lock().iter_mut().rev().find(|held| !held.is_left && paths::key(&held.path) == key).map(work)
    }

    fn find_by<T>(&self, id: &str, work: impl FnOnce(&mut Held) -> T) -> Result<T> {
        let found = self.kept.lock().iter_mut().find(|held| held.id() == id).map(work);
        found.ok_or_else(|| AppError::new(ErrorCode::NotFound, "열어 둔 파일이 아닙니다"))
    }

    /// 이미 받아 둔 것. 서버에는 묻지 않는다.
    pub fn known(&self, path: &Path) -> Option<PathBuf> {
        self.find(path, |held| held.file.clone()).filter(|file| file.is_file())
    }

    /// 지금 서버에 있는 것을 받아 둔다. 받아 둔 것이 그대로면 다시 받지 않는다.
    pub fn take(&self, connections: &Connections, path: &Path, quit: &dyn Fn() -> bool) -> Result<(Entry, PathBuf)> {
        let turn = self.turns.lock().entry(paths::key(path)).or_default().clone();
        let _turn = loop {
            if let Some(turn) = turn.try_lock_for(Duration::from_millis(50)) {
                break turn;
            }
            if quit() {
                return Err(AppError::cancelled());
            }
        };
        let item = connections.on_server(path, |server, place| server.stat(place))?;
        if item.is_dir {
            return Err(AppError::new(ErrorCode::NotFound, "파일이 아닙니다").at(path));
        }
        let now = Mark::far(&item);
        // 고치고 아직 올리지 않은 것은 새로 받아서 덮지 않는다.
        let known = self.find(path, |held| (held.far == now || held.is_edited()).then(|| held.file.clone()));
        if let Some(file) = known.flatten().filter(|file| file.is_file()) {
            return Ok((item.entry(path), file));
        }
        let dir = self.dir.join(self.next.fetch_add(1, Ordering::Relaxed).to_string());
        fs::create_dir_all(&dir).at(&dir)?;
        let file = dir.join(near_name(&paths::file_name(path)));
        let near = download(connections, path, now, &file, quit).inspect_err(|_| clear(&dir))?;
        let (path, window) = (path.to_path_buf(), String::new());
        let entry = item.entry(&path);
        let (is_left, is_open, asked, seen) = (false, false, None, None);
        self.keep(Held { path, file: file.clone(), far: now, near, is_left, is_open, window, asked, seen });
        Ok((entry, file))
    }

    /// 받아 둔 것이 너무 많으면 오래된 것부터 치운다.
    fn keep(&self, new: Held) {
        let mut kept = self.kept.lock();
        // 서버에서 바뀌어 새로 받았으면 예전 것은 필요 없다.
        let key = paths::key(&new.path);
        let (old, rest): (Vec<_>, Vec<_>) =
            kept.drain(..).partition(|held| !held.is_open && paths::key(&held.path) == key);
        *kept = rest;
        old.iter().for_each(|held| clear(held.dir()));
        kept.push(new);
        let mut sum: u64 = kept.iter().map(|held| held.far.size).sum();
        while sum > ROOM {
            let last = kept.len() - 1;
            let Some(at) = kept[..last].iter().position(|held| !held.is_open) else { return };
            let old = kept.remove(at);
            sum -= old.far.size;
            clear(old.dir());
        }
    }

    /// 다른 프로그램으로 열 파일. 보기 전용으로 연결한 곳이면 고칠 수 없게 두어, 다른 이름으로 저장하게 한다.
    pub fn open(
        &self,
        connections: &Connections,
        window: &str,
        path: &Path,
        quit: &dyn Fn() -> bool,
    ) -> Result<PathBuf> {
        let ext = paths::split_name(&paths::file_name(path), false).1.trim_start_matches('.').to_lowercase();
        if RUNS.contains(&ext.as_str()) {
            return Err(AppError::unsupported("이 컴퓨터로 복사한 다음에 실행해 주세요").at(path));
        }
        let (_, file) = self.take(connections, path, quit)?;
        let is_fixed = connections.check_writable(path).is_err();
        if let Ok(mut permissions) = fs::metadata(&file).map(|meta| meta.permissions()) {
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(is_fixed);
            let _ = fs::set_permissions(&file, permissions);
        }
        self.find(path, |held| {
            (held.is_open, held.window) = (true, window.to_string());
            held.note();
        });
        Ok(file)
    }

    /// 열어 둔 것 가운데 새로 고친 것과, 그것을 연 창. 두 번 이어 보아 같은 모습일 때만 알리고, 한 번 알린 모습은 다시 알리지 않는다.
    pub fn edited(&self) -> Vec<(String, EditedFile)> {
        let mut found = Vec::new();
        for held in self.kept.lock().iter_mut().filter(|held| held.is_open) {
            // 저장하면서 잠시 지우는 프로그램도 있다.
            let Ok(now) = Mark::near(&held.file) else { continue };
            let is_still = held.seen.replace(now) == Some(now);
            if now != held.near && is_still && held.asked != Some(now) {
                held.asked = Some(now);
                let (id, path, name) = (held.id(), paths::display(&held.path), paths::file_name(&held.path));
                found.push((held.window.clone(), EditedFile { id, path, name }));
            }
        }
        found
    }

    /// 고친 것을 올릴 준비를 하고, 올릴 파일과 서버에서의 자리, 올리는 것의 모습을 돌려준다. 다 올리면 `sent`를 부른다.
    /// 받은 뒤에 서버의 파일도 바뀌었으면 `Changed`를 돌려준다. `anyway`면 그래도 올린다.
    pub fn send(&self, connections: &Connections, id: &str, anyway: bool) -> Result<(PathBuf, PathBuf, Mark)> {
        let (path, far) = self.find_by(id, |held| (held.path.clone(), held.far))?;
        connections.check_writable(&path)?;
        let is_same = match connections.on_server(&path, |server, place| server.stat(place)) {
            Ok(item) => Mark::far(&item) == far,
            // 그사이에 지워졌으면 새로 올린다.
            Err(error) if error.code == ErrorCode::NotFound => true,
            Err(error) => return Err(error),
        };
        if !is_same && !anyway {
            return Err(AppError::new(ErrorCode::Changed, "그사이 서버의 파일도 바뀌었습니다").at(path));
        }
        let (file, now) = self.find_by(id, |held| {
            // 이 모습으로는 다시 묻지 않는다. 올리는 동안 또 고치면 다시 묻는다.
            let now = Mark::near(&held.file);
            held.asked = now.as_ref().ok().copied();
            (held.file.clone(), now)
        })?;
        Ok((file, path, now?))
    }

    /// `sent` 모습이던 것을 올리는 일이 끝났다. 올리지 못했으면 고친 채로 남아, 앱을 다시 켰을 때 또 묻는다.
    pub fn sent(&self, connections: &Connections, id: &str, sent: Mark, is_done: bool) {
        let Ok(path) = self.find_by(id, |held| held.path.clone()) else { return };
        let there = if is_done { connections.on_server(&path, |server, place| server.stat(place)).ok() } else { None };
        let _ = self.find_by(id, |held| {
            if let Some(there) = there {
                (held.far, held.near, held.is_left) = (Mark::far(&there), sent, false);
                held.note();
            }
        });
    }

    /// 올리지 않기로 했다. 다시 고치면 또 묻는다.
    pub fn leave(&self, id: &str) {
        let _ = self.find_by(id, |held| {
            if let Some(asked) = held.asked {
                (held.near, held.is_left) = (asked, true);
                held.note();
            }
        });
    }

    /// 다른 프로그램에 끌어다 놓을 것을 받는다. 폴더가 있거나 크면 `None`이다.
    pub fn hand_out(&self, connections: &Connections, list: &[PathBuf]) -> Result<Option<Vec<PathBuf>>> {
        let mut size = 0;
        for path in list.iter().filter(|path| paths::is_remote(path)) {
            let item = connections.on_server(path, |server, place| server.stat(place))?;
            size += item.size;
            if item.is_dir || size > HANDED {
                return Ok(None);
            }
        }
        let near = |path: &PathBuf| {
            if !paths::is_remote(path) {
                return Ok(path.clone());
            }
            let (_, file) = self.take(connections, path, &|| false)?;
            // 받는 쪽이 언제 가져갈지 모르므로 앱을 닫을 때까지 둔다. 바로 열어서 고치는 프로그램도 있다.
            self.find(path, |held| {
                held.is_open = true;
                held.note();
            });
            Ok(file)
        };
        list.iter().map(near).collect::<Result<_>>().map(Some)
    }
}

fn download(connections: &Connections, path: &Path, mark: Mark, to: &Path, quit: &dyn Fn() -> bool) -> Result<Mark> {
    let mut file = File::create_new(to).at(to)?;
    let mut done = 0;
    connections.on_server(path, |server, place| {
        // 끊겼다가 다시 이어졌으면 받은 다음부터 받는다.
        server.read(place, done, &mut |part| {
            file.write_all(part).at(to)?;
            done += part.len() as u64;
            if quit() {
                Err(AppError::cancelled())
            } else {
                Ok(())
            }
        })
    })?;
    if done != mark.size {
        return Err(AppError::new(ErrorCode::VerifyFailed, "받은 크기가 서버와 다릅니다").at(path));
    }
    if let Some(after) = u64::try_from(mark.modified).ok().filter(|after| *after > 0) {
        let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(after));
    }
    drop(file);
    Mark::near(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{ConnectionDraft, LoginDraft},
        remote::samples::{Host, Kind, Yes, KINDS, PASSWORD, USER},
        secret::Secret,
        store::Store,
        watch::DirWatcher,
    };

    struct Lab {
        tmp: tempfile::TempDir,
        host: Host,
        connections: Connections,
        root: PathBuf,
        id: i64,
        holds: Holds,
    }

    impl Lab {
        fn new(kind: Kind) -> Self {
            let (tmp, host) = (tempfile::tempdir().unwrap(), Host::new(kind));
            let store = Arc::new(Store::in_memory().unwrap());
            let connections = Connections::new(store, Arc::new(DirWatcher::new(|_| {})), |_| {}).unwrap();
            let password = Some(Secret::new(PASSWORD));
            let login = LoginDraft { guest: false, user: USER.into(), password, save: false, key: None };
            let draft = ConnectionDraft { address: host.address.clone(), name: String::new(), login, read_only: false };
            let added = connections.add(draft, &Yes::default()).unwrap();
            let holds = Holds::new(tmp.path().join("받은 것"));
            Self { tmp, host, connections, root: added.path.into(), id: added.id, holds }
        }

        fn take(&self, name: &str) -> Result<PathBuf> {
            self.holds.take(&self.connections, &self.root.join(name), &|| false).map(|(_, file)| file)
        }

        fn open(&self, name: &str) -> Result<PathBuf> {
            self.holds.open(&self.connections, "main", &self.root.join(name), &|| false)
        }

        /// 다른 프로그램이 저장한 것처럼 고친다.
        fn edit(file: &Path, text: &str) {
            fs::write(file, text).unwrap();
        }

        /// 새로 고친 것의 번호. 두 번 보아야 알리므로, 한 번 본 것까지 더한다.
        fn told(&self) -> Vec<String> {
            let mut found = self.holds.edited();
            found.extend(self.holds.edited());
            assert!(found.iter().all(|(window, file)| window == "main" && file.name == "글.txt"));
            found.into_iter().map(|(_, file)| file.id).collect()
        }

        fn held(&self) -> usize {
            paths::items(&self.tmp.path().join("받은 것")).count()
        }

        /// 앱을 다시 켠다.
        fn next(&self) -> Holds {
            Holds::new(self.tmp.path().join("받은 것"))
        }

        /// 하루가 지난 것처럼 만든다.
        fn age(&self) {
            for note in paths::items(&self.tmp.path().join("받은 것")).filter(|item| item.path().is_file()) {
                platform::set_modified(&note.path(), SystemTime::now() - KEPT).unwrap();
            }
        }
    }

    #[test]
    fn a_file_is_fetched_once_until_it_changes() {
        for kind in KINDS {
            let lab = Lab::new(kind);
            lab.host.put("글.txt", "처음");
            let path = lab.root.join("글.txt");
            assert!(lab.holds.known(&path).is_none());
            let file = lab.take("글.txt").unwrap();
            assert_eq!(
                (fs::read(&file).unwrap(), paths::file_name(&file)),
                ("처음".into(), "글.txt".into()),
                "{kind:?}"
            );
            assert_eq!((lab.holds.known(&path), lab.take("글.txt").unwrap()), (Some(file.clone()), file.clone()));

            lab.host.put("글.txt", "바뀐 것입니다");
            let fresh = lab.take("글.txt").unwrap();
            assert_eq!(fs::read(&fresh).unwrap(), "바뀐 것입니다".as_bytes(), "{kind:?}");
            assert_eq!((file.exists(), lab.held()), (false, 1));
            assert_eq!(lab.take("없는 것.txt").unwrap_err().code, ErrorCode::NotFound);
            lab.host.put("폴더/a.txt", "");
            assert_eq!(lab.take("폴더").unwrap_err().code, ErrorCode::NotFound);
            lab.holds.close();
            assert_eq!(lab.held(), 0);
        }
    }

    #[test]
    fn a_dropped_or_given_up_download_leaves_nothing_half_done() {
        let lab = Lab::new(Kind::Sftp);
        let big: Vec<u8> = (0..2_000_000u32).map(|at| (at % 251) as u8).collect();
        lab.host.put("큰 것.bin", &big);
        lab.host.ways.cut_after(700_000);
        assert!(fs::read(lab.take("큰 것.bin").unwrap()).unwrap() == big);
        lab.host.put("다른 것.bin", &big);
        let given_up = lab.holds.take(&lab.connections, &lab.root.join("다른 것.bin"), &|| true);
        assert_eq!(given_up.map(drop).unwrap_err().code, ErrorCode::Cancelled);
        assert_eq!(lab.held(), 1);
    }

    #[test]
    fn an_edited_file_is_offered_once_for_each_change() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        let far = lab.root.join("글.txt");
        let send = |id: &str, anyway| lab.holds.send(&lab.connections, id, anyway);
        let file = lab.open("글.txt").unwrap();
        assert!(lab.told().is_empty());
        Lab::edit(&file, "고친 것");
        let id = lab.told().remove(0);
        assert!(lab.told().is_empty());
        // 고친 것을 새로 받은 것으로 덮지 않는다.
        assert_eq!(lab.open("글.txt").unwrap(), file);

        // 올리고 나면 그것이 서버의 것이다.
        let (from, to, sent) = send(&id, false).unwrap();
        assert_eq!((from, to), (file.clone(), far.clone()));
        lab.host.put("글.txt", "고친 것");
        lab.holds.sent(&lab.connections, &id, sent, true);
        assert!(lab.told().is_empty());
        assert_eq!(lab.take("글.txt").unwrap(), file);
        Lab::edit(&file, "두 번째로 고친 것");
        assert_eq!(lab.told(), [id.as_str()]);
        assert!(send(&id, false).is_ok());

        // 그사이에 서버의 것도 바뀌었으면 묻고 올린다.
        lab.host.put("글.txt", "누가 서버에서 고친 것입니다");
        assert_eq!(send(&id, false).unwrap_err().code, ErrorCode::Changed);
        assert!(send(&id, true).is_ok());
        lab.holds.leave(&id);
        assert!(lab.told().is_empty());
        Lab::edit(&file, "다시 고쳤다");
        assert_eq!(lab.told(), [id.as_str()]);

        lab.connections.set_read_only(lab.id, true).unwrap();
        assert_eq!(send(&id, true).unwrap_err().code, ErrorCode::ReadOnly);
        assert_eq!(send("없는 것", true).unwrap_err().code, ErrorCode::NotFound);
    }

    #[test]
    fn what_was_not_sent_survives_the_app_closing() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        lab.host.put("본 것.txt", "보기만");
        let file = lab.open("글.txt").unwrap();
        let seen = lab.take("본 것.txt").unwrap();
        Lab::edit(&file, "고치고 올리지 못한 것");
        let id = lab.told().remove(0);
        let (_, _, sent) = lab.holds.send(&lab.connections, &id, false).unwrap();
        lab.holds.sent(&lab.connections, &id, sent, false);
        assert!(lab.told().is_empty());
        lab.holds.close();
        assert!(!seen.exists());

        lab.age();
        let again = lab.next();
        again.edited();
        let (window, found) = again.edited().remove(0);
        assert_eq!((window.as_str(), &found.id, found.path), ("", &id, paths::display(&lab.root.join("글.txt"))));
        let (again_file, ..) = again.send(&lab.connections, &id, false).unwrap();
        assert_eq!(fs::read(again_file).unwrap(), "고치고 올리지 못한 것".as_bytes());
        again.leave(&id);
        again.close();
        // 정했으면 하루 뒤에 치운다.
        lab.next();
        assert!(file.exists());
        lab.age();
        lab.next();
        assert_eq!(lab.held(), 0);
    }

    #[test]
    fn what_is_edited_after_the_app_closed_is_asked_about_next_time() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        lab.host.put("넘긴 것.txt", "처음");
        let opened = lab.open("글.txt").unwrap();
        let handed = lab.holds.hand_out(&lab.connections, &[lab.root.join("넘긴 것.txt")]).unwrap().unwrap().remove(0);
        lab.holds.close();
        // 문서를 열어 둔 프로그램은 앱을 닫은 뒤에도 그 자리에 저장한다.
        fs::write(&opened, "앱을 닫고 나서 고친 것").unwrap();
        fs::write(&handed, "이것도 고친 것").unwrap();
        let again = lab.next();
        again.edited();
        let mut names: Vec<_> = again.edited().into_iter().map(|(_, file)| file.name).collect();
        names.sort();
        assert_eq!(names, ["글.txt", "넘긴 것.txt"]);
    }

    /// 문서를 연 프로그램이 파일을 잡고 있으면 하루가 지나도 지워지지 않는다. 지우지 못한 것을 잊으면, 그 뒤에 고친 것이 다음에 지워진다.
    #[cfg(windows)]
    #[test]
    fn a_document_that_stays_open_is_still_watched() {
        use std::os::windows::fs::OpenOptionsExt;
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        let file = lab.open("글.txt").unwrap();
        // 읽고 쓰는 것만 함께 할 수 있게 연다.
        let word = fs::OpenOptions::new().read(true).share_mode(3).open(&file).unwrap();
        lab.holds.close();
        lab.age();
        let again = lab.next();
        Lab::edit(&file, "앱을 다시 켠 뒤에 고친 것");
        drop(word);
        again.edited();
        assert_eq!(again.edited().len(), 1);
        again.close();
        assert_eq!(lab.next().kept.lock().len(), 1);
    }

    #[test]
    fn notes_of_the_version_before_are_read() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        let file = lab.open("글.txt").unwrap();
        lab.holds.close();
        let (note, old) = (note_of(file.parent().unwrap()), file.with_file_name(OLD_NOTE));
        let text = fs::read_to_string(&note).unwrap().replace(r#""is_left":false,"#, "");
        fs::remove_file(&note).unwrap();
        fs::write(&old, text).unwrap();
        Lab::edit(&file, "올리지 못한 것");
        let again = lab.next();
        again.edited();
        assert_eq!((again.edited().len(), again.take_saved().len(), note.exists()), (1, 0, true));
    }

    #[test]
    fn what_was_saved_beside_it_is_not_thrown_away() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        let file = lab.open("글.txt").unwrap();
        let (mine, lock) = (file.with_file_name("글 (고침).txt"), file.with_file_name("~$글.txt"));
        fs::write(&mine, "다른 이름으로 저장한 것").unwrap();
        fs::write(&lock, "").unwrap();
        lab.holds.close();
        assert_eq!(lab.next().take_saved(), [mine.clone()]);
        lab.age();
        let again = lab.next();
        assert_eq!(again.take_saved(), [mine.clone()]);
        assert!(again.take_saved().is_empty());
        assert!(mine.exists() && !file.exists() && !lock.exists());
        // 옮겨 가고 나면 폴더도 치운다.
        fs::remove_file(&mine).unwrap();
        lab.next();
        assert_eq!(lab.held(), 0);
    }

    #[test]
    fn what_is_saved_again_while_uploading_is_asked_about_again() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        let file = lab.open("글.txt").unwrap();
        Lab::edit(&file, "고친 것");
        let id = lab.told().remove(0);
        let (_, _, sent) = lab.holds.send(&lab.connections, &id, false).unwrap();
        lab.host.put("글.txt", "고친 것");
        // 올리는 동안 또 저장했고, 창에는 이미 물어 두었다.
        Lab::edit(&file, "올리는 동안 또 고친 것");
        assert_eq!(lab.told(), [id.as_str()]);
        lab.holds.sent(&lab.connections, &id, sent, true);
        lab.holds.close();
        let again = lab.next();
        again.edited();
        assert_eq!(again.edited().len(), 1);
    }

    #[test]
    fn a_file_with_the_name_of_our_note_is_only_a_file() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("note.json", "{}");
        let file = lab.open("note.json").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"{}");
        lab.holds.edited();
        assert!(lab.holds.edited().is_empty());
        Lab::edit(&file, "[]");
        lab.holds.edited();
        let (_, told) = lab.holds.edited().remove(0);
        let (_, _, sent) = lab.holds.send(&lab.connections, &told.id, false).unwrap();
        lab.host.put("note.json", "[]");
        lab.holds.sent(&lab.connections, &told.id, sent, true);
        assert_eq!(fs::read(&file).unwrap(), b"[]");
    }

    #[test]
    fn what_was_not_uploaded_is_not_shown_as_the_one_on_the_server() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("글.txt", "처음");
        let file = lab.open("글.txt").unwrap();
        Lab::edit(&file, "고친 것");
        let id = lab.told().remove(0);
        lab.holds.leave(&id);
        let shown = lab.take("글.txt").unwrap();
        assert_eq!(fs::read(&shown).unwrap(), "처음".as_bytes());
        // 아직 열려 있는 것을 다시 고치면 또 묻는다.
        Lab::edit(&file, "다시 고친 것");
        assert_eq!(lab.told(), [id.as_str()]);
    }

    #[test]
    fn programs_are_not_run_and_read_only_places_stay_so() {
        let lab = Lab::new(Kind::Sftp);
        lab.host.put("설치.EXE", "MZ");
        lab.host.put("글.txt", "가");
        lab.host.put("큰 것.bin", vec![0; HANDED as usize + 1]);
        assert_eq!(lab.open("설치.EXE").unwrap_err().code, ErrorCode::Unsupported);
        assert!(!fs::metadata(lab.open("글.txt").unwrap()).unwrap().permissions().readonly());
        lab.connections.set_read_only(lab.id, true).unwrap();
        assert!(fs::metadata(lab.open("글.txt").unwrap()).unwrap().permissions().readonly());

        let own = lab.tmp.path().join("내 것.txt");
        let out = lab.holds.hand_out(&lab.connections, &[own.clone(), lab.root.join("글.txt")]).unwrap().unwrap();
        assert_eq!((out.len(), &out[0], out[1].is_file()), (2, &own, true));
        assert!(lab.holds.hand_out(&lab.connections, &[lab.root.join("큰 것.bin")]).unwrap().is_none());
        assert!(lab.holds.hand_out(&lab.connections, std::slice::from_ref(&lab.root)).unwrap().is_none());
    }
}
