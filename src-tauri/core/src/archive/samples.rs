//! 시험에 쓰는 압축 파일. 7z와 rar는 라이브러리로, alz와 egg는 만들어 주는 것이 없어 한 바이트씩 적어 만든다.

use crate::platform;
use std::{io::Cursor, time::SystemTime};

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
    let time = (year - 1980) << 25 | month << 21 | day << 16 | hour << 11 | minute << 5 | second / 2;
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
    ]
}
