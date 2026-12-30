//! 압축 파일 안을 폴더처럼 본다. `C:\자료.zip\사진\바다.jpg`처럼, 압축 파일의 이름을 폴더 이름처럼 이어 적은 경로를 쓴다.
//!
//! 보고 꺼내기만 하고 압축 파일은 고치지 않는다. 파일을 열거나 미리 볼 때는 그 파일만 앱의 폴더에 꺼내 둔다. 거기서 고친 것은
//! 압축 파일에 들어가지 않으므로 읽기 전용으로 두어, 다른 이름으로 저장하게 한다. 꺼내 둔 것은 앱을 닫거나 다시 켤 때 치우고,
//! 사용자가 그 옆에 저장한 것은 남긴다.

use super::{archive::Unpack, clear, clear_but, saved_in};
use crate::{
    archive::{names::is_archive, stamp, Contents, Key, Package, Stamp},
    error::{AppError, At, ErrorCode, Result},
    listing::millis,
    model::Entry,
    paths, platform,
    secret::Secret,
    store::now_ms,
};
use parking_lot::{Mutex, MutexGuard};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs, iter,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, SystemTime},
};

/// 목록을 기억해 두는 압축 파일의 수
const KEPT: usize = 8;
/// 기억해 두는 비밀번호의 수. 하나하나 맞춰 보는 데 시간이 걸린다
const SECRETS: usize = 10;
/// 시키지 않은 일로 풀어도 되는 크기
const GLANCE: u64 = 64 << 20;
/// 앞에서부터 차례로 풀어야 하면, 하나를 꺼낼 때마다 그 앞의 것까지 다시 읽어야 한다
const GLANCE_IN_TURN: u64 = 16 << 20;
/// 미리 보려고 꺼내 둔 것이 이보다 많아지면 오래된 것부터 치운다
const ROOM: u64 = 2 << 30;
/// 다른 프로그램에 넘기려고 한 번에 꺼내는 크기. 다 꺼낼 때까지 아무것도 보여 줄 수 없다
const HANDED: u64 = 1 << 30;

/// 두 번 누르면 실행되는 것. 옆에 있어야 할 것이 없는 채로 실행하지 않게, 먼저 풀게 한다.
pub(crate) const RUNS: [&str; 18] = [
    "exe", "msi", "msix", "appx", "bat", "cmd", "com", "scr", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "reg",
    "lnk", "url",
];

/// 얼마나 기다려도 되는지
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Care {
    /// 사용자가 시킨 것
    Asked,
    /// 지나가다 보이는 것. 많이 풀어야 하면 그만둔다
    Glance,
}

/// 열어 본 압축 파일들
pub struct Archives {
    /// 꺼낸 것을 두는 폴더
    dir: PathBuf,
    /// 나중에 본 것이 뒤에 있다
    opened: Mutex<Vec<Arc<Opened>>>,
    /// 맞는 것을 확인한 비밀번호. 디스크에는 적지 않는다
    secrets: Mutex<Vec<Secret>>,
    taken: Mutex<Vec<Taken>>,
    /// 다른 프로그램에 넘긴 폴더와 그 크기. 아직 붙여넣는 중일 수 있어 앱을 닫아도 두고, 너무 많아지면 오래된 것부터 치운다
    handed: Mutex<VecDeque<(PathBuf, u64)>>,
    /// 지난번에 꺼내 둔 것 옆에 사용자가 저장한 것
    saved: Mutex<Vec<PathBuf>>,
    next: AtomicU64,
}

/// 미리 보려고 꺼내 둔 것 하나
struct Taken {
    dir: PathBuf,
    size: u64,
    /// 다른 프로그램으로 열었다. 앱이 닫힐 때까지 둔다
    is_used: bool,
}

/// 목록을 읽어 둔 압축 파일. 파일을 잡고 있지는 않아서 그동안 옮기거나 지울 수 있다.
struct Opened {
    /// 화면에 보이는 경로
    shown: PathBuf,
    /// 읽는 파일. 압축 파일 안에 든 압축 파일이면 꺼내 둔 것이다
    file: PathBuf,
    stamp: Stamp,
    is_random: bool,
    /// 풀 수 없는 것이 있는데 아직 알리지 않았다
    is_partial: AtomicBool,
    /// 맨 앞이 압축 파일 자신이다
    nodes: Vec<Node>,
    lock: Mutex<Lock>,
    /// 꺼내 둔 파일
    real: Mutex<HashMap<usize, PathBuf>>,
    /// 앞에서부터 풀어야 하는 것은 한 번에 하나씩만 꺼낸다
    turn: Mutex<()>,
}

#[derive(Default)]
struct Lock {
    key: Option<Key>,
    /// 맞는 것을 찾지 못했을 때 맞춰 본 비밀번호의 수
    tried: Option<usize>,
}

/// 안에 든 파일이나 폴더
struct Node {
    name: String,
    above: usize,
    is_dir: bool,
    size: u64,
    modified: Option<SystemTime>,
    is_locked: bool,
    /// 여기까지 푸는 데 읽어야 하는 크기
    reach: u64,
    /// 소문자로 적은 이름마다의 자리
    inside: BTreeMap<String, usize>,
}

impl Node {
    fn folder(name: &str, above: usize) -> Self {
        let inside = BTreeMap::new();
        Self { name: name.into(), above, is_dir: true, size: 0, modified: None, is_locked: false, reach: 0, inside }
    }
}

/// 목록에 적힌 것을 폴더 모양으로 바꾼다. 폴더가 따로 적혀 있지 않은 압축 파일도 많다.
fn grow(contents: &Contents) -> Vec<Node> {
    let mut nodes = vec![Node::folder("", 0)];
    let mut reach = 0u64;
    for entry in &contents.entries {
        reach = reach.saturating_add(entry.size);
        let mut at = 0;
        for (depth, name) in entry.parts.iter().enumerate() {
            let is_last = depth + 1 == entry.parts.len();
            let is_dir = !is_last || entry.is_dir;
            let key = name.to_lowercase();
            let made = if is_dir {
                Node::folder(name, at)
            } else {
                let (size, modified, is_locked) = (entry.size, entry.modified, entry.is_locked);
                Node { is_dir: false, size, modified, is_locked, reach, ..Node::folder(name, at) }
            };
            at = match nodes[at].inside.get(&key).copied() {
                Some(found) if is_dir && nodes[found].is_dir => found,
                // 이름이 같은 파일과 폴더가 함께 들었으면 폴더를, 파일이 둘이면 나중 것을 보여 준다. 다 풀면 둘 다 나온다.
                Some(found) if is_dir || !nodes[found].is_dir => {
                    nodes[found] = made;
                    found
                }
                Some(_) => break,
                None => {
                    let found = nodes.len();
                    nodes[at].inside.insert(key, found);
                    nodes.push(made);
                    found
                }
            };
            if is_last && is_dir {
                nodes[at].modified = entry.modified;
            }
        }
    }
    nodes
}

impl Opened {
    fn path(&self, at: usize) -> PathBuf {
        let mut path = self.shown.clone();
        path.extend(self.parts(at));
        path
    }

    /// 압축 파일 안에서의 자리
    fn parts(&self, mut at: usize) -> Vec<String> {
        let mut parts = Vec::new();
        while at != 0 {
            parts.push(self.nodes[at].name.clone());
            at = self.nodes[at].above;
        }
        parts.reverse();
        parts
    }

    fn entry(&self, at: usize, path: &Path) -> Entry {
        let node = &self.nodes[at];
        Entry {
            path: paths::display(path),
            name: node.name.clone(),
            is_dir: node.is_dir,
            size: node.size,
            modified: node.modified.map_or(0, |time| millis(Ok(time))),
            created: 0,
            hidden: false,
            system: false,
            read_only: false,
            is_link: false,
        }
    }

    /// 이것과 그 안에 든 것 모두
    fn within(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        let mut pending = vec![at];
        iter::from_fn(move || {
            let at = pending.pop()?;
            pending.extend(self.nodes[at].inside.values().rev());
            Some(at)
        })
    }

    /// 맞는 비밀번호를 찾아 둔다.
    fn unlock(&self, secrets: &[Secret], care: Care) -> Result<Key> {
        let mut lock = self.lock.lock();
        if let Some(key) = &lock.key {
            return Ok(key.clone());
        }
        // 맞춰 보는 데 시간이 걸려서, 지나가다 보이는 것마다 다시 하지는 않는다.
        if care == Care::Glance && lock.tried == Some(secrets.len()) {
            return Err(AppError::new(ErrorCode::Locked, "비밀번호가 필요합니다").at(&self.shown));
        }
        let found =
            Package::open(&self.file, secrets).and_then(|(mut package, contents)| package.unlock(&contents, secrets));
        match found {
            Ok(Some(key)) => {
                lock.key = Some(key.clone());
                Ok(key)
            }
            Ok(None) => Err(AppError::new(ErrorCode::Changed, "보는 동안 압축 파일이 바뀌었습니다").at(&self.shown)),
            Err(error) => {
                lock.tried = (error.code == ErrorCode::Locked).then_some(secrets.len());
                Err(error.at(&self.shown))
            }
        }
    }

    /// `picked`를 `dest`에 꺼내는 일
    fn order(&self, picked: &[usize], dest: PathBuf, secrets: Vec<Secret>, care: Care) -> Result<Unpack> {
        let all = || picked.iter().flat_map(|at| self.within(*at)).map(|at| &self.nodes[at]);
        let key = if all().any(|node| node.is_locked) { Some(self.unlock(&secrets, care)?) } else { None };
        let (files, size) = (all().filter(|node| !node.is_dir).count(), all().map(|node| node.size).sum());
        let only = picked.iter().map(|at| self.parts(*at)).collect();
        Ok(Unpack::known(self.file.clone(), only, dest, (secrets, key), (files as u64, size)))
    }
}

/// 압축 파일 안의 한 자리
struct Spot {
    opened: Arc<Opened>,
    at: usize,
}

/// 경로에 든 압축 파일과, 그 안에서의 자리. 이름만 `자료.zip`인 폴더는 압축 파일이 아니다.
fn split(path: &Path) -> Option<(PathBuf, Vec<String>)> {
    let mut parts = Vec::new();
    let mut found = None;
    for above in path.ancestors() {
        let Some(name) = above.file_name().map(|name| name.to_string_lossy().into_owned()) else { break };
        if is_archive(&name) {
            found = Some((above, parts.len()));
        }
        parts.push(name);
    }
    // 대부분은 여기서 끝난다. 디스크에는 압축 파일처럼 생긴 이름이 있을 때만 물어본다.
    found?;
    parts.reverse();
    path.ancestors().collect::<Vec<_>>().into_iter().rev().find_map(|above| {
        let name = above.file_name()?.to_string_lossy();
        if !is_archive(&name) || !above.is_file() {
            return None;
        }
        let depth = path.ancestors().take_while(|one| *one != above).count();
        Some((above.to_path_buf(), parts[parts.len() - depth..].to_vec()))
    })
}

/// 이 경로가 압축 파일 안을 가리키면 그 압축 파일. 압축 파일 자신은 아니다.
pub fn holder(path: &Path) -> Option<PathBuf> {
    split(path).filter(|(_, parts)| !parts.is_empty()).map(|(zip, _)| zip)
}

fn cannot_change(path: &Path) -> AppError {
    AppError::new(ErrorCode::ReadOnly, "압축 파일 안은 바꿀 수 없습니다").at(path)
}

/// 압축 파일 안의 것이면 바꾸지 못하게 한다.
pub fn check_writable(path: &Path) -> Result<()> {
    holder(path).map_or(Ok(()), |_| Err(cannot_change(path)))
}

/// 무엇을 넣을 폴더로 압축 파일이나 그 안을 고르지 못하게 한다.
pub fn check_dest(dir: &Path) -> Result<()> {
    split(dir).map_or(Ok(()), |_| Err(cannot_change(dir)))
}

/// 다른 프로그램에 넘긴 때를 적어 두는 빈 파일. 꺼내 둔 폴더의 옆에 둔다.
fn stamp_of(dir: &Path) -> PathBuf {
    dir.with_extension("out")
}

/// 넘긴 뒤에 사용자가 거기에 저장한 것. 고친 때를 넘긴 때와 견주어 안다.
fn saved_since(dir: &Path) -> Vec<PathBuf> {
    let handed = fs::metadata(stamp_of(dir)).and_then(|about| about.modified());
    let (Ok(handed), now) = (handed, SystemTime::now()) else { return Vec::new() };
    // 압축 파일에 앞날로 적혀 있던 것은 저장한 것이 아니다.
    saved_in(dir, &|_, about| !about.modified().is_ok_and(|at| at > handed && at <= now))
}

impl Archives {
    /// `dir`은 이 앱만 쓰는 폴더여야 한다. 전에 꺼내 두고 치우지 못한 것부터 치운다.
    pub fn new(dir: PathBuf) -> Self {
        let mut saved = Vec::new();
        for dir in paths::items(&dir).map(|item| item.path()).filter(|path| path.is_dir()) {
            let mine = saved_since(&dir);
            clear_but(&dir, &mine);
            saved.extend(mine);
        }
        for stamp in paths::items(&dir).map(|item| item.path()).filter(|path| !path.is_dir()) {
            if !stamp.with_extension("").is_dir() {
                let _ = platform::remove_file(&stamp);
            }
        }
        let _ = platform::remove_dir(&dir);
        Self {
            dir,
            opened: Mutex::default(),
            secrets: Mutex::default(),
            taken: Mutex::default(),
            handed: Mutex::default(),
            saved: Mutex::new(saved),
            // 남긴 폴더와 이름이 겹치지 않게 한다.
            next: AtomicU64::new(now_ms() as u64),
        }
    }

    /// 지난번에 꺼내 둔 것 옆에 사용자가 저장한 것. 한 번 가져가면 비어 있다.
    pub fn take_saved(&self) -> Vec<PathBuf> {
        std::mem::take(&mut self.saved.lock())
    }

    /// 앱을 닫을 때 부른다. 다른 프로그램에 넘긴 것은 아직 쓰고 있을 수 있어, 다음에 켤 때 치운다.
    pub fn close(&self) {
        for Taken { dir, is_used, .. } in self.taken.lock().drain(..) {
            if !is_used {
                clear(&dir);
            }
        }
    }

    pub fn secrets(&self) -> Vec<Secret> {
        self.secrets.lock().clone()
    }

    /// 맞는 비밀번호면 기억해 두고 `true`를 돌려준다. `path`는 잠겨 있다고 알린 압축 파일이다.
    pub fn unlock(&self, path: &Path, secret: Secret) -> Result<bool> {
        let file = if path.is_file() { path.to_path_buf() } else { self.real(path, Care::Asked, &|| false)? };
        let alone = std::slice::from_ref(&secret);
        let opens = Package::open(&file, alone).and_then(|(mut package, contents)| package.unlock(&contents, alone));
        match opens {
            Err(error) if error.code == ErrorCode::Locked => return Ok(false),
            opens => opens?,
        };
        let mut secrets = self.secrets.lock();
        secrets.retain(|known| known.reveal() != secret.reveal());
        secrets.insert(0, secret);
        secrets.truncate(SECRETS);
        Ok(true)
    }

    fn open(&self, file: &Path, shown: &Path, quit: &dyn Fn() -> bool) -> Result<Arc<Opened>> {
        let now = stamp(file).map_err(|error| error.at(shown))?;
        let key = paths::key(shown);
        let mut kept = self.opened.lock();
        if let Some(at) = kept.iter().position(|one| paths::key(&one.shown) == key) {
            let one = kept.remove(at);
            if one.file == file && one.stamp == now {
                kept.push(one.clone());
                return Ok(one);
            }
        }
        drop(kept);
        let (package, contents) = Package::open_until(file, &self.secrets(), quit).map_err(|error| error.at(shown))?;
        let one = Arc::new(Opened {
            shown: shown.to_path_buf(),
            file: file.to_path_buf(),
            stamp: now,
            is_random: package.is_random(),
            is_partial: contents.is_partial().into(),
            nodes: grow(&contents),
            lock: Mutex::default(),
            real: Mutex::default(),
            turn: Mutex::default(),
        });
        let mut kept = self.opened.lock();
        kept.push(one.clone());
        if kept.len() > KEPT {
            kept.remove(0);
        }
        Ok(one)
    }

    /// 압축 파일 안의 자리를 찾는다. `path`가 압축 파일 안이 아니면 `None`이다.
    /// `goes_in`이면 `path`에 있는 압축 파일의 안으로 들어간다.
    fn find(&self, path: &Path, goes_in: bool, quit: &dyn Fn() -> bool) -> Result<Option<Spot>> {
        let Some((zip, parts)) = split(path).filter(|(_, parts)| goes_in || !parts.is_empty()) else { return Ok(None) };
        let mut spot = Spot { opened: self.open(&zip, &zip, quit)?, at: 0 };
        for (nth, name) in parts.iter().enumerate() {
            let Spot { opened, at } = &spot;
            let found = opened.nodes[*at].inside.get(&name.to_lowercase()).copied();
            let at = found.ok_or_else(|| AppError::new(ErrorCode::NotFound, "압축 파일 안에 없습니다").at(path))?;
            let node = &opened.nodes[at];
            let enters = !node.is_dir && is_archive(&node.name) && (goes_in || nth + 1 < parts.len());
            spot = Spot { opened: opened.clone(), at };
            if enters {
                let file = self.take(&spot, Care::Asked, quit)?;
                spot = Spot { opened: self.open(&file, &spot.opened.path(at), quit)?, at: 0 };
            }
        }
        Ok(Some(spot))
    }

    /// 압축 파일이나 그 안의 폴더에 든 것. 압축 파일과 상관없는 곳이면 `None`이다.
    pub fn list(&self, dir: &Path, quit: &dyn Fn() -> bool) -> Result<Option<Vec<Entry>>> {
        let Some(Spot { opened, at }) = self.find(dir, true, quit)? else { return Ok(None) };
        if !opened.nodes[at].is_dir {
            return Err(AppError::new(ErrorCode::NotFound, "폴더가 아닙니다").at(dir));
        }
        let base = opened.path(at);
        let inside = opened.nodes[at].inside.values();
        Ok(Some(inside.map(|at| opened.entry(*at, &base.join(&opened.nodes[*at].name))).collect()))
    }

    /// 풀 수 없는 것이 있어 다 보이지 않는 압축 파일인지. 한 번 알린 것은 다시 말하지 않는다.
    pub fn is_partial(&self, dir: &Path) -> bool {
        let spot = self.find(dir, true, &|| false).ok().flatten();
        spot.is_some_and(|Spot { opened, .. }| opened.is_partial.swap(false, Ordering::Relaxed))
    }

    /// 안에 든 것 하나. 압축 파일 자신은 보통 파일이라 `None`이다.
    pub fn entry(&self, path: &Path) -> Result<Option<Entry>> {
        Ok(self.find(path, false, &|| false)?.map(|Spot { opened, at }| opened.entry(at, &opened.path(at))))
    }

    /// 폴더 안에 든 것 모두. 그 안의 폴더에 든 것까지
    pub fn everything(&self, dir: &Path) -> Result<Option<Vec<Entry>>> {
        let Some(Spot { opened, at }) = self.find(dir, true, &|| false)? else { return Ok(None) };
        Ok(Some(opened.within(at).skip(1).map(|at| opened.entry(at, &opened.path(at))).collect()))
    }

    /// 여러 파일을 읽을 수 있는 자리로 바꾼다. 압축 파일 안의 파일은 꺼내 두고 그 자리를 준다.
    pub fn real(&self, path: &Path, care: Care, quit: &dyn Fn() -> bool) -> Result<PathBuf> {
        match self.find(path, false, quit)? {
            Some(spot) => self.take(&spot, care, quit),
            None => Ok(path.to_path_buf()),
        }
    }

    /// 다른 프로그램으로 열 파일을 꺼낸다.
    pub fn open_outside(&self, path: &Path) -> Result<PathBuf> {
        let ext = paths::split_name(&paths::file_name(path), false).1.trim_start_matches('.').to_lowercase();
        if RUNS.contains(&ext.as_str()) && holder(path).is_some() {
            return Err(AppError::unsupported("압축을 푼 다음에 실행해 주세요").at(path));
        }
        let real = self.real(path, Care::Asked, &|| false)?;
        for taken in self.taken.lock().iter_mut().filter(|taken| real.starts_with(&taken.dir)) {
            // 다시 열 때 고쳐 적으면, 그 앞에 저장한 것을 꺼내 둔 것으로 잘못 안다.
            if !std::mem::replace(&mut taken.is_used, true) {
                let _ = fs::write(stamp_of(&taken.dir), "");
            }
        }
        Ok(real)
    }

    fn new_dir(&self) -> Result<PathBuf> {
        let dir = self.dir.join(self.next.fetch_add(1, Ordering::Relaxed).to_string());
        fs::create_dir_all(&dir).at(&dir)?;
        Ok(dir)
    }

    fn take(&self, Spot { opened, at }: &Spot, care: Care, quit: &dyn Fn() -> bool) -> Result<PathBuf> {
        let node = &opened.nodes[*at];
        let known = || opened.real.lock().get(at).filter(|path| path.is_file()).cloned();
        if let Some(path) = known() {
            return Ok(path);
        }
        if node.is_dir {
            return Err(AppError::new(ErrorCode::NotFound, "파일이 아닙니다").at(opened.path(*at)));
        }
        let is_heavy = if opened.is_random { node.size > GLANCE } else { node.reach > GLANCE_IN_TURN };
        if care == Care::Glance && is_heavy {
            return Err(AppError::unsupported("커서 바로 보여 주지 않습니다").at(opened.path(*at)));
        }
        let _turn = if opened.is_random { None } else { Some(wait(&opened.turn, quit)?) };
        if let Some(path) = known() {
            return Ok(path);
        }
        let dir = self.new_dir()?;
        let made = opened.order(&[*at], dir.clone(), self.secrets(), care).and_then(|order| order.now(quit));
        let path = match made {
            // 이름이 같은 것이 둘이면 둘 다 꺼내진다. 목록에 보이는 것은 나중 것이다.
            Ok(made) => made.into_iter().last().ok_or_else(|| AppError::other("압축 파일에서 꺼내지 못했습니다")),
            Err(error) => Err(error),
        };
        let path = path.map_err(|error| {
            clear(&dir);
            let locked = error.code == ErrorCode::Locked;
            error.at(if locked { opened.shown.clone() } else { opened.path(*at) })
        })?;
        if let Ok(mut permissions) = fs::metadata(&path).map(|meta| meta.permissions()) {
            permissions.set_readonly(true);
            let _ = fs::set_permissions(&path, permissions);
        }
        opened.real.lock().insert(*at, path.clone());
        self.keep(Taken { dir, size: node.size, is_used: false });
        Ok(path)
    }

    /// 꺼내 둔 것이 너무 많으면 오래된 것부터 치운다.
    fn keep(&self, new: Taken) {
        let mut taken = self.taken.lock();
        taken.push(new);
        let mut sum: u64 = taken.iter().map(|one| one.size).sum();
        while sum > ROOM {
            let last = taken.len() - 1;
            let Some(old) = taken[..last].iter().position(|one| !one.is_used) else { return };
            let old = taken.remove(old);
            sum -= old.size;
            clear(&old.dir);
        }
    }

    /// 압축 파일 안에서 고른 것을 `dest`에 꺼내는 일. 압축 파일마다 하나씩 만든다.
    pub fn orders(&self, list: &[PathBuf], dest: &Path) -> Result<Vec<Unpack>> {
        let mut groups: Vec<(Arc<Opened>, Vec<usize>)> = Vec::new();
        for path in list {
            let Some(Spot { opened, at }) = self.find(path, false, &|| false)? else { continue };
            match groups.iter_mut().find(|(one, _)| Arc::ptr_eq(one, &opened)) {
                Some((_, picked)) => picked.push(at),
                None => groups.push((opened, vec![at])),
            }
        }
        let order = |(opened, picked): (Arc<Opened>, Vec<usize>)| {
            opened.order(&picked, dest.to_path_buf(), self.secrets(), Care::Asked)
        };
        groups.into_iter().map(order).collect()
    }

    /// 다른 프로그램에 넘길 것을 앱의 폴더에 꺼낸다. 압축 파일 안의 것이 아니면 그대로 둔다. 너무 크면 `None`이다.
    pub fn hand_out(&self, list: Vec<PathBuf>, quit: &dyn Fn() -> bool) -> Result<Option<Vec<PathBuf>>> {
        if list.iter().all(|path| holder(path).is_none()) {
            return Ok(Some(list));
        }
        let dir = self.new_dir()?;
        let orders = self.orders(&list, &dir)?;
        let size = orders.iter().map(Unpack::size).sum::<u64>();
        if size > HANDED {
            clear(&dir);
            return Ok(None);
        }
        let mut out: Vec<_> = list.into_iter().filter(|path| holder(path).is_none()).collect();
        for order in orders {
            out.extend(order.now(quit).inspect_err(|_| clear(&dir))?);
        }
        let _ = fs::write(stamp_of(&dir), "");
        let mut handed = self.handed.lock();
        handed.push_back((dir, size));
        while handed.iter().map(|(_, size)| size).sum::<u64>() > ROOM {
            handed.pop_front().into_iter().for_each(|(old, _)| clear_but(&old, &saved_since(&old)));
        }
        Ok(Some(out))
    }
}

/// 차례를 기다린다. 그만두면 그만 기다린다.
fn wait<'a>(turn: &'a Mutex<()>, quit: &dyn Fn() -> bool) -> Result<MutexGuard<'a, ()>> {
    loop {
        if let Some(turn) = turn.try_lock_for(Duration::from_millis(50)) {
            return Ok(turn);
        }
        if quit() {
            return Err(AppError::cancelled());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{
        samples::{egg, every, gz, seven_z, tar, How, Item},
        tests::{raw, zip_of},
    };
    use std::time::Instant;

    struct Lab {
        tmp: tempfile::TempDir,
        archives: Archives,
    }

    const TREE: [Item; 6] = [
        ("사진/바다.jpg", b"sea"),
        ("사진/안/산.jpg", b"mountain"),
        ("사진/빈 폴더/", b""),
        ("글.txt", "가나다".as_bytes()),
        ("설치.exe", b"MZ"),
        ("사진/글.txt", b"other"),
    ];

    impl Lab {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let archives = Archives::new(tmp.path().join("꺼낸 것"));
            Self { tmp, archives }
        }

        fn at(&self, path: &str) -> PathBuf {
            path.split('/').fold(self.tmp.path().to_path_buf(), |dir, name| dir.join(name))
        }

        fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
            fs::write(self.at(name), bytes).unwrap();
        }

        fn names(&self, dir: &str) -> Vec<String> {
            let list = self.archives.list(&self.at(dir), &|| false).unwrap().unwrap();
            let mut names: Vec<_> = list
                .into_iter()
                .map(|entry| {
                    assert_eq!(entry.path, paths::display(&self.at(dir).join(&entry.name)));
                    entry.name + if entry.is_dir { "/" } else { "" }
                })
                .collect();
            names.sort();
            names
        }

        fn real(&self, path: &str) -> Result<PathBuf> {
            self.archives.real(&self.at(path), Care::Asked, &|| false)
        }
    }

    #[test]
    fn an_archive_is_looked_into_like_a_folder() {
        let lab = Lab::new();
        let zips = [("묶음.zip", zip_of(&TREE.map(|(name, data)| raw(name, data))))].into_iter().chain(every(&TREE));
        for (name, bytes) in zips {
            lab.put(name, bytes);
            assert_eq!(lab.names(name), ["글.txt", "사진/", "설치.exe"], "{name}");
            assert_eq!(lab.names(&format!("{name}/사진")), ["글.txt", "바다.jpg", "빈 폴더/", "안/"], "{name}");
            assert!(lab.names(&format!("{name}/사진/빈 폴더")).is_empty());
            let entry = |path: &str| lab.archives.entry(&lab.at(&format!("{name}/{path}")));
            let photo = entry("사진/안/산.jpg").unwrap().unwrap();
            assert_eq!((photo.name.as_str(), photo.size, photo.is_dir), ("산.jpg", 8, false));
            assert!(photo.modified > 1_700_000_000_000 && entry("사진").unwrap().unwrap().is_dir);
            assert_eq!(entry("없는 것.txt").unwrap_err().code, ErrorCode::NotFound);
            assert_eq!(lab.archives.everything(&lab.at(name)).unwrap().unwrap().len(), 8);
            // 파일은 읽을 때에만 꺼내고, 꺼낸 것은 고칠 수 없다.
            let real = lab.real(&format!("{name}/사진/글.txt")).unwrap();
            assert_eq!((fs::read(&real).unwrap(), paths::file_name(&real)), (b"other".to_vec(), "글.txt".to_string()));
            assert!(fs::metadata(&real).unwrap().permissions().readonly());
            assert_eq!(lab.real(&format!("{name}/사진/글.txt")).unwrap(), real);
        }
        // 압축 파일과 상관없는 것은 그대로다.
        lab.put("보통.txt", "x");
        assert_eq!(lab.real("보통.txt").unwrap(), lab.at("보통.txt"));
        assert_eq!(lab.real("묶음.zip").unwrap(), lab.at("묶음.zip"));
        assert!(lab.archives.entry(&lab.at("묶음.zip")).unwrap().is_none());
        assert!(lab.archives.list(lab.tmp.path(), &|| false).unwrap().is_none());
    }

    #[test]
    fn a_folder_named_like_an_archive_stays_a_folder() {
        let lab = Lab::new();
        fs::create_dir_all(lab.at("백업.zip/안")).unwrap();
        fs::write(lab.at("백업.zip/안/속.zip"), zip_of(&[raw("a.txt", "a")])).unwrap();
        assert!(holder(&lab.at("백업.zip/안")).is_none() && check_dest(&lab.at("백업.zip/안")).is_ok());
        assert_eq!(holder(&lab.at("백업.zip/안/속.zip/a.txt")), Some(lab.at("백업.zip/안/속.zip")));
        assert!(
            holder(&lab.at("백업.zip/안/속.zip")).is_none() && check_writable(&lab.at("백업.zip/안/속.zip")).is_ok()
        );
        assert_eq!(check_dest(&lab.at("백업.zip/안/속.zip")).unwrap_err().code, ErrorCode::ReadOnly);
        assert_eq!(check_writable(&lab.at("백업.zip/안/속.zip/a.txt")).unwrap_err().code, ErrorCode::ReadOnly);
        assert_eq!(lab.names("백업.zip/안/속.zip"), ["a.txt"]);
    }

    #[test]
    fn an_archive_inside_an_archive_opens_too() {
        let lab = Lab::new();
        let inner = zip_of(&[raw("깊은 곳/속.txt", "안의 안")]);
        lab.put("겉.egg", egg(&[("폴더/속.zip", &inner), ("폴더/a.txt", b"a")], true));
        assert_eq!(lab.names("겉.egg/폴더"), ["a.txt", "속.zip"]);
        assert!(!lab.archives.entry(&lab.at("겉.egg/폴더/속.zip")).unwrap().unwrap().is_dir);
        assert_eq!(lab.names("겉.egg/폴더/속.zip"), ["깊은 곳/"]);
        assert_eq!(fs::read(lab.real("겉.egg/폴더/속.zip/깊은 곳/속.txt").unwrap()).unwrap(), "안의 안".as_bytes());
    }

    #[test]
    fn a_changed_archive_is_read_again() {
        let lab = Lab::new();
        lab.put("일.zip", zip_of(&[raw("a.txt", "하나")]));
        let before = lab.real("일.zip/a.txt").unwrap();
        lab.put("일.zip", zip_of(&[raw("a.txt", "하나 둘"), raw("b.txt", "")]));
        assert_eq!(lab.names("일.zip"), ["a.txt", "b.txt"]);
        let after = lab.real("일.zip/a.txt").unwrap();
        assert_ne!(before, after);
        assert_eq!(fs::read(after).unwrap(), "하나 둘".as_bytes());
        // 보고 있어도 압축 파일을 옮기거나 지울 수 있다.
        fs::rename(lab.at("일.zip"), lab.at("이.zip")).unwrap();
        assert_eq!(lab.archives.list(&lab.at("일.zip"), &|| false).unwrap(), None);
    }

    #[test]
    fn a_password_is_asked_once() {
        let lab = Lab::new();
        let how = How { is_solid: true, password: Some("비밀 1!"), hides_names: false };
        lab.put("보임.7z", seven_z(&TREE, how));
        lab.put("숨김.7z", seven_z(&TREE, How { hides_names: true, ..how }));
        assert_eq!(lab.names("보임.7z").len(), 3);
        for (code, path) in [
            (lab.archives.list(&lab.at("숨김.7z"), &|| false).map(|_| ()), "숨김.7z"),
            (lab.real("보임.7z/글.txt").map(|_| ()), "보임.7z"),
        ] {
            // 화면이 어느 압축 파일의 비밀번호를 물을지 알 수 있어야 한다.
            let error = code.unwrap_err();
            assert_eq!((error.code, error.path), (ErrorCode::Locked, Some(paths::display(&lab.at(path)))));
        }
        assert!(!lab.archives.unlock(&lab.at("숨김.7z"), Secret::new("틀림")).unwrap());
        assert!(!lab.archives.unlock(&lab.at("보임.7z"), Secret::new("틀림")).unwrap());
        assert!(lab.archives.secrets().is_empty());
        assert!(lab.archives.unlock(&lab.at("숨김.7z"), Secret::new("비밀 1!")).unwrap());
        assert_eq!(lab.names("숨김.7z").len(), 3);
        // 한 번 맞은 비밀번호는 다른 압축 파일에도 맞춰 본다.
        assert_eq!(fs::read(lab.real("보임.7z/글.txt").unwrap()).unwrap(), "가나다".as_bytes());
    }

    #[test]
    fn programs_are_not_run_from_inside() {
        let lab = Lab::new();
        lab.put("일.zip", zip_of(&TREE.map(|(name, data)| raw(name, data))));
        let open = |path: &str| lab.archives.open_outside(&lab.at(path));
        assert_eq!(open("일.zip/설치.exe").unwrap_err().code, ErrorCode::Unsupported);
        let used = open("일.zip/글.txt").unwrap();
        let seen = lab.real("일.zip/사진/글.txt").unwrap();
        lab.put("밖.exe", "MZ");
        assert_eq!(open("밖.exe").unwrap(), lab.at("밖.exe"));
        // 다른 프로그램으로 연 것은 앱을 닫을 때 그대로 두고, 다시 켤 때 치운다.
        lab.archives.close();
        assert!(used.exists() && !seen.exists());
        Archives::new(lab.at("꺼낸 것"));
        assert!(!used.exists() && !lab.at("꺼낸 것").exists());
    }

    #[test]
    fn what_was_saved_beside_what_was_taken_out_is_not_cleared() {
        let lab = Lab::new();
        lab.put("묶음.zip", zip_of(&TREE.map(|(name, data)| raw(name, data))));
        let open = || lab.archives.open_outside(&lab.at("묶음.zip/글.txt")).unwrap();
        // 파일에 적히는 때는 촘촘하지 않다.
        let save = |path: &Path| {
            std::thread::sleep(Duration::from_millis(40));
            fs::write(path, "저장한 것").unwrap();
        };
        let mine = open().with_file_name("글 (고침).txt");
        save(&mine);
        let opened = open();
        let handed = lab.archives.hand_out(vec![lab.at("묶음.zip/사진")], &|| false).unwrap().unwrap().remove(0);
        save(&handed.join("바다.jpg"));
        lab.archives.close();

        let next = Archives::new(lab.at("꺼낸 것"));
        let mut saved = next.take_saved();
        saved.sort();
        assert_eq!(saved, [mine, handed.join("바다.jpg")]);
        assert!(saved.iter().all(|path| path.exists()) && !opened.exists() && !handed.join("안").exists());
        assert!(next.take_saved().is_empty());
        // 새로 꺼내는 것은 남긴 것과 섞이지 않는다.
        let fresh = next.open_outside(&lab.at("묶음.zip/글.txt")).unwrap();
        assert_eq!(paths::items(fresh.parent().unwrap()).count(), 1);
    }

    #[test]
    fn big_things_are_not_unpacked_in_passing() {
        let lab = Lab::new();
        let film = vec![7; GLANCE as usize];
        lab.put("영상.egg", egg(&[("앞.txt", b"1"), ("영상.mp4", &film), ("뒤.txt", b"2")], true));
        let glance = |path: &str| lab.archives.real(&lab.at(path), Care::Glance, &|| false);
        assert!(glance("영상.egg/앞.txt").is_ok());
        assert_eq!(glance("영상.egg/뒤.txt").unwrap_err().code, ErrorCode::Unsupported);
        let stopped = lab.archives.real(&lab.at("영상.egg/영상.mp4"), Care::Asked, &|| true);
        assert_eq!(stopped.unwrap_err().code, ErrorCode::Cancelled);
        lab.real("영상.egg/뒤.txt").unwrap();
        // 한 번 꺼낸 것은 지나가다가도 보인다.
        assert!(glance("영상.egg/뒤.txt").is_ok());
    }

    #[test]
    fn chosen_things_are_handed_to_other_programs() {
        let lab = Lab::new();
        lab.put("일.zip", zip_of(&TREE.map(|(name, data)| raw(name, data))));
        lab.put("보통.txt", "x");
        let list = ["일.zip/사진", "일.zip/글.txt", "보통.txt"].map(|path| lab.at(path)).to_vec();
        let out = lab.archives.hand_out(list, &|| false).unwrap().unwrap();
        let mut names: Vec<_> = out.iter().map(|path| paths::file_name(path)).collect();
        names.sort();
        assert_eq!(names, ["글.txt", "보통.txt", "사진"]);
        let photos = out.iter().find(|path| path.is_dir()).unwrap();
        assert_eq!(fs::read(photos.join("안").join("산.jpg")).unwrap(), b"mountain");
        // 넘겨받은 쪽에서는 보통 파일이라야 한다.
        assert!(!fs::metadata(photos.join("글.txt")).unwrap().permissions().readonly());
    }

    /// 다른 프로그램에 넘길 때는 무엇이 빠졌는지 알릴 길이 없다.
    #[test]
    fn nothing_is_handed_out_with_something_missing() {
        let lab = Lab::new();
        let whole = tar(&[("일/a.txt", b"1"), ("일/b.txt", b"2")]);
        lab.put("일.tar.gz", gz(&whole[..1100]));
        assert_eq!(lab.names("일.tar.gz/일"), ["a.txt"]);
        let out = |path: &str| lab.archives.hand_out(vec![lab.at(path)], &|| false);
        assert_eq!(out("일.tar.gz/일").unwrap_err().message, "여기부터 손상되어 읽을 수 없습니다");
        assert_eq!(out("일.tar.gz/일/a.txt").unwrap().unwrap().len(), 1);
        assert_eq!(fs::read(lab.real("일.tar.gz/일/a.txt").unwrap()).unwrap(), b"1");
    }

    /// 나눈 것은 고른 것이 그대로여도 다른 조각이 바뀔 수 있다.
    #[test]
    fn the_list_is_read_again_when_any_piece_changes() {
        let lab = Lab::new();
        let put = |name: &str, bytes: &[u8]| {
            for (at, part) in bytes.chunks(1536).enumerate() {
                lab.put(&format!("{name}.{:03}", at + 1), part);
            }
        };
        for (name, is_pressed) in [("일.tar", false), ("일.tgz", true)] {
            let made = |last: &str| {
                let noise: Vec<u8> = (0..3000u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
                let whole = tar(&[("a.bin", &noise), (last, b"2")]);
                if is_pressed {
                    gz(&whole)
                } else {
                    whole
                }
            };
            put(name, &made("b.txt"));
            let first = format!("{name}.001");
            assert_eq!(lab.names(&first), ["a.bin", "b.txt"]);
            let then = fs::metadata(lab.at(&first)).unwrap().modified().unwrap();
            put(name, &made("c.txt"));
            // 앞의 조각은 크기도 날짜도 그대로다.
            fs::File::options().write(true).open(lab.at(&first)).unwrap().set_modified(then).unwrap();
            assert_eq!(lab.names(&first), ["a.bin", "c.txt"], "{name}");
        }
    }

    #[test]
    fn a_long_list_is_looked_into_in_time() {
        let lab = Lab::new();
        let items: Vec<_> = (0..20_000).map(|n| raw(format!("폴더 {}/{n}.txt", n % 200), "x")).collect();
        lab.put("많은 것.zip", zip_of(&items));
        let started = Instant::now();
        assert_eq!(lab.names("많은 것.zip").len(), 200);
        for n in 0..200 {
            assert_eq!(lab.names(&format!("많은 것.zip/폴더 {n}")).len(), 100);
        }
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
