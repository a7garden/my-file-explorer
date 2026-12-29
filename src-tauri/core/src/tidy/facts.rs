//! 이름을 짓는 데 쓸 것을 파일 안에서 읽는다. 읽을 수 없으면 비워 둔다. 그러면 화면이 파일의 날짜로 짓는다.

use super::join;
use crate::{
    error::{guarded, AppError, At, Result},
    model::TidyDetail,
    platform,
    preview::{picture, sheets, text, words},
    search::inside::first_page,
    store::now_ms,
};
use std::{
    collections::HashMap,
    fs::File,
    hash::{DefaultHasher, Hasher},
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};
use zip::ZipArchive;

type Cancelled<'a> = &'a dyn Fn() -> bool;

/// 첫 줄을 읽으려고 이보다 큰 문서를 풀지는 않는다.
const MOST_PAPER: u64 = 64 << 20;
/// PDF는 통째로 읽어야 첫 쪽을 볼 수 있어서 더 작은 것만 연다.
const MOST_PDF: u64 = 24 << 20;
/// 문서의 앞부분에서 이만큼만 본다.
const MOST_LEAD: usize = 800;

pub fn details(root: &Path, list: &[String], cancelled: Cancelled) -> Result<Vec<TidyDetail>> {
    list.iter()
        .map(|path| {
            if cancelled() {
                return Err(AppError::cancelled());
            }
            let path = join(root, path);
            // 깨진 파일 하나 때문에 나머지를 읽지 못하는 일이 없게 한다.
            Ok(guarded(|| detail(&path)).unwrap_or_default())
        })
        .collect()
}

fn detail(path: &Path) -> TidyDetail {
    let nothing = TidyDetail::default();
    let Ok(meta) = path.symlink_metadata() else { return nothing };
    // 인터넷에만 있는 파일을 열면 내려받는다.
    if !meta.is_file() || platform::is_online(&meta) {
        return nothing;
    }
    let ext = path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "jfif" | "heic" | "heif" | "avif" | "tif" | "tiff" | "png" | "webp" | "dng" | "cr2"
        | "nef" | "arw" | "orf" | "rw2" | "raf" => TidyDetail { taken: picture::read(path).taken, ..nothing },
        "mp4" | "m4v" | "mov" | "3gp" | "3g2" | "m4a" => TidyDetail { filmed: filmed(path), ..nothing },
        _ if meta.len() <= MOST_PAPER => {
            let lines = paper(path, &ext).unwrap_or_default();
            TidyDetail { title: title(&lines), lead: lead(&lines), ..nothing }
        }
        _ => nothing,
    }
}

/// MP4와 MOV는 상자가 겹겹이 든 모양이고, `moov` 안의 `mvhd`에 찍은 때가 1904년부터 센 초로 적혀 있다.
fn filmed(path: &Path) -> Option<i64> {
    const SINCE_1904: i64 = 2_082_844_800;
    const YEAR_2000: i64 = 946_684_800;
    const MOST_BOXES: usize = 1000;
    let mut file = File::open(path).ok()?;
    let (mut at, mut end) = (0, file.metadata().ok()?.len());
    let mut boxes = 0;
    for wanted in [b"moov", b"mvhd"] {
        loop {
            boxes += 1;
            let mut head = [0; 16];
            file.seek(SeekFrom::Start(at)).ok()?;
            file.read_exact(&mut head[..8]).ok()?;
            let (size, skip) = match u32::from_be_bytes(head[..4].try_into().ok()?) {
                0 => (end - at, 8),
                1 => {
                    file.read_exact(&mut head[8..]).ok()?;
                    (u64::from_be_bytes(head[8..].try_into().ok()?), 16)
                }
                size => (u64::from(size), 8),
            };
            let next = at.checked_add(size).filter(|next| *next <= end && size >= skip && boxes < MOST_BOXES)?;
            if head[4..8] == *wanted {
                (at, end) = (at + skip, next);
                break;
            }
            at = next;
        }
    }
    let mut body = [0; 12];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut body).ok()?;
    let seconds = match body[0] {
        1 => i64::try_from(u64::from_be_bytes(body[4..].try_into().ok()?)).ok()?,
        _ => i64::from(u32::from_be_bytes(body[4..8].try_into().ok()?)),
    } - SINCE_1904;
    // 찍은 때를 모르는 프로그램은 0을 적어 둔다.
    (seconds >= YEAR_2000 && seconds <= now_ms() / 1000 + 86_400).then_some(seconds * 1000)
}

/// 문서에 적힌 줄들. 앞부분만 있어도 된다.
fn paper(path: &Path, ext: &str) -> Option<Vec<String>> {
    Some(match ext {
        "hwp" => {
            let mut bytes = Vec::new();
            cfb::open(path).ok()?.open_stream("PrvText").ok()?.read_to_end(&mut bytes).ok()?;
            lines(&encoding_rs::UTF_16LE.decode(&bytes).0)
        }
        "hwpx" => {
            let mut text = String::new();
            let mut zip = ZipArchive::new(BufReader::new(File::open(path).ok()?)).ok()?;
            zip.by_name("Preview/PrvText.txt").ok()?.take(1 << 20).read_to_string(&mut text).ok()?;
            lines(&text)
        }
        "doc" | "docx" | "docm" | "ppt" | "pptx" | "pptm" => {
            words::read(path).ok()?.into_iter().flat_map(|part| part.lines).collect()
        }
        "xls" | "xlsx" | "xlsm" | "xlsb" => sheets::first_text(path).ok()?.into_iter().collect(),
        "txt" | "md" | "markdown" => lines(&text::read(path, None, 0, &|| false).ok()?.text),
        "pdf" => lines(&first_page(path, MOST_PDF)?),
        _ => return None,
    })
}

/// 글이 있는 첫 줄
fn title(lines: &[String]) -> Option<String> {
    lines.iter().map(|line| plain(line)).find(|line| line.chars().filter(|letter| letter.is_alphanumeric()).count() > 1)
}

/// 앞부분을 칸마다 한 줄씩. 무슨 문서인지는 첫 줄이 아니라 표의 가운데 칸에 적혀 있기도 하다.
fn lead(lines: &[String]) -> Option<String> {
    let mut out = String::new();
    for cell in lines.iter().flat_map(|line| line.split(['\t', '<', '>'])).map(plain).filter(|cell| !cell.is_empty()) {
        if out.len() + cell.len() > MOST_LEAD {
            break;
        }
        out.push_str(&cell);
        out.push('\n');
    }
    (!out.is_empty()).then(|| out.trim_end().to_string())
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// 표라면 첫 칸만, 마크다운이라면 앞의 표시를 떼고. 한글은 표의 칸을 `<제목><날짜>`처럼 적어 둔다.
fn plain(line: &str) -> String {
    const MOST: usize = 200;
    let cell = line.split(['\t', '<', '>']).map(str::trim).find(|cell| !cell.is_empty()).unwrap_or_default();
    let words: Vec<&str> = cell.trim_start_matches(['#', '*', '-', '=', '>', ' ']).split_whitespace().collect();
    words.join(" ").chars().filter(|letter| !letter.is_control()).take(MOST).collect()
}

/// 크기가 같은 파일들 가운데 내용까지 똑같은 것끼리 묶는다. 짝이 없는 것은 뺀다.
///
/// 지우기 바로 전에 한 번 더 비교하므로, 여기서는 내용을 줄여 적은 값만 견준다.
pub fn same(root: &Path, list: &[String], cancelled: Cancelled) -> Result<Vec<Vec<String>>> {
    const FIRST: u64 = 64 << 10;
    let mut groups = vec![list.to_vec()];
    // 앞부분만 읽어도 거의 다 갈린다. 남은 것만 끝까지 읽는다.
    for most in [FIRST, u64::MAX] {
        let mut next = Vec::new();
        for group in groups {
            let mut found: HashMap<u64, Vec<String>> = HashMap::new();
            for path in group {
                if let Some(print) = print(&join(root, &path), most, cancelled)? {
                    found.entry(print).or_default().push(path);
                }
            }
            next.extend(found.into_values().filter(|group| group.len() > 1));
        }
        groups = next;
    }
    groups.iter_mut().for_each(|group| group.sort());
    groups.sort();
    Ok(groups)
}

/// 앞에서부터 `most` 바이트까지의 내용을 줄여 적은 값. 읽을 수 없는 것은 누구와도 같지 않다.
fn print(path: &Path, most: u64, cancelled: Cancelled) -> Result<Option<u64>> {
    if path.symlink_metadata().is_ok_and(|meta| !meta.is_file() || platform::is_online(&meta)) {
        return Ok(None);
    }
    let Ok(file) = File::open(path) else { return Ok(None) };
    let (mut file, mut hasher, mut buffer) = (file.take(most), DefaultHasher::new(), vec![0; 1 << 20]);
    loop {
        if cancelled() {
            return Err(AppError::cancelled()).at(path);
        }
        match file.read(&mut buffer) {
            Ok(0) => return Ok(Some(hasher.finish())),
            Ok(read) => hasher.write(&buffer[..read]),
            Err(_) => return Ok(None),
        }
    }
}
