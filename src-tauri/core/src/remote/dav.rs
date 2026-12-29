//! WebDAV. 웹 주소로 폴더를 읽고 파일을 주고받는다.

use super::{
    already, digest::Digest, lost, missing, names::Names, needs_login, not_empty, patiently, split, tls,
    wrong_password, Item, Joined, Login, Scheme, Server, Sink, Spot, Talk, BLOCK, PATIENCE, PLAIN, RUNTIME, SILENCE,
};
use crate::{
    error::{AppError, ErrorCode, Result},
    listing::millis,
    model::{Question, Space},
};
use parking_lot::Mutex;
use quick_xml::{events::Event, Reader};
use reqwest::{
    header::{
        HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION,
    },
    header::{RANGE, WWW_AUTHENTICATE},
    Body, Client, Method, Response, StatusCode,
};
use std::{
    fmt::Write,
    io::Read,
    pin::Pin,
    sync::{atomic::Ordering, Arc},
    task::{Context, Poll},
};
use tokio::sync::mpsc;

const LISTED: &str = "<resourcetype/><getcontentlength/><getlastmodified/>";
const MEASURED: &str = "<quota-available-bytes/><quota-used-bytes/>";
/// 폴더 하나의 목록이 이보다 크면 잘못된 대답으로 본다
const LONGEST: usize = 256 << 20;

/// 비밀번호를 보내는 법
enum Key {
    Open,
    Basic(HeaderValue),
    Digest(Box<Digest>),
}

struct Dav {
    client: Client,
    /// `https://서버:번호`
    root: String,
    login: Login,
    key: Mutex<Key>,
    names: Names,
    /// 고친 때를 적어 두라고 할 수 있는 서버(Nextcloud, ownCloud)
    keeps_time: bool,
}

/// 서버가 적어 준 것 하나
#[derive(Debug, Default, Clone, PartialEq)]
struct Told {
    href: String,
    is_dir: bool,
    size: u64,
    modified: i64,
    available: Option<u64>,
    used: Option<u64>,
}

/// 여러 파일에 대한 대답(207)을 읽는다. 이름 앞에 붙는 말(`D:`)은 서버마다 다르다.
fn read_answers(xml: &[u8]) -> Result<Vec<Told>> {
    let odd = || AppError::unsupported("서버가 보낸 폴더 목록을 읽지 못했습니다");
    let xml = String::from_utf8_lossy(xml);
    let mut reader = Reader::from_str(&xml);
    let mut told = Vec::new();
    let (mut now, mut some) = (Told::default(), Told::default());
    let (mut text, mut is_good, mut is_dav) = (String::new(), true, false);
    loop {
        match reader.read_event().map_err(|_| odd())? {
            Event::Start(tag) => {
                text.clear();
                match tag.local_name().as_ref() {
                    "multistatus" => is_dav = true,
                    "response" => now = Told::default(),
                    "propstat" => (some, is_good) = (Told::default(), true),
                    "collection" => some.is_dir = true,
                    _ => {}
                }
            }
            Event::Empty(tag) => match tag.local_name().as_ref() {
                "multistatus" => is_dav = true,
                "collection" => some.is_dir = true,
                _ => {}
            },
            Event::Text(part) => text.push_str(&part),
            Event::CData(part) => text.push_str(&part),
            Event::GeneralRef(part) => match (part.resolve_char_ref(), &*part) {
                (Ok(Some(letter)), _) => text.push(letter),
                (_, "amp") => text.push('&'),
                (_, "lt") => text.push('<'),
                (_, "gt") => text.push('>'),
                (_, "quot") => text.push('"'),
                (_, "apos") => text.push('\''),
                _ => return Err(odd()),
            },
            Event::End(tag) => {
                let said = text.trim();
                match tag.local_name().as_ref() {
                    "href" if now.href.is_empty() => now.href = said.to_string(),
                    "status" => is_good = said.split(' ').nth(1).is_none_or(|code| code.starts_with('2')),
                    "getcontentlength" => some.size = said.parse().unwrap_or(0),
                    "getlastmodified" => some.modified = httpdate::parse_http_date(said).map_or(0, |at| millis(Ok(at))),
                    "quota-available-bytes" => some.available = said.parse().ok(),
                    "quota-used-bytes" => some.used = said.parse().ok(),
                    "propstat" if is_good => now = Told { href: std::mem::take(&mut now.href), ..some.clone() },
                    "response" if !now.href.is_empty() => told.push(std::mem::take(&mut now)),
                    _ => {}
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if is_dav {
        Ok(told)
    } else {
        Err(odd())
    }
}

fn decode(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = (*first == b'%').then(|| tail.get(..2)).flatten().and_then(|hex| std::str::from_utf8(hex).ok());
        let code = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    bytes
}

fn encode(path: &[u8]) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            out.push(char::from(*byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `https://서버/가/나` → `/가/나`
fn path_of(href: &str) -> &str {
    let path = match href.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("/", |at| &rest[at..]),
        None => href,
    };
    path.split(['?', '#']).next().unwrap_or(path)
}

/// 주소에서 `서버:번호`
fn host_of(url: &str) -> Option<&str> {
    url.split_once("://").and_then(|(_, rest)| rest.split(['/', '?']).next())
}

fn from_http(error: reqwest::Error) -> AppError {
    // 바깥 말에는 주소가 통째로 들어 있어서, 가장 안쪽 까닭을 쓴다.
    let mut inner: &dyn std::error::Error = &error;
    while let Some(next) = inner.source() {
        inner = next;
    }
    lost(inner.to_string())
}

/// 바라던 대답이 아닐 때의 까닭
fn refused(status: StatusCode) -> AppError {
    let code = match status.as_u16() {
        401 => return needs_login(),
        404 | 410 => return missing(),
        412 => return already(),
        403 => ErrorCode::AccessDenied,
        409 => ErrorCode::NotFound,
        423 => ErrorCode::InUse,
        413 | 507 => ErrorCode::DiskFull,
        405 | 415 | 501 => ErrorCode::Unsupported,
        502..=504 => ErrorCode::Disconnected,
        _ => ErrorCode::Other,
    };
    AppError::new(code, format!("서버가 하지 못했다고 합니다: {status}"))
}

/// 보낼 내용. 읽는 스레드가 조금씩 넘겨준다.
struct Parcel {
    parts: mpsc::Receiver<std::io::Result<Vec<u8>>>,
    left: u64,
}

impl http_body::Body for Parcel {
    type Data = bytes::Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context,
    ) -> Poll<Option<std::io::Result<http_body::Frame<bytes::Bytes>>>> {
        self.parts.poll_recv(context).map(|part| {
            part.map(|part| {
                part.map(|part| {
                    self.left = self.left.saturating_sub(part.len() as u64);
                    http_body::Frame::data(part.into())
                })
            })
        })
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(self.left)
    }
}

pub fn join(spot: &Spot, login: &Login, trust: Option<&str>, talk: &dyn Talk) -> Result<Joined> {
    let mut trust = trust.map(str::to_string);
    let mut spot = spot.clone();
    let mut moves = 0;
    loop {
        let (config, doubt) = tls::config(trust.as_deref())?;
        let client = Client::builder()
            .tls_backend_preconfigured(config)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(PATIENCE)
            .tcp_nodelay(true)
            .user_agent("WebDAV-client")
            .build()
            .map_err(from_http)?;
        let dav = Dav {
            client,
            root: spot.root(),
            login: login.clone(),
            key: Mutex::new(Key::Open),
            names: Names::default(),
            keeps_time: spot.path.contains("/remote.php/"),
        };
        dav.names.is_modern.store(true, Ordering::Relaxed);
        let asked = dav.ask_first(&spot.path, trust.as_deref(), talk);
        match asked {
            Err(error) => trust = Some(doubt.settle(trust.as_deref(), talk, error)?),
            Ok(First::Moved(to)) => {
                // 암호화한 주소로 보내거나 끝에 `/`를 붙이라는 서버가 많다. 다른 서버로는 따라가지 않는다.
                let next = Spot::read(&to).filter(|next| next.host == spot.host && next.scheme != Scheme::Http);
                let Some(next) = next.filter(|_| moves < 5) else {
                    return Err(AppError::unsupported(format!("서버가 다른 주소로 옮겼다고 합니다: {to}")));
                };
                moves += 1;
                spot = Spot { path: dav.names.read(&decode(&next.path)), ..next };
            }
            Ok(First::Plain) => trust = Some(PLAIN.to_string()),
            Ok(First::Entered) => {
                let (scheme, home) = (spot.scheme, spot.path);
                return Ok(Joined { server: Arc::new(dav), trust, scheme, home });
            }
        }
    }
}

/// 처음 물어본 결과
enum First {
    Entered,
    Moved(String),
    /// 암호화하지 않아도 된다고 했다. 처음부터 다시 한다
    Plain,
}

impl Dav {
    /// 폴더가 보이는지 묻고, 로그인하라고 하면 로그인한다.
    fn ask_first(&self, path: &str, trust: Option<&str>, talk: &dyn Talk) -> Result<First> {
        let url = self.url(path, true);
        let ask = |key: Option<HeaderValue>| {
            let (body, mut headers) = question(LISTED, "0");
            headers.extend(key.map(|key| (AUTHORIZATION, key)));
            let asked = self.client.request(propfind(), &url).headers(headers).body(body).send();
            RUNTIME.block_on(patiently(async { asked.await.map_err(from_http) }, SILENCE, &|| talk.cancelled()))
        };
        let mut answer = ask(None)?;
        if answer.status() == StatusCode::UNAUTHORIZED {
            if self.login.guest || self.login.user.is_empty() {
                return Err(needs_login());
            }
            let key = self.key_for(answer.headers())?;
            // 다이제스트는 비밀번호를 보내지 않지만, 주고받는 파일은 똑같이 남이 볼 수 있다.
            if self.root.starts_with("http://") && trust != Some(PLAIN) {
                talk.ask(Question::Plain { can_encrypt: false })?;
                return Ok(First::Plain);
            }
            *self.key.lock() = key;
            answer = ask(self.sign("PROPFIND", &url))?;
            if answer.status() == StatusCode::UNAUTHORIZED {
                return Err(wrong_password());
            }
        }
        let status = answer.status();
        if status.is_redirection() {
            let to = answer.headers().get(LOCATION).and_then(|to| to.to_str().ok()).unwrap_or_default();
            return Ok(First::Moved(if to.starts_with('/') { format!("{}{to}", self.root) } else { to.to_string() }));
        }
        match status {
            StatusCode::MULTI_STATUS => read_answers(&self.whole(answer)?).map(|_| First::Entered),
            StatusCode::NOT_FOUND => Err(AppError::new(ErrorCode::NotFound, "이 주소에는 폴더가 없습니다")),
            StatusCode::FORBIDDEN => Err(refused(status)),
            _ if status.is_server_error() && status != StatusCode::NOT_IMPLEMENTED => Err(refused(status)),
            _ => Err(AppError::unsupported("이 주소는 폴더를 보여 주지 않습니다. WebDAV 주소인지 확인해 주세요")),
        }
    }

    /// 서버가 받는다는 방법 가운데 비밀번호가 드러나지 않는 것부터 쓴다.
    fn key_for(&self, headers: &HeaderMap) -> Result<Key> {
        let offers: Vec<_> =
            headers.get_all(WWW_AUTHENTICATE).iter().map(|offer| String::from_utf8_lossy(offer.as_bytes())).collect();
        let offers: Vec<_> = offers.iter().map(|offer| offer.as_ref()).collect();
        let password = self.login.password.as_ref().map_or("", |password| password.reveal());
        if let Some(digest) = Digest::read(&offers, &self.login.user, password) {
            return Ok(Key::Digest(Box::new(digest)));
        }
        if offers.iter().any(|offer| offer.to_ascii_lowercase().contains("basic")) {
            let mut value =
                HeaderValue::try_from(format!("Basic {}", base64(&format!("{}:{password}", self.login.user))))
                    .map_err(|_| wrong_password())?;
            value.set_sensitive(true);
            return Ok(Key::Basic(value));
        }
        Err(AppError::new(ErrorCode::LoginRefused, "이 앱이 모르는 방법으로 로그인하는 서버입니다"))
    }

    fn sign(&self, method: &str, url: &str) -> Option<HeaderValue> {
        match &mut *self.key.lock() {
            Key::Open => None,
            Key::Basic(value) => Some(value.clone()),
            Key::Digest(digest) => {
                let mut value = HeaderValue::from_bytes(digest.sign(method, path_of(url)).as_bytes()).ok()?;
                value.set_sensitive(true);
                Some(value)
            }
        }
    }

    fn url(&self, path: &str, is_dir: bool) -> String {
        let path = encode(&self.names.write(path));
        let end = if is_dir && !path.ends_with('/') { "/" } else { "" };
        format!("{}{path}{end}", self.root)
    }

    /// 물어보고 대답의 머리까지 받는다. 번호표(nonce)가 오래되었으면 새로 받아 한 번 더 한다.
    fn send(
        &self,
        method: &str,
        url: &str,
        headers: HeaderMap,
        body: &str,
        quit: &dyn Fn() -> bool,
    ) -> Result<Response> {
        let mut url = url.to_string();
        let mut tries = 0;
        loop {
            let mut headers = headers.clone();
            headers.extend(self.sign(method, &url).map(|key| (AUTHORIZATION, key)));
            let kind = Method::from_bytes(method.as_bytes()).map_err(|_| AppError::other("모르는 명령입니다"))?;
            let asked = self.client.request(kind, &url).headers(headers).body(body.to_string()).send();
            // 큰 폴더를 통째로 복사하거나 지우는 데는 오래 걸리기도 한다.
            let limit = if matches!(method, "COPY" | "MOVE" | "DELETE") { SILENCE * 20 } else { SILENCE };
            let answer = RUNTIME.block_on(patiently(async { asked.await.map_err(from_http) }, limit, quit))?;
            tries += 1;
            if answer.status() == StatusCode::UNAUTHORIZED && tries < 3 && self.renew(answer.headers()) {
                continue;
            }
            if answer.status().is_redirection() && tries < 3 {
                let to = answer.headers().get(LOCATION).and_then(|to| to.to_str().ok()).unwrap_or_default();
                let next = if to.starts_with('/') { format!("{}{to}", self.root) } else { to.to_string() };
                // 비밀번호를 함께 보내므로 다른 서버로는 따라가지 않는다.
                if next != url && next.starts_with(&self.root) && host_of(&next) == host_of(&self.root) {
                    url = next;
                    continue;
                }
            }
            return Ok(answer);
        }
    }

    /// 다이제스트의 번호표를 새로 받는다. 비밀번호가 틀린 것이면 `false`
    fn renew(&self, headers: &HeaderMap) -> bool {
        let offers: Vec<_> =
            headers.get_all(WWW_AUTHENTICATE).iter().map(|offer| String::from_utf8_lossy(offer.as_bytes())).collect();
        let offers: Vec<_> = offers.iter().map(|offer| offer.as_ref()).collect();
        match &mut *self.key.lock() {
            Key::Digest(digest) => digest.renew(&offers),
            _ => false,
        }
    }

    /// 됐다는 대답만 받는다.
    fn must(&self, method: &str, url: &str, headers: HeaderMap) -> Result<()> {
        let answer = self.send(method, url, headers, "", &|| false)?;
        match answer.status() {
            // 207은 폴더 안의 어느 하나를 하지 못했다는 말이다.
            StatusCode::MULTI_STATUS => Err(refused(StatusCode::FORBIDDEN)),
            status if status.is_success() => Ok(()),
            status => Err(refused(status)),
        }
    }

    fn part(&self, answer: &mut Response) -> Result<Option<bytes::Bytes>> {
        RUNTIME.block_on(async {
            let part = tokio::time::timeout(SILENCE, answer.chunk()).await;
            part.unwrap_or_else(|_| Ok(None)).map_err(from_http)
        })
    }

    fn whole(&self, mut answer: Response) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        while let Some(part) = self.part(&mut answer)? {
            all.extend_from_slice(&part);
            if all.len() > LONGEST {
                return Err(AppError::unsupported("서버가 보낸 폴더 목록이 너무 깁니다"));
            }
        }
        Ok(all)
    }

    fn told(
        &self,
        path: &str,
        is_dir: bool,
        props: &str,
        depth: &'static str,
        quit: &dyn Fn() -> bool,
    ) -> Result<Vec<Told>> {
        let (body, headers) = question(props, depth);
        let answer = self.send("PROPFIND", &self.url(path, is_dir), headers, &body, quit)?;
        if answer.status() != StatusCode::MULTI_STATUS {
            return Err(refused(answer.status()));
        }
        read_answers(&self.whole(answer)?)
    }

    /// `to`에 다른 것이 있으면 하지 않는다.
    fn relocate(&self, method: &str, from: &str, to: &str, is_dir: bool) -> Result<()> {
        let to = HeaderValue::try_from(self.url(to, is_dir)).map_err(|_| AppError::other("옮길 수 없는 이름입니다"))?;
        let headers = [("destination", to), ("overwrite", HeaderValue::from_static("F"))];
        let headers = headers.map(|(name, value)| (HeaderName::from_static(name), value));
        self.must(method, &self.url(from, is_dir), headers.into_iter().collect())
    }
}

fn propfind() -> Method {
    Method::from_bytes(b"PROPFIND").expect("올바른 이름이다")
}

fn question(props: &str, depth: &'static str) -> (String, HeaderMap) {
    let body =
        format!(r#"<?xml version="1.0" encoding="utf-8"?><propfind xmlns="DAV:"><prop>{props}</prop></propfind>"#);
    let kind = HeaderValue::from_static("application/xml; charset=utf-8");
    let headers = [(CONTENT_TYPE, kind), (HeaderName::from_static("depth"), HeaderValue::from_static(depth))];
    (body, headers.into_iter().collect())
}

fn base64(text: &str) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in text.as_bytes().chunks(3) {
        let bits = three.iter().fold(0u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for index in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * index)) as usize & 63];
            out.push(if index <= three.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

impl Server for Dav {
    fn list(&self, dir: &str, quit: &dyn Fn() -> bool) -> Result<Vec<Item>> {
        let own = decode(path_of(&self.url(dir, true)));
        let mut items = Vec::new();
        for told in self.told(dir, true, LISTED, "1", quit)? {
            let place = decode(path_of(&told.href));
            let place = place.strip_suffix(b"/").unwrap_or(&place);
            // 물어본 폴더 자신도 함께 적어 준다.
            if place == own.strip_suffix(b"/").unwrap_or(&own) {
                continue;
            }
            let name = self.names.read(place.rsplit(|byte| *byte == b'/').next().unwrap_or(place));
            if !name.is_empty() {
                items.push(item(name, &told));
            }
        }
        Ok(items)
    }

    fn stat(&self, path: &str) -> Result<Item> {
        let name = split(path).1;
        self.told(path, name.is_empty(), LISTED, "0", &|| false)?
            .first()
            .map(|told| item(name.to_string(), told))
            .ok_or_else(missing)
    }

    fn read(&self, path: &str, from: u64, sink: Sink) -> Result<()> {
        let mut headers = HeaderMap::new();
        if from > 0 {
            headers.extend(HeaderValue::try_from(format!("bytes={from}-")).ok().map(|value| (RANGE, value)));
        }
        let mut answer = self.send("GET", &self.url(path, false), headers, "", &|| false)?;
        // 이어받지 못하는 서버는 처음부터 다시 보낸다. 이미 받은 만큼은 버린다.
        let mut skip = match answer.status() {
            StatusCode::PARTIAL_CONTENT => {
                let range = answer.headers().get(CONTENT_RANGE).and_then(|range| range.to_str().ok());
                let start =
                    range.and_then(|range| range.strip_prefix("bytes ")?.split('-').next()?.parse::<u64>().ok());
                match start.unwrap_or(from) {
                    start if start <= from => from - start,
                    _ => return Err(AppError::unsupported("서버가 다른 곳부터 보냈습니다")),
                }
            }
            StatusCode::RANGE_NOT_SATISFIABLE if from > 0 => return Ok(()),
            status if status.is_success() => from,
            status => return Err(refused(status)),
        };
        while let Some(part) = self.part(&mut answer)? {
            let cut = skip.min(part.len() as u64);
            skip -= cut;
            if cut < part.len() as u64 {
                sink(&part[cut as usize..])?;
            }
        }
        Ok(())
    }

    fn write(&self, path: &str, from: u64, size: u64, source: &mut (dyn Read + Send)) -> Result<()> {
        if from > 0 {
            return Err(AppError::unsupported("이어서 올릴 수 없는 서버입니다"));
        }
        // 보내기 시작한 뒤에 번호표가 오래되었다고 하면 처음부터 다시 보내야 한다.
        if matches!(&*self.key.lock(), Key::Digest(_)) {
            let _ = self.told(split(path).0, true, LISTED, "0", &|| false);
        }
        let url = self.url(path, false);
        let (parts, taken) = mpsc::channel(4);
        let mut headers = HeaderMap::from_iter([(CONTENT_LENGTH, HeaderValue::from(size))]);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
        headers.extend(self.sign("PUT", &url).map(|key| (AUTHORIZATION, key)));
        let body = Body::wrap(Parcel { parts: taken, left: size });
        let sending = RUNTIME.spawn(self.client.put(&url).headers(headers).body(body).send());
        let mut left = size;
        while left > 0 {
            let mut block = vec![0; BLOCK.min(usize::try_from(left).unwrap_or(BLOCK))];
            let part = match source.read(&mut block) {
                // 그사이 파일이 짧아졌다. 여기서 끊어야 서버가 반쪽짜리를 받아들이지 않는다.
                Ok(0) => Err(AppError::new(ErrorCode::Changed, "올리는 동안 파일이 바뀌었습니다")),
                Ok(read) => {
                    block.truncate(read);
                    left -= read as u64;
                    Ok(block)
                }
                Err(error) => Err(AppError::from(error)),
            };
            let (part, failed) = match part {
                Ok(part) => (Ok(part), None),
                Err(error) => (Err(std::io::Error::other("그만둡니다")), Some(error)),
            };
            let sent = RUNTIME.block_on(async { tokio::time::timeout(SILENCE, parts.send(part)).await });
            if let Some(error) = failed {
                let _ = RUNTIME.block_on(sending);
                return Err(error);
            }
            match sent {
                Ok(Ok(())) => {}
                // 다 받기 전에 대답부터 한 것이다. 까닭은 대답에 있다.
                Ok(Err(_)) => break,
                Err(_) => {
                    sending.abort();
                    return Err(lost("서버가 답하지 않습니다"));
                }
            }
        }
        drop(parts);
        let answer = RUNTIME.block_on(async { tokio::time::timeout(SILENCE * 4, sending).await });
        let answer = answer.map_err(|_| lost("서버가 답하지 않습니다"))?.map_err(|_| lost("올리다가 멈췄습니다"))?;
        let status = answer.map_err(from_http)?.status();
        if status.is_success() && left == 0 {
            Ok(())
        } else {
            Err(refused(status))
        }
    }

    /// 이어 적는 법이 정해져 있지 않다.
    fn resume_from(&self, _size: u64) -> u64 {
        0
    }

    fn make_dir(&self, path: &str) -> Result<()> {
        self.must("MKCOL", &self.url(path, true), HeaderMap::new()).map_err(|error| match error.code {
            ErrorCode::Unsupported if self.stat(path).is_ok() => already(),
            _ => error,
        })
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let is_dir = self.stat(from)?.is_dir;
        self.relocate("MOVE", from, to, is_dir)
    }

    fn copy(&self, from: &str, to: &str) -> Option<Result<()>> {
        Some(self.relocate("COPY", from, to, false))
    }

    fn remove_file(&self, path: &str) -> Result<()> {
        self.must("DELETE", &self.url(path, false), HeaderMap::new())
    }

    fn remove_dir(&self, path: &str) -> Result<()> {
        // 안에 든 것까지 지우는 명령이라 비었는지 먼저 본다.
        if !self.list(path, &|| false)?.is_empty() {
            return Err(not_empty());
        }
        self.must("DELETE", &self.url(path, true), HeaderMap::new())
    }

    fn set_modified(&self, path: &str, modified: i64) {
        if self.keeps_time && modified > 0 {
            let at = modified / 1000;
            let body = format!(
                r#"<?xml version="1.0"?><propertyupdate xmlns="DAV:"><set><prop><lastmodified>{at}</lastmodified></prop></set></propertyupdate>"#
            );
            let kind = HeaderValue::from_static("application/xml; charset=utf-8");
            let headers = HeaderMap::from_iter([(CONTENT_TYPE, kind)]);
            let _ = self.send("PROPPATCH", &self.url(path, false), headers, &body, &|| false);
        }
    }

    fn space(&self, path: &str) -> Option<Space> {
        let told = self.told(path, true, MEASURED, "0", &|| false).ok()?;
        let told = told.first()?;
        let free = told.available?;
        Some(Space { total: free.checked_add(told.used?)?, free }).filter(|space| space.total > 0)
    }
}

fn item(name: String, told: &Told) -> Item {
    let size = if told.is_dir { 0 } else { told.size };
    Item { name, is_dir: told.is_dir, is_link: false, size, modified: told.modified, read_only: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read() {
        let xml = br#"<?xml version="1.0"?>
<D:multistatus xmlns:D="DAV:"><D:response><D:href>/dav/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype>
<D:getcontentlength>12</D:getcontentlength></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>
<D:response xmlns:lp1="DAV:"><D:href>/dav/a%20&amp;%20b.txt</D:href><D:propstat><D:prop><lp1:resourcetype/><lp1:getcontentlength>34</lp1:getcontentlength>
<lp1:getlastmodified>Thu, 29 Feb 2024 23:59:59 GMT</lp1:getlastmodified></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat>
<D:propstat><D:prop><D:quota-used-bytes/></D:prop><D:status>HTTP/1.1 404 Not Found</D:status></D:propstat></D:response></D:multistatus>"#;
        let told = read_answers(xml).unwrap();
        assert_eq!(told[0], Told { href: "/dav/".into(), is_dir: true, size: 12, ..Told::default() });
        let href = "/dav/a%20&%20b.txt".to_string();
        assert_eq!(told[1], Told { href, size: 34, modified: 1_709_251_199_000, ..Told::default() });
        assert_eq!(told.len(), 2);
        assert_eq!(read_answers(b"<html><body>hello</body></html>").unwrap_err().code, ErrorCode::Unsupported);
        assert_eq!(read_answers(b"<p>1 < 2").unwrap_err().code, ErrorCode::Unsupported);
    }

    #[test]
    fn addresses_are_written_and_read() {
        assert_eq!(encode("/a b/가#%?.txt".as_bytes()), "/a%20b/%EA%B0%80%23%25%3F.txt");
        assert_eq!(decode("/a%20b/%EA%B0%80%zz+"), "/a b/가%zz+".as_bytes());
        assert_eq!(path_of("https://nas.example:5006/dav/a?x=1"), "/dav/a");
        assert_eq!(path_of("/dav/a"), "/dav/a");
        assert_eq!(host_of("https://nas.example:5006/dav"), Some("nas.example:5006"));
        for (text, code) in [("a:b", "YTpi"), ("ab:c", "YWI6Yw=="), ("아이디:x", "7JWE7J2065SUOng=")] {
            assert_eq!(base64(text), code);
        }
    }
}
