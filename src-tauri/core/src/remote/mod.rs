//! SFTP, FTP, WebDAV 서버. 디스크가 아니어서, 폴더를 읽고 파일을 주고받는 일을 모두 여기에서 직접 한다.
//!
//! 서버 안의 자리는 `sftp://192.168.0.20/home/사진`처럼 적는다. 접속은 `connections`가 정하고,
//! 여기서는 시키는 대로 접속해서 묻는 일만 한다.

mod dav;
mod digest;
mod ftp;
mod hold;
mod listed;
mod names;
mod sftp;
mod spot;
mod tls;

#[cfg(test)]
pub(crate) mod samples;
#[cfg(test)]
mod tests;

pub use hold::Holds;
pub use spot::{Scheme, Spot, BACKSLASH};

use crate::{
    error::{AppError, ErrorCode, Result},
    model::{Entry, Question, Space},
    paths,
    secret::Secret,
};
use std::{
    future::Future,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::Duration,
};

/// 접속을 기다리는 시간
const PATIENCE: Duration = Duration::from_secs(12);
/// 이만큼 아무 말이 없으면 끊긴 것으로 본다
const SILENCE: Duration = Duration::from_secs(45);
/// 한 번에 주고받는 크기
const BLOCK: usize = 256 << 10;

/// 서버와 이야기하는 스레드. 서버를 쓰지 않으면 만들지 않는다.
static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("server")
        .enable_all()
        .build()
        .expect("서버와 이야기할 스레드를 만들지 못했습니다")
});

/// 서버에 있는 파일이나 폴더
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    /// 링크면 가리키는 것을 따른다
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    /// 고친 때(밀리초). 알려 주지 않는 서버면 0
    pub modified: i64,
    pub read_only: bool,
}

impl Item {
    fn folder(name: impl Into<String>) -> Self {
        Self { name: name.into(), is_dir: true, is_link: false, size: 0, modified: 0, read_only: false }
    }

    pub fn entry(&self, path: &Path) -> Entry {
        Entry {
            path: paths::display(path),
            name: self.name.clone(),
            is_dir: self.is_dir,
            size: if self.is_dir { 0 } else { self.size },
            modified: self.modified,
            created: 0,
            hidden: self.name.starts_with('.'),
            system: false,
            read_only: self.read_only,
            is_link: self.is_link,
        }
    }
}

/// 받은 것을 넘겨받는다. 오류를 돌려주면 그만 받는다.
pub type Sink<'a> = &'a mut dyn FnMut(&[u8]) -> Result<()>;

/// 접속한 서버 하나. 여러 스레드에서 함께 써도 된다.
///
/// 자리는 모두 `/`로 시작하는 서버 안의 경로다. 접속이 끊기면 `Disconnected`를 돌려주고, 다시 접속하지는 않는다.
pub trait Server: Send + Sync {
    fn list(&self, dir: &str, quit: &dyn Fn() -> bool) -> Result<Vec<Item>>;

    /// 없으면 `NotFound`
    fn stat(&self, path: &str) -> Result<Item>;

    /// 크기만 묻는다.
    fn size(&self, path: &str) -> Result<u64> {
        self.stat(path).map(|item| item.size)
    }

    /// 점으로 시작하는 이름을 목록에서 빼기도 하는 서버인지
    fn hides_names(&self) -> bool {
        false
    }

    /// `from`번째 바이트부터 끝까지 받는다.
    fn read(&self, path: &str, from: u64, sink: Sink) -> Result<()>;

    /// `from`번째 바이트부터 적는다. `size`는 다 적었을 때의 크기다. `from`이 0이면 새로 만든다.
    fn write(&self, path: &str, from: u64, size: u64, source: &mut (dyn Read + Send)) -> Result<()>;

    /// 적다가 끊긴 파일이 `size`만큼 있을 때, 믿고 이어서 적을 수 있는 자리. 이어 적지 못하는 서버면 0
    fn resume_from(&self, size: u64) -> u64 {
        size
    }

    fn make_dir(&self, path: &str) -> Result<()>;

    /// 자리를 옮긴다. 그 자리에 다른 것이 있으면 `AlreadyExists`
    fn rename(&self, from: &str, to: &str) -> Result<()>;

    /// 서버 안에서 파일 하나를 복사한다. 그럴 수 없는 서버면 `None`
    fn copy(&self, _from: &str, _to: &str, _quit: &dyn Fn() -> bool) -> Option<Result<()>> {
        None
    }

    fn remove_file(&self, path: &str) -> Result<()>;

    /// 비어 있을 때만 지운다.
    fn remove_dir(&self, path: &str) -> Result<()>;

    /// 고친 때를 원본과 맞춘다. 그럴 수 없는 서버면 그냥 둔다.
    fn set_modified(&self, _path: &str, _modified: i64) {}

    fn space(&self, _path: &str) -> Option<Space> {
        None
    }

    fn close(&self) {}
}

/// 서버에 들어갈 때 쓰는 것
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Login {
    pub user: String,
    /// 키로 들어가면 키의 암호
    pub password: Option<Secret>,
    /// SSH 키 파일
    pub key: Option<PathBuf>,
    pub guest: bool,
}

/// 접속하는 동안 사용자와 주고받는 것
pub trait Talk {
    fn cancelled(&self) -> bool;
    /// 답할 때까지 기다린다. 그만두면 `Cancelled`
    fn ask(&self, question: Question) -> Result<Secret>;
}

/// 시키지 않은 접속. 물어볼 것이 생기면 접속하지 않고 로그인이 필요하다고 한다.
pub struct Silent;

impl Talk for Silent {
    fn cancelled(&self) -> bool {
        false
    }

    fn ask(&self, _question: Question) -> Result<Secret> {
        Err(needs_login())
    }
}

/// 시키지 않은 접속인데, 그만둘 수는 있는 것
pub struct Until<'a>(pub &'a dyn Fn() -> bool);

impl Talk for Until<'_> {
    fn cancelled(&self) -> bool {
        (self.0)()
    }

    fn ask(&self, _question: Question) -> Result<Secret> {
        Err(needs_login())
    }
}

/// 접속한 결과
pub struct Joined {
    pub server: Arc<dyn Server>,
    /// 믿기로 한 것. 다음에는 이것과 같으면 묻지 않는다
    pub trust: Option<String>,
    /// 접속하면서 바뀐 방식. FTP로 시작했다가 FTPS로 바꾸기도 한다
    pub scheme: Scheme,
    /// 접속한 번호. 웹 주소는 다른 번호로 보내기도 한다
    pub port: Option<u16>,
    /// 폴더를 적지 않았을 때 처음에 여는 폴더
    pub home: String,
}

/// 암호화하지 않아도 된다고 한 연결에 적어 두는 것
const PLAIN: &str = "plain";

/// `trust`는 전에 믿기로 한 것이다. 처음 보거나 달라졌으면 `talk`로 묻는다.
pub fn join(spot: &Spot, login: &Login, trust: Option<&str>, talk: &dyn Talk) -> Result<Joined> {
    match spot.scheme {
        Scheme::Sftp => sftp::join(spot, login, trust, talk),
        Scheme::Ftp | Scheme::Ftps => ftp::join(spot, login, trust, talk),
        Scheme::Http | Scheme::Https => dav::join(spot, login, trust, talk),
    }
}

/// 그만두었는지 보면서 기다린다.
async fn patiently<T>(work: impl Future<Output = Result<T>>, limit: Duration, quit: &dyn Fn() -> bool) -> Result<T> {
    let watch = async {
        while !quit() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::select! {
        done = work => done,
        () = watch => Err(AppError::cancelled()),
        () = tokio::time::sleep(limit) => Err(lost("서버가 답하지 않습니다")),
    }
}

fn needs_login() -> AppError {
    AppError::new(ErrorCode::LoginNeeded, "로그인이 필요합니다")
}

fn wrong_password() -> AppError {
    AppError::new(ErrorCode::WrongPassword, "아이디나 비밀번호가 맞지 않습니다")
}

fn lost(why: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Disconnected, why)
}

fn missing() -> AppError {
    AppError::new(ErrorCode::NotFound, "서버에 없습니다")
}

fn already() -> AppError {
    AppError::new(ErrorCode::AlreadyExists, "같은 이름이 이미 있습니다")
}

fn not_empty() -> AppError {
    AppError::other("폴더가 비어 있지 않습니다")
}

/// 폴더에 든 것의 이름인지. `../밖`이나 `C:/a`처럼 다른 자리를 이름이라고 적어 보내면 그 말대로 하지 않는다.
fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
}

/// `/a/b/c` → (`/a/b`, `c`). 맨 위는 이름이 비어 있다
fn split(path: &str) -> (&str, &str) {
    let path = path.trim_end_matches('/');
    match path.rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some((dir, name)) => (dir, name),
        None => ("/", path),
    }
}

/// 폴더 안에 든 것 모두. 링크로 이어진 폴더에는 들어가지 않는다. `found`가 거짓을 돌려주면 그만둔다.
pub fn walk(
    server: &dyn Server,
    dir: &str,
    quit: &dyn Fn() -> bool,
    found: &mut dyn FnMut(&str, Vec<Item>) -> bool,
) -> Result<()> {
    let mut pending = std::collections::VecDeque::from([dir.to_string()]);
    let mut is_first = true;
    while let Some(dir) = pending.pop_front() {
        let items = match server.list(&dir, quit) {
            Ok(items) => items,
            // 볼 수 없는 폴더는 건너뛴다. 맨 처음 폴더라면 까닭을 알린다.
            Err(error) if is_first || matches!(error.code, ErrorCode::Cancelled | ErrorCode::Disconnected) => {
                return Err(error)
            }
            Err(_) => continue,
        };
        is_first = false;
        let base = dir.trim_end_matches('/');
        pending.extend(items.iter().filter(|item| item.is_dir && !item.is_link).map(|i| format!("{base}/{}", i.name)));
        if quit() || !found(&dir, items) {
            return Err(AppError::cancelled());
        }
    }
    Ok(())
}
