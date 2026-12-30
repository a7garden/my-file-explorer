//! FTP 서버가 글로 적어 준 폴더 목록을 읽는다.
//!
//! 새 서버는 정해진 모양(MLSD)으로, 오래된 서버는 유닉스의 `ls -l`이나 DOS의 `dir`처럼 적는다.

use super::{is_name, names::Names, Item};
use crate::{listing::millis, platform};
use std::time::SystemTime;

/// 1970년 1월 1일부터 센 날
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// `20260103142530`. 세계 표준시
pub fn from_utc(text: &str) -> Option<i64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (part(0, 4)?, part(4, 6)?, part(6, 8)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let seconds = part(8, 10)? * 3600 + part(10, 12)? * 60 + part(12, 14)?;
    Some((days(year, month, day) * 86_400 + seconds) * 1000)
}

pub fn utc_text(at: i64) -> String {
    let seconds = at.div_euclid(1000);
    let (day, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // 날수에서 해와 달을 거꾸로 찾는다.
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let moon = (5 * of_year + 2) / 153;
    let month = if moon < 10 { moon + 3 } else { moon - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let day = of_year - (153 * moon + 2) / 5 + 1;
    format!("{year:04}{month:02}{day:02}{:02}{:02}{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

pub fn read(text: &[u8], by_machine: bool, names: &Names) -> Vec<Item> {
    let now = platform::local_time(SystemTime::now()).unwrap_or([2026, 1, 1, 0, 0, 0]);
    let lines = text.split(|byte| *byte == b'\n').map(|line| line.strip_suffix(b"\r").unwrap_or(line));
    let read = |line: &[u8]| {
        let (item, name) = if by_machine { facts(line)? } else { unix(line, now).or_else(|| dos(line))? };
        let name = names.read(name);
        is_name(&name).then_some(Item { name, ..item })
    };
    lines.filter_map(read).collect()
}

/// `type=file;size=12;modify=20260103142530; 이름.txt`
pub fn facts(line: &[u8]) -> Option<(Item, &[u8])> {
    let line = line.strip_prefix(b" ").unwrap_or(line);
    let end = line.iter().position(|byte| *byte == b' ')?;
    let mut item = Item::folder("");
    item.is_dir = false;
    let mut is_known = false;
    for fact in std::str::from_utf8(&line[..end]).ok()?.split(';') {
        let Some((key, value)) = fact.split_once('=') else { continue };
        match key.to_ascii_lowercase().as_str() {
            "type" => {
                is_known = true;
                let kind = value.to_ascii_lowercase();
                match kind.as_str() {
                    "cdir" | "pdir" => return None,
                    "dir" => item.is_dir = true,
                    _ => item.is_link = kind.contains("link"),
                }
            }
            "size" => item.size = value.parse().unwrap_or(0),
            "modify" => item.modified = from_utc(value).unwrap_or(0),
            "perm" if !item.is_dir => item.read_only = !value.is_empty() && !value.contains(['w', 'a', 'W', 'A']),
            _ => {}
        }
    }
    is_known.then_some((item, &line[end + 1..]))
}

/// 빈칸으로 나눈 말과, 그 말이 끝나는 자리
fn words(line: &[u8]) -> Vec<(&str, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    for (at, byte) in line.iter().chain([&b' ']).enumerate() {
        if *byte == b' ' {
            // 사용자의 이름처럼 읽지 못해도 되는 말은 물음표로 둔다.
            if at > from {
                out.push((std::str::from_utf8(&line[from..at]).unwrap_or("?"), at));
            }
            from = at + 1;
        }
    }
    out
}

/// `Jan`이나 `1월`
fn month(word: &str) -> Option<u16> {
    const NAMES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let short = word.get(..3).unwrap_or(word).to_ascii_lowercase();
    if let Some(at) = NAMES.iter().position(|name| *name == short) {
        return Some(at as u16 + 1);
    }
    word.strip_suffix('월')?.parse().ok().filter(|month| (1..=12).contains(month))
}

fn clock(word: &str) -> Option<(u16, u16)> {
    let (hour, rest) = word.split_once(':')?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let (mut hour, minute): (u16, u16) = (hour.parse().ok()?, digits.parse().ok()?);
    match rest.to_ascii_lowercase().get(digits.len()..) {
        Some("pm") if hour < 12 => hour += 12,
        Some("am") if hour == 12 => hour = 0,
        _ => {}
    }
    (hour < 24 && minute < 60).then_some((hour, minute))
}

fn local(year: u16, month: u16, day: u16, (hour, minute): (u16, u16)) -> i64 {
    platform::from_local([year, month, day, hour, minute, 0]).map_or(0, |time| millis(Ok(time)))
}

/// `-rw-r--r--   1 minji users   1234 Jan 12 10:30 이름.txt`. 시각은 서버가 있는 곳의 것이라 이 컴퓨터와 같다고 본다.
fn unix(line: &[u8], now: [u16; 6]) -> Option<(Item, &[u8])> {
    let kind = *line.first().filter(|kind| b"-dlbcps".contains(kind))?;
    let words = words(line);
    let mode = words.first().map(|(mode, _)| *mode).filter(|mode| mode.len() >= 10)?;
    let mut found = None;
    for at in 2..words.len().saturating_sub(1) {
        let size = words[at - 1].0.parse::<u64>().ok();
        let after = |n: usize| words.get(at + n).map(|(word, _)| *word);
        // `2026-01-12 10:30`
        let iso: Vec<u16> = words[at].0.split('-').filter_map(|part| part.parse().ok()).collect();
        if let ([year, month, day], Some(time)) = (iso.as_slice(), after(1).and_then(clock)) {
            found = Some((at + 1, size, local(*year, *month, *day, time)));
            break;
        }
        let Some(month) = month(words[at].0) else { continue };
        let day = after(1).and_then(|day| day.trim_end_matches('일').parse::<u16>().ok()).filter(|day| *day <= 31);
        let (Some(day), Some(last)) = (day, after(2)) else { continue };
        let time = match (clock(last), last.parse()) {
            // 해를 적지 않은 것은 여섯 달 안의 것이다.
            (Some(time), _) => {
                let is_later = (month, day) > (now[1], now[2] + 1);
                local(now[0] - u16::from(is_later), month, day, time)
            }
            (None, Ok(year)) => local(year, month, day, (0, 0)),
            // 달처럼 보였을 뿐이다. `marketing 12 Jan`에서 앞의 것은 모둠의 이름이다.
            _ => continue,
        };
        found = Some((at + 2, size, time));
        break;
    }
    let (at, size, modified) = found?;
    let mut name = line.get(words[at].1 + 1..)?;
    if kind == b'l' {
        let arrow = name.windows(4).position(|part| part == b" -> ");
        name = &name[..arrow.unwrap_or(name.len())];
    }
    let read_only = kind == b'-' && !mode.contains('w');
    let item =
        Item { name: String::new(), is_dir: kind == b'd', is_link: kind == b'l', size: size?, modified, read_only };
    Some((item, name))
}

/// `01-12-26  10:30AM       <DIR>          이름`
fn dos(line: &[u8]) -> Option<(Item, &[u8])> {
    let words = words(line);
    let [(date, _), (time, _), (size, end), ..] = words.as_slice() else { return None };
    let parts: Vec<u16> = date.split(['-', '/']).filter_map(|part| part.parse().ok()).collect();
    let (year, month, day) = match parts.as_slice() {
        [year, month, day] if *year > 99 => (*year, *month, *day),
        [month, day, year] if *year > 99 => (*year, *month, *day),
        [month, day, year] => (if *year < 70 { 2000 + year } else { 1900 + year }, *month, *day),
        _ => return None,
    };
    let is_dir = size.eq_ignore_ascii_case("<dir>");
    let is_link = matches!(size.to_ascii_uppercase().as_str(), "<JUNCTION>" | "<SYMLINKD>" | "<SYMLINK>");
    let bytes = if is_dir || is_link { 0 } else { size.replace(',', "").parse().ok()? };
    // 폴더의 이름은 열 칸쯤 띄우고 적는다. 파일의 이름은 한 칸 뒤에서 시작한다.
    let rest = line.get(end + 1..)?;
    let from = if is_dir || is_link { rest.iter().position(|byte| *byte != b' ')? } else { 0 };
    let modified = local(year, month, day, clock(time)?);
    Some((Item { is_dir, is_link, size: bytes, modified, ..Item::folder("") }, &rest[from..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str, by_machine: bool) -> Vec<(String, bool, bool, u64, i64)> {
        read(text.as_bytes(), by_machine, &Names::default())
            .into_iter()
            .map(|item| (item.name, item.is_dir, item.is_link, item.size, item.modified))
            .collect()
    }

    fn at(parts: [u16; 6]) -> i64 {
        millis(Ok(platform::from_local(parts).unwrap()))
    }

    #[test]
    fn dates_go_back_and_forth() {
        for (text, at) in
            [("19700101000000", 0), ("20240229235959", 1_709_251_199_000), ("20261229120000", 1_798_545_600_000)]
        {
            assert_eq!((from_utc(text), utc_text(at)), (Some(at), text.to_string()));
        }
        assert_eq!(from_utc("20261301000000"), None);
        assert_eq!(from_utc("엉뚱한 말"), None);
    }

    #[test]
    fn lists_for_machines_are_read() {
        let text = "type=cdir;modify=20240101000000; .\r\ntype=dir;modify=20240229235959;perm=flcdmpe; 여행 사진\r\n\
                    Type=file;Size=1234;Modify=20240229235959.123;Perm=r; 보고서  최종.txt\r\n\
                    type=OS.unix=slink:/data;size=4; 바로 가기\r\n엉뚱한 줄\r\n";
        let day = 1_709_251_199_000;
        assert_eq!(
            all(text, true),
            [
                ("여행 사진".to_string(), true, false, 0, day),
                ("보고서  최종.txt".to_string(), false, false, 1234, day),
                ("바로 가기".to_string(), false, true, 4, 0),
            ]
        );
    }

    #[test]
    fn lists_for_people_are_read() {
        let year = platform::local_time(SystemTime::now()).unwrap()[0];
        let text = "total 12\r\ndrwxr-xr-x   2 minji users     4096 Mar  5  2021 여행 사진\r\n\
                    -rw-r--r--   1 minji users     1234 Jan  1 00:00  앞이 빈 이름.txt\r\n\
                    -r--r--r--   1 0        0          77 2023-11-02 08:15 a.log\r\n\
                    -rw-r--r-- 1 민지 77 12월 25 2022 한글.txt\r\n\
                    -rw-r--r--   1 ftp  marketing      12 Mar  5  2021 달 이름 같은 모둠.txt\r\n\
                    lrwxrwxrwx   1 minji users        9 Mar  5  2021 링크 -> /srv/자료\r\n\
                    01-12-24  10:30PM       <DIR>          새 폴더\r\n2024-01-12  12:05AM  1,234 그림.png\r\n";
        assert_eq!(
            all(text, false),
            [
                ("여행 사진".to_string(), true, false, 4096, at([2021, 3, 5, 0, 0, 0])),
                (" 앞이 빈 이름.txt".to_string(), false, false, 1234, at([year, 1, 1, 0, 0, 0])),
                ("a.log".to_string(), false, false, 77, at([2023, 11, 2, 8, 15, 0])),
                ("한글.txt".to_string(), false, false, 77, at([2022, 12, 25, 0, 0, 0])),
                ("달 이름 같은 모둠.txt".to_string(), false, false, 12, at([2021, 3, 5, 0, 0, 0])),
                ("링크".to_string(), false, true, 9, at([2021, 3, 5, 0, 0, 0])),
                ("새 폴더".to_string(), true, false, 0, at([2024, 1, 12, 22, 30, 0])),
                ("그림.png".to_string(), false, false, 1234, at([2024, 1, 12, 0, 5, 0])),
            ]
        );
    }

    #[test]
    fn old_korean_names_can_be_sent_back() {
        let names = Names::default();
        let (raw, ..) = encoding_rs::EUC_KR.encode("보고서.txt");
        let line = [b"-rw-r--r-- 1 a a 5 Mar  5  2021 ".as_slice(), &raw].concat();
        let items = read(&line, false, &names);
        assert_eq!(items[0].name, "보고서.txt");
        assert_eq!(names.write("/자료/보고서.txt"), [encoding_rs::EUC_KR.encode("/자료/").0.as_ref(), &raw].concat());
        // UTF-8로 적힌 이름은 그대로 보낸다.
        let modern = Names::default();
        assert_eq!(modern.write(&format!("/{}", modern.read("가\\나".as_bytes()))), "/가\\나".as_bytes());
    }
}
