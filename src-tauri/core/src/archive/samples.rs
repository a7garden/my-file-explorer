//! 시험에 쓰는 압축 파일. 7z와 rar는 라이브러리로, 나머지는 다른 프로그램이 만든 것처럼 한 바이트씩 적어 만든다.

use crate::platform;
use std::{
    io::{Cursor, Write},
    time::SystemTime,
};

/// 2024-05-03 14:13:20
pub const TIME: [u16; 6] = [2024, 5, 3, 14, 13, 20];

pub fn time() -> SystemTime {
    platform::from_local(TIME).unwrap()
}

/// 1601년부터 100나노초씩 센 것
fn ticks() -> u64 {
    let since = time().duration_since(SystemTime::UNIX_EPOCH).unwrap();
    (since.as_secs() + 11_644_473_600) * 10_000_000
}

/// 이름과 내용. 이름이 `/`로 끝나면 폴더다.
pub type Item<'a> = (&'a str, &'a [u8]);

/// 만드는 방법
#[derive(Debug, Clone, Copy, Default)]
pub struct How<'a> {
    /// 여러 파일을 이어 붙여 누른다
    pub is_solid: bool,
    pub password: Option<&'a str>,
    /// 이름까지 잠근다
    pub hides_names: bool,
}

pub fn seven_z(items: &[Item], how: How) -> Vec<u8> {
    use sevenz_rust2::{encoder_options::AesEncoderOptions, ArchiveEntry, ArchiveWriter, EncoderMethod, SourceReader};
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    if let Some(password) = how.password {
        let mut lock = AesEncoderOptions::new(password.into());
        // 원래대로 하면 비밀번호를 한 번 맞춰 볼 때마다 오래 걸린다.
        lock.num_cycles_power = 6;
        writer.set_content_methods(vec![lock.into(), EncoderMethod::LZMA2.into()]);
    }
    writer.set_encrypt_header(how.hides_names);
    let entry = |name: &str| {
        let mut entry = match name.strip_suffix('/') {
            Some(name) => ArchiveEntry::new_directory(name),
            None => ArchiveEntry::new_file(name),
        };
        entry.has_last_modified_date = true;
        entry.last_modified_date = ticks().into();
        entry
    };
    let (full, empty): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|(_, data)| !data.is_empty());
    if how.is_solid {
        let entries = full.iter().map(|(name, _)| entry(name)).collect();
        let readers = full.iter().map(|(_, data)| SourceReader::new(*data)).collect();
        writer.push_archive_entries(entries, readers).unwrap();
    } else {
        for (name, data) in full {
            writer.push_archive_entry(entry(name), Some(*data)).unwrap();
        }
    }
    for (name, _) in empty {
        writer.push_archive_entry::<&[u8]>(entry(name), None).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn rar_with(items: &[Item], how: How) -> rars::Builder {
    let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50)
        .solid(how.is_solid)
        .password(how.password.map(|password| password.as_bytes().to_vec()))
        .header_encryption(how.hides_names);
    let time = || Some(time().try_into().unwrap());
    for (name, data) in items {
        match name.strip_suffix('/') {
            Some(name) => builder.add_directory(name.into(), time(), None).unwrap(),
            None => builder.add_bytes((*name).into(), data.to_vec(), time(), None).unwrap(),
        }
    }
    builder
}

pub fn rar(items: &[Item], how: How) -> Vec<u8> {
    rar_with(items, how).to_bytes().unwrap()
}

/// `size`씩 나눈 rar
pub fn rar_parts(items: &[Item], how: How, size: usize) -> Vec<Vec<u8>> {
    rar_with(items, how).volume_size(Some(size)).build_volumes(None).unwrap()
}

/// 누르지 않은 alz. 이름은 한글 Windows의 옛 글자로 적는다.
pub fn alz(items: &[Item]) -> Vec<u8> {
    let [year, month, day, hour, minute, second] = TIME.map(u32::from);
    let time = ((year - 1980) << 25) | (month << 21) | (day << 16) | (hour << 11) | (minute << 5) | (second / 2);
    let mut out = b"ALZ\x01\x0A\0\0\0".to_vec();
    for (name, data) in items {
        let is_dir = name.ends_with('/');
        let name = encoding_rs::EUC_KR.encode(name.trim_end_matches('/')).0;
        out.extend(b"BLZ\x01");
        out.extend((name.len() as u16).to_le_bytes());
        out.push(if is_dir { 0x10 } else { 0x20 });
        out.extend(time.to_le_bytes());
        // 크기를 몇 바이트로 적는지. 폴더에는 크기가 없다
        out.extend([if is_dir { 0 } else { 0x40 }, 0]);
        if !is_dir {
            out.extend([0, 0]);
            out.extend(crc32fast::hash(data).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
        }
        out.extend(&*name);
        out.extend(*data);
    }
    out.extend(b"CLZ\x01");
    out.extend([0; 12]);
    out.extend(b"CLZ\x02");
    out
}

/// 누르지 않은 egg
pub fn egg(items: &[Item], is_solid: bool) -> Vec<u8> {
    const END: [u8; 4] = 0x08E2_8222_u32.to_le_bytes();
    let mut out = [&0x4147_4745_u32.to_le_bytes()[..], &0x0100_u16.to_le_bytes(), &[1, 2, 3, 4], &[0; 4]].concat();
    if is_solid {
        out.extend(0x24E5_A060_u32.to_le_bytes());
        out.extend([0, 0, 0]);
    }
    out.extend(END);
    for (at, (name, data)) in items.iter().enumerate() {
        let (is_dir, name) = (name.ends_with('/'), name.trim_end_matches('/').as_bytes());
        out.extend(0x0A85_90E3_u32.to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        out.extend((data.len() as u64).to_le_bytes());
        out.extend(0x0A85_91AC_u32.to_le_bytes());
        out.push(0);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name);
        out.extend(0x2C86_950B_u32.to_le_bytes());
        out.push(0);
        out.extend(9_u16.to_le_bytes());
        out.extend(ticks().to_le_bytes());
        out.push(if is_dir { 0x80 } else { 0 });
        out.extend(END);
        if !data.is_empty() {
            out.extend(0x02B5_0C13_u32.to_le_bytes());
            out.extend([0, 0]);
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(crc32fast::hash(data).to_le_bytes());
            out.extend(END);
            out.extend(*data);
        }
    }
    out.extend(END);
    out
}

/// tar에 적는 앞머리. `kind`는 종류를 나타내는 글자다.
pub fn tar_head(name: &[u8], size: u64, kind: u8) -> [u8; 512] {
    let mut head = [0; 512];
    let mut put = |at: usize, text: &[u8]| head[at..at + text.len()].copy_from_slice(text);
    put(0, &name[..name.len().min(100)]);
    put(100, b"0000644\0");
    if size < 1 << 33 {
        put(124, format!("{size:011o}\0").as_bytes());
    } else {
        put(124, &[&[0x80, 0, 0, 0][..], &size.to_be_bytes()].concat());
    }
    let since = time().duration_since(SystemTime::UNIX_EPOCH).unwrap();
    put(136, format!("{:011o}\0", since.as_secs()).as_bytes());
    put(156, &[kind]);
    put(257, b"ustar\x0000");
    sealed(head)
}

/// 앞머리를 고친 다음에 더한 값을 다시 적는다.
pub fn sealed(mut head: [u8; 512]) -> [u8; 512] {
    head[148..156].fill(b' ');
    let sum: u32 = head.iter().map(|byte| u32::from(*byte)).sum();
    head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    head
}

/// 앞머리와 내용. 자리가 남으면 채운다.
pub fn tar_item(head: [u8; 512], data: &[u8]) -> Vec<u8> {
    let pad = data.len().wrapping_neg() % 512;
    [&head[..], data, &vec![0; pad]].concat()
}

pub fn tar(items: &[Item]) -> Vec<u8> {
    let of = |(name, data): &Item| {
        let kind = if name.ends_with('/') { b'5' } else { b'0' };
        tar_item(tar_head(name.as_bytes(), data.len() as u64, kind), data)
    };
    [items.iter().flat_map(of).collect(), vec![0; 1024]].concat()
}

pub fn gz(data: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

pub fn bz2(data: &[u8]) -> Vec<u8> {
    let mut out = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

pub fn xz(data: &[u8]) -> Vec<u8> {
    let options = lzma_rust2::XzOptions::with_preset(1);
    let mut out = lzma_rust2::XzWriter::new(Vec::new(), options).unwrap();
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

/// zip이 스스로 나눈 것. `cuts`에서 자르고, 목록에는 몇 번째 파일의 어디인지를 적는다. `is_wide`면 4GB가 넘을 때처럼
/// 자리와 크기를 따로 적는다.
pub fn spanned(whole: &[u8], cuts: &[usize], is_wide: bool) -> Vec<Vec<u8>> {
    let at32 = |data: &[u8], at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let at16 = |data: &[u8], at: usize| usize::from(u16::from_le_bytes(data[at..at + 2].try_into().unwrap()));
    let place = |at: usize| {
        let disk = cuts.iter().filter(|cut| **cut <= at).count();
        (disk as u32, (at - if disk > 0 { cuts[disk - 1] } else { 0 }) as u32)
    };
    let end = whole.len() - 22;
    let from = at32(whole, end + 16) as usize;
    // 맨 앞에는 나누었다는 표시가 붙어서 모두 네 칸씩 밀린다.
    let mut out = [b"PK\x07\x08", &whole[..from]].concat();
    let (list_at, mut at, mut count) = (out.len(), from, 0u64);
    while at < end {
        let mut head = whole[at..at + 46].to_vec();
        let next = at + 46 + at16(&head, 28) + at16(&head, 30) + at16(&head, 32);
        let (disk, inside) = place(at32(&head, 42) as usize + 4);
        let mut extra = Vec::new();
        if is_wide {
            let sizes = [24, 20].map(|at| u64::from(at32(&head, at)));
            extra.extend([1, 0, 28, 0]);
            [sizes[0], sizes[1], inside.into()].iter().for_each(|value| extra.extend(value.to_le_bytes()));
            extra.extend(disk.to_le_bytes());
            head[20..28].fill(0xFF);
            let length = (at16(&head, 30) + extra.len()) as u16;
            head[30..32].copy_from_slice(&length.to_le_bytes());
        }
        let (disk, inside) = if is_wide { (0xFFFF, u32::MAX) } else { (disk as u16, inside) };
        head[34..36].copy_from_slice(&disk.to_le_bytes());
        head[42..46].copy_from_slice(&inside.to_le_bytes());
        let name = at + 46 + at16(&whole[at..], 28);
        out.extend([&head[..], &whole[at + 46..name], &extra, &whole[name..next]].concat());
        (at, count) = (next, count + 1);
    }
    let (length, last) = ((out.len() - list_at) as u64, cuts.len() as u32);
    let (disk, inside) = place(list_at);
    let mut tail = whole[end..].to_vec();
    tail[4..6].copy_from_slice(&(last as u16).to_le_bytes());
    tail[6..8].copy_from_slice(&(disk as u16).to_le_bytes());
    tail[12..16].copy_from_slice(&(length as u32).to_le_bytes());
    tail[16..20].copy_from_slice(&inside.to_le_bytes());
    if is_wide {
        let (end_disk, end_inside) = place(out.len());
        out.extend([&b"PK\x06\x06"[..], &44u64.to_le_bytes(), &[45, 0, 45, 0]].concat());
        [last, disk].iter().for_each(|value| out.extend(value.to_le_bytes()));
        [count, count, length, inside.into()].iter().for_each(|value| out.extend(value.to_le_bytes()));
        out.extend([&b"PK\x06\x07"[..], &end_disk.to_le_bytes(), &u64::from(end_inside).to_le_bytes()].concat());
        out.extend((last + 1).to_le_bytes());
        tail[8..20].fill(0xFF);
    }
    out.extend(tail);
    let ends = cuts.iter().copied().chain([out.len()]);
    [0].iter().chain(cuts).zip(ends).map(|(from, to)| out[*from..to].to_vec()).collect()
}

/// 모든 형식으로 만든 것. 앞은 붙일 이름이다.
pub fn every(items: &[Item]) -> Vec<(&'static str, Vec<u8>)> {
    let solid = How { is_solid: true, ..How::default() };
    vec![
        ("낱낱.7z", seven_z(items, How::default())),
        ("이은 것.7z", seven_z(items, solid)),
        ("낱낱.rar", rar(items, How::default())),
        ("이은 것.rar", rar(items, solid)),
        ("묶음.alz", alz(items)),
        ("낱낱.egg", egg(items, false)),
        ("이은 것.egg", egg(items, true)),
        ("그대로.tar", tar(items)),
        ("묶음.tar.gz", gz(&tar(items))),
        ("묶음.tbz2", bz2(&tar(items))),
        ("묶음.tar.xz", xz(&tar(items))),
    ]
}
