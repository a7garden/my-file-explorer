//! 서버 안의 자리를 적는 법. `sftp://192.168.0.20:2222/home/사진`
//!
//! 이름은 읽는 그대로 적는다(`%20`이 아니라 빈칸). Windows는 경로를 `\`로 이어 붙이므로 `sftp:\서버\폴더`도 같은 자리로 읽는다.
//! 이름에 정말로 `\`가 들어 있으면 리눅스용 Windows 하위 시스템처럼 U+F05C로 바꿔 적는다.

use std::path::Path;

/// 이름에 든 `\` 대신 적는 글자
pub const BACKSLASH: char = '\u{f05c}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Sftp,
    Ftp,
    Ftps,
    Http,
    Https,
}

impl Scheme {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Ftp => "ftp",
            Self::Ftps => "ftps",
            Self::Http => "http",
            Self::Https => "https",
        }
    }

    pub fn port(self) -> u16 {
        match self {
            Self::Sftp => 22,
            Self::Ftp | Self::Ftps => 21,
            Self::Http => 80,
            Self::Https => 443,
        }
    }

    fn read(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "sftp" => Self::Sftp,
            "ftp" => Self::Ftp,
            "ftps" => Self::Ftps,
            "http" => Self::Http,
            "https" => Self::Https,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub scheme: Scheme,
    /// 소문자로 적은 서버의 이름. IPv6 주소는 `[::1]`처럼 묶어 적는다
    pub host: String,
    /// 늘 쓰는 번호면 비어 있다
    pub port: Option<u16>,
    /// 늘 `/`로 시작하고, 맨 위가 아니면 `/`로 끝나지 않는다
    pub path: String,
}

impl Spot {
    pub fn of(path: &Path) -> Option<Self> {
        Self::read(path.to_str()?)
    }

    /// `path`가 이런 주소가 아니면 `None`. 대부분은 디스크의 경로여서 앞의 몇 글자만 보고 끝난다.
    pub fn read(text: &str) -> Option<Self> {
        if !text.starts_with(['s', 'f', 'h', 'S', 'F', 'H']) {
            return None;
        }
        let (scheme, rest) = text.split_once(':')?;
        let scheme = Scheme::read(scheme)?;
        if !rest.starts_with(['/', '\\']) {
            return None;
        }
        let mut parts = rest.split(['/', '\\']).filter(|part| !part.is_empty());
        let (host, port) = split_port(parts.next()?)?;
        let mut path = String::new();
        for part in parts {
            match part {
                "." => {}
                ".." => path.truncate(path.rfind('/').unwrap_or(0)),
                name => {
                    path.push('/');
                    path.push_str(name);
                }
            }
        }
        if path.is_empty() {
            path.push('/');
        }
        Some(Self { scheme, host: host.to_lowercase(), port: port.filter(|port| *port != scheme.port()), path })
    }

    /// `sftp://서버:번호`까지
    pub fn root(&self) -> String {
        let port = self.port.map_or(String::new(), |port| format!(":{port}"));
        format!("{}://{}{port}", self.scheme.name(), self.host)
    }

    /// 화면에 보이는 주소. 맨 위는 `/` 없이 적는다.
    pub fn text(&self) -> String {
        self.root() + if self.path == "/" { "" } else { &self.path }
    }

    pub fn port(&self) -> u16 {
        self.port.unwrap_or(self.scheme.port())
    }

    /// 접속할 때 쓰는 이름. IPv6 주소의 묶음을 뺀다.
    pub fn address(&self) -> &str {
        self.host.trim_start_matches('[').trim_end_matches(']')
    }

    pub fn is_same_server(&self, other: &Self) -> bool {
        (self.scheme, &self.host, self.port) == (other.scheme, &other.host, other.port)
    }
}

/// `서버:22`를 나눈다. 번호가 이상하면 `None`
pub fn split_port(host: &str) -> Option<(&str, Option<u16>)> {
    let end = if host.starts_with('[') { host.find(']')? + 1 } else { host.find(':').unwrap_or(host.len()) };
    let (name, rest) = host.split_at(end);
    if name.is_empty() || name == "[]" {
        return None;
    }
    match rest.strip_prefix(':') {
        None if rest.is_empty() => Some((name, None)),
        Some("") => Some((name, None)),
        Some(port) => port.parse().ok().filter(|port| *port > 0).map(|port| (name, Some(port))),
        None => None,
    }
}
