//! SFTP. SSH로 들어가서 파일을 주고받는다.

use super::{
    already, is_name, lost, missing, names::Names, needs_login, not_empty, patiently, wrong_password, Item, Joined,
    Login, Scheme, Server, Sink, Spot, Talk, BLOCK, PATIENCE, RUNTIME, SILENCE,
};
use crate::{
    error::{AppError, ErrorCode, Result},
    model::{Question, Space},
};
use parking_lot::Mutex;
use russh::{
    client::{self, AuthResult, DisconnectReason, Handle, KeyboardInteractiveAuthResponse},
    keys::{self, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
    Disconnect, MethodKind, MethodSet,
};
use russh_sftp::{
    client::{error::Error as SftpError, SftpSession},
    protocol::{FileAttributes, OpenFlags, StatusCode},
};
use std::{
    borrow::Cow,
    future::Future,
    io::{ErrorKind, Read, SeekFrom},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

/// 서버의 지문이 전에 믿기로 한 것과 같은지 본다.
struct Checker {
    trusted: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    was_cut: Arc<AtomicBool>,
}

impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> std::result::Result<bool, russh::Error> {
        let fingerprint = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.fingerprint(HashAlg::Sha256),
            PublicKeyOrCertificate::Certificate(certificate) => certificate.public_key().fingerprint(HashAlg::Sha256),
        }
        .to_string();
        let is_known = self.trusted.as_ref() == Some(&fingerprint);
        *self.seen.lock() = Some(fingerprint);
        Ok(is_known)
    }

    /// 여러 번 틀려서 끊는 서버는 그만하자고 말하고 끊는다. 그런 말이 없었는지를 적어 둔다.
    async fn disconnected(&mut self, reason: DisconnectReason<russh::Error>) -> std::result::Result<(), russh::Error> {
        match reason {
            DisconnectReason::ReceivedDisconnect(_) => Ok(()),
            DisconnectReason::Error(error) => {
                self.was_cut.store(true, Ordering::Release);
                Err(error)
            }
        }
    }
}

fn from_ssh(error: russh::Error) -> AppError {
    match error {
        russh::Error::IO(error) => from_io(error),
        russh::Error::NoCommonAlgo { .. } => AppError::unsupported("서버가 쓰는 암호화 방식을 이 앱이 모릅니다"),
        error => lost(error.to_string()),
    }
}

fn from_io(error: std::io::Error) -> AppError {
    let error = AppError::from(error);
    if error.code == ErrorCode::AccessDenied {
        error
    } else {
        lost(error.message)
    }
}

fn from_sftp(error: SftpError) -> AppError {
    let SftpError::Status(status) = error else { return lost(error.to_string()) };
    let code = match status.status_code {
        StatusCode::NoSuchFile => return missing(),
        StatusCode::PermissionDenied => ErrorCode::AccessDenied,
        StatusCode::NoConnection | StatusCode::ConnectionLost => ErrorCode::Disconnected,
        StatusCode::OpUnsupported => ErrorCode::Unsupported,
        _ => refused(&status.error_message),
    };
    AppError::new(code, format!("서버가 하지 못했다고 합니다: {}", status.error_message))
}

/// 파일을 읽고 적다가 난 오류. 서버가 한 말이 안에 들어 있다.
fn from_file(error: std::io::Error) -> AppError {
    if error.kind() == ErrorKind::TimedOut {
        return lost("서버가 답하지 않습니다");
    }
    match error.get_ref().map(|inner| inner.downcast_ref::<SftpError>()) {
        Some(Some(error)) => from_sftp(error.clone()),
        Some(None) => AppError::new(refused(&error.to_string()), format!("서버가 하지 못했다고 합니다: {error}")),
        None => lost(error.to_string()),
    }
}

/// 버전 3에는 자리가 모자란다는 번호가 없어서 말로만 알려 준다.
fn refused(said: &str) -> ErrorCode {
    let said = said.to_lowercase();
    if said.contains("space") || said.contains("quota") {
        ErrorCode::DiskFull
    } else {
        ErrorCode::Other
    }
}

pub fn join(spot: &Spot, login: &Login, trust: Option<&str>, talk: &dyn Talk) -> Result<Joined> {
    if login.user.is_empty() {
        return Err(needs_login());
    }
    let mut trust = trust.map(str::to_string);
    let (handle, was_cut) = loop {
        let (seen, was_cut) = (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
        let checker = Checker { trusted: trust.clone(), seen: seen.clone(), was_cut: was_cut.clone() };
        match RUNTIME.block_on(dial(spot, checker, talk)) {
            Ok(handle) => break (handle, was_cut),
            Err(error) => {
                // 지문이 달라서 그만둔 것이면 묻고 다시 한다.
                let Some(fingerprint) = seen.lock().take().filter(|seen| trust.as_ref() != Some(seen)) else {
                    return Err(error);
                };
                let shown = fingerprint.clone();
                talk.ask(match trust {
                    None => Question::NewServer { fingerprint: shown },
                    Some(_) => Question::ChangedServer { fingerprint: shown },
                })?;
                trust = Some(fingerprint);
            }
        }
    };
    RUNTIME.block_on(async {
        let mut handle = handle;
        Entry { handle: &mut handle, user: &login.user, was_cut, talk }.log_in(login).await?;
        let open = async {
            let channel = handle.channel_open_session().await.map_err(from_ssh)?;
            channel.request_subsystem(true, "sftp").await.map_err(from_ssh)?;
            let session = SftpSession::new(channel.into_stream()).await.map_err(|error| match from_sftp(error) {
                error if error.code == ErrorCode::Disconnected => {
                    AppError::unsupported("SSH로는 들어갔지만, 이 서버는 파일을 보여 주지 않습니다")
                }
                error => error,
            })?;
            session.set_timeout(SILENCE.as_secs());
            let home = session.canonicalize(".").await.map_err(from_sftp)?;
            Ok((session, home))
        };
        let (session, home) = patiently(open, PATIENCE, &|| talk.cancelled()).await?;
        let names = Names::default();
        names.is_modern.store(true, Ordering::Relaxed);
        let home = names.read(home.as_bytes());
        let server = Sftp { handle, session: Arc::new(session), names };
        Ok(Joined { server: Arc::new(server), trust, scheme: Scheme::Sftp, port: spot.port, home })
    })
}

async fn dial(spot: &Spot, checker: Checker, talk: &dyn Talk) -> Result<Handle<Checker>> {
    let mut config = client::Config::default();
    config.nodelay = true;
    config.keepalive_interval = Some(Duration::from_secs(20));
    config.client_id = russh::SshId::Standard(Cow::Borrowed("SSH-2.0-russh"));
    let work =
        async { client::connect(Arc::new(config), (spot.address(), spot.port()), checker).await.map_err(from_ssh) };
    patiently(work, PATIENCE, &|| talk.cancelled()).await
}

fn key_error(error: keys::Error, password: Option<&str>) -> AppError {
    match (error, password) {
        (keys::Error::IO(error), _) => AppError::new(AppError::from(error).code, "키 파일을 읽지 못했습니다"),
        (_, Some(_)) => AppError::new(ErrorCode::WrongPassword, "키의 암호가 맞지 않거나, SSH 키 파일이 아닙니다"),
        (keys::Error::KeyIsEncrypted, None) => AppError::new(ErrorCode::LoginNeeded, "키의 암호가 필요합니다"),
        _ => AppError::new(ErrorCode::LoginNeeded, "SSH 키 파일이 아니거나, 키의 암호가 필요합니다"),
    }
}

/// 로그인하는 동안 쓰는 것
struct Entry<'a> {
    handle: &'a mut Handle<Checker>,
    user: &'a str,
    was_cut: Arc<AtomicBool>,
    talk: &'a dyn Talk,
}

/// 로그인하는 말에 서버가 답하기를 기다린다. 사용자가 적는 동안은 재지 않는다.
async fn answer<T>(talk: &dyn Talk, work: impl Future<Output = std::result::Result<T, russh::Error>>) -> Result<T> {
    patiently(async { work.await.map_err(from_ssh) }, SILENCE, &|| talk.cancelled()).await
}

impl Entry<'_> {
    /// 아무 말 없이 끊겨도 라이브러리는 거절당했다고 한다. 비밀번호가 틀린 것으로 적어 두면 다시 로그인할 때까지 접속하지 않는다.
    fn told(&self, answer: AuthResult) -> Result<AuthResult> {
        match answer {
            AuthResult::Failure { remaining_methods, .. }
                if remaining_methods.is_empty() && self.was_cut.load(Ordering::Acquire) =>
            {
                Err(lost("로그인하는 동안 서버와 연결이 끊겼습니다"))
            }
            answer => Ok(answer),
        }
    }

    async fn log_in(&mut self, login: &Login) -> Result<()> {
        let password =
            login.password.as_ref().map(|password| password.reveal()).filter(|password| !password.is_empty());
        let (user, talk) = (self.user, self.talk);
        if let Some(path) = &login.key {
            let key = keys::load_secret_key(path, password).map_err(|error| key_error(error, password))?;
            let hash = match key.algorithm().is_rsa() {
                // 답하지 않는 서버는 오래된 것이라 SHA-1만 안다.
                true => answer(talk, self.handle.best_supported_rsa_hash()).await?.unwrap_or(None),
                false => None,
            };
            let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
            let told = answer(talk, self.handle.authenticate_publickey(user, key)).await?;
            return match self.told(told)? {
                AuthResult::Success => Ok(()),
                AuthResult::Failure { partial_success: true, remaining_methods } => {
                    self.go_on(&remaining_methods).await
                }
                AuthResult::Failure { .. } => {
                    Err(AppError::new(ErrorCode::WrongPassword, "이 키로는 들어갈 수 없습니다"))
                }
            };
        }
        // 무엇으로 들어갈 수 있는지부터 물어본다. 틀린 비밀번호를 두 번 보내면 계정이 잠기기도 한다.
        let told = answer(talk, self.handle.authenticate_none(user)).await?;
        let methods = match self.told(told)? {
            AuthResult::Success => return Ok(()),
            AuthResult::Failure { remaining_methods, .. } => remaining_methods,
        };
        let Some(password) = password else { return Err(needs_login()) };
        if methods.contains(&MethodKind::KeyboardInteractive) && self.converse(Some(password)).await? {
            return Ok(());
        }
        if !methods.contains(&MethodKind::Password) {
            return Err(AppError::new(ErrorCode::LoginRefused, "비밀번호로는 들어갈 수 없는 서버입니다"));
        }
        let told = answer(talk, self.handle.authenticate_password(user, password)).await?;
        match self.told(told)? {
            AuthResult::Success => Ok(()),
            AuthResult::Failure { partial_success: true, remaining_methods } => self.go_on(&remaining_methods).await,
            AuthResult::Failure { .. } => Err(wrong_password()),
        }
    }

    /// 하나는 맞았고, 서버가 하나를 더 묻는다.
    async fn go_on(&mut self, methods: &MethodSet) -> Result<()> {
        if methods.contains(&MethodKind::KeyboardInteractive) && self.converse(None).await? {
            return Ok(());
        }
        if !methods.contains(&MethodKind::Password) {
            return Err(AppError::new(ErrorCode::LoginRefused, "이 앱이 모르는 방법으로 한 번 더 확인하는 서버입니다"));
        }
        let password = self.talk.ask(Question::Code { prompt: "비밀번호".into(), echo: false })?;
        let told = answer(self.talk, self.handle.authenticate_password(self.user, password.reveal())).await?;
        match self.told(told)? {
            AuthResult::Success => Ok(()),
            AuthResult::Failure { .. } => Err(wrong_password()),
        }
    }

    /// 서버가 묻는 대로 답한다. 아무것도 묻지 않고 거절하면 `false`다.
    /// 가려 적는 첫 물음에는 비밀번호로 답하고, 나머지는 사용자에게 묻는다.
    async fn converse(&mut self, password: Option<&str>) -> Result<bool> {
        let mut unused = password;
        let mut was_asked = false;
        let mut now = answer(self.talk, self.handle.authenticate_keyboard_interactive_start(self.user, None)).await?;
        loop {
            now = match now {
                KeyboardInteractiveAuthResponse::Success => return Ok(true),
                KeyboardInteractiveAuthResponse::Failure { .. } if was_asked => return Err(wrong_password()),
                KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
                KeyboardInteractiveAuthResponse::InfoRequest { prompts, instructions, .. } => {
                    was_asked |= !prompts.is_empty();
                    let mut answers = Vec::new();
                    for prompt in &prompts {
                        if let Some(password) = unused.take_if(|_| !prompt.echo) {
                            answers.push(password.to_string());
                            continue;
                        }
                        // 적어 준 비밀번호가 틀리면 같은 말을 다시 묻는 서버가 있다.
                        if password.is_some() && !prompt.echo && asks_password(&prompt.prompt) {
                            return Err(wrong_password());
                        }
                        let text = if prompt.prompt.trim().is_empty() { &instructions } else { &prompt.prompt };
                        let question = Question::Code { prompt: text.trim().to_string(), echo: prompt.echo };
                        answers.push(self.talk.ask(question)?.reveal().to_string());
                    }
                    let told = self.handle.authenticate_keyboard_interactive_respond(answers);
                    match answer(self.talk, told).await {
                        // 너무 여러 번 틀렸다고 말하고 끊었다.
                        Err(_) if self.handle.is_closed() && !self.was_cut.load(Ordering::Acquire) => {
                            return Err(wrong_password())
                        }
                        told => told?,
                    }
                }
            };
        }
    }
}

/// 일회용 번호가 아니라 비밀번호를 묻는 말인지
fn asks_password(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    ["password", "비밀번호", "암호"].iter().any(|word| prompt.contains(word))
        && !["one-time", "one time", "otp", "code", "token", "일회용", "인증"].iter().any(|word| prompt.contains(word))
}

struct Sftp {
    handle: Handle<Checker>,
    session: Arc<SftpSession>,
    names: Names,
}

impl Sftp {
    /// 서버가 답할 때까지 기다린다. 답이 너무 늦으면 끊긴 것으로 본다.
    fn wait<T>(&self, work: impl Future<Output = std::result::Result<T, SftpError>>) -> Result<T> {
        self.within(async { work.await.map_err(from_sftp) })
    }

    fn wait_file<T>(&self, work: impl Future<Output = std::io::Result<T>>) -> Result<T> {
        self.within(async { work.await.map_err(from_file) })
    }

    fn within<T>(&self, work: impl Future<Output = Result<T>>) -> Result<T> {
        if self.handle.is_closed() {
            return Err(lost("서버와 연결이 끊겼습니다"));
        }
        RUNTIME.block_on(async {
            tokio::time::timeout(SILENCE, work).await.unwrap_or_else(|_| Err(lost("서버가 답하지 않습니다")))
        })
    }

    fn item(name: String, about: &FileAttributes, is_link: bool) -> Item {
        Item {
            name,
            is_dir: about.is_dir(),
            is_link,
            size: about.size.unwrap_or(0),
            modified: about.mtime.map_or(0, |at| i64::from(at) * 1000),
            // 쓸 수 있는 사람이 아무도 없는 것만. 내가 쓸 수 있는지는 해 봐야 안다.
            read_only: about.permissions.is_some_and(|mode| mode & 0o222 == 0),
        }
    }
}

impl Server for Sftp {
    fn list(&self, dir: &str, quit: &dyn Fn() -> bool) -> Result<Vec<Item>> {
        /// 링크가 가리키는 것을 한 번에 물어보는 수
        const AT_ONCE: usize = 32;
        let place = self.names.write(dir);
        let read = async { self.session.read_dir(&place).await.map_err(from_sftp) };
        if self.handle.is_closed() {
            return Err(lost("서버와 연결이 끊겼습니다"));
        }
        let found = RUNTIME.block_on(patiently(read, SILENCE * 4, quit))?;
        let mut items = Vec::new();
        let mut links = Vec::new();
        for one in found {
            let (name, about) = (self.names.read(one.file_name().as_bytes()), one.metadata());
            if !is_name(&name) {
                continue;
            }
            if about.is_symlink() {
                links.push((items.len(), one.path()));
            }
            items.push(Self::item(name, &about, about.is_symlink()));
        }
        for some in links.chunks(AT_ONCE) {
            if quit() {
                return Err(AppError::cancelled());
            }
            let asked = some.iter().map(|(at, path)| {
                let (session, at, path) = (self.session.clone(), *at, path.clone());
                RUNTIME.spawn(async move { (at, session.metadata(path).await) })
            });
            for asked in asked.collect::<Vec<_>>() {
                // 가리키는 것이 없으면 링크 자신을 보여 준다.
                if let Ok((at, Ok(about))) = RUNTIME.block_on(asked) {
                    items[at] = Self::item(std::mem::take(&mut items[at].name), &about, true);
                }
            }
        }
        Ok(items)
    }

    fn stat(&self, path: &str) -> Result<Item> {
        let place = self.names.write(path);
        let name = super::split(path).1.to_string();
        let own = self.wait(self.session.symlink_metadata(&place))?;
        if !own.is_symlink() {
            return Ok(Self::item(name, &own, false));
        }
        Ok(Self::item(name, &self.wait(self.session.metadata(&place)).unwrap_or(own), true))
    }

    fn read(&self, path: &str, from: u64, sink: Sink) -> Result<()> {
        let mut file = self.wait(self.session.open(&self.names.write(path)))?;
        if from > 0 {
            self.wait_file(file.seek(SeekFrom::Start(from)))?;
        }
        let mut block = vec![0; BLOCK];
        let done = loop {
            match self.wait_file(file.read(&mut block)) {
                Ok(0) => break Ok(()),
                Ok(size) => {
                    if let Err(error) = sink(&block[..size]) {
                        break Err(error);
                    }
                }
                Err(error) => break Err(error),
            }
        };
        let _ = self.wait_file(file.close());
        done
    }

    fn write(&self, path: &str, from: u64, _size: u64, source: &mut (dyn Read + Send)) -> Result<()> {
        let flags = if from == 0 { OpenFlags::CREATE | OpenFlags::TRUNCATE } else { OpenFlags::empty() };
        let mut file = self.wait(self.session.open_with_flags(&self.names.write(path), flags | OpenFlags::WRITE))?;
        if from > 0 {
            self.wait_file(file.seek(SeekFrom::Start(from)))?;
        }
        let mut block = vec![0; BLOCK];
        loop {
            match source.read(&mut block).map_err(AppError::from)? {
                0 => break,
                size => self.wait_file(file.write_all(&block[..size]))?,
            }
        }
        // 보낸 것을 서버가 모두 받았다고 할 때까지 기다린다.
        self.wait_file(file.close())
    }

    /// 답을 기다리지 않고 여러 조각을 잇달아 보내므로, 앞의 것은 못 적고 뒤의 것만 적혔을 수 있다.
    /// 한꺼번에 보내는 것은 32KB씩 열여섯 조각이라 그보다 넉넉히 앞에서부터 다시 적는다.
    fn resume_from(&self, size: u64) -> u64 {
        size.saturating_sub(1 << 20)
    }

    fn make_dir(&self, path: &str) -> Result<()> {
        self.wait(self.session.create_dir(&self.names.write(path))).map_err(|error| match self.stat(path) {
            Ok(_) => already(),
            Err(_) => error,
        })
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        // 그 자리의 것을 덮어쓰는 서버도 있어서 먼저 본다.
        match self.stat(to) {
            Ok(_) => return Err(already()),
            Err(error) if error.code != ErrorCode::NotFound => return Err(error),
            Err(_) => {}
        }
        self.wait(self.session.rename(&self.names.write(from), &self.names.write(to)))
    }

    fn remove_file(&self, path: &str) -> Result<()> {
        self.wait(self.session.remove_file(&self.names.write(path)))
    }

    fn remove_dir(&self, path: &str) -> Result<()> {
        self.wait(self.session.remove_dir(&self.names.write(path))).map_err(|error| {
            let is_full =
                error.code == ErrorCode::Other && self.list(path, &|| false).is_ok_and(|list| !list.is_empty());
            if is_full {
                not_empty()
            } else {
                error
            }
        })
    }

    fn set_modified(&self, path: &str, modified: i64) {
        let at = u32::try_from(modified / 1000).ok();
        if at.is_some_and(|at| at > 0) {
            let about = FileAttributes { atime: at, mtime: at, ..FileAttributes::empty() };
            let _ = self.wait(self.session.set_metadata(&self.names.write(path), about));
        }
    }

    fn space(&self, path: &str) -> Option<Space> {
        let about = self.wait(self.session.fs_info(&self.names.write(path))).ok()??;
        let block = if about.fragment_size > 0 { about.fragment_size } else { about.block_size };
        let (total, free) = (about.blocks * block, about.blocks_avail * block);
        (total > 0).then_some(Space { total, free })
    }

    fn close(&self) {
        let bye = self.handle.disconnect(Disconnect::ByApplication, "", "");
        let _ = RUNTIME.block_on(async { tokio::time::timeout(Duration::from_millis(500), bye).await });
    }
}
