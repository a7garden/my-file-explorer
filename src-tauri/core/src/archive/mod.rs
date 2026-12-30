//! 압축 파일을 읽고 만든다. 어디에 풀고 언제 멈출지는 `ops`가 정한다. 만드는 것은 zip뿐이다.
//!
//! 압축 파일에 적힌 것은 남이 적은 것이라 믿지 않는다. 푸는 자리를 벗어나는 이름은 버리고, 다른 곳으로 이어지는 링크는
//! 만들지 않고, 적힌 크기보다 크게 풀리면 멈춘다.

mod formats;
pub mod names;
pub mod pack;
mod split;
mod stream;
mod tar;
mod window;

#[cfg(test)]
mod format_tests;
#[cfg(test)]
pub(crate) mod samples;
#[cfg(test)]
pub(crate) mod tests;

use crate::{
    error::{AppError, At, ErrorCode, Result},
    paths, platform,
    secret::Secret,
};
pub use formats::REST;
use formats::{since_1601, Kind, Listed, Trouble};
use names::Charset;
use parking_lot::Mutex;
use split::Joined;
use std::{
    borrow::Cow,
    collections::HashSet,
    fs::Metadata,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use stream::Stream;
use tar::Press;
use window::Window;
use zip::{
    read::ZipFile, result::ZipError, CompressionMethod, DateTime, ExtraField, System, ZipArchive, ZipReadOptions,
};

/// 압축 파일에 든 파일이나 폴더 하나
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// 압축 파일에서의 차례
    pub at: usize,
    /// 푸는 자리에서부터의 이름. 폴더마다 나눠 적는다
    pub parts: Vec<String>,
    pub is_dir: bool,
    /// 풀었을 때의 크기. 목록에 적힌 것이라 다를 수도 있다
    pub size: u64,
    /// 목록에 적힌 날짜. zip은 푼 다음에 더 자세한 것을 알려 준다
    pub modified: Option<SystemTime>,
    pub is_locked: bool,
}

/// 압축 파일에서 풀 것 모두
#[derive(Debug, Default)]
pub struct Contents {
    pub entries: Vec<Entry>,
    /// 풀지 않을 것의 이름과 그 까닭
    pub refused: Vec<(String, AppError)>,
    /// 다른 곳으로 이어져서 만들지 않을 링크의 수
    pub links: u32,
}

/// 풀면 맨 위에 무엇이 생기는지
#[derive(Debug, PartialEq)]
pub enum Top<'a> {
    File(&'a str),
    Folder(&'a str),
    /// 두 가지가 넘어서, 새 폴더를 만들어 담아야 한다
    Several,
}

impl Contents {
    /// 다 풀어도 빠지는 것이 있는지. 손상되어 뒷부분을 읽지 못한 것도 그렇다
    pub fn is_partial(&self) -> bool {
        !self.refused.is_empty() || self.links > 0
    }

    /// 다 풀었을 때의 크기
    pub fn size(&self) -> u64 {
        self.entries.iter().fold(0, |sum, entry| sum.saturating_add(entry.size))
    }

    pub fn files(&self) -> u64 {
        self.entries.iter().filter(|entry| !entry.is_dir).count() as u64
    }

    /// 풀 것이 하나도 없으면 `None`이다.
    pub fn top(&self) -> Option<Top<'_>> {
        let first = self.entries.first()?;
        let name = first.parts[0].as_str();
        let is_folder = |entry: &Entry| entry.is_dir || entry.parts.len() > 1;
        // Windows에서는 대문자와 소문자만 다른 이름이 같은 폴더를 가리킨다.
        let key = name.to_lowercase();
        let is_same = |entry: &Entry| entry.parts[0] == name || entry.parts[0].to_lowercase() == key;
        Some(match self.entries.as_slice() {
            [_] if !is_folder(first) => Top::File(name),
            all if all.iter().all(|entry| is_same(entry) && is_folder(entry)) => Top::Folder(name),
            _ => Top::Several,
        })
    }
}

/// 맞는 것을 확인한 비밀번호
#[derive(Debug, Clone)]
pub struct Key {
    secret: Secret,
    /// 한글 Windows의 옛 프로그램처럼 CP949로 적은 것인지
    is_old: bool,
}

impl Key {
    fn bytes(&self) -> Cow<'_, [u8]> {
        if self.is_old {
            encoding_rs::EUC_KR.encode(self.secret.reveal()).0
        } else {
            self.secret.reveal().as_bytes().into()
        }
    }
}

/// 읽는 중인 압축 파일
pub struct Package {
    path: PathBuf,
    stamp: Stamp,
    inner: Inner,
    /// 이름까지 잠근 것을 연 비밀번호. 안에 든 것도 이것으로 푼다
    secret: Option<Secret>,
}

enum Inner {
    Zip { archive: ZipArchive<Window>, buffer: Box<[u8]> },
    Stream(Stream),
}

/// 그사이에 다른 파일로 바뀌었는지 알아보는 데 쓴다. 나눈 것이면 조각마다 하나씩이다.
pub type Stamp = Vec<(u64, Option<SystemTime>)>;

pub fn stamp(path: &Path) -> Result<Stamp> {
    let meta = path.metadata().at(path)?;
    // Windows에서는 폴더를 파일로 열면 권한이 없다고 한다.
    if meta.is_dir() {
        return Err(AppError::unsupported("압축 파일이 아닙니다").at(path));
    }
    let of = |meta: Metadata| (meta.len(), meta.modified().ok());
    let mut stamp = vec![of(meta)];
    let key = paths::key(path);
    let set = names::set_of(&key);
    // 스스로 나눈 zip의 마지막 것은 이름이 보통 zip과 같다.
    if set != key || key.ends_with(".zip") && path.with_extension("z01").exists() {
        let pieces =
            paths::items(path.parent().unwrap_or(path)).filter(|item| names::set_of(&paths::key(&item.path())) == set);
        stamp.extend(pieces.filter_map(|item| item.metadata().ok()).map(of));
        // 폴더에 든 차례는 때마다 다를 수 있다.
        stamp.sort_unstable();
    }
    Ok(stamp)
}

fn open_zip(mut source: Joined) -> Result<ZipArchive<Window>> {
    let may_lack = source.may_lack();
    source.mend().map_err(blame)?;
    ZipArchive::new(Window::new(source)).map_err(|error| match broken(error) {
        error if error.code == ErrorCode::Other && may_lack => blame(Trouble::missing()),
        error if error.code == ErrorCode::Other => unknown(),
        error => error,
    })
}

/// 압축 파일을 열고 종류를 본다. 이름이 아니라 안에 적힌 것으로 안다. zip이면 종류가 없다.
fn look(path: &Path) -> Result<(Joined, Option<Kind>)> {
    let mut source = Joined::open(path).map_err(|trouble| blame(trouble).at(path))?;
    let kind = Kind::of(&mut source, &paths::file_name(path)).at(path)?;
    Ok((source, kind))
}

/// zip의 맨 뒤에 적힌 목록. zip이 아니거나 여러 개로 나눈 것이면 `None`이다. `most`보다 길면 읽지 않는다.
pub fn plain_list(path: &Path, most: u64) -> Result<Option<Vec<u8>>> {
    let (mut source, kind) = look(path)?;
    if kind.is_some() || source.is_split() || source.may_lack() {
        return Ok(None);
    }
    let list = source.listed(most).map_err(|trouble| blame(trouble).at(path))?;
    list.map(Some).ok_or_else(|| unknown().at(path))
}

/// 끝까지 풀어 보아야 무엇이 들었는지 아는데, 아직 보지 않은 것인지. 이런 것은 잠겨 있지 않다.
pub fn is_unread(path: &Path) -> bool {
    let is_slow = look(path).is_ok_and(|(_, kind)| kind.is_some_and(Kind::is_slow));
    is_slow && stamp(path).is_ok_and(|stamp| recall(path, &stamp).is_none())
}

/// 다 풀어 보고 안 목록. 안을 보다가 하나씩 꺼낼 때마다 처음부터 다시 풀지 않게 한다.
static READ: Mutex<Vec<(PathBuf, Stamp, Vec<Listed>)>> = Mutex::new(Vec::new());

fn recall(path: &Path, stamp: &Stamp) -> Option<Vec<Listed>> {
    let read = READ.lock();
    read.iter().find(|(one, then, _)| one == path && then == stamp).map(|(.., list)| list.clone())
}

fn remember(path: &Path, stamp: Stamp, list: &[Listed]) {
    /// 기억해 두는 압축 파일과 항목의 수
    const KEPT: usize = 4;
    const MOST: usize = 300_000;
    if list.len() > MOST {
        return;
    }
    let mut read = READ.lock();
    read.retain(|(one, ..)| one != path);
    read.push((path.to_path_buf(), stamp, list.to_vec()));
    while read.len() > KEPT || read.iter().map(|(.., list)| list.len()).sum::<usize>() > MOST {
        read.remove(0);
    }
}

/// tar에서 같은 이름을 뒤에 다시 적어 갈음한 것들의 차례. 풀면 앞의 것이 나중 것으로 덮인다.
fn replaced(list: &[Listed]) -> HashSet<usize> {
    let (mut names, mut old) = (HashSet::new(), HashSet::new());
    for (at, one) in list.iter().enumerate().rev().filter(|(_, one)| !one.is_dir) {
        if names.contains(one.name.as_str()) {
            old.insert(at);
        } else if !one.is_link && one.refused.is_none() {
            names.insert(one.name.as_str());
        }
    }
    old
}

/// zip에 적힌 이름을 읽을 글자표를 정하고, 든 것을 차례대로 모은다.
fn list_zip(archive: &ZipArchive<Window>) -> Contents {
    let mut charset = Charset::default();
    let entries = || (0..archive.len()).filter_map(|at| Some((at, archive.by_index_data(at).ok()?)));
    // UTF-8로 적었다는 표시
    let says_utf8 = |flags: u16| flags & 0x800 != 0;
    for (_, entry) in entries() {
        if !says_utf8(entry.flags().as_u16()) {
            let by_unix = matches!(entry.system(), System::Unix | System::OsDarwin | System::Macintosh);
            charset.see(split::plain(entry.name_raw()), by_unix);
        }
    }
    let mut contents = Contents::default();
    for (at, entry) in entries() {
        let flags = entry.flags().as_u16();
        let name = charset.read(split::plain(entry.name_raw()), says_utf8(flags));
        // 폴더의 이름 끝에 `/`를 적지 않고 폴더라는 표시만 해 두는 프로그램도 있다.
        let is_marked = entry.size() == 0 && entry.unix_mode().is_some_and(|mode| mode & 0o170_000 == 0o040_000);
        contents.take(
            at,
            Listed {
                is_dir: name.ends_with('/') || is_marked,
                is_link: entry.is_symlink(),
                is_locked: entry.encrypted(),
                size: entry.size(),
                modified: entry.last_modified().and_then(local),
                // 인증서로 잠그는 방식. 비밀번호가 있어도 풀 수 없다.
                refused: (flags & 0x40 != 0).then_some("이 앱이 아직 풀지 못하는 방식으로 잠근 파일입니다"),
                name,
            },
        );
    }
    contents
}

impl Contents {
    /// 목록에 적힌 것 하나를 넣는다. 풀지 않을 것이면 따로 적어 둔다.
    fn take(&mut self, at: usize, listed: Listed) {
        let Listed { name, is_dir, is_link, is_locked, size, modified, refused } = listed;
        let parts = match names::parts(&name) {
            Ok(parts) => parts,
            Err(error) => return self.refused.push((name, error)),
        };
        // 맥이 압축할 때 함께 넣는 것. Windows에서는 쓸 데가 없다.
        if parts.is_empty() || parts[0] == "__MACOSX" || !is_dir && parts.last().is_some_and(|p| p == ".DS_Store") {
            return;
        }
        if is_link {
            self.links += 1;
        } else if let Some(reason) = refused {
            self.refused.push((parts.join("/"), AppError::unsupported(reason)));
        } else {
            let size = if is_dir { 0 } else { size };
            self.entries.push(Entry { at, parts, is_dir, size, modified, is_locked: !is_dir && is_locked });
        }
    }
}

impl Package {
    /// 연다. 이름까지 잠근 것은 `secrets`에 맞는 비밀번호가 있어야 목록이라도 볼 수 있다.
    pub fn open(path: &Path, secrets: &[Secret]) -> Result<(Self, Contents)> {
        Self::open_until(path, secrets, &|| false)
    }

    /// 연다. 다 풀어 보아야 해서 오래 걸리면 `quit`가 참일 때 그만둔다.
    pub fn open_until(path: &Path, secrets: &[Secret], quit: &dyn Fn() -> bool) -> Result<(Self, Contents)> {
        let stamp = stamp(path)?;
        let (source, kind) = look(path)?;
        let may_lack = source.may_lack();
        let Some(kind) = kind else {
            let archive = open_zip(source).at(path)?;
            let contents = list_zip(&archive);
            let inner = Inner::Zip { archive, buffer: vec![0; 256 << 10].into() };
            return Ok((Self { path: path.to_path_buf(), stamp, inner, secret: None }, contents));
        };
        let known = if kind.is_slow() { recall(path, &stamp) } else { None };
        let is_known = known.is_some();
        let mut found = known.map(|list| (list, None)).ok_or(Trouble::Password);
        let mut is_damaged = false;
        for secret in [None].into_iter().chain(secrets.iter().map(Some)).filter(|_| !is_known) {
            found = kind.list(path, secret, quit).map(|list| (list, secret.cloned()));
            // 비밀번호를 넣어도 틀린 것이면 손상된 것처럼 읽히기도 한다.
            let is_wrong = |trouble: &Trouble| match trouble {
                Trouble::Password => true,
                Trouble::Damaged => secret.is_some(),
                Trouble::Failed(_) => false,
            };
            if !found.as_ref().is_err_and(is_wrong) {
                // 비밀번호 없이도 손상된 것으로 읽혔으면, 무엇을 넣어도 열리지 않는다.
                is_damaged = matches!(found, Err(Trouble::Damaged));
                break;
            }
        }
        let (list, secret) = found.map_err(|trouble| match trouble {
            Trouble::Failed(error) => error.at(path),
            Trouble::Damaged if may_lack => blame(Trouble::missing()).at(path),
            Trouble::Damaged if is_damaged => damaged().at(path),
            _ => needs_password(secrets).at(path),
        })?;
        if kind.is_slow() && !is_known {
            remember(path, stamp.clone(), &list);
        }
        let old = if let Kind::Tar(_) = kind { replaced(&list) } else { HashSet::new() };
        let mut contents = Contents::default();
        let kept = list.into_iter().enumerate().filter(|(at, _)| !old.contains(at));
        kept.for_each(|(at, listed)| contents.take(at, listed));
        let inner = Inner::Stream(Stream::new(path.to_path_buf(), kind, &contents.entries));
        Ok((Self { path: path.to_path_buf(), stamp, inner, secret }, contents))
    }

    /// 읽다가 끊긴 다음에 다시 연다. 그사이에 다른 파일로 바뀌었으면 이어서 풀 수 없다.
    pub fn reopen(&mut self) -> Result<()> {
        if stamp(&self.path)? != self.stamp {
            return Err(AppError::new(ErrorCode::Changed, "푸는 동안 압축 파일이 바뀌었습니다").at(&self.path));
        }
        match &mut self.inner {
            Inner::Zip { archive, .. } => *archive = open_zip(look(&self.path)?.0).at(&self.path)?,
            Inner::Stream(stream) => stream.restart(),
        }
        Ok(())
    }

    /// 앞으로 이것들만 푼다. 앞에서부터 읽어야 하는 압축 파일에서 나머지를 건너뛰게 한다.
    pub fn expect<'a>(&mut self, entries: impl Iterator<Item = &'a Entry>) {
        if let Inner::Stream(stream) = &mut self.inner {
            stream.expect(entries);
        }
    }

    /// 아무 파일이나 바로 찾아가 풀 수 있는지
    pub fn is_random(&self) -> bool {
        match &self.inner {
            Inner::Zip { .. } => true,
            Inner::Stream(stream) => stream.kind() == Kind::Tar(Press::Plain),
        }
    }

    /// 잠긴 파일이 있으면 `secrets` 가운데 맞는 비밀번호를 찾는다. 잠긴 것이 없으면 `None`이다.
    pub fn unlock(&mut self, contents: &Contents, secrets: &[Secret]) -> Result<Option<Key>> {
        let locked = contents.entries.iter().filter(|entry| entry.is_locked);
        // 맞는지는 풀어 보아야 알 수 있다. zip은 가장 작은 것이 빠르고, 나머지는 맨 앞에 있는 것이 빠르다.
        // 빈 파일로는 옛 방식에서 틀린 것을 다 가려내지 못한다.
        let entry = if self.is_random() {
            locked.min_by_key(|entry| (entry.size == 0, entry.size))
        } else {
            locked.min_by_key(|entry| (entry.size == 0, entry.at))
        };
        let Some(entry) = entry else { return Ok(None) };
        let known = self.secret.clone();
        for secret in known.iter().chain(secrets) {
            for is_old in [false, true] {
                let key = Key { secret: secret.clone(), is_old };
                // CP949로 적는 것은 zip뿐이다. alz는 라이브러리가 알아서 바꾼다.
                if !(is_old && (secret.reveal().is_ascii() || !self.is_random())) && self.fits(entry, &key)? {
                    return Ok(Some(key));
                }
            }
        }
        Err(needs_password(secrets).at(&self.path))
    }

    fn fits(&mut self, entry: &Entry, key: &Key) -> Result<bool> {
        /// 이만큼 풀릴 때까지 아무 문제가 없으면 맞는 비밀번호다.
        const ENOUGH: u64 = 64 << 20;
        let from_disk = |error: &io::Error| error.raw_os_error().is_some();
        let archive = match &mut self.inner {
            Inner::Zip { archive, .. } => archive,
            Inner::Stream(stream) => {
                let mut is_enough = false;
                let mut progress = |done| {
                    is_enough = done >= ENOUGH;
                    !is_enough
                };
                let result = stream.unpack(entry, Some(&key.secret), &mut io::sink(), &mut progress);
                stream.restart();
                return match result {
                    Ok(()) => Ok(true),
                    Err(Trouble::Password) => Ok(false),
                    Err(Trouble::Damaged) => Ok(!stream.kind().hides_wrong_password()),
                    Err(Trouble::Failed(_)) if is_enough => Ok(true),
                    // 모르는 방식처럼 비밀번호 탓이 아닌 것은 풀 때 까닭을 알린다.
                    Err(Trouble::Failed(error)) if matches!(error.code, ErrorCode::Unsupported | ErrorCode::Other) => {
                        Ok(true)
                    }
                    Err(Trouble::Failed(error)) => Err(error.at(&self.path)),
                };
            }
        };
        if !has_memory(archive, entry) {
            return Ok(true);
        }
        let options = ZipReadOptions::new();
        let mut file = match archive.by_index_with_options(entry.at, options.password(Some(&key.bytes()))) {
            Ok(file) => file,
            Err(ZipError::InvalidPassword) => return Ok(false),
            Err(ZipError::Io(error)) if from_disk(&error) => return Err(error).at(&self.path),
            // 풀 수 없는 방식이거나 손상되었다. 비밀번호 탓이 아니므로 풀 때 까닭을 알린다.
            Err(_) => return Ok(true),
        };
        // AES는 틀린 비밀번호를 여기까지 오기 전에 거의 다 가려낸다. 옛 방식은 256번에 한 번은 지나친다.
        let is_aes = file.extra_data_fields().any(|field| matches!(field, ExtraField::AeXEncryption(_)));
        match io::copy(&mut (&mut file).take(ENOUGH), &mut io::sink()) {
            Ok(_) => Ok(true),
            Err(error) if from_disk(&error) => Err(error).at(&self.path),
            Err(_) => Ok(is_aes),
        }
    }

    /// 적혀 있는 수정한 날짜
    pub fn modified(&mut self, entry: &Entry) -> Option<SystemTime> {
        match &mut self.inner {
            Inner::Zip { archive, .. } => archive.by_index_raw(entry.at).ok().as_ref().and_then(modified),
            Inner::Stream(_) => entry.modified,
        }
    }

    /// 파일 하나를 풀어 `out`에 적고, 적혀 있는 수정한 날짜를 돌려준다. `progress`에는 지금까지 푼 크기를 알리고,
    /// `false`를 받으면 멈춘다.
    pub fn unpack(
        &mut self,
        entry: &Entry,
        key: Option<&Key>,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Option<SystemTime>> {
        let (archive, buffer) = match &mut self.inner {
            Inner::Zip { archive, buffer } => (archive, buffer),
            Inner::Stream(stream) => {
                let secret = key.map(|key| &key.secret).or(self.secret.as_ref());
                return stream.unpack(entry, secret, out, progress).map(|()| entry.modified).map_err(blame);
            }
        };
        if !has_memory(archive, entry) {
            return Err(AppError::other("메모리가 모자라 풀 수 없습니다"));
        }
        let secret = key.filter(|_| entry.is_locked).map(Key::bytes);
        let options = ZipReadOptions::new().password(secret.as_deref());
        let mut file = archive.by_index_with_options(entry.at, options).map_err(broken)?;
        let modified = modified(&file);
        let mut done = 0;
        loop {
            let read = match file.read(buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(broken(error.into())),
            };
            done += read as u64;
            // 몇 바이트짜리라고 적어 두고 디스크를 가득 채우는 zip도 있다.
            if done > entry.size {
                return Err(damaged());
            }
            out.write_all(&buffer[..read])?;
            if !progress(done) {
                return Err(AppError::cancelled());
            }
        }
        if done == entry.size {
            Ok(modified)
        } else {
            Err(damaged())
        }
    }
}

/// LZMA는 풀린 것을 통째로 들고 있어야 할 때가 있다. 자리가 없는데 시작하면 앱이 꺼지므로 먼저 본다.
fn has_memory(zip: &ZipArchive<Window>, entry: &Entry) -> bool {
    let is_heavy = zip.by_index_data(entry.at).is_ok_and(|data| data.compression() == CompressionMethod::LZMA);
    !is_heavy || Vec::<u8>::new().try_reserve_exact(entry.size.min(u32::MAX.into()) as usize).is_ok()
}

fn blame(trouble: Trouble) -> AppError {
    match trouble {
        Trouble::Password => wrong_password(),
        Trouble::Damaged => damaged(),
        Trouble::Failed(error) => error,
    }
}

fn damaged() -> AppError {
    AppError::other("압축 파일이 손상되어 읽을 수 없습니다")
}

pub fn unknown() -> AppError {
    AppError::other("압축 파일이 손상되었거나 이 앱이 모르는 형식이라 열 수 없습니다")
}

/// `WrongPassword`는 연결한 곳의 로그인이 틀린 것이라, 그것으로 알리면 엉뚱하게 로그인 창이 뜬다.
fn wrong_password() -> AppError {
    AppError::new(ErrorCode::Locked, "비밀번호가 맞지 않습니다")
}

fn needs_password(tried: &[Secret]) -> AppError {
    if tried.is_empty() {
        AppError::new(ErrorCode::Locked, "비밀번호가 필요합니다")
    } else {
        wrong_password()
    }
}

/// zip을 읽다가 난 문제. 디스크에서 읽지 못한 것과 내용이 잘못된 것을 나눈다.
fn broken(error: ZipError) -> AppError {
    match error {
        ZipError::Io(error) if error.raw_os_error().is_some() => error.into(),
        // 모르는 방식으로 압축한 것은 읽기 시작할 때에야 드러난다.
        ZipError::Io(error) if error.kind() == io::ErrorKind::Unsupported => {
            AppError::unsupported("이 앱이 아직 풀지 못하는 방식으로 압축한 파일입니다")
        }
        ZipError::InvalidPassword | ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => wrong_password(),
        _ => damaged(),
    }
}

/// 1970년부터의 시각으로 적은 것이 있으면 그것을, 없으면 압축한 곳의 시각을 쓴다.
fn modified(file: &ZipFile<'_, Window>) -> Option<SystemTime> {
    let mut seconds = None;
    for field in file.extra_data_fields() {
        match field {
            ExtraField::Ntfs(times) => {
                if let Some(time) = since_1601(times.mtime()) {
                    return Some(time);
                }
            }
            ExtraField::ExtendedTimestamp(times) => seconds = times.mod_time(),
            _ => {}
        }
    }
    if let Some(seconds) = seconds {
        return SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds.into()));
    }
    file.last_modified().and_then(local)
}

/// 압축한 곳의 시각으로 적힌 때
fn local(at: DateTime) -> Option<SystemTime> {
    if !at.is_valid() {
        return None;
    }
    let rest = [at.month(), at.day(), at.hour(), at.minute(), at.second()].map(u16::from);
    platform::from_local([at.year(), rest[0], rest[1], rest[2], rest[3], rest[4]])
}
