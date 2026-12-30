use super::*;
use crate::{
    archive::samples::{tar_head, tar_item},
    model::CleanItem,
};
use std::{fs::File, io::Write};

/// 사용자 폴더 하나가 든 디스크. 만든 것은 모두 오래된 것으로 적어 둔다.
struct Lab {
    tmp: tempfile::TempDir,
}

const LONG_AGO: i64 = 400;

impl Lab {
    fn new() -> Self {
        platform::private_trash();
        let lab = Self { tmp: tempfile::tempdir().unwrap() };
        for name in ["Downloads", "Desktop", "Documents", "Temp", "Local", "Roaming"] {
            fs::create_dir_all(lab.home(name)).unwrap();
        }
        lab
    }

    fn at(&self, path: &str) -> PathBuf {
        path.split('/').fold(self.tmp.path().to_path_buf(), |at, part| at.join(part))
    }

    fn home(&self, path: &str) -> PathBuf {
        self.at(&format!("Users/minji/{path}"))
    }

    /// 사용자 폴더에 `size`만큼의 파일을 만든다. 내용은 `letter`가 이어진 것이다.
    fn put(&self, path: &str, size: usize, letter: u8) -> &Self {
        let path = self.home(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![letter; size]).unwrap();
        self
    }

    fn put_big(&self, path: &str, size: u64) -> &Self {
        let path = self.home(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(&path).unwrap().set_len(size).unwrap();
        self
    }

    fn zip(&self, path: &str, files: &[(&str, usize)]) -> &Self {
        let path = self.home(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let plain = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, size) in files {
            zip.start_file(*name, plain).unwrap();
            zip.write_all(&vec![b'z'; *size]).unwrap();
        }
        zip.finish().unwrap();
        self
    }

    /// 이 안에 든 것이 모두 `days`일 전에 생긴 것으로 한다.
    fn age(&self, path: &str, days: i64) -> &Self {
        age(&self.at(path), days);
        self
    }

    fn scan(&self) -> Scan {
        let usual = [("Desktop", "바탕화면"), ("Downloads", "다운로드"), ("Documents", "문서")];
        self.scan_with(&usual.map(|(dir, name)| (self.home(dir), name)))
    }

    /// `folders`는 늘 쓰는 폴더의 자리와 이름이다.
    fn scan_with(&self, folders: &[(PathBuf, &str)]) -> Scan {
        let folder = |(dir, name): &(PathBuf, &str)| KnownFolder { path: paths::display(dir), name: name.to_string() };
        let data = DataPlaces {
            temp: self.home("Temp"),
            local: self.home("Local"),
            roaming: self.home("Roaming"),
            profile: self.home(""),
        };
        let folders = folders.iter().map(folder).collect();
        let closed = ["Temp", "Local", "Roaming"].map(|name| self.home(name)).to_vec();
        let off = OffLimits { closed, bare: vec![self.at("Users")] };
        Scan::start_within(self.tmp.path().to_path_buf(), Some(data), folders, off)
    }

    /// 오래된 것으로 만들어 놓고 찾은 것. 갈래와 이름의 차례로 준다.
    fn found(&self) -> Vec<(CleanKind, String, u64)> {
        self.age("", LONG_AGO);
        told(&self.scan())
    }
}

/// 휴지통은 컴퓨터에 하나뿐이라, 다른 시험이 넣은 것이 보일 수 있다.
fn told(scan: &Scan) -> Vec<(CleanKind, String, u64)> {
    let mut out: Vec<_> = items(scan).into_iter().map(|item| (item.kind, item.name, item.bytes)).collect();
    out.sort();
    out
}

fn items(scan: &Scan) -> Vec<CleanItem> {
    let mut items = scan.finished().items;
    items.retain(|item| item.kind != Trash);
    items
}

pub(crate) fn age(path: &Path, days: i64) {
    if path.is_dir() {
        fs::read_dir(path).unwrap().flatten().for_each(|item| age(&item.path(), days));
    }
    let at = std::time::SystemTime::now() - Duration::from_secs(days as u64 * 86_400);
    let times = fs::FileTimes::new().set_modified(at).set_accessed(at);
    let mut open = fs::OpenOptions::new();
    #[cfg(windows)]
    let times = {
        use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
        // 폴더도 열 수 있고, 적힌 때만 바꾼다.
        open.access_mode(0x100).custom_flags(0x0200_0000);
        times.set_created(at)
    };
    #[cfg(not(windows))]
    open.read(true);
    open.open(path).unwrap().set_times(times).unwrap();
}

/// 찾던 일이 뜻밖에 멈춰도 ‘찾는 중’으로 남지 않고, 나머지는 끝까지 찾는다.
#[test]
fn a_search_that_breaks_down_does_not_keep_people_waiting() {
    let search = Arc::new(Search::new(PathBuf::from("/")));
    search.hire(&[Trash, Temp, Browser, App, Report, Tool], |_| panic!("뜻밖의 파일"));
    search.hire(&[Copy, Installer, Archive, Large, Received, Project], |search| {
        search.add(found(Copy, "바다.jpg".to_string(), Measure::default()), What::Binned(Arc::default()));
    });
    let view = Scan(search).look(0, Duration::from_secs(60));
    assert_eq!((view.searching.len(), view.items.len()), (0, 1));
}

/// 비울지 묻는 동안에도 휴지통에는 새로 들어온다. 보여 준 적이 없는 것까지 비우면 되찾을 길이 없다.
#[test]
fn only_what_was_shown_in_the_bin_is_emptied() {
    let search = Arc::new(Search::new(PathBuf::from("/")));
    let put = |names: [&str; 2]| {
        let sum = Measure { bytes: 20, files: 2, newest: 0 };
        search.tell_bin("최근에 버린 것", false, (names.map(String::from).to_vec(), sum));
    };
    let scan = Scan(search.clone());
    let shown = || scan.look(0, Duration::ZERO).turn;
    let taken = |seen| match &scan.take(&[0], seen)[..] {
        [What::Binned(list)] => list.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
        _ => panic!(),
    };
    put(["a", "b"]);
    let before = shown();
    put(["b", "c"]);
    assert_eq!(taken(before), ["b"]);
    assert_eq!(taken(shown()), ["b", "c"]);
}

#[test]
fn only_the_caches_of_a_browser_are_told_and_never_what_people_saved() {
    let lab = Lab::new();
    let chrome = "Local/Google/Chrome/User Data";
    for (path, size) in [
        ("Default/Cache/Cache_Data/data_1", 10),
        ("Default/Code Cache/js/index", 20),
        ("Default/GPUCache/data_0", 30),
        ("Profile 1/Cache/Cache_Data/f_000001", 40),
        ("ShaderCache/index", 50),
        // 로그인과 방문 기록, 확장 프로그램이 저장한 것
        ("Default/Network/Cookies", 1000),
        ("Default/Login Data", 1000),
        ("Default/History", 1000),
        ("Default/Local Storage/leveldb/000003.log", 1000),
        ("Default/Service Worker/CacheStorage/a/b", 1000),
        ("Default/IndexedDB/https_mail/1.ldb", 1000),
        ("Local State", 1000),
    ] {
        lab.put(&format!("{chrome}/{path}"), size, b'c');
    }
    lab.put("Local/Mozilla/Firefox/Profiles/ab.default/cache2/entries/A1", 60, b'f')
        .put("Roaming/Mozilla/Firefox/Profiles/ab.default/logins.json", 1000, b'f')
        .put("Roaming/Opera Software/Opera Stable/Code Cache/js/index", 5, b'o')
        .put("Local/Opera Software/Opera Stable/Cache/Cache_Data/data_1", 6, b'o');
    assert_eq!(
        lab.found(),
        [(Browser, "Chrome".into(), 150), (Browser, "Firefox".into(), 60), (Browser, "Opera".into(), 11)]
    );
}

#[test]
fn caches_of_apps_and_tools_are_told_under_the_names_people_know() {
    let lab = Lab::new();
    lab.put("Roaming/Code/Cache/Cache_Data/data_1", 10, b'a')
        .put("Roaming/Code/CachedData/1a2b/main.code", 5, b'a')
        .put("Roaming/Code/User/settings.json", 1000, b'a')
        .put("Roaming/discord/Partitions/first/Cache/Cache_Data/f_1", 7, b'a')
        .put("Roaming/discord/Code Cache/js/x", 3, b'a')
        .put("Roaming/Microsoft/Teams/Cache/Cache_Data/f_1", 6, b'a')
        .put("Local/Company/Notes/EBWebView/Default/Cache/Cache_Data/f_1", 4, b'a')
        .put("Local/kr.my-file-explorer/EBWebView/Default/Cache/Cache_Data/f_1", 999, b'a')
        .put("Local/Kakao/KakaoTalk/users/ab/chat_data/chat.edb", 1000, b'a')
        .put("Local/D3DSCache/ab/x.idx", 2, b'a')
        .put("Local/notes-updater/pending/setup.exe", 8, b'a')
        .put("Local/CrashDumps/app.exe.123.dmp", 9, b'r')
        .put("Local/npm-cache/_cacache/content/ab", 11, b't')
        .put(".gradle/caches/modules-2/a.jar", 12, b't')
        .put(".gradle/gradle.properties", 1000, b't')
        .put(".m2/repository/a.jar", 1000, b't');
    let expected = [
        (App, "Discord", 10),
        (App, "Microsoft Teams", 6),
        (App, "Notes", 4),
        (App, "VS Code", 15),
        (App, "그래픽 셰이더", 2),
        (App, "업데이트하고 남은 설치 파일", 8),
        (Report, "멈춘 프로그램의 기록", 9),
        (Tool, "Gradle", 12),
        (Tool, "npm", 11),
    ];
    assert_eq!(lab.found(), expected.map(|(kind, name, size)| (kind, name.to_string(), size)));

    // 개발 도구가 받아 둔 것은 다시 받는 데 오래 걸려서 골라 두지 않는다.
    let suggested = |kind| items(&lab.scan()).into_iter().filter(|one| one.kind == kind).all(|one| one.suggested);
    assert_eq!([App, Report, Tool].map(suggested), [true, true, false]);
}

#[test]
fn temporary_things_wait_until_nobody_touched_them_for_a_day() {
    let lab = Lab::new();
    lab.put("Temp/old.tmp", 10, b't')
        .put("Temp/old folder/a/b.tmp", 20, b't')
        .put("Temp/busy folder/a/old.tmp", 30, b't')
        .put("Local/Packages/Notes_1/TempState/old.png", 40, b't')
        .put("Local/Packages/Notes_1/LocalState/notes.db", 1000, b't')
        .age("", 2);
    // 오늘 쓴 것이 하나라도 들어 있으면 폴더째 둔다.
    lab.put("Temp/busy folder/a/new.tmp", 5, b't').put("Temp/new.tmp", 5, b't').put(
        "Local/Packages/Notes_1/TempState/new.png",
        5,
        b't',
    );
    let told = told(&lab.scan());
    let expected = [(Temp, "old folder", 20), (Temp, "old.tmp", 10), (Temp, "스토어 앱의 임시 파일", 40)];
    assert_eq!(told, expected.map(|(kind, name, size)| (kind, name.to_string(), size)));
}

#[test]
fn a_strange_temporary_folder_is_left_alone() {
    let lab = Lab::new();
    lab.put("memo.txt", 10, b'm').age("", LONG_AGO);
    let data = |temp: PathBuf| DataPlaces {
        temp,
        local: lab.home("Local"),
        roaming: lab.home("Roaming"),
        profile: lab.home(""),
    };
    // 사용자 폴더나 다른 이름의 폴더를 임시 폴더로 정해 둔 컴퓨터도 있다.
    for temp in [lab.home(""), lab.at("Users"), lab.home("Documents"), lab.tmp.path().to_path_buf()] {
        assert_eq!(places::spots(&data(temp)).map(|(_, spots)| spots.len()).sum::<usize>(), 0);
    }
}

#[test]
fn a_folder_moved_elsewhere_and_linked_is_not_followed() {
    let lab = Lab::new();
    lab.put("Documents/정말 중요한 것/a.txt", 10, b'x');
    fs::create_dir_all(lab.home("Local/npm-cache")).unwrap();
    let link = lab.home("Local/npm-cache/_cacache");
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(lab.home("Documents"), &link).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(lab.home("Documents"), &link).is_err() {
        return;
    }
    assert_eq!(told(&lab.scan()), []);
}

const MB: usize = 1 << 20;

#[test]
fn files_worth_a_look_are_told_once_and_none_is_picked() {
    let lab = Lab::new();
    lab.put("Downloads/setup.exe", 10, b'i')
        .put("Downloads/도구/작은도구.msi", 10, b'i')
        .put_big("Downloads/강의.mp4", 120 << 20)
        .put_big("Documents/작은 영상.mp4", 90 << 20)
        .put("Documents/카카오톡 받은 파일/사진.jpg", 10, b'k')
        .put("Documents/회의록.hwp", 10, b'h')
        .zip("Downloads/자료.zip", &[("보고서.pdf", MB), ("그림/표.png", 10)])
        .put("Downloads/자료/보고서.pdf", MB, b'z')
        .put("Downloads/자료/그림/표.png", 10, b'z')
        .zip("Downloads/안 푼 것.zip", &[("보고서.pdf", MB + 1)])
        // 나눈 것은 하나만 지우면 나머지도 쓸 수 없게 된다.
        .zip("Downloads/나눈 것.zip", &[("설계.pdf", MB + 2)])
        .put("Downloads/나눈 것.z01", 10, b'a')
        .put("Downloads/나눈 것/설계.pdf", MB + 2, b'z')
        .age("", LONG_AGO);
    let scan = lab.scan();
    let list = items(&scan);
    assert!(list.iter().all(|item| !item.suggested && item.path.is_some()));
    let mut names: Vec<_> = list.into_iter().map(|item| (item.kind, item.name)).collect();
    names.sort();
    let expected = [
        (Installer, "setup.exe"),
        (Installer, "작은도구.msi"),
        (Archive, "자료.zip"),
        (Large, "강의.mp4"),
        (Received, "사진.jpg"),
    ];
    assert_eq!(names, expected.map(|(kind, name)| (kind, name.to_string())));
}

/// 풀 때 빠진 것이 있으면, 그것은 압축 파일에만 남아 있다.
#[test]
fn an_archive_that_could_not_be_unpacked_whole_is_kept() {
    let lab = Lab::new();
    let good = tar_item(tar_head(b"a.txt", 2 << 20, b'0'), &vec![b'z'; 2 << 20]);
    let odd = tar_item(tar_head("빈 곳.img".as_bytes(), 1, b'S'), b"x");
    let link = tar_item(tar_head("바로 가는 곳".as_bytes(), 0, b'2'), b"");
    let end = vec![0; 1024];
    lab.put("Downloads/a.txt", 2 << 20, b'z');
    for (name, bytes) in [
        ("모두.tar", [&good[..], &end].concat()),
        ("장치.tar", [&good[..], &odd, &end].concat()),
        ("링크.tar", [&good[..], &link, &end].concat()),
        ("잘린 것.tar", [&good[..], &odd[..100]].concat()),
    ] {
        fs::write(lab.home("Downloads").join(name), bytes).unwrap();
    }
    let found: Vec<_> =
        lab.found().into_iter().filter(|(kind, ..)| *kind == Archive).map(|(_, name, _)| name).collect();
    assert_eq!(found, ["모두.tar"]);
}

#[test]
fn new_things_are_not_worth_a_look_yet() {
    let lab = Lab::new();
    lab.put("Downloads/setup.exe", 10, b'i')
        .put_big("Downloads/강의.mp4", 120 << 20)
        .put("Documents/카카오톡 받은 파일/사진.jpg", 10, b'k')
        .age("", 20);
    assert_eq!(told(&lab.scan()), []);
}

#[test]
fn of_identical_files_the_one_people_put_away_stays() {
    let lab = Lab::new();
    let made = |path: &str| lab.put(path, MB + 5, b'p').age(&format!("Users/minji/{path}"), LONG_AGO);
    for path in [
        "Documents/여행/바다.jpg",
        "Documents/여행/바다 (1).jpg",
        "Downloads/바다.jpg",
        // 일부러 하나 더 둔 것은 말하지 않는다.
        "Documents/백업/바다.jpg",
    ] {
        made(path);
    }
    // 크기만 같고 내용이 다르다.
    let other = lab.home("Documents/여행/산.jpg");
    let mut bytes = vec![b'p'; MB + 5];
    bytes[MB / 2 + 100] = b'q';
    fs::write(other, bytes).unwrap();
    let mut copies: Vec<_> = items(&lab.scan())
        .into_iter()
        .map(|item| (item.kind, item.path.unwrap(), item.keep.map(|keep| paths::file_name(Path::new(&keep)))))
        .collect();
    copies.sort();
    let keep = Some("바다.jpg".to_string());
    let path = |path: &str| paths::display(&lab.home(path));
    assert_eq!(
        copies,
        [(Copy, path("Documents/여행/바다 (1).jpg"), keep.clone()), (Copy, path("Downloads/바다.jpg"), keep.clone())]
    );
}

/// 디스크의 맨 위를 문서 폴더로 정했거나 두 폴더를 한자리로 정해 두면 같은 곳을 두 번 보기 쉽다.
/// 그 파일을 똑같은 파일 둘로 알고 하나를 버리면 하나뿐인 것이 없어진다.
#[test]
fn a_file_is_never_its_own_copy() {
    let lab = Lab::new();
    lab.put("Documents/바다.jpg", 2 * MB, b'p');
    lab.age("", LONG_AGO);
    let (root, papers) = (lab.tmp.path().to_path_buf(), lab.home("Documents"));
    for folders in [vec![(root, "문서")], vec![(papers.clone(), "다운로드"), (papers, "문서")]] {
        assert_eq!(told(&lab.scan_with(&folders)), [], "{folders:?}");
    }

    // 한 파일에 이름을 하나 더 붙인 것도 하나다. 버려도 자리가 비지 않는다.
    fs::hard_link(lab.home("Documents/바다.jpg"), lab.home("Documents/하늘.jpg")).unwrap();
    assert_eq!(lab.found(), []);
    lab.put("Downloads/바다.jpg", 2 * MB, b'p');
    assert_eq!(lab.found(), [(Copy, "바다.jpg".to_string(), 2 * MB as u64)]);
}

#[test]
fn a_large_file_that_turns_out_to_be_a_copy_moves_there() {
    let lab = Lab::new();
    lab.put_big("Documents/영상/여행.mp4", 101 << 20).put_big("Downloads/여행.mp4", 101 << 20).age("", LONG_AGO);
    let scan = lab.scan();
    let view = scan.finished();
    let list = || items(&scan).into_iter().map(|item| (item.kind, item.path.unwrap())).collect::<Vec<_>>();
    let path = |path: &str| paths::display(&lab.home(path));
    let found = [(Large, path("Documents/영상/여행.mp4")), (Copy, path("Downloads/여행.mp4"))];
    assert_eq!(list(), found);
    assert_eq!(view.gone.len(), 1);
    // 다시 살펴보아도 옮겨 가기 전의 갈래에 되살아나지 않는다.
    scan.recheck();
    assert_eq!(list(), found);
}

#[test]
fn folders_a_sleeping_project_can_rebuild_are_told_and_busy_ones_are_left() {
    let lab = Lab::new();
    let node = |name: &str| {
        lab.put(&format!("code/{name}/package.json"), 2, b' ')
            .put(&format!("code/{name}/src/index.js"), 10, b's')
            .put(&format!("code/{name}/node_modules/a/index.js"), 11 * MB, b'n')
            .put(&format!("code/{name}/영상.mp4"), 2 * MB, b'v');
        fs::write(lab.home(&format!("code/{name}/package.json")), "{\"name\":\"shop\"}").unwrap();
    };
    node("shop");
    node("busy");
    lab.put("code/shop/packages/ui/node_modules/b/index.js", 12 * MB, b'n');
    fs::write(lab.home("code/shop/packages/ui/package.json"), "{}").unwrap();
    lab.age("", LONG_AGO).age("Users/minji/code/busy/src/index.js", 3);
    let mut list: Vec<_> = items(&lab.scan())
        .into_iter()
        .map(|item| (item.kind, item.path.unwrap(), item.is_dir, item.bytes / MB as u64))
        .collect();
    list.sort();
    let path = |path: &str| paths::display(&lab.home(path));
    assert_eq!(
        list,
        [
            (Project, path("code/shop/node_modules"), true, 11),
            (Project, path("code/shop/packages/ui/node_modules"), true, 12)
        ]
    );
}

#[test]
fn what_belongs_to_programs_windows_and_others_is_not_looked_at() {
    let lab = Lab::new();
    let video = 101 << 20;
    lab.put_big("Games/멋진 게임/intro.mp4", video)
        .put("Games/멋진 게임/game.exe", 1, b'g')
        .put("Games/멋진 게임/engine.dll", 1, b'g')
        .put_big("SteamLibrary/steamapps/common/a/movie.mp4", video + 1)
        .put_big("Downloads/.숨김/영상.mp4", video + 2)
        .put_big("../junho/Videos/영상.mp4", video + 3)
        .put_big("../../Windows/영상.mp4", video + 4)
        .put_big("Documents/game.pak", video + 5)
        // 부품이 곁에 있는 실행 파일은 설치 파일이 아니라 풀어 놓고 쓰는 프로그램이다.
        .put("Downloads/tool.exe", 1, b't')
        .put("Downloads/tool.dll", 1, b't')
        .put("Documents/setup.exe", 1, b't');
    assert_eq!(lab.found(), []);
}

#[test]
fn a_look_brings_only_what_changed_since_the_last_one() {
    let lab = Lab::new();
    lab.put("Temp/a.tmp", 10, b't').put("Downloads/setup.exe", 10, b'i').age("", LONG_AGO);
    let scan = lab.scan();
    let first = scan.finished();
    assert!(first.searching.is_empty() && first.seen == 1);
    assert_eq!(items(&scan).len(), 2);
    let again = scan.look(first.turn, Duration::ZERO);
    assert_eq!((again.items, again.gone, again.turn), (Vec::new(), Vec::new(), first.turn));

    // 다른 곳에서 지웠다가 되돌린 것도 알아차린다.
    let setup = lab.home("Downloads/setup.exe");
    let kept = lab.home("Downloads/잠깐");
    fs::rename(&setup, &kept).unwrap();
    scan.recheck();
    let id = first.items.iter().find(|item| item.kind == Installer).unwrap().id;
    let mine = |view: CleanView| {
        let ids: Vec<u32> = view.items.iter().filter(|item| item.kind != Trash).map(|item| item.id).collect();
        (ids, view.gone.into_iter().filter(|gone| *gone == id).collect::<Vec<_>>(), view.turn)
    };
    let (items, gone, turn) = mine(scan.look(first.turn, Duration::ZERO));
    assert_eq!((items, gone), (vec![], vec![id]));
    fs::rename(&kept, &setup).unwrap();
    scan.recheck();
    let (items, gone, _) = mine(scan.look(turn, Duration::ZERO));
    assert_eq!((items, gone), (vec![id], vec![]));
}

/// 지우는 동안에도 화면은 다시 봐 달라고 한다. 그때 재다 만 것을 다 지운 뒤의 크기로 알면 안 된다.
#[test]
fn what_was_cleaned_is_measured_again_only_when_told() {
    let lab = Lab::new();
    lab.put("Local/CrashDumps/a.dmp", 10, b'd').put("Local/CrashDumps/b.dmp", 20, b'd').age("", LONG_AGO);
    let scan = lab.scan();
    let first = scan.finished();
    let report = first.items.iter().find(|item| item.kind == Report).unwrap();
    assert_eq!((report.bytes, report.files), (30, 2));

    fs::remove_file(lab.home("Local/CrashDumps/b.dmp")).unwrap();
    scan.recheck();
    let changed = |since: u32| {
        let view = scan.look(since, Duration::ZERO);
        let items = view.items.into_iter().filter(|item| item.kind == Report);
        (items.map(|item| (item.bytes, item.files)).collect::<Vec<_>>(), view.gone.contains(&report.id), view.turn)
    };
    let (items, gone, turn) = changed(first.turn);
    assert_eq!((items, gone), (vec![], false));
    scan.settle(&[report.id]);
    let (items, gone, turn) = changed(turn);
    assert_eq!((items, gone), (vec![(10, 1)], false));
    fs::remove_file(lab.home("Local/CrashDumps/a.dmp")).unwrap();
    scan.settle(&[report.id]);
    let (items, gone, _) = changed(turn);
    assert_eq!((items, gone), (vec![], true));
}
