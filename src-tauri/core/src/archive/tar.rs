//! tar와, 파일 하나만 누르는 gz, bz2, xz.
//!
//! tar는 파일마다 앞머리를 붙여 이어 놓은 것이라 목록이 따로 없다. 그대로 둔 tar는 앞머리만 건너뛰며 읽지만, 눌러 둔 것은
//! 끝까지 풀어 보아야 무엇이 들었는지 안다. gz와 bz2, xz는 이름도 없이 내용만 눌러 둔 것이라, 안에 tar가 들었는지는 풀어서 본다.

use super::{
    formats::{memory, Listed, Trouble},
    names::{self, Charset},
    split::Joined,
    stream::Pipe,
    window::Window,
};
use crate::{error::AppError, paths};
use std::{
    collections::BTreeSet,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, SystemTime},
};

/// tar는 무엇이든 이만큼씩 적는다.
const BLOCK: usize = 512;
/// 한 번에 읽는 양
const CHUNK: usize = 256 << 10;

/// 무엇으로 눌렀는지
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// 누르지 않은 것
    Plain,
    Gz,
    Bz2,
    Xz,
}

impl Press {
    pub fn of(head: &[u8]) -> Self {
        match head {
            [0x1F, 0x8B, 8, ..] => Self::Gz,
            [b'B', b'Z', b'h', b'1'..=b'9', 0x31, 0x41, 0x59, 0x26, ..] => Self::Bz2,
            // 아무것도 누르지 않은 bz2
            [b'B', b'Z', b'h', b'1'..=b'9', 0x17, 0x72, 0x45, 0x38, ..] => Self::Bz2,
            [0xFD, b'7', b'z', b'X', b'Z', 0, ..] => Self::Xz,
            _ => Self::Plain,
        }
    }
}

/// 여러 번 나누어 눌러 이어 붙인 gz와 bz2. 라이브러리는 뒤에 다른 것이 붙어 있으면 손상된 것으로 친다. 테이프에 맞추느라
/// 빈 자리를 채워 둔 것이 있어서, 이어지는 것이 없으면 거기서 끝난 것으로 본다.
#[allow(clippy::large_enum_variant)] // 압축 파일 하나에 하나만 만들어, 크기가 서로 달라도 괜찮다.
enum Members<R> {
    Gz(flate2::bufread::GzDecoder<R>),
    Bz2(bzip2::bufread::BzDecoder<R>),
    Over,
}

impl<R: BufRead> Members<R> {
    fn next(self) -> io::Result<Self> {
        Ok(match self {
            Self::Gz(done) => {
                let mut rest = done.into_inner();
                let goes_on = rest.fill_buf()?.first() == Some(&0x1F);
                if goes_on {
                    Self::Gz(flate2::bufread::GzDecoder::new(rest))
                } else {
                    Self::Over
                }
            }
            Self::Bz2(done) => {
                let mut rest = done.into_inner();
                let goes_on = rest.fill_buf()?.first() == Some(&b'B');
                if goes_on {
                    Self::Bz2(bzip2::bufread::BzDecoder::new(rest))
                } else {
                    Self::Over
                }
            }
            Self::Over => Self::Over,
        })
    }
}

impl<R: BufRead> Read for Members<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            let read = match self {
                Self::Gz(member) => member.read(out)?,
                Self::Bz2(member) => member.read(out)?,
                Self::Over => return Ok(0),
            };
            if read > 0 {
                return Ok(read);
            }
            *self = std::mem::replace(self, Self::Over).next()?;
        }
    }
}

/// 누른 것을 푸는 읽기
fn pressed<'a>(source: impl Read + 'a, press: Press) -> Box<dyn Read + 'a> {
    let source = BufReader::with_capacity(CHUNK, source);
    match press {
        Press::Plain => Box::new(source),
        Press::Gz => Box::new(Members::Gz(flate2::bufread::GzDecoder::new(source))),
        Press::Bz2 => Box::new(Members::Bz2(bzip2::bufread::BzDecoder::new(source))),
        Press::Xz => Box::new(lzma_rust2::XzReader::new_mem_limit(source, true, (memory() >> 10) as u32)),
    }
}

/// 자리가 다 차거나 끝날 때까지 읽는다.
fn fill(source: &mut dyn Read, out: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < out.len() {
        match source.read(&mut out[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

/// `source`에 tar가 들었는지. 이름은 처음부터 망가졌거나 비어 있어서 알 수 없을 때만 본다.
pub fn holds_tar(source: &mut Joined, press: Press, name: &str) -> io::Result<bool> {
    source.seek(SeekFrom::Start(0))?;
    let mut head = [0; BLOCK];
    match fill(&mut *pressed(&mut *source, press), &mut head) {
        Ok(BLOCK) if is_header(&head) => Ok(true),
        // 비어 있는 tar에는 빈 칸만 있다.
        Ok(read) if head == [0; BLOCK] => Ok(names::is_tar(name) && (read > 0 || press != Press::Plain)),
        Ok(_) => Ok(false),
        // 디스크에서 읽지 못한 것은 tar인지와 상관없다.
        Err(error) if error.raw_os_error().is_some() => Err(error),
        Err(_) => Ok(names::is_tar(name)),
    }
}

/// 앞머리에는 글자를 모두 더한 값이 적혀 있다. 부호를 붙여 더하던 옛 프로그램도 있다.
fn is_header(head: &[u8; BLOCK]) -> bool {
    let bytes = || head.iter().enumerate().map(|(at, byte)| if (148..156).contains(&at) { b' ' } else { *byte });
    let Some(sum) = number(&head[148..156]) else { return false };
    let signed: i64 = bytes().map(|byte| i64::from(byte as i8)).sum();
    bytes().map(u64::from).sum::<u64>() == sum || i64::try_from(sum) == Ok(signed)
}

/// 여덟 가지 숫자로 적은 값. 거기에 다 들어가지 않는 큰 값은 바이트 그대로 적는다.
fn number(field: &[u8]) -> Option<u64> {
    if field[0] & 0x80 != 0 {
        let first = u64::from(field[0] & 0x7F);
        return field[1..].iter().try_fold(first, |sum, byte| sum.checked_mul(256)?.checked_add(u64::from(*byte)));
    }
    let digits = field.iter().skip_while(|byte| **byte == b' ').take_while(|byte| !matches!(byte, 0 | b' '));
    digits.copied().try_fold(0u64, |sum, digit| match digit {
        b'0'..=b'7' => sum.checked_mul(8)?.checked_add(u64::from(digit - b'0')),
        _ => None,
    })
}

/// 빈 글자가 나올 때까지
fn text(field: &[u8]) -> &[u8] {
    field.split(|byte| *byte == 0).next().unwrap_or_default()
}

/// 앞머리에 다 적지 못해 따로 적어 둔 것(pax)
#[derive(Default, Clone)]
struct Marks {
    path: Option<Vec<u8>>,
    size: Option<u64>,
    modified: Option<SystemTime>,
    /// 빈 곳을 빼고 적은 파일인지
    is_sparse: bool,
    /// 이름을 UTF-8로 적지 않았는지
    is_raw: bool,
}

impl Marks {
    /// `길이 이름=값`을 한 줄에 하나씩 적어 둔다. 길이에는 줄 전체가 들어간다.
    fn read(&mut self, mut data: &[u8]) {
        while let Some(space) = data.iter().position(|byte| *byte == b' ') {
            let length = std::str::from_utf8(&data[..space]).ok().and_then(|length| length.parse::<usize>().ok());
            let Some(line) = length.and_then(|length| data.get(space + 1..length)) else { return };
            data = &data[space + 1 + line.len()..];
            let mut halves = line.strip_suffix(b"\n").unwrap_or(line).splitn(2, |byte| *byte == b'=');
            let (Some(key), Some(value)) = (halves.next(), halves.next()) else { return };
            let number = || std::str::from_utf8(value).ok();
            match key {
                b"path" if !self.is_sparse => self.path = Some(value.to_vec()),
                b"size" => self.size = number().and_then(|size| size.parse().ok()),
                b"mtime" => self.modified = number().and_then(since_1970),
                b"hdrcharset" => self.is_raw = value == b"BINARY",
                b"GNU.sparse.name" => (self.path, self.is_sparse) = (Some(value.to_vec()), true),
                key if key.starts_with(b"GNU.sparse.") => self.is_sparse = true,
                _ => {}
            }
        }
    }
}

/// `1714713200.25`처럼 적은 때
fn since_1970(text: &str) -> Option<SystemTime> {
    let (seconds, rest) = text.split_once('.').unwrap_or((text, ""));
    let nanos = format!("{rest:0<9}").get(..9)?.parse().ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::new(seconds.parse().ok()?, nanos))
}

/// 앞머리에서 읽은 것 하나. 이름은 글자표를 정한 다음에 읽는다.
struct Head {
    name: Vec<u8>,
    says_utf8: bool,
    listed: Listed,
}

enum Source {
    Plain(Window),
    Pressed(Box<dyn Read>),
}

/// tar를 앞에서부터 하나씩 읽는다. 목록을 만들 때와 풀 때 똑같이 세어야, 몇 번째 것인지로 찾을 수 있다.
struct Walk<'a> {
    source: Source,
    quit: &'a dyn Fn() -> bool,
    /// 지금 것의 아직 읽지 않은 크기와, 그 뒤에 채워 둔 자리
    left: u64,
    pad: u64,
    /// 끝이라는 표시를 보았는지
    is_over: bool,
    /// 뒤에 오는 모든 것에 붙는 것
    all: Marks,
    buffer: Box<[u8]>,
}

impl<'a> Walk<'a> {
    fn new(source: Joined, press: Press, quit: &'a dyn Fn() -> bool) -> Self {
        let source = match press {
            Press::Plain => Source::Plain(Window::new(source)),
            press => Source::Pressed(pressed(source, press)),
        };
        Self { source, quit, left: 0, pad: 0, is_over: false, all: Marks::default(), buffer: vec![0; CHUNK].into() }
    }

    fn check(&self) -> Result<(), Trouble> {
        if (self.quit)() {
            Err(Trouble::Failed(AppError::cancelled()))
        } else {
            Ok(())
        }
    }

    fn fill(&mut self, most: usize) -> Result<usize, Trouble> {
        let source: &mut dyn Read = match &mut self.source {
            Source::Plain(source) => source,
            Source::Pressed(source) => source,
        };
        fill(source, &mut self.buffer[..most]).map_err(|error| Trouble::io(&error))
    }

    /// 다음 칸. 다 읽었으면 `None`이다.
    fn block(&mut self) -> Result<Option<[u8; BLOCK]>, Trouble> {
        self.check()?;
        match self.fill(BLOCK)? {
            0 => Ok(None),
            BLOCK => Ok(Some(self.buffer[..BLOCK].try_into().expect("방금 다 채웠다"))),
            _ => Err(Trouble::Damaged),
        }
    }

    fn enter(&mut self, size: u64) -> Result<(), Trouble> {
        /// 이보다 큰 파일은 없다. 더하다가 넘치지 않게 여기서 막는다
        const MOST: u64 = 1 << 62;
        if size > MOST {
            return Err(Trouble::Damaged);
        }
        (self.left, self.pad) = (size, size.wrapping_neg() % BLOCK as u64);
        Ok(())
    }

    /// 지금 것의 내용을 `out`에 넘긴다.
    fn body(&mut self, out: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> Result<(), Trouble> {
        while self.left > 0 {
            self.check()?;
            let most = self.left.min(CHUNK as u64) as usize;
            let read = self.fill(most)?;
            out(&self.buffer[..read]).map_err(|error| Trouble::io(&error))?;
            self.left -= read as u64;
            if read < most {
                return Err(Trouble::Damaged);
            }
        }
        Ok(())
    }

    /// 지금 것의 남은 데를 지나간다.
    fn leave(&mut self) -> Result<(), Trouble> {
        if let Source::Plain(source) = &mut self.source {
            let (size, at) = (source.size(), source.stream_position().map_err(|error| Trouble::io(&error))?);
            let end = at.saturating_add(self.left);
            if end > size {
                return Err(Trouble::Damaged);
            }
            // 맨 끝에는 자리를 채우지 않은 것도 있다.
            let next = end.saturating_add(self.pad).min(size);
            source.seek(SeekFrom::Start(next)).map_err(|error| Trouble::io(&error))?;
        } else {
            self.body(&mut |_| Ok(()))?;
            self.fill(self.pad as usize)?;
        }
        (self.left, self.pad) = (0, 0);
        Ok(())
    }

    /// 다음 것의 앞에 따로 적힌 글
    fn note(&mut self, size: u64) -> Result<Vec<u8>, Trouble> {
        /// 이름 하나를 적는 데 이보다 많이 쓰지는 않는다
        const MOST: u64 = 16 << 20;
        if size > MOST {
            return Err(Trouble::Damaged);
        }
        self.enter(size)?;
        let mut note = Vec::new();
        self.body(&mut |data| {
            note.extend(data);
            Ok(())
        })?;
        self.leave()?;
        Ok(note)
    }

    /// 다음 것. 앞의 것을 다 읽지 않았으면 지나간다.
    fn next(&mut self) -> Result<Option<Head>, Trouble> {
        self.leave()?;
        let (mut marks, mut is_marked, mut long) = (Marks::default(), false, None);
        loop {
            let Some(head) = self.block()? else { return Ok(None) };
            // 끝에는 빈 칸을 적어 둔다.
            if head == [0; BLOCK] {
                self.is_over = true;
                return Ok(None);
            }
            if !is_header(&head) {
                return Err(Trouble::Damaged);
            }
            let size = number(&head[124..136]).ok_or(Trouble::Damaged)?;
            match head[156] {
                b'x' | b'X' => {
                    is_marked = true;
                    marks.read(&self.note(size)?);
                }
                b'g' => {
                    let note = self.note(size)?;
                    self.all.read(&note);
                }
                b'L' => long = Some(text(&self.note(size)?).to_vec()),
                // 이어질 곳의 긴 이름과, 테이프에 붙인 이름
                b'K' | b'V' => _ = self.note(size)?,
                kind => return self.head(&head, kind, size, marks, is_marked, long).map(Some),
            }
        }
    }

    fn head(
        &mut self,
        head: &[u8; BLOCK],
        kind: u8,
        size: u64,
        marks: Marks,
        is_marked: bool,
        long: Option<Vec<u8>>,
    ) -> Result<Head, Trouble> {
        let is_sparse = kind == b'S' || marks.is_sparse;
        let mut goes_on = kind == b'S' && head[482] != 0;
        while goes_on {
            goes_on = self.block()?.ok_or(Trouble::Damaged)?[504] != 0;
        }
        let size = marks.size.or(self.all.size).unwrap_or(size);
        // 다른 파일을 가리키는 것과 폴더, 장치에는 내용이 없는데도 크기를 적어 두는 프로그램이 있다.
        let is_bare = matches!(kind, b'2'..=b'6') || kind == b'1' && !is_marked;
        self.enter(if is_bare { 0 } else { size })?;
        let says_utf8 = marks.path.is_some() && !marks.is_raw;
        let name = marks.path.or(long).or_else(|| self.all.path.clone()).unwrap_or_else(|| {
            let (name, above) = (text(&head[..100]), text(&head[345..500]));
            // GNU의 옛 형식은 이 자리에 다른 것을 적는다.
            if head[257..263] == *b"ustar\0" && !above.is_empty() {
                [above, b"/", name].concat()
            } else {
                name.to_vec()
            }
        });
        // 옛 형식에는 폴더라는 표시가 없다.
        let is_dir = matches!(kind, b'5' | b'D') || matches!(kind, 0 | b'0') && name.ends_with(b"/");
        let seconds = number(&head[136..148]).map(Duration::from_secs);
        let listed = Listed {
            is_dir,
            is_link: kind == b'2',
            size: if is_dir { 0 } else { self.left },
            modified: marks
                .modified
                .or_else(|| seconds.and_then(|seconds| SystemTime::UNIX_EPOCH.checked_add(seconds))),
            refused: match kind {
                b'1' => Some("같은 내용의 다른 파일을 가리키기만 해서 풀지 못했습니다"),
                b'3' | b'4' | b'6' => Some("장치를 가리키는 항목이라 풀지 않았습니다"),
                _ if is_sparse => Some("비어 있는 곳을 빼고 적은 파일이라 풀지 못했습니다"),
                _ => None,
            },
            ..Listed::default()
        };
        Ok(Head { name, says_utf8, listed })
    }

    /// 끝까지 읽어 본다. 눌러 둔 것은 다 풀어 보아야 온전한지 안다.
    fn finish(&mut self) -> Result<(), Trouble> {
        if let Source::Pressed(_) = self.source {
            while self.fill(CHUNK)? > 0 {
                self.check()?;
            }
        }
        Ok(())
    }
}

pub fn list(path: &Path, press: Press, quit: &dyn Fn() -> bool) -> Result<Vec<Listed>, Trouble> {
    /// 목록을 담는 데 쓸 메모리. 작게 눌러 둔 것이 끝없이 많은 항목으로 풀리기도 한다
    const MOST: usize = 512 << 20;
    let source = Joined::open(path)?;
    let may_lack = source.may_lack();
    let mut walk = Walk::new(source, press, quit);
    let (mut heads, mut held) = (Vec::new(), 0);
    let mut is_cut = true;
    let broken = loop {
        match walk.next() {
            Ok(Some(head)) => {
                held += head.name.len() + std::mem::size_of::<Head>();
                if held > MOST {
                    return Err(Trouble::Failed(AppError::unsupported("든 것이 너무 많아 열 수 없습니다")));
                }
                heads.push(head);
            }
            // 끝이라는 표시를 적지 않는 프로그램도 있지만, 나눈 것이면 뒤의 조각이 없는 것이다.
            Ok(None) if may_lack && !walk.is_over => break Some(Trouble::Damaged),
            Ok(None) => {
                is_cut = false;
                break walk.finish().err();
            }
            Err(trouble) => break Some(trouble),
        }
    };
    let warning = match broken {
        None => None,
        // 망가진 곳의 앞까지는 풀 수 있다. 조각이 모자란 것이면 나머지를 찾는 것이 먼저다.
        Some(Trouble::Damaged) if !heads.is_empty() && !may_lack => Some(if is_cut {
            Listed::rest("여기부터 손상되어 읽을 수 없습니다")
        } else {
            let reason = Some("손상된 곳이 있어 푼 것이 원래와 다를 수 있습니다");
            Listed { name: paths::file_name(path), refused: reason, ..Listed::default() }
        }),
        Some(trouble) => return Err(trouble),
    };
    let mut charset = Charset::default();
    heads.iter().filter(|head| !head.says_utf8).for_each(|head| charset.see(&head.name, true));
    let mut listed: Vec<_> = heads
        .into_iter()
        .map(|Head { name, says_utf8, listed }| Listed { name: charset.read(&name, says_utf8), ..listed })
        .collect();
    listed.extend(warning);
    Ok(listed)
}

pub fn run(path: &Path, press: Press, wanted: &BTreeSet<usize>, pipe: &Pipe) -> Result<(), Trouble> {
    let quit = || pipe.is_over();
    let mut walk = Walk::new(Joined::open(path)?, press, &quit);
    let last = wanted.last().copied().unwrap_or(0);
    for at in 0..=last {
        if walk.next()?.is_none() {
            break;
        }
        if wanted.contains(&at) {
            let mut tap = pipe.tap(at, false);
            let done = walk.body(&mut |data| tap.write_all(data));
            pipe.done(at, done.clone());
            done?;
        }
    }
    Ok(())
}

/// 파일 하나만 누른 것. 크기는 적혀 있지 않거나 믿을 수 없어서 풀어 보며 센다.
pub fn list_single(path: &Path, press: Press, quit: &dyn Fn() -> bool) -> Result<Vec<Listed>, Trouble> {
    let mut walk = Walk::new(Joined::open(path)?, press, quit);
    let mut size = 0;
    loop {
        walk.check()?;
        match walk.fill(CHUNK)? {
            0 => break,
            read => size += read as u64,
        }
    }
    let modified = path.metadata().and_then(|meta| meta.modified()).ok();
    Ok(vec![Listed { name: names::inside_single(&paths::file_name(path)), size, modified, ..Listed::default() }])
}

pub fn run_single(path: &Path, press: Press, pipe: &Pipe) -> Result<(), Trouble> {
    let quit = || pipe.is_over();
    let mut walk = Walk::new(Joined::open(path)?, press, &quit);
    let mut tap = pipe.tap(0, false);
    loop {
        walk.check()?;
        let read = walk.fill(CHUNK)?;
        if read == 0 {
            break;
        }
        tap.write_all(&walk.buffer[..read]).map_err(|error| Trouble::io(&error))?;
    }
    pipe.done(0, Ok(()));
    Ok(())
}
