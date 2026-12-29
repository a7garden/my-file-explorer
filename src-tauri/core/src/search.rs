//! 이름과 조건, 문서 안의 글로 찾거나, 하위 폴더에 든 파일을 모두 모은다.
//!
//! 컴퓨터 전체에서 찾거나 문서 안의 글을 찾을 때는 Windows가 만들어 둔 검색 색인에 먼저 물어 바로 보여 주고,
//! 색인에 없는 것을 직접 뒤져서 채운다.

pub(crate) mod inside;
#[cfg(any(windows, test))]
mod sql;

use self::inside::Needle;
#[cfg(windows)]
pub use self::sql::question;
use crate::{
    hangul::Wanted,
    listing::entry_from,
    model::{Asked, DiskKind, Entry, SearchProgress},
    ops::is_partial_name,
    paths,
    platform::{self, index},
    store::now_ms,
};
use parking_lot::{Condvar, Mutex};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::{self, Metadata},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use unicode_normalization::is_nfc;

const MAX_HITS: usize = 10_000;
/// 모두 모을 때는 더 많이 받는다. 사진 폴더 하나에도 만 장은 넘게 들어 있다
const MAX_FILES: usize = 50_000;
/// 화면에 한 번에 넘기는 수
const AT_ONCE: usize = 5_000;
/// 문서 안의 글을 함께 읽는 수. 더 늘리면 다른 일이 느려진다
const READERS: usize = 4;
/// 고친 지 이만큼 지나지 않은 문서는 아직 색인에 없을 수 있다(밀리초)
const SETTLES: i64 = 10 * 60 * 1000;
/// 휴지통에 든 것은 휴지통에서 찾는다.
const BIN: &str = "$recycle.bin";

/// 찾을 곳
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// 앞의 것부터 찾는다
    first: Vec<PathBuf>,
    /// 나머지를 다 본 다음에 찾을 곳
    last: Vec<PathBuf>,
    everywhere: bool,
}

impl Places {
    pub fn inside(root: PathBuf) -> Self {
        Self { first: vec![root], ..Default::default() }
    }
}

/// 이 컴퓨터에 붙은 디스크 전체. 내 폴더부터 보고, Windows와 프로그램의 폴더는 맨 나중에 본다.
pub fn everywhere() -> Places {
    let disks = platform::disks().into_iter();
    let disks = disks.filter(|disk| disk.ready && matches!(disk.kind, DiskKind::Fixed | DiskKind::Removable));
    let first = std::env::home_dir().into_iter().chain(disks.map(|disk| disk.path.into())).collect();
    Places { first, last: platform::off_limits().closed, everywhere: true }
}

pub struct Query<'a> {
    pub places: Places,
    /// 비어 있으면 하위 폴더에 든 파일을 모두 모은다
    pub asked: Option<&'a Asked>,
    pub include_hidden: bool,
}

/// 이미 아는 목록에서 찾는다. 압축 파일 안에서 찾을 때 쓴다.
pub fn among(mut entries: Vec<Entry>, asked: Option<&Asked>, finds: &Finds) {
    fed(asked, &|| false, finds, &mut |take| _ = take(std::mem::take(&mut entries)));
}

/// 다른 곳에서 읽어 주는 목록에서 찾는다. 폴더를 읽을 때마다 `take`에 넘기고, 거짓을 돌려주면 그만 읽는다.
pub fn fed(
    asked: Option<&Asked>,
    cancelled: &(dyn Fn() -> bool + Sync),
    finds: &Finds,
    feed: &mut dyn FnMut(&dyn Fn(Vec<Entry>) -> bool),
) {
    let _over = Over(finds);
    let query = Query { places: Places::default(), asked, include_hidden: true };
    let hunt = Hunt::new(&query, MAX_FILES, cancelled, finds);
    feed(&|entries| {
        finds.held.lock().scanned += entries.len() as u64;
        entries
            .into_iter()
            .filter(|entry| hunt.names(&entry.name) && hunt.fits(entry))
            .for_each(|entry| hunt.add(entry));
        !hunt.stopped()
    });
}

/// 찾은 것을 화면이 가져갈 때까지 담아 두는 곳.
///
/// 받는 쪽은 그때마다 모두 다시 늘어놓는다. 찾는 대로 보내면 느린 컴퓨터에서는 그 일이 밀려 화면이 멈추므로,
/// 화면이 앞의 것을 다 늘어놓은 다음에 더 달라고 하게 한다.
#[derive(Default)]
pub struct Finds {
    held: Mutex<Held>,
    came: Condvar,
}

#[derive(Default)]
struct Held {
    entries: Vec<Entry>,
    /// 지금까지 넘긴 수
    taken: usize,
    scanned: u64,
    full: bool,
    over: bool,
}

impl Held {
    /// 한 번에 넘길 수. 많이 넘겼을수록 늘어놓는 데 오래 걸리므로, 뜸하게 많이씩 넘긴다.
    fn portion(&self) -> usize {
        self.taken.max(AT_ONCE)
    }
}

impl Finds {
    /// 새로 찾은 것이 넉넉히 모이거나 다 찾을 때까지 기다렸다가 넘긴다. 오래 걸리면 있는 만큼만 넘긴다.
    pub fn take(&self) -> SearchProgress {
        let mut held = self.held.lock();
        let portion = held.portion();
        let until = Instant::now() + Duration::from_millis(100 + held.taken as u64 / 40);
        while !held.over && held.entries.len() < portion && !self.came.wait_until(&mut held, until).timed_out() {}
        let count = portion.min(held.entries.len());
        let rest = held.entries.split_off(count);
        let entries = std::mem::replace(&mut held.entries, rest);
        held.taken += count;
        SearchProgress { entries, scanned: held.scanned, done: held.over && held.entries.is_empty(), full: held.full }
    }
}

/// 뜻밖의 문제로 그만두더라도, 기다리는 쪽이 끝난 것을 알게 한다.
struct Over<'a>(&'a Finds);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        self.0.held.lock().over = true;
        self.0.came.notify_all();
    }
}

/// 가까운 폴더부터 찾아 `finds`에 담는다.
pub fn run(query: &Query, cancelled: &(dyn Fn() -> bool + Sync), finds: &Finds) {
    hunt(query, if query.asked.is_none() { MAX_FILES } else { MAX_HITS }, cancelled, finds);
}

/// 이름과 조건, 찾는 글을 견주기 좋게 바꾸어 둔 것
struct Hunt<'a> {
    query: &'a Query<'a>,
    name: Wanted,
    inside: Option<Needle>,
    most: usize,
    cancelled: &'a (dyn Fn() -> bool + Sync),
    finds: &'a Finds,
    /// 색인이 먼저 알려 준 것
    known: HashSet<String>,
    /// 색인이 아는 것을 빠짐없이 답했는지. 묻다가 끊겼으면 색인에 든 문서도 직접 읽어야 한다
    is_answered: bool,
    full: AtomicBool,
}

/// 안의 글을 읽어 볼 문서
type Paper = (PathBuf, inside::Kind, Entry);

fn hunt(query: &Query, most: usize, cancelled: &(dyn Fn() -> bool + Sync), finds: &Finds) {
    let _over = Over(finds);
    let mut hunt = Hunt::new(query, most, cancelled, finds);
    hunt.ask_index();
    if hunt.inside.is_none() {
        return hunt.walk(&mut |_| {});
    }
    // 문서를 읽는 것이 폴더를 뒤지는 것보다 훨씬 오래 걸려서, 여럿이 나누어 읽는다.
    let (papers, waiting) = mpsc::sync_channel::<Paper>(64);
    let waiting = Mutex::new(waiting);
    let count = thread::available_parallelism().map_or(1, |all| (all.get() / 2).clamp(1, READERS));
    thread::scope(|scope| {
        for _ in 0..count {
            scope.spawn(|| loop {
                let Ok((path, kind, entry)) = ({ waiting.lock().recv() }) else { break };
                hunt.read(&path, kind, entry);
            });
        }
        hunt.walk(&mut |paper| {
            let _ = papers.send(paper);
        });
        drop(papers);
    });
}

impl<'a> Hunt<'a> {
    fn new(query: &'a Query<'a>, most: usize, cancelled: &'a (dyn Fn() -> bool + Sync), finds: &'a Finds) -> Self {
        let text = |of: fn(&Asked) -> &String| query.asked.map_or("", |asked| of(asked).trim());
        Self {
            query,
            name: Wanted::new(text(|asked| &asked.name)),
            inside: Needle::new(text(|asked| &asked.inside)),
            most,
            cancelled,
            finds,
            known: HashSet::new(),
            is_answered: false,
            full: AtomicBool::new(false),
        }
    }

    fn stopped(&self) -> bool {
        (self.cancelled)() || self.full.load(Ordering::Relaxed)
    }

    fn names(&self, name: &str) -> bool {
        self.name.is_empty() || self.name.is_in(name)
    }

    /// 이름을 뺀 조건이 맞는지
    fn fits(&self, entry: &Entry) -> bool {
        let Some(asked) = self.query.asked else { return !entry.is_dir };
        let ext = || paths::split_name(&entry.name, false).1.trim_start_matches('.').to_lowercase();
        asked.kinds.as_ref().is_none_or(|kinds| if entry.is_dir { kinds.folders } else { kinds.exts.contains(&ext()) })
            && asked.size.is_none_or(|size| !entry.is_dir && size.holds(entry.size as i64))
            && asked.modified.is_none_or(|time| time.holds(entry.modified))
    }

    /// 너무 많이 찾았으면 더하지 않고 그만둔다.
    fn add(&self, entry: Entry) {
        let mut held = self.finds.held.lock();
        if held.taken + held.entries.len() == self.most {
            held.full = true;
            self.full.store(true, Ordering::Relaxed);
            return;
        }
        held.entries.push(entry);
        if held.entries.len() >= held.portion() {
            self.finds.came.notify_one();
        }
    }

    /// Windows의 검색 색인이 아는 것을 먼저 보여 준다. 그사이에 지웠거나 바꾼 것은 빼려고 하나씩 다시 본다.
    fn ask_index(&mut self) {
        let Some(asked) = self.query.asked else { return };
        // 폴더 하나에서 이름으로 찾을 때는 직접 뒤지는 것도 빠르고 빠짐이 없다. 색인은 초성으로 찾을 줄 모른다.
        if self.inside.is_none() && (!self.query.places.everywhere || self.name.has_initials()) {
            return;
        }
        // 색인에 든 문서는 다시 읽지 않으므로, 덜 친 글자나 초성에 맞는 이름까지 빠짐없이 받아서 여기서 고른다.
        let unnamed = Asked { name: String::new(), ..asked.clone() };
        let asked = if self.inside.is_some() && !self.name.is_plain() { &unnamed } else { asked };
        let root = self.query.places.first.first().filter(|_| !self.query.places.everywhere);
        let mut known = HashSet::new();
        let mut tucked = HashMap::new();
        let is_answered = index::ask(asked, root.map(PathBuf::as_path), self.most, &mut |path| {
            let Some(meta) = fs::symlink_metadata(&path).ok() else { return !self.stopped() };
            let name = paths::file_name(&path);
            let hidden = !self.query.include_hidden
                && (platform::flags(&name, &meta).hidden
                    || path.parent().is_some_and(|dir| self.is_tucked(dir, &mut tucked)));
            let entry = entry_from(&path, name, &meta);
            if !hidden && self.names(&entry.name) && self.fits(&entry) && known.insert(paths::key(&path)) {
                self.add(entry);
            }
            !self.stopped()
        });
        self.known = known;
        self.is_answered = is_answered;
        self.finds.came.notify_one();
    }

    /// 숨긴 폴더 안인지. 직접 뒤질 때 들어가지 않는 곳에 든 것은 색인이 알려 주어도 보여 주지 않는다.
    fn is_tucked(&self, dir: &Path, seen: &mut HashMap<PathBuf, bool>) -> bool {
        if let Some(is_tucked) = seen.get(dir) {
            return *is_tucked;
        }
        let Places { first, last, .. } = &self.query.places;
        // 일부러 뒤지는 곳은 숨긴 폴더여도 된다.
        let is_open = first.iter().chain(last).any(|root| paths::same(root, dir));
        let is_tucked = !is_open
            && dir.parent().is_some_and(|above| {
                let is_hidden = |meta: Metadata| platform::flags(&paths::file_name(dir), &meta).hidden;
                fs::symlink_metadata(dir).is_ok_and(is_hidden) || self.is_tucked(above, seen)
            });
        seen.insert(dir.to_path_buf(), is_tucked);
        is_tucked
    }

    /// 안의 글을 읽는 것은 `papers`에 맡기고, 나머지는 맞으면 바로 담는다.
    fn walk(&self, papers: &mut dyn FnMut(Paper)) {
        let Places { first, last, everywhere } = &self.query.places;
        // 프로그램이 저마다 쓰는 글은 찾는 문서가 아니다.
        let last = if self.inside.is_some() { &[][..] } else { last };
        let mut put_off: HashSet<String> = if *everywhere {
            self.query.places.last.iter().chain(first).map(|dir| paths::key(dir)).collect()
        } else {
            HashSet::new()
        };
        let covered = self.inside.is_some().then(index::Covered::new);
        let mut pending = VecDeque::new();
        for root in first.iter().chain(last) {
            put_off.insert(paths::key(root));
            pending.push_back(root.clone());
            while let Some(dir) = pending.pop_front() {
                // 끊긴 곳에서는 폴더마다 한참 만에 실패하므로, 열어 보기 전에도 본다.
                if self.stopped() {
                    return;
                }
                let mut is_covered = None;
                // 열 권한이 없는 폴더는 건너뛴다.
                for item in paths::items(&dir) {
                    if self.stopped() {
                        return;
                    }
                    let Ok(meta) = item.metadata() else { continue };
                    let name = item.file_name().to_string_lossy().into_owned();
                    self.finds.held.lock().scanned += 1;
                    if is_partial_name(&name)
                        || (!self.query.include_hidden && platform::flags(&name, &meta).hidden)
                        || name.eq_ignore_ascii_case(BIN)
                    {
                        continue;
                    }
                    let path = item.path();
                    // 링크를 따라가면 같은 곳을 끝없이 돌 수 있어 들어가지 않는다.
                    if meta.is_dir() && (!everywhere || !put_off.contains(&paths::key(&path))) {
                        pending.push_back(path.clone());
                    }
                    if !self.names(&name) {
                        continue;
                    }
                    let entry = entry_from(&path, name, &meta);
                    if !self.fits(&entry) || (!self.known.is_empty() && self.known.contains(&paths::key(&path))) {
                        continue;
                    }
                    let Some(covered) = &covered else {
                        self.add(entry);
                        continue;
                    };
                    let ext = paths::split_name(&entry.name, false).1.trim_start_matches('.').to_lowercase();
                    let Some(kind) = (!entry.is_dir).then(|| inside::kind_of(&ext)).flatten() else { continue };
                    // 인터넷에만 있는 것을 읽으면 내려받게 된다.
                    if platform::is_online(&meta) {
                        continue;
                    }
                    // 색인이 안의 글까지 아는 문서면 이미 물어본 것이다.
                    if self.is_answered
                        && self.is_known(&entry)
                        && covered.reads(&ext, &meta)
                        && *is_covered.get_or_insert_with(|| covered.holds(&dir))
                    {
                        continue;
                    }
                    papers((path, kind, entry));
                }
            }
        }
    }

    /// 색인에 물은 것으로 넉넉한 문서인지. 방금 고친 것은 아직 색인에 없을 수 있고, 색인은 맥에서 만든 이름처럼
    /// 자음과 모음이 풀린 것을 다른 이름으로 안다.
    fn is_known(&self, entry: &Entry) -> bool {
        now_ms() - entry.modified > SETTLES && (self.name.is_empty() || is_nfc(&entry.name))
    }

    fn read(&self, path: &Path, kind: inside::Kind, entry: Entry) {
        if self.stopped() {
            return;
        }
        let Some(wanted) = &self.inside else { return };
        if inside::holds(path, kind, wanted, &|| self.stopped()) {
            self.add(entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AskedKinds, Span};
    use unicode_normalization::UnicodeNormalization;

    fn inside(root: &Path) -> Places {
        Places::inside(root.to_path_buf())
    }

    fn names_of(places: Places, asked: Option<&Asked>, include_hidden: bool) -> Vec<String> {
        let finds = Finds::default();
        run(&Query { places, asked, include_hidden }, &|| false, &finds);
        let all = finds.take();
        assert!(all.done);
        let mut names: Vec<_> = all.entries.into_iter().map(|e| e.name).collect();
        names.sort();
        names
    }

    fn named(name: &str) -> Asked {
        Asked { name: name.into(), ..Default::default() }
    }

    /// 찾는 말이 비어 있으면 모두 모은다.
    fn search(root: &Path, text: &str, include_hidden: bool) -> Vec<String> {
        names_of(inside(root), (!text.is_empty()).then_some(&named(text)), include_hidden)
    }

    #[test]
    fn finds_names_in_subfolders() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("a/보고서 모음")).unwrap();
        fs::write(tmp.path().join("a/보고서 모음/분기 보고서.docx"), b"").unwrap();
        fs::write(tmp.path().join("a/Report.TXT"), b"").unwrap();
        assert_eq!(search(tmp.path(), "보고서", false), ["보고서 모음", "분기 보고서.docx"]);
        assert_eq!(search(tmp.path(), "report", false), ["Report.TXT"]);
    }

    #[test]
    fn finds_names_by_their_initials() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("받은 것/카페 하루")).unwrap();
        fs::write(tmp.path().join("받은 것/카페 하루/견적서 최종.txt"), "금액").unwrap();
        fs::write(tmp.path().join("받은 것/회의록.txt"), "금액").unwrap();
        assert_eq!(search(tmp.path(), "ㄱㅈㅅ", false), ["견적서 최종.txt"]);
        assert_eq!(search(tmp.path(), "ㅋㅍㅎㄹ", false), ["카페 하루"]);
        assert_eq!(search(tmp.path(), "회의ㄹ", false), ["회의록.txt"]);
        let asked = Asked { inside: "금액".into(), ..named("ㅎㅇㄹ") };
        assert_eq!(names_of(inside(tmp.path()), Some(&asked), false), ["회의록.txt"]);
    }

    #[test]
    fn finds_decomposed_korean_names() {
        let tmp = tempfile::tempdir().unwrap();
        let decomposed: String = "회의록.md".nfd().collect();
        fs::write(tmp.path().join(&decomposed), b"").unwrap();
        assert_eq!(search(tmp.path(), "회의록", false).len(), 1);
    }

    #[test]
    fn conditions_must_all_fit() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("여행 사진")).unwrap();
        for (name, size) in [("여행 사진/바다.JPG", 10), ("여행 사진/큰 바다.jpg", 5000), ("바다.txt", 5000)]
        {
            fs::write(tmp.path().join(name), vec![b'a'; size]).unwrap();
        }
        let find = |asked: Asked| names_of(inside(tmp.path()), Some(&asked), false);
        let pictures = Some(AskedKinds { folders: false, exts: vec!["jpg".into(), "png".into()] });
        let big = Some(Span { from: Some(1000), to: None });
        assert_eq!(find(Asked { kinds: pictures.clone(), ..Default::default() }), ["바다.JPG", "큰 바다.jpg"]);
        assert_eq!(find(Asked { size: big, ..Default::default() }), ["바다.txt", "큰 바다.jpg"]);
        assert_eq!(
            find(Asked { size: big, kinds: pictures, name: "바다".into(), ..Default::default() }),
            ["큰 바다.jpg"]
        );
        let folders = Some(AskedKinds { folders: true, exts: Vec::new() });
        assert_eq!(find(Asked { kinds: folders, ..Default::default() }), ["여행 사진"]);
        let now = crate::store::now_ms();
        let (before, after) =
            (Span { from: None, to: Some(now - 60_000) }, Span { from: Some(now - 60_000), to: None });
        assert!(find(Asked { modified: Some(before), ..Default::default() }).is_empty());
        assert_eq!(find(Asked { modified: Some(after), ..Default::default() }).len(), 4);
    }

    #[test]
    fn finds_words_inside_documents() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("계약서 모음")).unwrap();
        for n in 0..200 {
            let text = if n % 50 == 0 { "여기에 계약서 조항이 있다" } else { "다른 이야기" };
            fs::write(tmp.path().join(format!("계약서 모음/{n:03}.txt")), text).unwrap();
        }
        // 이름에만 들었거나 글이 아닌 파일은 나오지 않는다.
        fs::write(tmp.path().join("계약서.txt"), "빈 문서").unwrap();
        fs::write(tmp.path().join("계약서.bin"), "계약서 조항").unwrap();
        let asked = Asked { inside: "계약서 조항".into(), ..Default::default() };
        assert_eq!(names_of(inside(tmp.path()), Some(&asked), false), ["000.txt", "050.txt", "100.txt", "150.txt"]);
        let asked = Asked { name: "05".into(), ..asked };
        assert_eq!(names_of(inside(tmp.path()), Some(&asked), false), ["050.txt"]);
    }

    #[test]
    fn everywhere_starts_near_and_leaves_programs_for_last() {
        let tmp = tempfile::tempdir().unwrap();
        for dir in ["Windows/깊은 곳", "Users/me", "$Recycle.Bin", "자료"] {
            fs::create_dir_all(tmp.path().join(dir)).unwrap();
            fs::write(tmp.path().join(dir).join(format!("{} 여기에만.txt", dir.replace('/', "-"))), "여기에만 있는 글")
                .unwrap();
        }
        let at = |name: &str| tmp.path().join(name);
        let places = Places { first: vec![at("Users/me"), at("")], last: vec![at("Windows")], everywhere: true };
        let finds = Finds::default();
        // 색인은 컴퓨터 전체에서 답하므로, 다른 데에는 없을 이름으로 찾는다.
        run(
            &Query { places: places.clone(), asked: Some(&named("여기에만")), include_hidden: true },
            &|| false,
            &finds,
        );
        let names: Vec<String> = finds.take().entries.into_iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["Users-me 여기에만.txt", "자료 여기에만.txt", "Windows-깊은 곳 여기에만.txt"]);
        // 프로그램 폴더 안의 글은 읽지 않는다.
        let asked = Asked { inside: "여기에만 있는 글".into(), ..named("여기에만") };
        assert_eq!(names_of(places, Some(&asked), false), ["Users-me 여기에만.txt", "자료 여기에만.txt"]);
    }

    #[test]
    fn gathers_every_file_but_no_folder() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("a/빈 폴더")).unwrap();
        fs::create_dir_all(tmp.path().join(".숨김")).unwrap();
        for name in ["1.txt", "a/2.txt", "a/빈 폴더.txt", ".숨김/3.txt"] {
            fs::write(tmp.path().join(name), b"").unwrap();
        }
        #[cfg(unix)]
        {
            // 폴더를 가리키는 링크도 폴더이고, 따라 들어가지 않는다.
            std::os::unix::fs::symlink(tmp.path(), tmp.path().join("a/위로")).unwrap();
            assert_eq!(search(tmp.path(), "", false), ["1.txt", "2.txt", "빈 폴더.txt"]);
        }
        assert!(search(tmp.path(), "", true).contains(&"3.txt".to_string()));
    }

    #[test]
    fn tells_when_there_was_more() {
        let tmp = tempfile::tempdir().unwrap();
        for n in 0..5 {
            fs::write(tmp.path().join(format!("{n}.txt")), b"").unwrap();
        }
        let query = Query { places: inside(tmp.path()), asked: None, include_hidden: false };
        for (most, count, more) in [(4, 4, true), (5, 5, false)] {
            let finds = Finds::default();
            hunt(&query, most, &|| false, &finds);
            let all = finds.take();
            assert_eq!((all.entries.len(), all.full, all.done), (count, more, true));
        }
    }

    #[test]
    fn hands_over_a_lot_in_growing_portions() {
        let tmp = tempfile::tempdir().unwrap();
        for n in 0..AT_ONCE * 3 + 7 {
            fs::write(tmp.path().join(format!("{n}")), b"").unwrap();
        }
        let finds = Finds::default();
        let (mut portions, mut names) = (Vec::new(), std::collections::HashSet::new());
        thread::scope(|scope| {
            let query = Query { places: inside(tmp.path()), asked: None, include_hidden: false };
            scope.spawn(|| run(&{ query }, &|| false, &finds));
            loop {
                let part = finds.take();
                portions.push(part.entries.len());
                names.extend(part.entries.into_iter().map(|e| e.name));
                if part.done {
                    assert_eq!(part.scanned, (AT_ONCE * 3 + 7) as u64);
                    break;
                }
            }
        });
        assert_eq!(names.len(), AT_ONCE * 3 + 7);
        // 이미 받은 것보다 많이 오지 않고, 처음부터 잘게 나누어 오지도 않는다.
        let mut before = AT_ONCE;
        for portion in &portions {
            assert!(*portion <= before.max(AT_ONCE), "{portions:?}");
            before += portion;
        }
        assert!(portions.len() <= 8, "{portions:?}");
    }

    #[test]
    fn a_slow_search_hands_over_what_there_is() {
        let finds = Finds::default();
        let started = Instant::now();
        let part = finds.take();
        assert!(!part.done && part.entries.is_empty());
        assert!(started.elapsed() >= Duration::from_millis(100));
        // 찾던 스레드가 멈추어도 끝없이 기다리지 않는다.
        thread::scope(|scope| {
            let broken = scope.spawn(|| {
                let _over = Over(&finds);
                panic!("찾다가 멈춤");
            });
            assert!(broken.join().is_err());
        });
        assert!(finds.take().done);
    }

    #[test]
    fn what_is_in_a_hidden_folder_stays_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        let deep = tmp.path().join(".숨긴 곳/안");
        fs::create_dir_all(&deep).unwrap();
        #[cfg(windows)]
        std::process::Command::new("attrib").arg("+h").arg(tmp.path().join(".숨긴 곳")).status().unwrap();
        let is_tucked = |root: &Path, dir: &Path| {
            let (query, finds) = (Query { places: inside(root), asked: None, include_hidden: false }, Finds::default());
            Hunt::new(&query, 1, &|| false, &finds).is_tucked(dir, &mut HashMap::new())
        };
        assert!(is_tucked(tmp.path(), &deep) && is_tucked(tmp.path(), &tmp.path().join(".숨긴 곳")));
        assert!(!is_tucked(tmp.path(), tmp.path()));
        // 숨긴 폴더를 열어 놓고 그 안에서 찾을 때는 보인다.
        assert!(!is_tucked(&tmp.path().join(".숨긴 곳"), &deep));
    }

    #[test]
    fn stops_when_cancelled() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("a"), b"").unwrap();
        let finds = Finds::default();
        run(&Query { places: inside(tmp.path()), asked: Some(&named("a")), include_hidden: false }, &|| true, &finds);
        let all = finds.take();
        assert!(all.done && all.entries.is_empty());
    }
}
