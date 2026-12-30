//! 시험할 때 이 컴퓨터 안에서 켜는 서버. 임시 폴더 하나를 보여 준다.

mod dav;
mod ftp;
mod sftp;

use super::{Login, Question, Talk};
use crate::{
    error::{AppError, Result},
    secret::Secret,
};
use parking_lot::Mutex;
use rustls::{
    pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer},
    ServerConfig,
};
use std::{
    fs,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

pub const USER: &str = "minji";
pub const PASSWORD: &str = "비밀 번호:1";
pub const CODE: &str = "123456";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sftp,
    Ftp,
    Ftps,
    /// 이름을 CP949로 적고 새 명령을 모르는 서버
    OldFtp,
    Dav,
    /// 비밀번호를 보내지 않는 로그인을 쓰는 서버
    DavDigest,
    Davs,
}

pub const KINDS: [Kind; 7] = [Kind::Sftp, Kind::Ftp, Kind::Ftps, Kind::OldFtp, Kind::Dav, Kind::DavDigest, Kind::Davs];

/// 서버가 하는 짓. 시험하는 동안에도 바꿀 수 있다.
pub struct Ways {
    pub root: PathBuf,
    /// 이만큼 더 주고받으면 끊는다. 음수면 끊지 않는다
    cut: AtomicI64,
    /// 끊고 나서 아무도 받지 않는다
    pub is_down: AtomicBool,
    /// 끊을 때 아예 꺼진다
    pub dies: AtomicBool,
    pub joined: AtomicUsize,
    /// 비밀번호 다음에 번호를 하나 더 묻는다
    pub asks_code: AtomicBool,
    pub takes_guests: AtomicBool,
    /// 이 키로도 들어갈 수 있다(SHA-256 지문)
    pub key: Mutex<Option<String>>,
    /// 비밀번호를 받고는 말없이 끊는다. SFTP 서버만 본다
    pub cuts_login: AtomicBool,
    /// 비밀번호를 받고는 아무 말이 없다. SFTP 서버만 본다
    pub stalls_login: AtomicBool,
    /// 보는 것은 누구나 할 수 있고, 바꾸려면 로그인해야 한다. WebDAV 서버만 본다
    pub shows_all: AtomicBool,
    /// 이 주소로 가라고 한다. WebDAV 서버만 본다
    pub sends_to: Mutex<Option<String>>,
    /// 내용을 반만 보내고 아무 말이 없다. WebDAV 서버만 본다
    pub stalls_midway: AtomicBool,
    /// 받은 것을 적을 자리가 없다
    pub is_full: AtomicBool,
    /// 파일의 크기를 물어도 모르는 명령이라고 한다. 오래된 FTP 서버만 본다
    pub knows_little: AtomicBool,
    /// 이어 주고받기와 덮어쓰기를 막아 두었다. FTP 서버만 본다
    pub starts_over: AtomicBool,
    /// 맨 위 폴더에 있지도 않으면서 있다고 적는 이름
    pub odd_names: Mutex<Vec<&'static str>>,
    /// 폴더의 목록을 보낸 횟수
    pub listed: AtomicUsize,
    /// 꺼져 있는 동안 누가 접속하려고 한 횟수
    pub knocked: AtomicUsize,
}

impl Ways {
    /// `size`만큼 주고받아도 되는지. 끊을 때가 되면 `false`다.
    fn spend(&self, size: usize) -> bool {
        if self.is_down.load(Ordering::Relaxed) {
            return false;
        }
        let left = self.cut.load(Ordering::Relaxed);
        if left < 0 {
            return true;
        }
        let left = left - size as i64;
        // 한 번 끊고 나면 다시 받는다.
        self.cut.store(if left > 0 { left } else { -1 }, Ordering::Relaxed);
        if left <= 0 && self.dies.load(Ordering::Relaxed) {
            self.is_down.store(true, Ordering::Relaxed);
        }
        left > 0
    }

    pub fn cut_after(&self, size: i64) {
        self.cut.store(size, Ordering::Relaxed);
    }

    fn is_welcome(&self, user: &str, password: &str) -> bool {
        (user, password) == (USER, PASSWORD) || user == "anonymous" && self.takes_guests.load(Ordering::Relaxed)
    }

    /// `path`가 맨 위 폴더면 있다고 우기는 이름들
    fn odd_names(&self, path: &str) -> Vec<&'static str> {
        if path.trim_matches('/').is_empty() {
            self.odd_names.lock().clone()
        } else {
            Vec::new()
        }
    }

    /// `/사진/바다.jpg`가 있는 진짜 자리
    fn real(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_matches('/'))
    }
}

pub struct Host {
    dir: TempDir,
    pub ways: Arc<Ways>,
    pub address: String,
}

fn seconds(path: &Path) -> i64 {
    let time = fs::metadata(path).and_then(|about| about.modified()).unwrap_or(UNIX_EPOCH);
    time.duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64)
}

fn set_time(path: &Path, seconds: u64) {
    let time: SystemTime = UNIX_EPOCH + Duration::from_secs(seconds);
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _ = file.set_modified(time);
    }
}

/// 스스로 만든 인증서를 쓰는 서버의 설정
fn certified() -> Arc<ServerConfig> {
    let made = rcgen::generate_simple_self_signed(["localhost".to_string()]).unwrap();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.signing_key.serialize_der()));
    let config = ServerConfig::builder_with_provider(super::tls::provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key)
        .unwrap();
    Arc::new(config)
}

/// 오는 손님마다 스레드를 하나씩 붙인다.
fn serve(ways: Arc<Ways>, work: impl Fn(TcpStream, Arc<Ways>) + Send + Sync + 'static) -> u16 {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = door.local_addr().unwrap().port();
    let work = Arc::new(work);
    thread::spawn(move || {
        for stream in door.incoming().flatten() {
            if ways.is_down.load(Ordering::Relaxed) {
                ways.knocked.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let (ways, work) = (ways.clone(), work.clone());
            thread::spawn(move || work(stream, ways));
        }
    });
    port
}

impl Host {
    pub fn new(kind: Kind) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ways = Arc::new(Ways {
            root: dir.path().to_path_buf(),
            cut: AtomicI64::new(-1),
            is_down: AtomicBool::new(false),
            dies: AtomicBool::new(false),
            joined: AtomicUsize::new(0),
            asks_code: AtomicBool::new(false),
            takes_guests: AtomicBool::new(false),
            key: Mutex::new(None),
            cuts_login: AtomicBool::new(false),
            stalls_login: AtomicBool::new(false),
            shows_all: AtomicBool::new(false),
            sends_to: Mutex::default(),
            stalls_midway: AtomicBool::new(false),
            is_full: AtomicBool::new(false),
            knows_little: AtomicBool::new(false),
            starts_over: AtomicBool::new(false),
            odd_names: Mutex::default(),
            listed: AtomicUsize::new(0),
            knocked: AtomicUsize::new(0),
        });
        let shared = ways.clone();
        let (scheme, port) = match kind {
            Kind::Sftp => ("sftp", sftp::start(shared)),
            Kind::Ftp => ("ftp", ftp::start(shared, false, false)),
            Kind::Ftps => ("ftps", ftp::start(shared, true, false)),
            Kind::OldFtp => ("ftp", ftp::start(shared, false, true)),
            Kind::Dav => ("http", dav::start(shared, false, false)),
            Kind::DavDigest => ("http", dav::start(shared, false, true)),
            Kind::Davs => ("https", dav::start(shared, true, false)),
        };
        Self { dir, ways, address: format!("{scheme}://127.0.0.1:{port}") }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn put(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.root().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub fn has(&self, name: &str) -> bool {
        self.root().join(name).exists()
    }
}

pub fn login() -> Login {
    Login { user: USER.into(), password: Some(Secret::new(PASSWORD)), key: None, guest: false }
}

/// 묻는 것마다 적어 두고, 정해 둔 대로 답한다.
#[derive(Default)]
pub struct Yes {
    pub asked: Mutex<Vec<Question>>,
    pub refuses: AtomicBool,
    /// 암호화하지 않는다고 할 때 암호화하자고 한다
    pub encrypts: AtomicBool,
}

impl Talk for Yes {
    fn cancelled(&self) -> bool {
        false
    }

    fn ask(&self, question: Question) -> Result<Secret> {
        self.asked.lock().push(question.clone());
        if self.refuses.load(Ordering::Relaxed) {
            return Err(AppError::cancelled());
        }
        let answer = match question {
            Question::Code { .. } => CODE,
            Question::Plain { can_encrypt: true } if self.encrypts.load(Ordering::Relaxed) => "encrypt",
            _ => "",
        };
        Ok(Secret::new(answer))
    }
}
