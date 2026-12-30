use super::{certified, seconds, serve, Ways, PASSWORD, USER};
use md5::{Digest, Md5};
use rustls::{ServerConnection, StreamOwned};
use std::{
    collections::HashMap,
    fmt::Write as _,
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::Shutdown,
    path::Path,
    sync::{atomic::Ordering, Arc},
    time::{Duration, UNIX_EPOCH},
};

const NONCE: &str = "abc";

struct Asked {
    method: String,
    /// 받은 그대로의 경로
    url: String,
    headers: HashMap<String, String>,
}

pub fn start(ways: Arc<Ways>, is_safe: bool, is_digest: bool) -> u16 {
    let tls = is_safe.then(certified);
    serve(ways, move |stream, ways| {
        let raw = stream.try_clone().unwrap();
        match &tls {
            None => {
                talk(&mut BufReader::new(stream), &ways, is_digest);
            }
            Some(config) => {
                let mut stream = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), stream);
                if talk(&mut BufReader::new(&mut stream), &ways, is_digest).is_some() {
                    stream.conn.send_close_notify();
                    let _ = stream.flush();
                }
            }
        }
        // 보낸 것을 읽지 않고 닫으면 대답까지 버려진다. 진짜 서버처럼 잠깐 더 받아 준다.
        let _ = raw.shutdown(Shutdown::Write);
        let _ = raw.set_read_timeout(Some(Duration::from_millis(300)));
        while (&raw).read(&mut [0; 16 << 10]).is_ok_and(|size| size > 0) {}
    })
}

fn decode(text: &str) -> String {
    crate::connections::percent_decode(text)
}

fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        match byte {
            b'/' | b'.' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => out.push(char::from(byte)),
            _ => write!(out, "%{byte:02x}").unwrap(),
        }
        out
    })
}

fn talk<T: Read + Write>(wire: &mut BufReader<T>, ways: &Ways, is_digest: bool) -> Option<()> {
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        if wire.read_line(&mut line).ok()? == 0 {
            return None;
        }
        match line.trim_end() {
            "" => break,
            line => lines.push(line.to_string()),
        }
    }
    let mut first = lines.first()?.split(' ');
    let (method, url) = (first.next()?.to_string(), first.next()?.to_string());
    let headers = lines[1..].iter().filter_map(|line| line.split_once(": "));
    let headers = headers.map(|(name, value)| (name.to_ascii_lowercase(), value.to_string())).collect();
    let asked = Asked { method, url, headers };
    let away = ways.sends_to.lock().clone().map(|to| format!("Location: {to}{}\r\n", asked.url));
    let (code, extra, body) = match away {
        Some(to) => ("301 Moved Permanently", to, Vec::new()),
        None => answer(wire, ways, is_digest, &asked)?,
    };
    let head = format!("HTTP/1.1 {code}\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n", body.len());
    let wire = wire.get_mut();
    wire.write_all(head.as_bytes()).ok()?;
    if ways.stalls_midway.load(Ordering::Relaxed) {
        wire.write_all(&body[..body.len() / 2]).and_then(|()| wire.flush()).ok()?;
        std::thread::sleep(Duration::from_secs(3));
        return None;
    }
    for part in body.chunks(16 << 10) {
        if asked.method == "GET" && !ways.spend(part.len()) {
            return None;
        }
        wire.write_all(part).ok()?;
    }
    wire.flush().ok()
}

fn is_known(ways: &Ways, is_digest: bool, asked: &Asked) -> bool {
    let only_looks = matches!(asked.method.as_str(), "PROPFIND" | "GET");
    if ways.takes_guests.load(Ordering::Relaxed) || only_looks && ways.shows_all.load(Ordering::Relaxed) {
        return true;
    }
    let Some(said) = asked.headers.get("authorization") else { return false };
    if !is_digest {
        return said == "Basic bWluamk667mE67CAIOuyiO2YuDox";
    }
    let get = |name: &str| {
        let rest = &said[said.find(&format!("{name}="))? + name.len() + 1..];
        Some(rest.split(',').next()?.trim_matches('"').to_string())
    };
    let hash = |text: String| Md5::digest(text).iter().fold(String::new(), |out, byte| format!("{out}{byte:02x}"));
    let (count, own) = (get(" nc").unwrap_or_default(), get("cnonce").unwrap_or_default());
    let secret = hash(format!("{USER}:시험:{PASSWORD}"));
    let what = hash(format!("{}:{}", asked.method, asked.url));
    let right = Some(hash(format!("{secret}:{NONCE}:{count}:{own}:auth:{what}")));
    get("response") == right
}

type Answer = (&'static str, String, Vec<u8>);

fn said(done: std::io::Result<()>, good: &'static str) -> Answer {
    let code = match done {
        Ok(()) => good,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => "404 Not Found",
        Err(_) => "409 Conflict",
    };
    (code, String::new(), Vec::new())
}

fn answer(wire: &mut impl Read, ways: &Ways, is_digest: bool, asked: &Asked) -> Option<Answer> {
    let size: u64 = asked.headers.get("content-length").and_then(|size| size.parse().ok()).unwrap_or(0);
    let real = ways.real(&decode(&asked.url));
    if !is_known(ways, is_digest, asked) {
        std::io::copy(&mut wire.take(size), &mut std::io::sink()).ok()?;
        let offer = if is_digest {
            format!("Digest realm=\"시험\", nonce=\"{NONCE}\", qop=\"auth\"")
        } else {
            "Basic realm=\"시험\"".to_string()
        };
        return Some(("401 Unauthorized", format!("WWW-Authenticate: {offer}\r\n"), Vec::new()));
    }
    // Nextcloud는 자기가 쓰는 이름이라며 받지 않는다.
    if asked.method == "PUT" && asked.url.ends_with(".part") {
        std::io::copy(&mut wire.take(size), &mut std::io::sink()).ok()?;
        return Some(("400 Bad Request", String::new(), Vec::new()));
    }
    if asked.method == "PUT" {
        let mut file = match fs::File::create(&real) {
            Ok(file) => file,
            Err(error) => return Some(said(Err(error), "")),
        };
        if ways.is_full.load(Ordering::Relaxed) {
            return Some(("507 Insufficient Storage", String::new(), Vec::new()));
        }
        let mut left = size;
        let mut block = [0; 16 << 10];
        while left > 0 {
            let read = wire.read(&mut block[..left.min(16 << 10) as usize]).ok()?;
            if read == 0 || !ways.spend(read) {
                return None;
            }
            file.write_all(&block[..read]).ok()?;
            left -= read as u64;
        }
        return Some(said(Ok(()), "201 Created"));
    }
    if !ways.spend(0) {
        return None;
    }
    std::io::copy(&mut wire.take(size), &mut std::io::sink()).ok()?;
    let there = asked.headers.get("destination").map(|url| {
        let rest = url.split_once("://").map_or("", |(_, rest)| rest);
        ways.real(&decode(&rest[rest.find('/').unwrap_or(0)..]))
    });
    if let Some(there) = there.as_ref().filter(|there| there.exists()) {
        assert_eq!(asked.headers.get("overwrite").map(String::as_str), Some("F"), "{there:?}");
        return Some(("412 Precondition Failed", String::new(), Vec::new()));
    }
    Some(match asked.method.as_str() {
        "PROPFIND" => {
            ways.joined.fetch_add(usize::from(asked.url == "/"), Ordering::Relaxed);
            if !real.exists() {
                return Some(("404 Not Found", String::new(), Vec::new()));
            }
            let mut xml = "<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\">".to_string();
            tell(&mut xml, &decode(&asked.url), &real);
            if asked.headers.get("depth").map(String::as_str) == Some("1") {
                for entry in fs::read_dir(&real).ok()?.flatten() {
                    let base = decode(&asked.url);
                    let name = entry.file_name().to_string_lossy().into_owned();
                    tell(&mut xml, &format!("{}/{name}", base.trim_end_matches('/')), &entry.path());
                }
                for name in ways.odd_names(&asked.url) {
                    tell(&mut xml, &format!("/{name}"), &real.join("a.txt"));
                }
            }
            xml.push_str("</D:multistatus>");
            ("207 Multi-Status", "Content-Type: application/xml\r\n".into(), xml.into_bytes())
        }
        "GET" => match fs::File::open(&real) {
            Err(error) => said(Err(error), ""),
            Ok(mut file) => {
                let range =
                    asked.headers.get("range").and_then(|range| range.strip_prefix("bytes=")?.strip_suffix('-'));
                let from: Option<u64> = range.and_then(|from| from.parse().ok());
                let mut body = Vec::new();
                file.seek(SeekFrom::Start(from.unwrap_or(0))).ok()?;
                file.read_to_end(&mut body).ok()?;
                match from {
                    Some(from) => {
                        let all = from + body.len() as u64;
                        let extra = format!("Content-Range: bytes {from}-{}/{all}\r\n", all - 1);
                        ("206 Partial Content", extra, body)
                    }
                    None => ("200 OK", String::new(), body),
                }
            }
        },
        "MKCOL" if real.exists() => ("405 Method Not Allowed", String::new(), Vec::new()),
        "MKCOL" => said(fs::create_dir(&real), "201 Created"),
        "MOVE" => said(fs::rename(&real, there?), "201 Created"),
        "COPY" => said(fs::copy(&real, there?).map(drop), "201 Created"),
        "DELETE" if real.is_dir() => said(fs::remove_dir_all(&real), "204 No Content"),
        "DELETE" => said(fs::remove_file(&real), "204 No Content"),
        _ => ("501 Not Implemented", String::new(), Vec::new()),
    })
}

fn tell(xml: &mut String, path: &str, real: &Path) {
    let about = fs::metadata(real).unwrap();
    let at = httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(seconds(real) as u64));
    let kind = if about.is_dir() { "<D:collection/>" } else { "" };
    let end = if about.is_dir() && !path.ends_with('/') { "/" } else { "" };
    let _ = write!(
        xml,
        "<D:response><D:href>{}{end}</D:href><D:propstat><D:prop><D:resourcetype>{kind}</D:resourcetype>\
         <D:getcontentlength>{}</D:getcontentlength><D:getlastmodified>{at}</D:getlastmodified>\
         <D:quota-available-bytes>1000</D:quota-available-bytes><D:quota-used-bytes>24</D:quota-used-bytes></D:prop>\
         <D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>",
        encode(path),
        about.len()
    );
}
