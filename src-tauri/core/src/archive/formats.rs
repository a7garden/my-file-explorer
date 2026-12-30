//! zip이 아닌 압축 파일. 7z, rar, tar, 그리고 국내에서 많이 쓴 alz와 egg.
//!
//! 읽는 일은 저마다의 라이브러리가 하고, 여기서는 목록과 푼 것을 zip과 같은 모양으로 옮긴다. tar는 `tar.rs`가 읽는다.

use super::{
    names::Charset,
    split::Joined,
    stream::Pipe,
    tar::{self, Press},
};
use crate::error::{classify_code, AppError, ErrorCode, Result};
use crate::secret::Secret;
use parking_lot::Mutex;
use std::{
    cell::Cell,
    collections::BTreeSet,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, SystemTime},
};

/// 압축 파일의 종류. 이름이 아니라 맨 앞에 적힌 글자로 가린다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    SevenZ,
    Rar,
    Alz,
    Egg,
    Tar(Press),
    /// 파일 하나만 누른 것
    Single(Press),
}

/// 목록에 적힌 것 하나
#[derive(Debug, Default, Clone)]
pub struct Listed {
    pub name: String,
    pub is_dir: bool,
    pub is_link: bool,
    pub is_locked: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// 있어도 풀지 못하는 것이면 그 까닭
    pub refused: Option<&'static str>,
}

/// 잘리거나 손상되어 읽지 못한 뒷부분을, 풀지 못한 파일 하나처럼 알릴 때의 이름
pub const REST: &str = "뒷부분";

impl Listed {
    pub fn rest(reason: &'static str) -> Self {
        Self { name: REST.into(), refused: Some(reason), ..Self::default() }
    }
}

/// 읽지 못한 까닭
#[derive(Debug, Clone)]
pub enum Trouble {
    /// 비밀번호가 없거나 맞지 않다
    Password,
    Damaged,
    /// 압축 파일 탓이 아니거나, 까닭을 따로 알려야 하는 것
    Failed(AppError),
}

impl Trouble {
    pub fn unsupported() -> Self {
        Self::Failed(AppError::unsupported("이 앱이 아직 풀지 못하는 방식으로 압축한 파일입니다"))
    }

    /// 디스크에서 읽지 못한 것과 내용이 잘못된 것을 나눈다.
    pub fn io(error: &io::Error) -> Self {
        match error.raw_os_error() {
            Some(code) => Self::Failed(AppError::new(
                classify_code(code).unwrap_or(ErrorCode::Other),
                error.to_string().split(" (os error").next().unwrap_or_default().trim_end(),
            )),
            None => match error.kind() {
                io::ErrorKind::NotFound => Self::missing(),
                io::ErrorKind::OutOfMemory => Self::heavy(),
                io::ErrorKind::Unsupported => Self::unsupported(),
                _ => Self::Damaged,
            },
        }
    }

    /// `NotFound`로 알리면 고른 파일이 없다는 말이 된다.
    pub fn missing() -> Self {
        Self::Failed(AppError::other("나눈 압축 파일 가운데 없는 것이 있습니다"))
    }

    pub fn heavy() -> Self {
        Self::Failed(AppError::other("메모리가 모자라 풀 수 없습니다"))
    }
}

impl From<sevenz_rust2::Error> for Trouble {
    fn from(error: sevenz_rust2::Error) -> Self {
        use sevenz_rust2::Error::*;
        match error {
            PasswordRequired | MaybeBadPassword(_) => Self::Password,
            Io(error, _) | FileOpen(error, _) => Self::io(&error),
            UnsupportedVersion { .. } | ExternalUnsupported | UnsupportedCompressionMethod(_) | Unsupported(_) => {
                Self::unsupported()
            }
            MaxMemLimited { .. } => Self::heavy(),
            _ => Self::Damaged,
        }
    }
}

impl From<&rars::Error> for Trouble {
    fn from(error: &rars::Error) -> Self {
        use rars::ErrorKind::*;
        if let rars::Error::MissingVolume = error.root_cause() {
            return Self::missing();
        }
        if let rars::Error::Io(cause) = error.root_cause() {
            return cause.source().downcast_ref::<io::Error>().map_or(Self::Damaged, Self::io);
        }
        match error.kind() {
            PasswordRequired | BadPassword => Self::Password,
            UnsupportedFormat | UnsupportedFeature => Self::unsupported(),
            ResourceLimit => Self::heavy(),
            _ => Self::Damaged,
        }
    }
}

impl From<rars::Error> for Trouble {
    fn from(error: rars::Error) -> Self {
        Self::from(&error)
    }
}

impl From<unalz::AlzError> for Trouble {
    fn from(error: unalz::AlzError) -> Self {
        use unalz::AlzError::*;
        match error {
            PasswordNotSet | InvalidPassword => Self::Password,
            Io(error) | CantOpenFile(error) | CantOpenDestFile(error) => Self::io(&error),
            UnknownCompressionMethod(_) => Self::unsupported(),
            _ => Self::Damaged,
        }
    }
}

impl From<unegg::EggError> for Trouble {
    fn from(error: unegg::EggError) -> Self {
        use unegg::EggError::*;
        match error {
            PasswordNotSet | InvalidPassword | AuthenticationFailed => Self::Password,
            Io(error) | CantOpenFile(error) | CantOpenDestFile(error) => Self::io(&error),
            UnknownCompressionMethod(_) | UnsupportedEncryption(_) => Self::unsupported(),
            NotFirstVolume => Self::Failed(AppError::unsupported("나눈 압축 파일은 첫 번째 파일로 열어 주세요")),
            _ => Self::Damaged,
        }
    }
}

/// 사전이 큰 7z와 rar는 메모리를 몇 GB씩 쓴다. 자리가 없는데 시작하면 앱이 꺼지므로, 지금 쓸 수 있는 만큼만 허락한다.
pub fn memory() -> u64 {
    let fits = |size: &u64| usize::try_from(*size).is_ok_and(|size| Vec::<u8>::new().try_reserve_exact(size).is_ok());
    (28..=32).rev().map(|bits| 1 << bits).find(fits).unwrap_or(128 << 20)
}

impl Kind {
    /// zip이거나 모르는 것이면 `None`이다.
    pub fn of(source: &mut Joined, name: &str) -> io::Result<Option<Self>> {
        let mut head = [0; 8];
        source.seek(SeekFrom::Start(0))?;
        let read = source.read(&mut head)?;
        // tar의 맨 앞에는 첫 파일의 이름이 온다. ‘PKGBUILD’처럼 다른 압축 파일의 표시와 비슷한 것도 있다.
        if head.is_ascii() && tar::holds_tar(source, Press::Plain, name)? {
            return Ok(Some(Self::Tar(Press::Plain)));
        }
        Ok(match &head[..read] {
            [b'P', b'K', ..] => None,
            [b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C, ..] => Some(Self::SevenZ),
            [b'R', b'a', b'r', b'!', 0x1A, 0x07, ..] | [b'R', b'E', 0x7E, 0x5E, ..] => Some(Self::Rar),
            [b'A', b'L', b'Z', 1, ..] => Some(Self::Alz),
            [b'E', b'G', b'G', b'A', ..] => Some(Self::Egg),
            head => match Press::of(head) {
                press if tar::holds_tar(source, press, name)? => Some(Self::Tar(press)),
                Press::Plain => None,
                press => Some(Self::Single(press)),
            },
        })
    }

    /// 끝까지 풀어 보아야 무엇이 들었는지 아는 것인지
    pub fn is_slow(self) -> bool {
        matches!(self, Self::Single(_) | Self::Tar(Press::Gz | Press::Bz2 | Press::Xz))
    }

    /// 틀린 비밀번호로 풀어도 손상된 것처럼 보이는지. rar는 비밀번호가 틀린 것을 따로 알려 준다.
    pub fn hides_wrong_password(self) -> bool {
        self != Self::Rar
    }

    /// 오래 걸리는 것은 `quit`가 참이면 그만둔다.
    pub fn list(self, path: &Path, secret: Option<&Secret>, quit: &dyn Fn() -> bool) -> Result<Vec<Listed>, Trouble> {
        match self {
            Self::SevenZ => list_7z(path, secret),
            Self::Rar => list_rar(path, secret),
            Self::Alz => list_alz(path),
            Self::Egg => list_egg(path),
            Self::Tar(press) => tar::list(path, press, quit),
            Self::Single(press) => tar::list_single(path, press, quit),
        }
    }

    /// `wanted`를 앞에서부터 풀어 `pipe`로 보낸다. 하나하나 끝날 때마다 알리고, 더 풀 수 없게 되었을 때만 오류를 돌려준다.
    pub fn run(
        self,
        path: &Path,
        secret: Option<&Secret>,
        wanted: &BTreeSet<usize>,
        pipe: &Pipe,
    ) -> Result<(), Trouble> {
        match self {
            Self::SevenZ => run_7z(path, secret, wanted, pipe),
            Self::Rar => run_rar(path, secret, wanted, pipe),
            Self::Alz => run_alz(path, secret, wanted, pipe),
            Self::Egg => run_egg(path, secret, wanted, pipe),
            Self::Tar(press) => tar::run(path, press, wanted, pipe),
            Self::Single(press) => tar::run_single(path, press, pipe),
        }
    }
}

// ── 7z ────────────────────────────────────────────────────────

fn open_7z(
    path: &Path,
    secret: Option<&Secret>,
) -> Result<(Joined, sevenz_rust2::Archive, sevenz_rust2::Password), Trouble> {
    let password = secret.map_or_else(sevenz_rust2::Password::empty, |secret| secret.reveal().into());
    let mut file = Joined::open(path)?;
    let archive = sevenz_rust2::Archive::read_with_memory_limit(&mut file, &password, (memory() >> 10) as usize)?;
    Ok((file, archive, password))
}

fn list_7z(path: &Path, secret: Option<&Secret>) -> Result<Vec<Listed>, Trouble> {
    let (_, archive, _) = open_7z(path, secret)?;
    let is_locked = |block: &sevenz_rust2::Block| {
        block.coders.iter().any(|coder| coder.encoder_method_id() == sevenz_rust2::EncoderMethod::ID_AES256_SHA256)
    };
    let locked: Vec<_> = archive.blocks.iter().map(is_locked).collect();
    let listed = archive.files.iter().zip(&archive.stream_map.file_block_index).map(|(file, block)| {
        // Linux에서 만든 것은 위쪽 16비트에 그곳의 권한과 종류를 적는다.
        let marks = if file.has_windows_attributes { file.windows_attributes } else { 0 };
        let is_unix_link = marks & 0x8000 != 0 && marks >> 16 & 0o170_000 == 0o120_000;
        Listed {
            name: file.name.replace('\\', "/"),
            is_dir: file.is_directory,
            is_link: is_unix_link || marks & 0x400 != 0,
            is_locked: block.is_some_and(|block| locked.get(block) == Some(&true)),
            size: if file.has_stream { file.size } else { 0 },
            modified: file.has_last_modified_date.then(|| since_1601(file.last_modified_date.into())).flatten(),
            refused: file.is_anti_item.then_some("지우라는 표시만 있는 항목입니다"),
        }
    });
    Ok(listed.collect())
}

/// 100나노초로 센 시각. 라이브러리가 바꾸어 주는 것은 터무니없는 시각을 만나면 멈춘다.
pub fn since_1601(ticks: u64) -> Option<SystemTime> {
    /// 1601년부터 1970년까지
    const TO_1970: u64 = 116_444_736_000_000_000;
    let ticks = ticks.checked_sub(TO_1970)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::new(ticks / 10_000_000, (ticks % 10_000_000) as u32 * 100))
}

fn run_7z(path: &Path, secret: Option<&Secret>, wanted: &BTreeSet<usize>, pipe: &Pipe) -> Result<(), Trouble> {
    let (mut file, archive, password) = open_7z(path, secret)?;
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get() as u32);
    for block in 0..archive.blocks.len() {
        let inside = |at: &usize| archive.stream_map.file_block_index.get(*at) == Some(&Some(block));
        let mut left: BTreeSet<_> = wanted.iter().copied().filter(inside).collect();
        let Some(last) = left.last().copied() else { continue };
        let mut at = archive.stream_map.block_first_file_index[block];
        let mut buffer = vec![0; 256 << 10];
        let decoder = sevenz_rust2::BlockDecoder::new(threads, block, &archive, &password, &mut file);
        let done = decoder.for_each_entries(&mut |_, data: &mut dyn Read| {
            let index = at;
            at += 1;
            let is_wanted = left.contains(&index);
            // 앞의 것이 끝까지 맞게 풀렸는지는 다음 것으로 넘어올 때 확인된다. 그래서 끝났다고 알리는 것은 이 뒤에 한다.
            let mut tap = if is_wanted { pipe.tap(index, false) } else { pipe.drain() };
            loop {
                let read = match data.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(error.into()),
                };
                tap.write_all(&buffer[..read])?;
            }
            if is_wanted {
                pipe.done(index, Ok(()));
                left.remove(&index);
            }
            Ok(index < last)
        });
        if pipe.is_over() {
            return Ok(());
        }
        // 덩어리 하나가 망가져도 다른 덩어리는 풀 수 있다.
        if let Err(error) = done {
            let trouble = Trouble::from(error);
            left.iter().for_each(|at| pipe.done(*at, Err(trouble.clone())));
        }
    }
    Ok(())
}

// ── rar ───────────────────────────────────────────────────────

/// 나눈 것이면 옆에 있는 나머지까지, 첫 번째 파일부터 차례대로 연다.
fn open_rar(path: &Path, secret: Option<&Secret>) -> Result<Vec<rars::Archive>, Trouble> {
    // 뒤가 잘렸어도 그 앞의 것은 풀 수 있다.
    let go_on = |_: &rars::ArchiveMember, _: &rars::Error| Ok(rars::ExtractionErrorAction::Continue);
    let options = rars::ArchiveReadOptions::with_optional_password(secret.map(|secret| secret.reveal().as_bytes()))
        .with_member_error_handler(&go_on);
    let open = |path: &Path| rars::ArchiveReader::read_path_with_options(path, options);
    let first = open(path)?;
    if !first.is_volume() {
        return Ok(vec![first]);
    }
    let set = rars::volume_name::find_set(path);
    let volumes = set.iter().map(|path| open(path)).collect::<Result<Vec<_>, _>>()?;
    // 옆에 있는 것만 찾아 주므로, 가운데 빠진 것이 없는지는 차례를 보고 안다.
    let numbers: Vec<_> = set.iter().map(|path| rars::volume_name::parse(path).and_then(|name| name.index)).collect();
    let has_gap = numbers.windows(2).any(|pair| matches!(pair, [Some(a), Some(b)] if a + 1 != *b));
    let is_whole = !has_gap
        && volumes.first().is_some_and(|volume| volume.is_first_volume() != Some(false))
        && volumes.last().is_some_and(|volume| volume.has_next_volume() != Some(true));
    if is_whole {
        Ok(volumes)
    } else {
        Err(Trouble::missing())
    }
}

fn members_of(volumes: &[rars::Archive]) -> Result<Vec<rars::ArchiveMember>, Trouble> {
    let mut members = rars::VolumeMembers::new();
    for volume in volumes {
        members.push(volume)?;
    }
    Ok(members.finish()?)
}

/// rar 4까지는 Linux의 링크를 권한에만 적어 둔다.
fn is_rar_link(member: &rars::ArchiveMember) -> bool {
    member.meta.attr_source() == rars::AttrSource::Unix && member.meta.file_attr & 0o170_000 == 0o120_000
}

fn list_rar(path: &Path, secret: Option<&Secret>) -> Result<Vec<Listed>, Trouble> {
    /// 크기를 모르고 만든 것에 적히는 값
    const UNKNOWN: u64 = u64::MAX;
    let volumes = open_rar(path, secret)?;
    let is_cut = volumes.iter().filter_map(rars::Archive::truncation).any(|cut| !cut.members_complete);
    let members = members_of(&volumes)?;
    let mut charset = Charset::default();
    let plain = |member: &&rars::ArchiveMember| !member.name_is_unicode();
    members.iter().filter(plain).for_each(|member| charset.see(&member.meta.name, false));
    let listed = members.iter().map(|member| {
        let meta = &member.meta;
        let link = match &member.detail {
            rars::ArchiveMemberDetail::Rar50Plus { redirection, .. } => {
                redirection.as_ref().map(|to| to.redirection_type)
            }
            _ => None,
        };
        // 4와 5는 같은 압축 파일에 든 다른 파일과 내용이 같다는 표시다.
        let is_same = matches!(link, Some(4 | 5));
        Listed {
            name: charset.read(&meta.name, member.name_is_unicode()),
            is_dir: meta.is_directory,
            is_link: link.is_some() && !is_same || is_rar_link(member),
            is_locked: meta.is_encrypted,
            size: if meta.unpacked_size == UNKNOWN { 0 } else { meta.unpacked_size },
            modified: meta.modification_time().and_then(|time| time.try_into().ok()),
            refused: match () {
                () if is_same => Some("같은 내용의 다른 파일을 가리키기만 해서 풀지 못했습니다"),
                () if meta.unpacked_size == UNKNOWN => Some("크기가 적혀 있지 않아 풀지 못했습니다"),
                () => None,
            },
        }
    });
    Ok(listed.chain(is_cut.then(|| Listed::rest("여기부터 손상되어 읽을 수 없습니다"))).collect())
}

fn run_rar(path: &Path, secret: Option<&Secret>, wanted: &BTreeSet<usize>, pipe: &Pipe) -> Result<(), Trouble> {
    let volumes = open_rar(path, secret)?;
    let options = rars::ArchiveReadOptions::with_optional_password(secret.map(|secret| secret.reveal().as_bytes()))
        .with_max_rar50_dictionary_bytes(memory())
        .with_solid_skip_budget(u64::MAX);
    let last = wanted.last().copied().unwrap_or(0);
    // 지금 풀고 있는 것
    let now = Cell::new(0);
    let is_done = |result: Result<(), rars::Error>| match result {
        _ if pipe.is_over() => Ok(()),
        result => result.map_err(Trouble::from),
    };
    if let [archive] = volumes.as_slice() {
        let mut next = 0;
        let decide = |_: &rars::ArchiveMember| {
            let at = next;
            next += 1;
            now.set(at);
            Ok(match () {
                () if at > last || pipe.is_over() => rars::ExtractionDecision::Stop,
                () if wanted.contains(&at) => rars::ExtractionDecision::Extract(Box::new(pipe.tap(at, true))),
                () => rars::ExtractionDecision::Skip,
            })
        };
        let failed = |_: &rars::ArchiveMember, error: &rars::Error| {
            pipe.done(now.get(), Err(error.into()));
            Ok(rars::ExtractionErrorAction::Continue)
        };
        return is_done(archive.extract_with_control_and_errors(options, decide, failed).map(|_| ()));
    }
    // 나눈 것은 고른 것만 건너뛰며 풀 수 없어, 나머지는 풀어서 버린다. 링크는 차례에서 빠진다.
    let members = members_of(&volumes)?;
    let turn = Mutex::new(Turn::new(&members));
    let open = |meta: &rars::ExtractedEntryMeta| -> rars::Result<Box<dyn Write>> {
        let at = turn.lock().open(&meta.name);
        Ok(Box::new(if wanted.contains(&at) { pipe.tap(at, true) } else { pipe.drain() }))
    };
    // 하나가 망가져도 나머지는 풀 수 있다.
    let failed = |member: &rars::ArchiveMember, error: &rars::Error| {
        let at = turn.lock().fail(&member.meta.name);
        if pipe.is_over() {
            return Ok(rars::ExtractionErrorAction::Abort);
        }
        pipe.done(at, Err(error.into()));
        Ok(rars::ExtractionErrorAction::Continue)
    };
    is_done(rars::extract_volumes_to_with_options(&volumes, options.with_member_error_handler(&failed), open))
}

/// 나눈 rar에서 지금 몇 번째 것을 푸는지. 라이브러리는 이름만 알려 준다.
struct Turn<'a> {
    /// 풀 차례대로 적은 번호와 이름
    order: Vec<(usize, &'a [u8])>,
    next: usize,
    now: Option<(usize, &'a [u8])>,
}

impl<'a> Turn<'a> {
    fn new(members: &'a [rars::ArchiveMember]) -> Self {
        let is_told = |(_, member): &(usize, &rars::ArchiveMember)| !member.meta.is_redirection && !is_rar_link(member);
        let order =
            members.iter().enumerate().filter(is_told).map(|(at, member)| (at, &member.meta.name[..])).collect();
        Self { order, next: 0, now: None }
    }

    /// 다음에 풀 것. 열지도 못하고 지나간 것이 있으면 건너뛰어, 이름이 같은 데로 간다.
    fn open(&mut self, name: &[u8]) -> usize {
        let left = &self.order[self.next.min(self.order.len())..];
        let skipped = left.iter().position(|(_, one)| *one == name).unwrap_or(0);
        self.now = left.get(skipped).copied();
        self.next += skipped + 1;
        self.now.map_or(usize::MAX, |(at, _)| at)
    }

    /// 풀지 못한 것. 열다가 만 것이 아니면 열지도 못한 다음 것이다.
    fn fail(&mut self, name: &[u8]) -> usize {
        match self.now.take() {
            Some((at, one)) if one == name => at,
            _ => self.open(name),
        }
    }
}

// ── alz와 egg ─────────────────────────────────────────────────

fn list_alz(path: &Path) -> Result<Vec<Listed>, Trouble> {
    let archive = unalz::AlzArchive::open(path)?;
    let listed = archive.entries().iter().map(|entry| Listed {
        name: entry.file_name.replace('\\', "/"),
        is_dir: entry.is_directory(),
        is_locked: entry.is_encrypted(),
        size: entry.uncompressed_size,
        modified: entry.modified_time(),
        ..Listed::default()
    });
    // `자료.a00`부터의 나머지가 옆에 없는 것인지, 받다가 끊긴 것인지는 적혀 있지 않다.
    let rest = || Listed::rest("여기부터 잘렸거나, 나눈 압축 파일 가운데 없는 것이 있습니다");
    Ok(listed.chain(archive.is_truncated().then(rest)).collect())
}

fn run_alz(path: &Path, secret: Option<&Secret>, wanted: &BTreeSet<usize>, pipe: &Pipe) -> Result<(), Trouble> {
    let mut archive = unalz::AlzArchive::open(path)?;
    for at in wanted {
        let done = archive.extract_to(*at, &mut pipe.tap(*at, false), secret.map(Secret::reveal));
        if pipe.is_over() {
            break;
        }
        pipe.done(*at, done.map_err(Trouble::from));
    }
    Ok(())
}

fn list_egg(path: &Path) -> Result<Vec<Listed>, Trouble> {
    let archive = unegg::EggArchive::open_path(path)?;
    let listed = archive.entries().iter().map(|entry| Listed {
        name: entry.file_name.clone(),
        is_dir: entry.is_directory(),
        is_locked: entry.is_encrypted(),
        size: entry.uncompressed_size,
        modified: entry.modified_time(),
        ..Listed::default()
    });
    Ok(listed.collect())
}

fn run_egg(path: &Path, secret: Option<&Secret>, wanted: &BTreeSet<usize>, pipe: &Pipe) -> Result<(), Trouble> {
    let mut archive = unegg::EggArchive::open_path(path)?;
    let secret = secret.map(Secret::reveal);
    if !archive.is_solid() {
        for at in wanted {
            let done = archive.extract_to(*at, &mut pipe.tap(*at, false), secret);
            if pipe.is_over() {
                break;
            }
            pipe.done(*at, done.map_err(Trouble::from));
        }
        return Ok(());
    }
    // 이어 붙여 누른 것은 처음부터 끝까지 한 번에 푼다. 폴더는 차례에서 빠진다.
    let files: Vec<_> = (0..archive.len()).filter(|at| !archive.entries()[*at].is_directory()).collect();
    let mut order = files.into_iter();
    let before = Cell::new(None);
    let done = archive.extract_with(secret, |_| {
        if let Some(at) = before.take() {
            pipe.done(at, Ok(()));
        }
        let at = order.next().filter(|at| wanted.contains(at));
        before.set(at);
        Ok(Some(Box::new(at.map_or_else(|| pipe.drain(), |at| pipe.tap(at, false)))))
    });
    match done {
        _ if pipe.is_over() => Ok(()),
        Ok(()) => {
            before.take().into_iter().for_each(|at| pipe.done(at, Ok(())));
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}
