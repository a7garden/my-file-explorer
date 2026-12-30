//! FTP와 FTPS. 명령을 주고받는 연결 하나로는 한 번에 파일 하나만 오갈 수 있어서, 필요한 만큼 더 접속해 두고 돌려 쓴다.

use super::{
    already, listed, lost, missing, names::Names, not_empty, split, tls, wrong_password, Item, Joined, Login, Scheme,
    Server, Sink, Spot, Talk, BLOCK, PATIENCE, PLAIN, SILENCE,
};
use crate::{
    error::{AppError, ErrorCode, Result},
    model::Question,
};
use parking_lot::Mutex;
use rustls::{pki_types::ServerName, ClientConfig, ClientConnection, StreamOwned};
use std::{
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

/// 이만큼 쉰 접속은 쓰기 전에 살아 있는지 물어본다
const RESTED: Duration = Duration::from_secs(10);

enum Wire {
    Plain(TcpStream),
    Safe(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Read for Wire {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Safe(stream) => stream.read(buffer),
        }
    }
}

impl Write for Wire {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buffer),
            Self::Safe(stream) => stream.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Safe(stream) => stream.flush(),
        }
    }
}

impl Wire {
    fn socket(&self) -> &TcpStream {
        match self {
            Self::Plain(stream) => stream,
            Self::Safe(stream) => &stream.sock,
        }
    }
}

fn from_io(error: io::Error) -> AppError {
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => lost("서버가 답하지 않습니다"),
        _ => lost(AppError::from(error).message),
    }
}

/// 서버의 대답 한 번
struct Reply {
    code: u16,
    text: String,
}

impl Reply {
    fn is(&self, class: u16) -> bool {
        self.code / 100 == class
    }

    /// 바라던 대답이 아니면 까닭을 가려낸다. 번호 하나를 여러 뜻으로 써서 말까지 본다.
    fn error(&self) -> AppError {
        let said = self.text.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
        let code = match self.code {
            421 | 425 | 426 => ErrorCode::Disconnected,
            530 | 532 => ErrorCode::LoginNeeded,
            452 | 552 => ErrorCode::DiskFull,
            _ if has(&["exist"]) && !has(&["not exist", "n't exist", "no such"]) => ErrorCode::AlreadyExists,
            _ if has(&["no such", "not found", "cannot find", "not exist", "n't exist"]) => ErrorCode::NotFound,
            _ if has(&["permission", "denied", "not allowed", "read-only", "read only"]) => ErrorCode::AccessDenied,
            553 => ErrorCode::InvalidName,
            500..=504 => ErrorCode::Unsupported,
            _ => ErrorCode::Other,
        };
        AppError::new(code, format!("서버가 하지 못했다고 합니다: {}", self.text))
    }
}

#[derive(Clone, Default)]
struct Features {
    is_modern: bool,
    lists_by_machine: bool,
    sets_time: bool,
}

/// 명령을 주고받는 연결
struct Control {
    wire: BufReader<Wire>,
    peer: SocketAddr,
    features: Features,
    /// EPSV를 모르는 서버
    is_old: bool,
    used: Instant,
    /// 파일이 오가다가 멈춰서, 다음 대답이 무엇에 대한 것인지 알 수 없다
    is_spoiled: bool,
}

/// 접속하는 법. 더 접속할 때도 똑같이 한다.
struct Door {
    spot: Spot,
    login: Login,
    safe: Option<Safe>,
    /// 처음부터 암호화하는 서버(보통 990번)
    is_implicit: bool,
}

struct Safe {
    config: Arc<ClientConfig>,
    name: ServerName<'static>,
}

impl Safe {
    /// 같은 설정을 함께 써야, 파일을 주고받는 연결이 명령을 주고받는 연결을 이어 쓴 것임을 서버가 알아본다.
    fn wrap(&self, stream: TcpStream) -> Result<Wire> {
        let client = ClientConnection::new(self.config.clone(), self.name.clone())
            .map_err(|error| AppError::other(error.to_string()))?;
        let mut wire = StreamOwned::new(client, stream);
        while wire.conn.is_handshaking() {
            wire.conn.complete_io(&mut wire.sock).map_err(from_io)?;
        }
        Ok(Wire::Safe(Box::new(wire)))
    }
}

fn dial(address: SocketAddr) -> Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&address, PATIENCE).map_err(from_io)?;
    let _ = stream.set_nodelay(true);
    stream.set_read_timeout(Some(SILENCE)).map_err(from_io)?;
    stream.set_write_timeout(Some(SILENCE)).map_err(from_io)?;
    Ok(stream)
}

/// 서버의 주소를 하나씩 불러 본다.
fn call(host: &str, port: u16) -> Result<TcpStream> {
    let addresses = (host, port).to_socket_addrs().map_err(|_| lost("그런 이름의 서버를 찾지 못했습니다"))?;
    let mut failed = lost("서버를 찾지 못했습니다");
    for address in addresses {
        match dial(address) {
            Ok(stream) => return Ok(stream),
            Err(error) => failed = error,
        }
    }
    Err(failed)
}

impl Door {
    fn port(&self) -> u16 {
        self.spot.port.unwrap_or(if self.is_implicit { 990 } else { 21 })
    }

    /// 인사를 나누고, 암호화하기로 했으면 암호화한다.
    fn knock(&self) -> Result<Control> {
        let stream = call(self.spot.address(), self.port())?;
        let peer = stream.peer_addr().map_err(from_io)?;
        let wire = match &self.safe {
            Some(safe) if self.is_implicit => safe.wrap(stream)?,
            _ => Wire::Plain(stream),
        };
        let mut control = Control {
            wire: BufReader::new(wire),
            peer,
            features: Features::default(),
            is_old: false,
            used: Instant::now(),
            is_spoiled: false,
        };
        let hello = loop {
            let reply = control.hear()?;
            // 120은 조금 기다리라는 말이다.
            if !reply.is(1) {
                break reply;
            }
        };
        if !hello.is(2) {
            return Err(hello.error());
        }
        if let Some(safe) = self.safe.as_ref().filter(|_| !self.is_implicit) {
            let reply = control.ask("AUTH TLS")?;
            if !reply.is(2) {
                return Err(AppError::unsupported("이 서버는 암호화한 접속(FTPS)을 받지 않습니다"));
            }
            let Wire::Plain(stream) = control.wire.into_inner() else {
                unreachable!("아직 암호화하지 않았다")
            };
            control.wire = BufReader::new(safe.wrap(stream)?);
        }
        Ok(control)
    }

    /// 로그인까지 마친 연결
    fn enter(&self, mut control: Control) -> Result<Control> {
        let (user, password) = match self.login.guest {
            true => ("anonymous", "guest@"),
            false => (self.login.user.as_str(), self.login.password.as_ref().map_or("", |password| password.reveal())),
        };
        let mut reply = control.ask(format!("USER {user}"))?;
        if reply.is(3) {
            reply = control.ask(format!("PASS {password}"))?;
        }
        if !reply.is(2) {
            // 손님을 받지 않는 서버면 아이디를 물어봐야 한다.
            return Err(match reply.code {
                421 => reply.error(),
                _ if self.login.guest => super::needs_login(),
                _ => wrong_password(),
            });
        }
        if self.safe.is_some() {
            control.ask("PBSZ 0")?;
            let reply = control.ask("PROT P")?;
            if !reply.is(2) {
                return Err(reply.error());
            }
        }
        let features = control.ask("FEAT")?;
        let features = if features.is(2) { features.text.to_uppercase() } else { String::new() };
        control.features = Features {
            is_modern: features.contains("UTF8"),
            lists_by_machine: features.contains("MLST") || features.contains("MLSD"),
            sets_time: features.contains("MFMT"),
        };
        if control.features.is_modern {
            // 켜 달라고 해야 켜는 서버가 있고, 늘 켜 둔 서버는 모른다고 답하기도 한다.
            control.ask("OPTS UTF8 ON")?;
        }
        control.must("TYPE I")?;
        Ok(control)
    }
}

impl Control {
    fn say(&mut self, words: &[u8]) -> Result<()> {
        // 이름에 줄바꿈이 있으면 그 뒤가 다른 명령이 된다.
        if words.iter().any(|byte| matches!(byte, b'\r' | b'\n' | 0)) {
            return Err(AppError::new(ErrorCode::InvalidName, "이름에 줄바꿈이 있어 다룰 수 없습니다"));
        }
        let mut line = words.to_vec();
        line.extend_from_slice(b"\r\n");
        self.used = Instant::now();
        let wire = self.wire.get_mut();
        wire.write_all(&line).and_then(|()| wire.flush()).map_err(from_io)
    }

    fn line(&mut self) -> Result<String> {
        const LONGEST: u64 = 64 << 10;
        let mut line = Vec::new();
        let size = self.wire.by_ref().take(LONGEST).read_until(b'\n', &mut line).map_err(from_io)?;
        if size == 0 {
            return Err(lost("서버가 연결을 끊었습니다"));
        }
        Ok(String::from_utf8_lossy(&line).trim_end().to_string())
    }

    /// `230-환영합니다`처럼 여러 줄에 나눠 적은 대답은 `230 `으로 시작하는 줄에서 끝난다.
    fn hear(&mut self) -> Result<Reply> {
        let first = self.line()?;
        let code = first.get(..3).and_then(|code| code.parse().ok());
        let Some(code) = code.filter(|code| (100..600).contains(code)) else {
            return Err(AppError::unsupported("FTP 서버가 아닙니다"));
        };
        let mut text = first.get(4..).unwrap_or_default().to_string();
        if first.as_bytes().get(3) == Some(&b'-') {
            let last = format!("{code} ");
            loop {
                let line = self.line()?;
                let is_last = line.starts_with(&last) || line == last.trim_end();
                text.push('\n');
                text.push_str(if is_last { line.get(4..).unwrap_or_default() } else { line.trim() });
                if is_last || text.len() > 256 << 10 {
                    break;
                }
            }
        }
        self.used = Instant::now();
        Ok(Reply { code, text })
    }

    fn ask(&mut self, words: impl AsRef<[u8]>) -> Result<Reply> {
        self.say(words.as_ref())?;
        self.hear()
    }

    /// 됐다는 대답만 받는다.
    fn must(&mut self, words: impl AsRef<[u8]>) -> Result<Reply> {
        let reply = self.ask(words)?;
        if reply.is(2) {
            Ok(reply)
        } else {
            Err(reply.error())
        }
    }

    /// 파일을 주고받을 연결을 하나 연다. 서버가 알려 주는 번호로 우리가 건다.
    fn passage(&mut self) -> Result<TcpStream> {
        if !self.is_old {
            let reply = self.ask("EPSV")?;
            let port = reply.text.rsplit('|').nth(1).and_then(|port| port.parse().ok());
            if let Some(port) = port.filter(|_| reply.code == 229) {
                return dial(SocketAddr::new(self.peer.ip(), port));
            }
            self.is_old = true;
        }
        let reply = self.must("PASV")?;
        let numbers: Vec<u16> =
            reply.text.split(|c: char| !c.is_ascii_digit()).filter_map(|number| number.parse().ok()).collect();
        let Some([.., high, low]) = numbers.get(..6).filter(|six| six.iter().all(|number| *number < 256)) else {
            return Err(AppError::unsupported("서버가 파일을 주고받을 자리를 알려 주지 않았습니다"));
        };
        // 공유기 안의 서버는 밖에서 닿지 않는 주소를 알려 주기도 해서, 주소는 우리가 아는 것을 쓴다.
        dial(SocketAddr::new(self.peer.ip(), high * 256 + low))
    }
}

pub struct Ftp {
    door: Door,
    names: Names,
    /// 새 명령을 모르는 서버. 무엇이 있는지는 사람이 보는 목록을 읽어서 안다
    is_old: bool,
    /// 쉬고 있는 연결
    idle: Mutex<Vec<Control>>,
    /// 쓰고 있는 연결의 수
    busy: AtomicUsize,
}

/// 연결을 쓰는 동안 쓰는 중이라고 적어 둔다.
struct Busy<'a>(&'a AtomicUsize);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn join(spot: &Spot, login: &Login, trust: Option<&str>, talk: &dyn Talk) -> Result<Joined> {
    if !login.guest && login.user.is_empty() {
        return Err(super::needs_login());
    }
    let mut trust = trust.map(str::to_string);
    let mut scheme = spot.scheme;
    let mut is_implicit = spot.port == Some(990);
    let name = ServerName::try_from(spot.address().to_string())
        .map_err(|_| AppError::new(ErrorCode::InvalidName, "서버의 이름이 올바르지 않습니다"))?;
    let (door, control) = loop {
        if talk.cancelled() {
            return Err(AppError::cancelled());
        }
        let safe = match scheme {
            Scheme::Ftps => Some(tls::config(trust.as_deref())?),
            _ => None,
        };
        let doubt = safe.as_ref().map(|(_, doubt)| doubt.clone());
        let safe = safe.map(|(config, _)| Safe { config: Arc::new(config), name: name.clone() });
        let door = Door { spot: spot.clone(), login: login.clone(), safe, is_implicit };
        let error = match door.knock() {
            Ok(control) if scheme == Scheme::Ftp && !login.guest && trust.as_deref() != Some(PLAIN) => {
                // 비밀번호를 보내기 전에, 가려서 보낼 수 있는지 알아보고 묻는다.
                let can_encrypt = can_encrypt(control);
                if talk.ask(Question::Plain { can_encrypt })?.reveal() == "encrypt" {
                    (scheme, trust) = (Scheme::Ftps, None);
                } else {
                    trust = Some(PLAIN.to_string());
                }
                continue;
            }
            Ok(control) => break (door, control),
            Err(error) => error,
        };
        let Some(doubt) = doubt else { return Err(error) };
        match doubt.settle(trust.as_deref(), talk, error) {
            Ok(fingerprint) => trust = Some(fingerprint),
            // 번호를 적지 않았으면 처음부터 암호화하는 번호도 불러 본다.
            Err(error) if spot.port.is_none() && !is_implicit && error.code != ErrorCode::Cancelled => {
                is_implicit = true;
                if call(spot.address(), 990).is_err() {
                    return Err(error);
                }
            }
            Err(error) => return Err(error),
        }
    };
    let mut control = door.enter(control)?;
    let names = Names::default();
    names.is_modern.store(control.features.is_modern, Ordering::Relaxed);
    let is_old = !control.features.lists_by_machine;
    let home = control.ask("PWD")?;
    let home = quoted(&home.text)
        .filter(|home| home.starts_with('/') && !home.contains(char::REPLACEMENT_CHARACTER))
        .unwrap_or_else(|| "/".to_string());
    let server = Ftp { door, names, is_old, idle: Mutex::new(vec![control]), busy: AtomicUsize::new(0) };
    Ok(Joined { server: Arc::new(server), trust, scheme, port: spot.port, home })
}

/// 암호화한 접속도 받는 서버인지. 물어본 연결은 더 쓸 수 없다.
fn can_encrypt(mut control: Control) -> bool {
    control.ask("AUTH TLS").is_ok_and(|reply| reply.is(2))
}

/// `257 "/home/a" is current`에서 폴더만 꺼낸다. 이름에 든 `"`는 두 번 적혀 있다.
fn quoted(text: &str) -> Option<String> {
    let inside = text.split_once('"')?.1;
    let mut out = String::new();
    let mut letters = inside.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '"' && letters.next_if_eq(&'"').is_none() {
            return Some(out);
        }
        out.push(letter);
    }
    None
}

/// `RETR`와 경로를 이어 적은 명령
fn command(verb: &str, path: &[u8]) -> Vec<u8> {
    [verb.as_bytes(), b" ", path].concat()
}

impl Ftp {
    /// 쉬는 연결을 꺼내거나 하나 더 접속한다. 더 받아 주지 않는 서버면 쓰던 것이 끝나기를 기다린다.
    fn take(&self) -> Result<Control> {
        const QUEUE: Duration = Duration::from_secs(60);
        let since = Instant::now();
        loop {
            let ready = self.idle.lock().pop();
            if let Some(mut control) = ready {
                if control.used.elapsed() < RESTED || control.ask("NOOP").is_ok_and(|reply| reply.is(2)) {
                    return Ok(control);
                }
                continue;
            }
            match self.door.knock().and_then(|control| self.door.enter(control)) {
                Err(_) if self.busy.load(Ordering::Relaxed) > 1 && since.elapsed() < QUEUE => {
                    thread::sleep(Duration::from_millis(200));
                }
                control => return control,
            }
        }
    }

    fn with<T>(&self, work: impl FnOnce(&mut Control) -> Result<T>) -> Result<T> {
        /// 쉬는 채로 남겨 두는 수
        const KEPT: usize = 3;
        self.busy.fetch_add(1, Ordering::Relaxed);
        let _busy = Busy(&self.busy);
        let mut control = self.take()?;
        let done = work(&mut control);
        let is_lost = done.as_ref().is_err_and(|error| error.code == ErrorCode::Disconnected);
        let mut idle = self.idle.lock();
        if !control.is_spoiled && !is_lost && idle.len() < KEPT {
            idle.push(control);
        }
        done
    }

    /// 파일이나 목록이 오갈 길을 연다. 뒤의 값은 서버가 이어 보내지 못해서 받는 대로 버려야 하는 크기다.
    fn open(&self, control: &mut Control, words: &[u8], from: u64) -> Result<(Wire, u64)> {
        control.is_spoiled = true;
        let stream = control.passage()?;
        let goes_on = from > 0 && control.ask(format!("REST {from}"))?.code == 350;
        let reply = control.ask(words)?;
        if !reply.is(1) {
            control.is_spoiled = false;
            return Err(reply.error());
        }
        let wire = match &self.door.safe {
            Some(safe) => safe.wrap(stream)?,
            None => Wire::Plain(stream),
        };
        Ok((wire, if goes_on { 0 } else { from }))
    }

    /// 다 주고받았다는 대답을 듣는다.
    fn finish(control: &mut Control, wire: Wire) -> Result<()> {
        drop(wire);
        let reply = control.hear()?;
        control.is_spoiled = false;
        if reply.is(2) {
            Ok(())
        } else {
            Err(reply.error())
        }
    }

    fn receive(&self, control: &mut Control, words: &[u8], from: u64, sink: Sink) -> Result<()> {
        let (mut wire, mut skip) = self.open(control, words, from)?;
        let mut block = vec![0; BLOCK];
        loop {
            match wire.read(&mut block) {
                Ok(0) => break,
                Ok(size) => {
                    let cut = skip.min(size as u64);
                    skip -= cut;
                    // 버리는 동안에도 그만두라는 말은 들어야 한다.
                    sink(&block[cut as usize..size])?;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                // 암호화를 끝낸다는 말 없이 끊는 서버가 많다. 다 왔는지는 서버의 대답과 크기로 안다.
                Err(error) if error.kind() == ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(from_io(error)),
            }
        }
        Self::finish(control, wire)
    }

    fn listing(&self, control: &mut Control, dir: &str) -> Result<Vec<Item>> {
        let reply = control.ask(command("CWD", &self.names.write(dir)))?;
        if !reply.is(2) {
            let error = reply.error();
            return Err(if error.code == ErrorCode::Other { missing() } else { error });
        }
        let mut text = Vec::new();
        let by_machine = control.features.lists_by_machine;
        self.receive(control, if by_machine { b"MLSD" } else { b"LIST" }, 0, &mut |part| {
            text.extend_from_slice(part);
            Ok(())
        })?;
        let mut items = listed::read(&text, by_machine, &self.names);
        // 링크는 들어가 보아야 폴더인지 안다.
        for item in items.iter_mut().filter(|item| item.is_link).take(100) {
            let path = format!("{}/{}", dir.trim_end_matches('/'), item.name);
            item.is_dir = control.ask(command("CWD", &self.names.write(&path)))?.is(2);
        }
        Ok(items)
    }

    fn look(&self, control: &mut Control, path: &str) -> Result<Item> {
        let (dir, name) = split(path);
        if name.is_empty() {
            return Ok(Item::folder(path));
        }
        if control.features.lists_by_machine {
            let reply = control.ask(command("MLST", &self.names.write(path)))?;
            if reply.is(2) {
                let line = reply.text.lines().find(|line| line.contains('=') && line.contains(';'));
                if let Some(mut item) = line.and_then(|line| listed::facts(line.as_bytes()).map(|(item, _)| item)) {
                    item.name = name.to_string();
                    return Ok(item);
                }
            } else {
                let error = reply.error();
                match error.code {
                    ErrorCode::Other => return Err(missing()),
                    ErrorCode::Unsupported => {}
                    _ => return Err(error),
                }
            }
        }
        match self.listing(control, dir)?.into_iter().find(|item| item.name == name) {
            Some(item) => Ok(item),
            None => self.unlisted(control, path),
        }
    }

    /// 목록에 없다고 없는 것은 아니다. `.htaccess`처럼 점으로 시작하는 이름은 빼고 적는 서버가 많다.
    fn unlisted(&self, control: &mut Control, path: &str) -> Result<Item> {
        let (name, raw) = (split(path).1, self.names.write(path));
        let size = control.ask(command("SIZE", &raw))?;
        if size.is(2) {
            let time = control.ask(command("MDTM", &raw))?;
            let modified = Some(time).filter(|time| time.is(2)).and_then(|time| listed::from_utc(time.text.trim()));
            return Ok(Item {
                is_dir: false,
                size: size.text.trim().parse().unwrap_or(0),
                modified: modified.unwrap_or(0),
                ..Item::folder(name)
            });
        }
        if control.ask(command("CWD", &raw))?.is(2) {
            return Ok(Item::folder(name));
        }
        // 크기도 모르는 서버면 이름을 바꿀 수 있는지 물어본다. 무엇이든 된다고 하는 서버도 있어서, 점으로 시작할 때만 믿는다.
        let is_unknown = (500..=504).contains(&size.code) && name.starts_with('.');
        if is_unknown && control.ask(command("RNFR", &raw))?.is(3) {
            return Ok(Item { is_dir: false, ..Item::folder(name) });
        }
        Err(missing())
    }

    /// 그 자리가 비었는지. 거기 있던 것을 덮어쓰는 서버가 많아서 옮기기 전에 본다.
    fn is_free(&self, control: &mut Control, path: &str) -> Result<bool> {
        // 오래된 서버에서 이름 하나를 보려면 목록을 다 받아야 한다. 없는 것의 이름은 바꿀 수 없다고 하니 그것부터 묻는다.
        if self.is_old && !control.ask(command("RNFR", &self.names.write(path)))?.is(3) {
            return Ok(true);
        }
        match self.look(control, path) {
            Ok(_) => Ok(false),
            Err(error) if error.code == ErrorCode::NotFound => Ok(true),
            Err(error) => Err(error),
        }
    }
}

impl Server for Ftp {
    fn list(&self, dir: &str, _quit: &dyn Fn() -> bool) -> Result<Vec<Item>> {
        self.with(|control| self.listing(control, dir))
    }

    fn stat(&self, path: &str) -> Result<Item> {
        self.with(|control| self.look(control, path))
    }

    fn size(&self, path: &str) -> Result<u64> {
        self.with(|control| {
            if self.is_old {
                let reply = control.ask(command("SIZE", &self.names.write(path)))?;
                if let Some(size) = reply.text.trim().parse().ok().filter(|_| reply.is(2)) {
                    return Ok(size);
                }
            }
            self.look(control, path).map(|item| item.size)
        })
    }

    fn hides_names(&self) -> bool {
        self.is_old
    }

    fn read(&self, path: &str, from: u64, sink: Sink) -> Result<()> {
        self.with(|control| self.receive(control, &command("RETR", &self.names.write(path)), from, sink))
    }

    fn write(&self, path: &str, from: u64, _size: u64, source: &mut (dyn Read + Send)) -> Result<()> {
        self.with(|control| {
            let verb = if from == 0 { "STOR" } else { "APPE" };
            let (mut wire, _) = match self.open(control, &command(verb, &self.names.write(path)), 0) {
                // 이어 적기를 막아 둔 서버가 있다. 정말 못 올리는 것이면 처음부터 올릴 때 까닭을 듣는다.
                Err(error) if from > 0 && error.code != ErrorCode::Disconnected => {
                    return Err(AppError::unsupported("이어서 올릴 수 없는 서버입니다"));
                }
                opened => opened?,
            };
            let mut block = vec![0; BLOCK];
            loop {
                match source.read(&mut block).map_err(AppError::from)? {
                    0 => break,
                    size => {
                        if let Err(error) = wire.write_all(&block[..size]) {
                            // 자리가 모자라면 서버가 길부터 끊는다. 까닭은 대답에 있다.
                            let said = Self::finish(control, wire);
                            return Err(said.err().unwrap_or_else(|| from_io(error)));
                        }
                    }
                }
            }
            let sent = wire.flush().map_err(from_io).and_then(|()| {
                if let Wire::Safe(stream) = &mut wire {
                    stream.conn.send_close_notify();
                    stream.flush().map_err(from_io)?;
                }
                wire.socket().shutdown(Shutdown::Write).map_err(from_io)
            });
            // 서버가 보낸 것을 읽지 않고 닫으면, 보낸 것까지 버려지기도 한다.
            let _ = wire.socket().set_read_timeout(Some(Duration::from_secs(5)));
            let mut rest = wire.socket();
            while sent.is_ok() && rest.read(&mut block).is_ok_and(|size| size > 0) {}
            Self::finish(control, wire).and(sent)
        })
    }

    fn make_dir(&self, path: &str) -> Result<()> {
        self.with(|control| match control.must(command("MKD", &self.names.write(path))) {
            Ok(_) => Ok(()),
            Err(error) if error.code != ErrorCode::Disconnected && self.look(control, path).is_ok() => Err(already()),
            Err(error) => Err(error),
        })
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        self.with(|control| {
            if !self.is_free(control, to)? {
                return Err(already());
            }
            let reply = control.ask(command("RNFR", &self.names.write(from)))?;
            if !reply.is(3) {
                let error = reply.error();
                return Err(if error.code == ErrorCode::Other { missing() } else { error });
            }
            control.must(command("RNTO", &self.names.write(to))).map(drop)
        })
    }

    fn remove_file(&self, path: &str) -> Result<()> {
        self.with(|control| control.must(command("DELE", &self.names.write(path))).map(drop))
    }

    fn remove_dir(&self, path: &str) -> Result<()> {
        self.with(|control| {
            // 안에 든 것까지 지우는 서버도 있다.
            if !self.listing(control, path)?.is_empty() {
                return Err(not_empty());
            }
            // 그 폴더 안에 서 있으면 지워지지 않는다.
            control.must("CWD /")?;
            control.must(command("RMD", &self.names.write(path))).map(drop)
        })
    }

    fn set_modified(&self, path: &str, modified: i64) {
        let _ = self.with(|control| {
            if control.features.sets_time {
                let words = format!("MFMT {}", listed::utc_text(modified));
                control.ask(command(&words, &self.names.write(path)))?;
            }
            Ok(())
        });
    }

    fn close(&self) {
        for mut control in self.idle.lock().drain(..) {
            let _ = control.say(b"QUIT");
        }
    }
}
