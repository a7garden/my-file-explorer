//! 여러 개로 나눈 압축 파일을 이어 붙여 하나처럼 읽는다.
//!
//! 나누는 방법은 둘이다. `자료.zip.001`은 아무 데서나 자른 것이라 이어 붙이기만 하면 된다. `자료.z01`과 `자료.zip`은 zip이
//! 스스로 나눈 것이라, 맨 뒤의 목록에 자리가 ‘몇 번째 파일의 어디’로 적혀 있다. 그래서 목록까지 고쳐 적어야 한다.

use super::{
    formats::Trouble,
    names::{numbered, spanned},
};
use crate::paths;
use std::{
    borrow::Cow,
    collections::HashSet,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// 이어 붙인 파일. 나누지 않은 것은 조각이 하나다.
pub struct Joined {
    pieces: Vec<Piece>,
    size: u64,
    /// 여기부터는 파일이 아니라 고쳐 적은 목록이다
    tail_at: u64,
    tail: Vec<u8>,
    /// 다음에 읽을 자리
    at: u64,
    /// 열어 둔 조각과, 그 파일이 가 있는 자리
    now: Option<(usize, File, u64)>,
}

struct Piece {
    path: PathBuf,
    /// 이어 붙인 것에서 시작하는 자리
    from: u64,
    size: u64,
}

/// zip의 맨 뒤에 있는 목록
struct List {
    at: u64,
    length: u64,
    /// 몇 개가 들었다고 적혀 있는지
    told: u64,
    /// 적힌 자리들이 이만큼 밀려 있다. 스스로 풀리는 압축 파일처럼 앞에 다른 것이 붙은 것이 그렇다
    ahead: u64,
}

impl Joined {
    /// 연다. 나눈 것이면 옆에 있는 나머지까지 찾는다.
    pub fn open(path: &Path) -> Result<Self, Trouble> {
        let name = paths::file_name(path);
        if let Some((stem, _)) = numbered(&name) {
            return Self::of(set(path, stem)?);
        }
        if spanned(&name).is_some() {
            let last = beside(path, "zip").ok_or_else(Trouble::missing)?;
            return Self::merged(&last)?.ok_or(Trouble::Damaged);
        }
        if paths::split_name(&name, false).1.eq_ignore_ascii_case(".zip") {
            if let Some(merged) = Self::merged(path)? {
                return Ok(merged);
            }
        }
        Self::of(vec![path.to_path_buf()])
    }

    fn of(list: Vec<PathBuf>) -> Result<Self, Trouble> {
        let mut size = 0;
        let mut pieces = Vec::new();
        for path in list {
            let length = path.metadata().map_err(|error| Trouble::io(&error))?.len();
            pieces.push(Piece { path, from: size, size: length });
            size += length;
        }
        // 열 수 없는 파일이면 여기서 안다.
        let first = File::open(&pieces[0].path).map_err(|error| Trouble::io(&error))?;
        Ok(Self { pieces, size, tail_at: size, tail: Vec::new(), at: 0, now: Some((0, first, 0)) })
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn is_split(&self) -> bool {
        self.pieces.len() > 1
    }

    /// 뒷부분이 옆에 없는 것일 수도 있는지. 마지막 조각은 보통 앞의 것보다 작다.
    pub fn may_lack(&self) -> bool {
        let of = |piece: &Piece| numbered(&paths::file_name(&piece.path)).is_some();
        matches!((self.pieces.first(), self.pieces.last()), (Some(a), Some(b)) if of(a) && b.size >= a.size)
    }

    fn read_at(&mut self, at: u64, length: u64) -> Result<Vec<u8>, Trouble> {
        if at.checked_add(length).is_none_or(|end| end > self.size) {
            return Err(Trouble::Damaged);
        }
        let mut data = Vec::new();
        data.try_reserve_exact(length as usize).map_err(|_| Trouble::heavy())?;
        self.at = at;
        self.by_ref().take(length).read_to_end(&mut data).map_err(|error| Trouble::io(&error))?;
        if data.len() as u64 == length {
            Ok(data)
        } else {
            Err(Trouble::Damaged)
        }
    }

    /// 그 자리에 `mark`가 있는지
    fn has(&mut self, at: u64, mark: &[u8]) -> Result<bool, Trouble> {
        let is_inside = at.checked_add(mark.len() as u64).is_some_and(|end| end <= self.size);
        Ok(is_inside && self.read_at(at, mark.len() as u64)? == mark)
    }

    /// zip의 목록이 있는 자리. 찾지 못하면 `None`이고, 뒷부분이 잘린 것이면 알린다.
    ///
    /// 잘린 zip의 끝에는 안에 든 다른 zip의 목록이 남아 있기도 하다. 처음부터 zip인데 목록이 적힌 자리에 있지 않은 것이 그렇다.
    fn list(&mut self) -> Result<Option<List>, Trouble> {
        let Some((mut stop, end)) = self.end()? else { return Ok(None) };
        let [mut told, mut length, mut from] =
            [u16_at(&end, 10).into(), u32_at(&end, 12).into(), u32_at(&end, 16).into()];
        if let Some(mark_at) = stop.checked_sub(20) {
            let mark = self.read_at(mark_at, 20)?;
            // 앞에 다른 것이 붙었으면 적힌 자리에 없다. 보통은 바로 앞에 있다.
            for at in [Some(u64_at(&mark, 8)), mark_at.checked_sub(56)].into_iter().flatten() {
                if mark.starts_with(END64_AT) && self.has(at, END64)? {
                    let wide = self.read_at(at, 56)?;
                    [told, length, from] = [32, 40, 48].map(|at| u64_at(&wide, at));
                    stop = at;
                    break;
                }
            }
        }
        // 목록은 끝에 붙어 있다. 길이가 잘못 적힌 것도 있어, 없으면 적힌 자리를 본다.
        let near = stop.checked_sub(length).filter(|near| *near >= from);
        let at = match near {
            Some(near) if length == 0 || self.has(near, ENTRY)? => Some(near),
            _ if self.has(from, ENTRY)? => Some(from),
            _ => None,
        };
        // 4GB가 넘는데도 따로 적지 않고, 넘친 만큼을 떼고 적는 프로그램이 있다.
        if at.is_none_or(|at| (at - from) % (1 << 32) != 0) && self.has(0, HEAD)? {
            return Err(if self.may_lack() { Trouble::missing() } else { Trouble::Damaged });
        }
        Ok(at.map(|at| List { at, length: length.min(stop.saturating_sub(at)), told, ahead: at - from }))
    }

    /// 나누지 않은 zip의 목록에 적힌 것. `most`보다 길면 읽지 않는다.
    pub fn listed(&mut self, most: u64) -> Result<Option<Vec<u8>>, Trouble> {
        let list = self.list()?.filter(|list| list.length <= most);
        list.map(|list| self.read_at(list.at, list.length)).transpose()
    }

    /// 그대로 읽으면 빠지는 것이 있는 zip이면 목록을 고쳐 적는다. 라이브러리는 이름이 같은 것을 하나로 보고, 적힌 수만큼만
    /// 읽는다. 그 수는 65,535까지만 적을 수 있어서, 넘으면 처음부터 다시 세는 프로그램이 있다.
    pub fn mend(&mut self) -> Result<(), Trouble> {
        // 스스로 나눈 것은 이어 붙일 때 이미 고쳐 적었다.
        if !self.tail.is_empty() {
            return Ok(());
        }
        let Some(List { at, length, told, ahead }) = self.list()? else { return Ok(()) };
        let old = self.read_at(at, length)?;
        let (mut names, mut count, mut rest) = (HashSet::new(), 0u64, &old[..]);
        while let Some((entry, name, extra)) = first(rest) {
            names.insert(called(entry, name, extra).0);
            rest = &rest[entry.len()..];
            count += 1;
        }
        // 망가진 목록은 고치지 않는다. 라이브러리가 읽어 보고 알린다.
        let is_same = count == told && names.len() as u64 == count;
        if is_same || count < told || !is_end(rest) {
            return Ok(());
        }
        self.rewrite(self.size, &old, &|_, at| at.checked_add(ahead).ok_or(Trouble::Damaged))
    }

    /// zip이 스스로 나눈 것이면 하나로 이어 붙인다. `path`는 마지막 조각이고, 나눈 것이 아니면 `None`이다.
    fn merged(path: &Path) -> Result<Option<Self>, Trouble> {
        let mut last = Self::of(vec![path.to_path_buf()])?;
        let Some((end_at, end)) = last.end()? else { return Ok(None) };
        let mut disk = u32::from(u16_at(&end, 4));
        if disk == 0xFFFF && end_at >= 20 {
            let wide = last.read_at(end_at - 20, 20)?;
            if wide.starts_with(END64_AT) {
                disk = u32_at(&wide, 16).saturating_sub(1);
            }
        }
        if disk == 0 {
            return Ok(None);
        }
        let mut list = Vec::new();
        for number in 1..=disk {
            list.push(beside(path, &format!("z{number:02}")).ok_or_else(Trouble::missing)?);
        }
        list.push(path.to_path_buf());
        let mut whole = Self::of(list)?;
        whole.settle(end_at, &end)?;
        Ok(Some(whole))
    }

    /// zip의 맨 끝에 적힌 것과 그 자리. 뒤에는 설명이 붙을 수 있다.
    fn end(&mut self) -> Result<Option<(u64, Vec<u8>)>, Trouble> {
        for room in [END_SIZE, END_SIZE + 0xFFFF] {
            let from = self.size.saturating_sub(room);
            let data = self.read_at(from, self.size - from)?;
            let fits = |at: &usize| {
                let Some(end) = data.get(*at..at + END_SIZE as usize) else { return false };
                end.starts_with(END) && at + end.len() + usize::from(u16_at(end, 20)) <= data.len()
            };
            if let Some(at) = (0..data.len()).rev().find(fits) {
                return Ok(Some((from + at as u64, data[at..at + END_SIZE as usize].to_vec())));
            }
        }
        Ok(None)
    }

    /// 목록에 적힌 자리를 이어 붙였을 때의 자리로 고친다. `end_at`은 마지막 조각에서 `end`가 있는 자리다.
    fn settle(&mut self, end_at: u64, end: &[u8]) -> Result<(), Trouble> {
        let starts: Vec<u64> = self.pieces.iter().map(|piece| piece.from).collect();
        let place = |disk: u32, at: u64| {
            starts.get(disk as usize).and_then(|from| from.checked_add(at)).ok_or(Trouble::Damaged)
        };
        let (mut disk, mut length, mut from) = (u16_at(end, 6).into(), u32_at(end, 12).into(), u32_at(end, 16).into());
        let end_at = starts.last().copied().unwrap_or(0) + end_at;
        if let Some(wide) = end_at.checked_sub(20).map(|at| self.read_at(at, 20)).transpose()? {
            // 크거나 항목이 많으면 목록의 자리를 따로 적어 둔다.
            if wide.starts_with(END64_AT) {
                let wide = self.read_at(place(u32_at(&wide, 4), u64_at(&wide, 8))?, 56)?;
                if !wide.starts_with(END64) {
                    return Err(Trouble::Damaged);
                }
                (disk, length, from) = (u32_at(&wide, 20), u64_at(&wide, 40), u64_at(&wide, 48));
            }
        }
        let from = place(disk, from)?;
        let old = self.read_at(from, length)?;
        self.rewrite(from, &old, &place)
    }

    /// 목록 `old`를 고쳐 적어 `from`에 놓는다. 거기부터는 파일에 적힌 것을 읽지 않는다.
    fn rewrite(
        &mut self,
        from: u64,
        old: &[u8],
        place: &dyn Fn(u32, u64) -> Result<u64, Trouble>,
    ) -> Result<(), Trouble> {
        let (mut list, mut count, mut rest) = (Vec::with_capacity(old.len()), 0u64, old);
        let mut names = HashSet::new();
        while let Some((entry, name, extra)) = first(rest) {
            // 라이브러리는 이름이 같은 것을 하나로 본다. 뒤의 것에는 차례를 붙여 두고, 이름을 읽을 때 뗀다.
            let (name_now, is_wide) = called(entry, name, extra);
            let again = [&name_now[..], TWICE, count.to_string().as_bytes()].concat();
            let new = (!names.insert(name_now)).then_some((again, is_wide));
            settle_entry(entry, name, extra, new, place, &mut list)?;
            rest = &rest[entry.len()..];
            count += 1;
        }
        if !is_end(rest) {
            return Err(Trouble::Damaged);
        }
        let (length, end64_at) = (list.len() as u64, from + list.len() as u64);
        // 크지 않아도 큰 것처럼 적으면 한 가지로 끝난다.
        list.extend([END64, &44u64.to_le_bytes(), &[45, 0, 45, 0], &[0; 8]].concat());
        [count, count, length, from].iter().for_each(|value| list.extend(value.to_le_bytes()));
        list.extend([END64_AT, &[0; 4], &end64_at.to_le_bytes(), &1u32.to_le_bytes()].concat());
        let (few, short, near) = (count.min(0xFFFF) as u16, narrow(length), narrow(from));
        list.extend([END, &[0; 4], &few.to_le_bytes(), &few.to_le_bytes()].concat());
        list.extend([&short.to_le_bytes()[..], &near.to_le_bytes(), &[0; 2]].concat());
        self.tail_at = from;
        self.size = from + list.len() as u64;
        self.tail = list;
        self.at = 0;
        Ok(())
    }
}

/// 압축한 것 하나하나의 앞머리. 보통의 zip은 이것으로 시작한다
const HEAD: &[u8] = b"PK\x03\x04";
const ENTRY: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
const END_SIZE: u64 = 22;
const END64: &[u8] = b"PK\x06\x06";
const END64_AT: &[u8] = b"PK\x06\x07";
/// 여기에 다 적지 못해 뒤에 따로 적었다는 표시
const FULL: u32 = u32::MAX;
/// 이름이 같은 것이 앞에 있을 때 이름 뒤에 붙이는 표시. 그 뒤에 차례를 적는다
const TWICE: &[u8] = b"\0#";

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from(u16_at(data, at)) | u32::from(u16_at(data, at + 2)) << 16
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from(u32_at(data, at)) | u64::from(u32_at(data, at + 4)) << 32
}

fn narrow(value: u64) -> u32 {
    value.min(FULL.into()) as u32
}

/// 목록의 맨 앞에 적힌 것 하나와, 그 이름과 덧붙인 것의 길이
fn first(list: &[u8]) -> Option<(&[u8], usize, usize)> {
    let lengths = list.get(28..34).filter(|_| list.starts_with(ENTRY))?;
    let [name, extra, comment] = [0, 2, 4].map(|at| usize::from(u16_at(lengths, at)));
    Some((list.get(..46 + name + extra + comment)?, name, extra))
}

/// 목록을 끝까지 다 읽었는지. 뒤에는 서명만 올 수 있다.
fn is_end(rest: &[u8]) -> bool {
    rest.is_empty() || rest.starts_with(b"PK\x05\x05")
}

/// 라이브러리가 쓰는 이름과, UTF-8로 한 번 더 적어 둔 것을 쓰는지. 그것은 원래 이름과 짝이 맞을 때만 쓴다.
fn called(entry: &[u8], name: usize, extra: usize) -> (Cow<'_, [u8]>, bool) {
    let (name, rest) = entry[46..].split_at(name);
    let mut extra = &rest[..extra];
    let mut found = (name.into(), false);
    while extra.len() >= 4 {
        let length = 4 + usize::from(u16_at(extra, 2));
        let Some(field) = extra.get(..length) else { break };
        extra = &extra[length..];
        let is_pair = u16_at(field, 0) == 0x7075 && length > 9 && u32_at(field, 5) == crc32fast::hash(name);
        if is_pair && std::str::from_utf8(&field[9..]).is_ok() {
            found = (field[9..].into(), true);
        }
    }
    found
}

/// 이름이 같은 것에 붙여 둔 차례를 뗀다.
pub fn plain(name: &[u8]) -> &[u8] {
    let digits = name.iter().rev().take_while(|byte| byte.is_ascii_digit()).count();
    name[..name.len() - digits].strip_suffix(TWICE).unwrap_or(name)
}

/// 목록에 적힌 것 하나를 고쳐 `out`에 적는다. `new`는 새로 적을 이름과, 그것이 UTF-8인지이다.
fn settle_entry(
    entry: &[u8],
    name: usize,
    extra: usize,
    new: Option<(Vec<u8>, bool)>,
    place: &dyn Fn(u32, u64) -> Result<u64, Trouble>,
    out: &mut Vec<u8>,
) -> Result<(), Trouble> {
    let (head, rest) = entry.split_at(46);
    let (name, rest) = rest.split_at(name);
    let (mut extra, comment) = rest.split_at(extra);
    let (mut flags, mut name) = (u16_at(head, 8), Cow::from(name));
    if let Some((new, is_utf8)) = new {
        (flags, name) = (flags | if is_utf8 { 0x800 } else { 0 }, new.into());
    }
    let [packed, size, at] = [20, 24, 42].map(|at| u64::from(u32_at(head, at)));
    let (mut packed, mut size, mut at, mut disk) = (packed, size, at, u32::from(u16_at(head, 34)));
    let mut kept = Vec::new();
    while extra.len() >= 4 {
        let length = 4 + usize::from(u16_at(extra, 2));
        let Some(field) = extra.get(..length) else { break };
        extra = &extra[length..];
        if u16_at(field, 0) != 1 {
            kept.extend(field);
            continue;
        }
        let mut wide = &field[4..];
        // 앞에 다 적지 못한 것만 이 차례로 적혀 있다.
        for value in [&mut size, &mut packed, &mut at] {
            if *value == u64::from(FULL) && wide.len() >= 8 {
                *value = u64_at(wide, 0);
                wide = &wide[8..];
            }
        }
        if disk == 0xFFFF && wide.len() >= 4 {
            disk = u32_at(wide, 0);
        }
    }
    let at = place(disk, at)?;
    let wide: Vec<u8> =
        [size, packed, at].into_iter().filter(|value| *value >= u64::from(FULL)).flat_map(u64::to_le_bytes).collect();
    if !wide.is_empty() {
        kept.splice(0..0, [&[1, 0, wide.len() as u8, 0], &wide[..]].concat());
    }
    out.extend(&head[..8]);
    out.extend(flags.to_le_bytes());
    out.extend(&head[10..20]);
    [packed, size].iter().for_each(|value| out.extend(narrow(*value).to_le_bytes()));
    for length in [name.len(), kept.len()] {
        out.extend(u16::try_from(length).map_err(|_| Trouble::Damaged)?.to_le_bytes());
    }
    out.extend(&head[32..34]);
    out.extend([0; 2]);
    out.extend(&head[36..42]);
    out.extend(narrow(at).to_le_bytes());
    out.extend([&name[..], &kept, comment].concat());
    Ok(())
}

/// 확장자만 다른 옆의 파일. 대문자로 적는 프로그램도 있다.
fn beside(path: &Path, ext: &str) -> Option<PathBuf> {
    [ext.to_string(), ext.to_uppercase()].iter().map(|ext| path.with_extension(ext)).find(|path| path.is_file())
}

/// `자료.zip.001`과 이름이 이어지는 것 모두. 가운데 빠진 것이 있으면 풀 수 없다.
fn set(path: &Path, stem: &str) -> Result<Vec<PathBuf>, Trouble> {
    let stem = stem.to_lowercase();
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    for item in paths::items(path.parent().unwrap_or(path)) {
        let name = item.file_name().to_string_lossy().to_lowercase();
        if let Some((_, number)) = numbered(&name).filter(|(one, _)| *one == stem) {
            found.push((number, item.path()));
        }
    }
    found.sort();
    // 0부터 세는 프로그램도 있다.
    let is_whole = found.first().is_some_and(|(number, _)| *number <= 1)
        && found.windows(2).all(|pair| pair[0].0 + 1 == pair[1].0);
    if is_whole {
        Ok(found.into_iter().map(|(_, path)| path).collect())
    } else {
        Err(Trouble::missing())
    }
}

impl Read for Joined {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.size || out.is_empty() {
            return Ok(0);
        }
        if let Some(inside) = self.at.checked_sub(self.tail_at) {
            let read = (&self.tail[inside as usize..]).read(out)?;
            self.at += read as u64;
            return Ok(read);
        }
        let nth = self.pieces.partition_point(|piece| piece.from <= self.at) - 1;
        let piece = &self.pieces[nth];
        let inside = self.at - piece.from;
        let (mut file, place) = match self.now.take() {
            Some((one, file, place)) if one == nth => (file, place),
            _ => (File::open(&piece.path)?, 0),
        };
        if place != inside {
            file.seek(SeekFrom::Start(inside))?;
        }
        let left = (piece.size - inside).min(self.tail_at - self.at);
        let most = out.len().min(left.try_into().unwrap_or(usize::MAX));
        let read = file.read(&mut out[..most])?;
        self.at += read as u64;
        self.now = Some((nth, file, inside + read as u64));
        Ok(read)
    }
}

impl Seek for Joined {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.size.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
