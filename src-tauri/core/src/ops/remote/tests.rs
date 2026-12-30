//! 이 컴퓨터에 켠 서버와 정말로 주고받아 본다.

use super::*;
use crate::{
    connections::Connections,
    model::{ConflictChoice, ConnectionDraft, CoreEvent, Decision, Job as View, JobKind, JobPhase, LoginDraft},
    ops::{SystemVolumes, Volume, Volumes},
    remote::samples::{Host, Kind, Yes, KINDS, PASSWORD, USER},
    secret::Secret,
    store::Store,
    watch::DirWatcher,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Instant,
};

/// 디스크는 진짜를 쓰고, 서버는 `Connections`가 맡는다. 뒤의 것이 참이면 디스크도 빠져 있다.
struct Both(Connections, AtomicBool);

impl Volumes for Both {
    fn of(&self, path: &Path) -> Volume {
        self.0.of(path)
    }

    fn alive(&self, volume: &Volume) -> bool {
        let is_out = !paths::is_remote(&volume.root) && self.1.load(Ordering::SeqCst);
        !is_out && self.0.alive(volume)
    }

    fn server(&self, path: &Path) -> Result<(Arc<dyn Server>, String)> {
        Volumes::server(&self.0, path)
    }

    fn noticed(&self, path: &Path, error: AppError) -> AppError {
        Volumes::noticed(&self.0, path, error)
    }
}

struct Lab {
    tmp: tempfile::TempDir,
    host: Host,
    root: PathBuf,
    connections: Arc<Both>,
    engine: Arc<Engine>,
}

fn draft(address: &str) -> ConnectionDraft {
    let login =
        LoginDraft { guest: false, user: USER.into(), password: Some(Secret::new(PASSWORD)), save: false, key: None };
    ConnectionDraft { address: address.into(), name: "집".into(), login, read_only: false }
}

impl Lab {
    fn new(kind: Kind) -> Self {
        platform::private_trash();
        let tmp = tempfile::tempdir().unwrap();
        let host = Host::new(kind);
        let store = Arc::new(Store::in_memory().unwrap());
        let watcher = Arc::new(DirWatcher::new(|_| {}));
        let both = Both(Connections::new(store.clone(), watcher.clone(), |_| {}).unwrap(), AtomicBool::new(false));
        let root = both.0.add(draft(&host.address), &Yes::default()).unwrap().path.into();
        let connections = Arc::new(both);
        let engine = Engine::new(store, connections.clone(), watcher, Arc::new(|_: CoreEvent| {}));
        Self { tmp, host, root, connections, engine }
    }

    fn near(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.tmp.path().to_path_buf(), |dir, part| dir.join(part))
    }

    fn far(&self, name: &str) -> PathBuf {
        name.split('/').filter(|part| !part.is_empty()).fold(self.root.clone(), |dir, part| dir.join(part))
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.near(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn send(&self, mode: Mode, from: &[PathBuf], to: PathBuf) -> u64 {
        self.engine.transfer("main", mode, from.to_vec(), to)
    }

    fn done(&self, id: u64) -> View {
        let view = self.engine.wait(id);
        assert_eq!((view.phase, &view.failures), (JobPhase::Done, &Vec::new()));
        view
    }

    fn until(&self, id: u64, ready: impl Fn(&View) -> bool) -> View {
        let since = Instant::now();
        loop {
            let view = self.engine.jobs().into_iter().find(|job| job.id == id).unwrap();
            if ready(&view) {
                return view;
            }
            assert!(since.elapsed() < Duration::from_secs(60), "{view:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn answer(&self, id: u64, choice: ConflictChoice) -> View {
        let view = self.until(id, |job| job.phase == JobPhase::NeedsDecision);
        self.engine.decide(id, view.conflicts.iter().map(|one| Decision { id: one.id, choice }).collect());
        view
    }

    fn server_tree(&self) -> Vec<String> {
        tree(self.host.root())
    }

    fn near_tree(&self, name: &str) -> Vec<String> {
        tree(&self.near(name))
    }
}

/// 아래의 모든 것. 폴더는 `/`로 끝난다.
fn tree(top: &Path) -> Vec<String> {
    fn walk(top: &Path, dir: &Path, out: &mut Vec<String>) {
        for item in fs::read_dir(dir).unwrap().flatten() {
            let path = item.path();
            let name = path.strip_prefix(top).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                out.push(format!("{name}/"));
                walk(top, &path, out);
            } else {
                out.push(name);
            }
        }
    }
    let mut out = Vec::new();
    walk(top, top, &mut out);
    out.sort();
    out
}

fn noise(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at * 7 + at / 251) as u8).collect()
}

fn modified(path: &Path) -> i64 {
    millis(fs::metadata(path).unwrap().modified()) / 1000
}

#[test]
fn a_folder_goes_up_and_comes_back_the_same() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        let old = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        lab.write("집/사진/제주/바다 #1.jpg", noise(300_000));
        let memo = lab.write("집/사진/메모.txt", "안녕");
        fs::File::options().write(true).open(memo).unwrap().set_modified(old).unwrap();
        lab.write("집/사진/빈 파일", "");
        fs::create_dir(lab.near("집/사진/빈 폴더")).unwrap();
        fs::create_dir(lab.near("받은 것")).unwrap();

        let view = lab.done(lab.send(Mode::Copy, &[lab.near("집/사진")], lab.far("")));
        let all = ["사진/", "사진/메모.txt", "사진/빈 파일", "사진/빈 폴더/", "사진/제주/", "사진/제주/바다 #1.jpg"];
        assert_eq!(lab.server_tree(), all, "{kind:?}");
        assert_eq!(lab.host.read("사진/제주/바다 #1.jpg"), noise(300_000));
        assert_eq!((view.files_done, view.files_total), (3, 3));
        assert_eq!(view.results, [paths::display(&lab.far("사진"))]);

        lab.done(lab.send(Mode::Copy, &[lab.far("사진")], lab.near("받은 것")));
        assert_eq!(lab.near_tree("받은 것"), all, "{kind:?}");
        assert_eq!(fs::read(lab.near("받은 것/사진/제주/바다 #1.jpg")).unwrap(), noise(300_000));
        if matches!(kind, Kind::Sftp | Kind::Ftp | Kind::Ftps) {
            assert_eq!(modified(&lab.near("받은 것/사진/메모.txt")), 1_700_000_000, "{kind:?}");
        }
        // 받은 것은 휴지통으로 되돌리면 된다. 올린 것은 되돌릴 수 없다고 알린다.
        lab.done(lab.engine.undo("main").unwrap());
        assert!(lab.near_tree("받은 것").is_empty());
        let undone = lab.engine.wait(lab.engine.undo("main").unwrap());
        assert_eq!(undone.failures[0].error.code, ErrorCode::Unsupported);
        assert_eq!(lab.server_tree(), all);
    }
}

#[test]
fn moving_leaves_the_original_in_the_recycle_bin_or_takes_it_off_the_server() {
    for kind in [Kind::Sftp, Kind::Ftp, Kind::Dav] {
        let lab = Lab::new(kind);
        lab.write("집/일/a.txt", "가");
        lab.write("집/일/안/b.txt", "나");
        let view = lab.done(lab.send(Mode::Move, &[lab.near("집/일")], lab.far("")));
        assert_eq!(view.results, [paths::display(&lab.far("일"))]);
        assert_eq!(lab.server_tree(), ["일/", "일/a.txt", "일/안/", "일/안/b.txt"]);
        assert!(lab.near_tree("집").is_empty());

        // 원본은 휴지통에 폴더째 있다. 서버의 것은 그대로 남고, 되돌리지 못했다고 알린다.
        let undone = lab.engine.wait(lab.engine.undo("main").unwrap());
        assert_eq!((undone.failures.len(), lab.near_tree("집").len()), (1, 4));
        assert_eq!(lab.server_tree().len(), 4);

        fs::create_dir(lab.near("받은 것")).unwrap();
        lab.done(lab.send(Mode::Move, &[lab.far("일")], lab.near("받은 것")));
        assert_eq!(lab.near_tree("받은 것"), ["일/", "일/a.txt", "일/안/", "일/안/b.txt"]);
        assert!(lab.server_tree().is_empty(), "{kind:?}");
    }
}

#[test]
fn what_is_skipped_stays_where_it_was() {
    let lab = Lab::new(Kind::Sftp);
    lab.write("집/일/a.txt", "새 것");
    lab.write("집/일/b.txt", "나");
    lab.host.put("일/a.txt", "예전 것");
    let id = lab.send(Mode::Move, &[lab.near("집/일")], lab.far(""));
    let view = lab.answer(id, ConflictChoice::Skip);
    assert_eq!((view.conflicts.len(), view.conflicts[0].target.size), (1, "예전 것".len() as u64));
    lab.done(id);
    assert_eq!(lab.near_tree("집"), ["일/", "일/a.txt"]);
    assert_eq!((lab.host.read("일/a.txt"), lab.host.read("일/b.txt")), ("예전 것".into(), "나".into()));
}

#[test]
fn the_same_name_is_asked_about_on_both_sides() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        let near = lab.write("집/a.txt", "내 것");
        lab.host.put("a.txt", "서버 것");
        let id = lab.send(Mode::Copy, std::slice::from_ref(&near), lab.far(""));
        lab.answer(id, ConflictChoice::KeepBoth);
        lab.done(id);
        assert_eq!(lab.server_tree(), ["a (2).txt", "a.txt"], "{kind:?}");
        assert_eq!(lab.host.read("a.txt"), "서버 것".as_bytes());

        let id = lab.send(Mode::Copy, std::slice::from_ref(&near), lab.far(""));
        lab.answer(id, ConflictChoice::Replace);
        lab.done(id);
        assert_eq!(lab.server_tree(), ["a (2).txt", "a.txt"], "{kind:?}");
        assert_eq!(lab.host.read("a.txt"), "내 것".as_bytes());

        // 받으면서 바꾼 것은 되돌리면 예전 파일이 휴지통에서 돌아온다.
        lab.host.put("a.txt", "더 새 것");
        let id = lab.send(Mode::Copy, &[lab.far("a.txt")], lab.near("집"));
        lab.answer(id, ConflictChoice::Replace);
        lab.done(id);
        assert_eq!(fs::read(&near).unwrap(), "더 새 것".as_bytes());
        lab.done(lab.engine.undo("main").unwrap());
        assert_eq!(fs::read(&near).unwrap(), "내 것".as_bytes());
    }
}

/// 목록에 없는 것이 그 자리에 있으면 덮어쓰지 않고 묻는다.
#[test]
fn a_name_that_the_server_does_not_list_is_asked_about_too() {
    let lab = Lab::new(Kind::OldFtp);
    let near = lab.write("집/.htaccess", "내 것");
    let was = lab.host.put(".htaccess", "서버 것이고 더 길다");
    let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    fs::File::options().write(true).open(was).unwrap().set_modified(time).unwrap();
    let id = lab.send(Mode::Copy, std::slice::from_ref(&near), lab.far(""));
    let target = &lab.answer(id, ConflictChoice::Skip).conflicts[0].target;
    assert_eq!((target.size, target.modified), ("서버 것이고 더 길다".len() as u64, 1_700_000_000_000));
    lab.done(id);
    assert_eq!(lab.host.read(".htaccess"), "서버 것이고 더 길다".as_bytes());

    let id = lab.send(Mode::Copy, &[near], lab.far(""));
    lab.answer(id, ConflictChoice::Replace);
    lab.done(id);
    assert_eq!((lab.host.read(".htaccess"), lab.server_tree().len()), ("내 것".into(), 1));
}

/// 파일이 많은 폴더의 목록은 크다. 올리는 파일마다 다시 받으면 올리는 것보다 오래 걸린다.
#[test]
fn an_old_server_is_not_asked_for_the_whole_list_for_every_file() {
    let lab = Lab::new(Kind::OldFtp);
    let files: Vec<_> = (0..5).map(|at| lab.write(&format!("집/{at}.txt"), "글")).collect();
    lab.host.ways.listed.store(0, Ordering::Relaxed);
    lab.done(lab.send(Mode::Copy, &files, lab.far("")));
    assert_eq!(lab.server_tree().len(), 5);
    let listed = lab.host.ways.listed.load(Ordering::Relaxed);
    assert!(listed <= 2, "목록을 {listed}번 받았다");
}

#[test]
fn a_dropped_line_is_picked_up_where_it_was() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        let big = noise(3_000_000);
        let near = lab.write("집/큰 것.bin", &big);
        lab.host.ways.cut_after(1_200_000);
        lab.done(lab.send(Mode::Copy, std::slice::from_ref(&near), lab.far("")));
        assert!(lab.host.read("큰 것.bin") == big, "{kind:?}");
        assert_eq!(lab.server_tree(), ["큰 것.bin"], "{kind:?}");

        fs::create_dir(lab.near("받은 것")).unwrap();
        lab.host.ways.cut_after(1_200_000);
        lab.done(lab.send(Mode::Move, &[lab.far("큰 것.bin")], lab.near("받은 것")));
        assert!(fs::read(lab.near("받은 것/큰 것.bin")).unwrap() == big, "{kind:?}");
        assert_eq!(lab.near_tree("받은 것"), ["큰 것.bin"]);
        assert!(lab.server_tree().is_empty(), "{kind:?}");
    }
}

/// 이어 주고받지 못하게 해 둔 FTP 서버면 처음부터 다시 한다.
#[test]
fn a_server_that_cannot_go_on_starts_over() {
    let lab = Lab::new(Kind::Ftp);
    lab.host.ways.starts_over.store(true, Ordering::SeqCst);
    let big = noise(3_000_000);
    let near = lab.write("집/큰 것.bin", &big);
    lab.host.ways.cut_after(1_200_000);
    lab.done(lab.send(Mode::Copy, std::slice::from_ref(&near), lab.far("")));
    assert!(lab.host.read("큰 것.bin") == big);
    assert_eq!(lab.server_tree(), ["큰 것.bin"]);

    fs::create_dir(lab.near("받은 것")).unwrap();
    lab.host.ways.cut_after(1_200_000);
    lab.done(lab.send(Mode::Move, &[lab.far("큰 것.bin")], lab.near("받은 것")));
    assert!(fs::read(lab.near("받은 것/큰 것.bin")).unwrap() == big);
    assert!(lab.server_tree().is_empty());
}

/// 받던 것이 상한 채로 이어 받으면 크기는 맞고 속은 다르다. 그대로 원본을 지우면 온전한 것이 어디에도 없다.
#[test]
fn what_was_picked_up_again_is_read_through_before_the_original_goes() {
    for kind in [Kind::Sftp, Kind::Ftp, Kind::Dav] {
        let lab = Lab::new(kind);
        let big = noise(3_000_000);
        let spoil = |dir: &Path| {
            let part = tree(dir).into_iter().find(|name| name.contains("moving")).unwrap();
            let mut file = OpenOptions::new().write(true).open(dir.join(part)).unwrap();
            file.write_all(&[0; 100_000]).unwrap();
        };
        let cut = |from: PathBuf, to: PathBuf| {
            lab.host.ways.dies.store(true, Ordering::SeqCst);
            lab.host.ways.cut_after(1_200_000);
            let id = lab.send(Mode::Move, &[from], to);
            lab.until(id, |job| job.phase == JobPhase::Disconnected);
            id
        };
        let back = || lab.host.ways.is_down.store(false, Ordering::SeqCst);

        lab.host.put("큰 것.bin", &big);
        fs::create_dir(lab.near("받은 것")).unwrap();
        let id = cut(lab.far("큰 것.bin"), lab.near("받은 것"));
        spoil(&lab.near("받은 것"));
        back();
        lab.done(id);
        assert!(fs::read(lab.near("받은 것/큰 것.bin")).unwrap() == big, "{kind:?}: 받은 것");
        assert!(lab.server_tree().is_empty(), "{kind:?}");

        let id = cut(lab.near("받은 것/큰 것.bin"), lab.far(""));
        spoil(lab.host.root());
        back();
        lab.done(id);
        assert!(lab.host.read("큰 것.bin") == big, "{kind:?}: 올린 것");
        assert_eq!((lab.server_tree(), lab.near_tree("받은 것")), (vec!["큰 것.bin".to_string()], Vec::new()));
    }
}

/// 받아 적던 디스크가 빠졌다가 돌아왔으면 먼저 다 받은 것도 믿을 수 없다.
#[test]
fn a_disk_that_was_pulled_out_is_not_trusted_with_the_only_copy() {
    let lab = Lab::new(Kind::Sftp);
    lab.host.put("일/가.txt", "먼저 받은 것");
    lab.host.put("일/나.bin", noise(3_000_000));
    fs::create_dir(lab.near("받은 것")).unwrap();
    lab.host.ways.dies.store(true, Ordering::SeqCst);
    lab.host.ways.cut_after(1_200_000);
    let id = lab.send(Mode::Move, &[lab.far("일")], lab.near("받은 것"));
    lab.connections.1.store(true, Ordering::SeqCst);
    lab.until(id, |job| job.phase == JobPhase::Disconnected);
    fs::write(lab.near("받은 것/일/가.txt"), [0; 5]).unwrap();
    lab.host.ways.is_down.store(false, Ordering::SeqCst);
    lab.connections.1.store(false, Ordering::SeqCst);
    let view = lab.engine.wait(id);
    let failed: Vec<_> = view.failures.iter().map(|failed| (failed.name.as_str(), failed.error.code)).collect();
    assert_eq!(failed, [("가.txt", ErrorCode::VerifyFailed)]);
    assert_eq!(lab.server_tree(), ["일/", "일/가.txt"]);
    assert_eq!(lab.host.read("일/가.txt"), "먼저 받은 것".as_bytes());
}

/// 서버가 다시 켜지면서 방금 받은 것을 잃었으면, 이 컴퓨터의 원본이라도 남아 있어야 한다.
#[test]
fn a_server_that_came_back_is_asked_what_it_still_has() {
    let lab = Lab::new(Kind::Sftp);
    lab.write("집/일/가.txt", "먼저 올린 것");
    lab.write("집/일/나.bin", noise(3_000_000));
    lab.host.ways.dies.store(true, Ordering::SeqCst);
    lab.host.ways.cut_after(1_200_000);
    let id = lab.send(Mode::Move, &[lab.near("집/일")], lab.far(""));
    lab.until(id, |job| job.phase == JobPhase::Disconnected);
    lab.host.put("일/가.txt", "");
    lab.host.ways.is_down.store(false, Ordering::SeqCst);
    let view = lab.engine.wait(id);
    assert_eq!((view.failures.len(), view.failures[0].error.code), (1, ErrorCode::VerifyFailed));
    assert_eq!(lab.near_tree("집"), ["일/", "일/가.txt"]);
}

/// 끊긴 서버에 올려 둔 것을 치우려고 하나마다 접속을 기다리지 않는다.
#[test]
fn giving_up_on_a_server_that_is_gone_does_not_wait_for_every_file() {
    let lab = Lab::new(Kind::Sftp);
    (0..40).for_each(|at| drop(lab.write(&format!("집/일/{at:02}.txt"), "글")));
    lab.write("집/일/큰 것.bin", noise(3_000_000));
    lab.host.ways.dies.store(true, Ordering::SeqCst);
    lab.host.ways.cut_after(1_200_000);
    let id = lab.send(Mode::Move, &[lab.near("집/일")], lab.far(""));
    lab.until(id, |job| job.phase == JobPhase::Disconnected);
    let knocked = lab.host.ways.knocked.load(Ordering::SeqCst);
    lab.engine.cancel(id);
    assert_eq!(lab.engine.wait(id).phase, JobPhase::Cancelled);
    let knocked = lab.host.ways.knocked.load(Ordering::SeqCst) - knocked;
    assert!(knocked <= 6, "{knocked}번 다시 접속했다");
    assert_eq!(lab.near_tree("집/일").len(), 41);
}

#[test]
fn a_move_that_is_given_up_leaves_everything_as_it_was() {
    for kind in [Kind::Sftp, Kind::Ftp, Kind::Dav] {
        let lab = Lab::new(kind);
        lab.write("집/일/가.txt", "먼저 올라가는 것");
        lab.write("집/일/나.bin", noise(3_000_000));
        lab.host.ways.dies.store(true, Ordering::SeqCst);
        lab.host.ways.cut_after(1_000_000);
        let id = lab.send(Mode::Move, &[lab.near("집/일")], lab.far(""));
        lab.until(id, |job| job.phase == JobPhase::Disconnected);
        lab.engine.cancel(id);
        assert_eq!(lab.engine.wait(id).phase, JobPhase::Cancelled);
        assert_eq!(lab.near_tree("집"), ["일/", "일/가.txt", "일/나.bin"], "{kind:?}");
        assert!(fs::read(lab.near("집/일/나.bin")).unwrap() == noise(3_000_000));

        // 끊긴 동안에는 서버에 남은 것을 치울 수 없다. 다시 이어지면 치운다.
        lab.host.ways.is_down.store(false, Ordering::SeqCst);
        assert!(lab.connections.alive(&lab.connections.of(&lab.root)));
        lab.engine.sweep_far(&lab.root);
        assert!(!lab.server_tree().iter().any(|name| name.contains("moving")), "{:?}", lab.server_tree());

        // 끊기지 않았으면 올리던 것까지 모두 치운다.
        lab.write("집/이/다.bin", noise(3_000_000));
        lab.host.ways.is_full.store(true, Ordering::SeqCst);
        let before = lab.server_tree();
        let id = lab.send(Mode::Move, &[lab.near("집/이")], lab.far(""));
        lab.until(id, |job| job.phase == JobPhase::DiskFull);
        lab.engine.cancel(id);
        assert_eq!(lab.engine.wait(id).phase, JobPhase::Cancelled);
        assert_eq!(lab.server_tree(), before, "{kind:?}");
        assert_eq!(lab.near_tree("집").len(), 5);
    }
}

#[test]
fn a_full_server_waits_for_room() {
    let lab = Lab::new(Kind::Sftp);
    let near = lab.write("집/a.bin", noise(500_000));
    lab.host.ways.is_full.store(true, Ordering::SeqCst);
    let id = lab.send(Mode::Copy, &[near], lab.far(""));
    lab.until(id, |job| job.phase == JobPhase::DiskFull);
    lab.host.ways.is_full.store(false, Ordering::SeqCst);
    lab.engine.pause(id, false);
    lab.done(id);
    assert_eq!(lab.host.read("a.bin"), noise(500_000));
}

#[test]
fn things_move_about_inside_the_server() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        lab.host.put("일/a.txt", "가");
        lab.host.put("일/안/b.txt", "나");
        lab.host.put("보관/일/c.txt", "다");
        // 이름이 같은 폴더는 합친다.
        lab.done(lab.send(Mode::Move, &[lab.far("일")], lab.far("보관")));
        let merged = ["보관/", "보관/일/", "보관/일/a.txt", "보관/일/c.txt", "보관/일/안/", "보관/일/안/b.txt"];
        assert_eq!(lab.server_tree(), merged, "{kind:?}");
        lab.done(lab.engine.undo("main").unwrap());
        let before = ["보관/", "보관/일/", "보관/일/c.txt", "일/", "일/a.txt", "일/안/", "일/안/b.txt"];
        assert_eq!(lab.server_tree(), before, "{kind:?}");

        // 같은 자리에 붙여넣으면 복사본이 생긴다.
        lab.done(lab.send(Mode::Copy, &[lab.far("일")], lab.far("")));
        let copied: Vec<_> = lab.server_tree().into_iter().filter(|name| name.contains("복사본")).collect();
        let expected = ["일 - 복사본/", "일 - 복사본/a.txt", "일 - 복사본/안/", "일 - 복사본/안/b.txt"];
        assert_eq!(copied, expected, "{kind:?}");
        assert_eq!(lab.host.read("일 - 복사본/안/b.txt"), "나".as_bytes());
    }
}

#[test]
fn one_server_hands_over_to_another() {
    let lab = Lab::new(Kind::Sftp);
    let other = Host::new(Kind::Dav);
    let there = PathBuf::from(lab.connections.0.add(draft(&other.address), &Yes::default()).unwrap().path);
    lab.host.put("일/a.bin", noise(700_000));
    lab.done(lab.send(Mode::Move, &[lab.far("일")], there));
    assert_eq!(tree(other.root()), ["일/", "일/a.bin"]);
    assert_eq!(other.read("일/a.bin"), noise(700_000));
    assert!(lab.server_tree().is_empty());
}

#[test]
fn deleting_on_the_server_takes_only_what_was_chosen() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        lab.host.put("일/a.txt", "가");
        lab.host.put("일/안/더 안/b.txt", "나");
        lab.host.put("남길 것.txt", "다");
        lab.host.put("지울 것.txt", "라");
        let binned = lab.engine.wait(lab.engine.trash("main", vec![lab.far("일")]));
        assert_eq!(binned.failures[0].error.code, ErrorCode::NoRecycleBin);
        let view = lab.done(lab.engine.delete("main", vec![lab.far("일"), lab.far("지울 것.txt")]));
        assert_eq!((view.files_done, view.files_total), (3, 3));
        assert_eq!(lab.server_tree(), ["남길 것.txt"], "{kind:?}");
        let gone = lab.engine.wait(lab.engine.delete("main", vec![lab.far("없는 것")]));
        assert_eq!(gone.failures[0].error.code, ErrorCode::NotFound, "{kind:?}");
        let all = lab.engine.wait(lab.engine.delete("main", vec![lab.far("/")]));
        assert_eq!((all.failures.len(), lab.server_tree().len()), (1, 1));
    }
}

#[test]
fn names_and_folders_are_changed_at_once() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        lab.host.put("a.txt", "가");
        lab.host.put("b.txt", "나");
        let code = |result: Result<PathBuf>| result.unwrap_err().code;
        assert_eq!(code(lab.engine.rename(&lab.far("a.txt"), "b.txt", None)), ErrorCode::AlreadyExists, "{kind:?}");
        assert_eq!(lab.engine.rename(&lab.far("a.txt"), "가 나.txt", None).unwrap(), lab.far("가 나.txt"));
        assert_eq!(lab.server_tree(), ["b.txt", "가 나.txt"]);
        lab.done(lab.engine.undo("main").unwrap());
        assert_eq!(lab.server_tree(), ["a.txt", "b.txt"], "{kind:?}");

        assert_eq!(lab.engine.new_folder(&lab.root, None).unwrap(), lab.far("새 폴더"));
        assert_eq!(lab.engine.new_folder(&lab.root, None).unwrap(), lab.far("새 폴더 (2)"));
        lab.done(lab.engine.undo("main").unwrap());
        assert_eq!(lab.server_tree(), ["a.txt", "b.txt", "새 폴더/"], "{kind:?}");

        let list = [lab.far("a.txt"), lab.far("b.txt")];
        assert_eq!(lab.engine.new_folder_with(&list, &lab.root).unwrap(), lab.far("새 폴더 (2)"));
        assert_eq!(lab.server_tree(), ["새 폴더 (2)/", "새 폴더 (2)/a.txt", "새 폴더 (2)/b.txt", "새 폴더/"]);
        lab.done(lab.engine.undo("main").unwrap());
        assert_eq!(lab.server_tree(), ["a.txt", "b.txt", "새 폴더/"], "{kind:?}");

        let made = lab.engine.new_file_with(&lab.far("새 폴더"), "글", ".txt", "붙인 글".as_bytes()).unwrap();
        let name = format!("새 폴더/{}", paths::file_name(&made));
        assert_eq!(lab.host.read(&name), "붙인 글".as_bytes(), "{kind:?}");
    }
}

#[test]
fn an_edited_file_takes_the_place_of_the_one_on_the_server() {
    for kind in KINDS {
        let lab = Lab::new(kind);
        lab.host.put("문서/보고서.txt", "처음");
        let near = lab.write("임시/보고서.txt", "고친 것");
        let told = Arc::new(Mutex::new(None));
        let tell = told.clone();
        let then = move |is_whole| *tell.lock() = Some(is_whole);
        let view = lab.done(lab.engine.upload_over("main", near, lab.far("문서/보고서.txt"), then));
        assert_eq!(*told.lock(), Some(true));
        assert_eq!((view.kind, view.conflicts.len()), (JobKind::Copy, 0));
        assert_eq!(lab.server_tree(), ["문서/", "문서/보고서.txt"], "{kind:?}");
        assert_eq!(lab.host.read("문서/보고서.txt"), "고친 것".as_bytes());
    }
}

/// 올리지 못했다가 ‘다시 시도’로 올린 것도 올린 것이다. 알리지 않으면 앱을 켤 때 또 묻는다.
#[test]
fn an_edited_file_that_went_up_on_the_second_try_is_told_too() {
    let lab = Lab::new(Kind::Sftp);
    let near = lab.write("임시/보고서.txt", "고친 것");
    let told = Arc::new(Mutex::new(Vec::new()));
    let tell = told.clone();
    let id = lab
        .engine
        .upload_over("main", near, lab.far("문서/보고서.txt"), move |is_whole| tell.lock().push(is_whole));
    assert_eq!(lab.until(id, |job| job.phase == JobPhase::Done).failures.len(), 1);
    lab.host.put("문서/보고서.txt", "처음");
    lab.done(lab.engine.retry(id).unwrap());
    assert_eq!(lab.host.read("문서/보고서.txt"), "고친 것".as_bytes());
    assert_eq!(*told.lock(), [false, true]);
}

#[test]
fn the_shelf_holds_things_from_the_server() {
    let lab = Lab::new(Kind::Sftp);
    lab.host.put("일/a.txt", "가");
    fs::create_dir(lab.near("집")).unwrap();
    assert_eq!(lab.engine.shelve(&[lab.far("일/a.txt")]).unwrap(), 1);
    assert_eq!(lab.engine.shelve(&[lab.far("일")]).unwrap(), 1);
    let names = |engine: &Engine| engine.shelf().into_iter().map(|entry| entry.name).collect::<Vec<_>>();
    assert_eq!(names(&lab.engine), ["일"]);
    lab.engine.rename(&lab.far("일"), "이", None).unwrap();
    assert_eq!(names(&lab.engine), ["이"]);
    lab.done(lab.engine.send_shelf("main", Mode::Copy, lab.near("집")).unwrap());
    assert_eq!(lab.near_tree("집"), ["이/", "이/a.txt"]);
    assert!(lab.engine.shelf().is_empty());
}

#[test]
fn an_original_that_changed_meanwhile_is_kept() {
    let lab = Lab::new(Kind::Sftp);
    lab.host.put("a.txt", "처음");
    let far = lab.far("a.txt");
    let mark = lab.engine.far_mark(&far).unwrap();
    lab.host.put("a.txt", "누가 고쳤다");
    assert_eq!(lab.engine.drop_source(&far, mark).unwrap_err().code, ErrorCode::VerifyFailed);
    assert!(lab.host.has("a.txt"));

    // 복사만 끝난 것은 내용을 견주어 보고 지운다.
    let near = lab.write("집/a.txt", "처음");
    let compare = |from: &Path, to: &Path| lab.engine.compare(from, to, &mut |_| true).map_err(|error| error.code);
    assert_eq!(compare(&far, &near), Err(ErrorCode::VerifyFailed));
    lab.host.put("a.txt", "처음");
    assert_eq!((compare(&far, &near), compare(&near, &far), compare(&far, &far)), (Ok(()), Ok(()), Ok(())));
    lab.host.put("a.txt", "처음 ");
    assert_eq!(compare(&near, &far), Err(ErrorCode::VerifyFailed));
}

/// 폴더로 이어진 길은 따라가지 않는다. 지울 때 그 너머의 것까지 지우지 않는다.
#[cfg(windows)]
#[test]
fn a_joined_folder_is_left_behind() {
    let lab = Lab::new(Kind::Sftp);
    lab.write("집/일/a.txt", "가");
    lab.write("먼 곳/b.txt", "나");
    let mut join = std::process::Command::new("cmd");
    join.args(["/c", "mklink", "/J"]).arg(lab.near("집/일/이음")).arg(lab.near("먼 곳"));
    assert!(join.output().unwrap().status.success());
    let view = lab.done(lab.send(Mode::Move, &[lab.near("집/일")], lab.far("")));
    assert_eq!((view.links, lab.server_tree()), (1, vec!["일/".to_string(), "일/a.txt".to_string()]));
    assert!(lab.near("집/일/이음/b.txt").exists());
    assert!(!lab.near("집/일/a.txt").exists());
    let refused = lab.engine.wait(lab.send(Mode::Move, &[lab.near("집/일/이음")], lab.far("")));
    assert_eq!(refused.failures[0].error.code, ErrorCode::Unsupported);
    assert!(lab.near("먼 곳/b.txt").exists());
}

#[test]
fn disks_do_not_know_about_servers() {
    let told = SystemVolumes.server(Path::new("sftp://nas/a"));
    assert_eq!(told.map(drop).unwrap_err().code, ErrorCode::Unsupported);
}
