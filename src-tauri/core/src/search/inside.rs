//! 문서 안의 글을 읽어, 찾는 말이 있는지 본다.
//!
//! 글만 꺼내고 모양은 버린다. 읽을 수 없거나 암호가 걸린 문서는 맞지 않는 것으로 본다.

use crate::preview::{markup, sheets, text, words};
use encoding_rs::UTF_16LE;
use flate2::read::DeflateDecoder;
use lopdf::{Document, LoadOptions, Object, ObjectId};
use std::{
    fs::File,
    io::{BufReader, Read},
    panic::{catch_unwind, AssertUnwindSafe},
    path::Path,
};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

type Cancelled<'a> = &'a dyn Fn() -> bool;

/// 한 부분을 풀었을 때 이보다 큰 것은 읽지 않는다.
const MOST_BYTES: u64 = 256 << 20;
/// PDF의 한 쪽을 푼 것이 이보다 크면 글이 아니라 도면이나 지도다. 그리는 명령을 하나씩 풀어 적느라 메모리를 수십 배 쓴다.
const MOST_PAGE: usize = 16 << 20;
/// 한 번에 읽는 PDF의 쪽 수. 라이브러리가 부를 때마다 쪽의 목록을 처음부터 다시 만든다
const PAGES: usize = 16;
/// 이보다 큰 PDF는 통째로 들고 있어야 해서 읽지 않는다.
const MOST_PDF: u64 = 200 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Words,
    Sheets,
    Pdf,
    Hwp,
    Hwpx,
    /// 오픈오피스와 리브레오피스의 문서
    Open,
}

/// 안의 글을 읽을 줄 아는 문서
pub fn kind_of(ext: &str) -> Option<Kind> {
    Some(match ext {
        "doc" | "docx" | "docm" | "dotx" | "ppt" | "pptx" | "pptm" | "ppsx" => Kind::Words,
        "xls" | "xlsx" | "xlsm" | "xlsb" => Kind::Sheets,
        "pdf" => Kind::Pdf,
        "hwp" => Kind::Hwp,
        "hwpx" => Kind::Hwpx,
        "odt" | "ods" | "odp" => Kind::Open,
        "txt" | "md" | "markdown" | "csv" | "tsv" | "log" | "srt" | "smi" | "tex" | "json" | "xml" | "yml" | "yaml"
        | "toml" | "ini" | "cfg" | "conf" | "env" | "html" | "htm" | "css" | "scss" | "less" | "js" | "jsx" | "mjs"
        | "cjs" | "ts" | "tsx" | "vue" | "svelte" | "py" | "rs" | "go" | "java" | "kt" | "c" | "h" | "cpp" | "hpp"
        | "cs" | "rb" | "php" | "swift" | "lua" | "sql" | "r" | "bat" | "cmd" | "ps1" | "sh" => Kind::Text,
        _ => return None,
    })
}

/// 찾는 말. 띄어쓰기를 몇 칸 했는지와 대소문자는 가리지 않는다.
pub struct Needle {
    text: String,
    /// 한글이나 한자가 들었으면 띄어쓰기를 아예 보지 않는다. PDF에서는 줄이 바뀌는 자리가 낱말 가운데일 때도 있다
    tight: bool,
}

impl Needle {
    /// 찾을 글자가 없으면 `None`
    pub fn new(text: &str) -> Option<Self> {
        let tight = text.nfc().any(|c| matches!(c, '\u{3040}'..='\u{9FFF}' | '가'..='힣'));
        let text = squeeze(text.trim(), tight);
        (!text.is_empty()).then_some(Self { text, tight })
    }

    pub fn is_in(&self, text: &str) -> bool {
        squeeze(text, self.tight).contains(&self.text)
    }
}

fn squeeze(text: &str, tight: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.nfc() {
        if c.is_whitespace() {
            gap = !tight;
            continue;
        }
        if std::mem::take(&mut gap) {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    if gap {
        out.push(' ');
    }
    out
}

/// 잘못된 문서를 읽다가 멈추어도 나머지는 계속 찾는다.
pub fn holds(path: &Path, kind: Kind, wanted: &Needle, cancelled: Cancelled) -> bool {
    catch_unwind(AssertUnwindSafe(|| look(path, kind, wanted, cancelled))).ok().flatten().unwrap_or(false)
}

fn look(path: &Path, kind: Kind, wanted: &Needle, cancelled: Cancelled) -> Option<bool> {
    Some(match kind {
        Kind::Text => plain(path, wanted, cancelled)?,
        Kind::Words => {
            let parts = words::read(path).ok()?;
            parts.iter().any(|part| wanted.is_in(&part.lines.join("\n")))
        }
        Kind::Sheets => sheets::any_cell(path, cancelled, &mut |cell| wanted.is_in(cell)).ok()?,
        Kind::Pdf => pdf(path, wanted, cancelled)?,
        Kind::Hwp => hwp(path, wanted, cancelled)?,
        Kind::Hwpx => zipped(
            path,
            |name| name.starts_with("Contents/section"),
            |xml| wanted.is_in(&words::paragraphs(xml).join("\n")),
        )?,
        Kind::Open => zipped(path, |name| name == "content.xml", |xml| wanted.is_in(&open_text(xml)))?,
    })
}

/// 큰 파일도 나누어 읽는다. 나눈 자리에 걸친 말을 놓치지 않게 앞부분의 끝을 이어 붙인다.
fn plain(path: &Path, wanted: &Needle, cancelled: Cancelled) -> Option<bool> {
    let (mut encoding, mut from, mut tail) = (None, 0, String::new());
    loop {
        if cancelled() {
            return None;
        }
        let part = text::read(path, encoding, from, cancelled).ok()?;
        encoding = Some(part.encoding);
        let now = tail + &squeeze(&part.text, wanted.tight);
        if now.contains(&wanted.text) {
            return Some(true);
        }
        from = part.next?;
        let mut cut = now.len().saturating_sub(wanted.text.len() + 1);
        while !now.is_char_boundary(cut) {
            cut -= 1;
        }
        tail = now[cut..].to_string();
    }
}

/// zip으로 묶은 문서에서 `is_wanted`인 부분을 차례대로 본다.
fn zipped(path: &Path, is_wanted: impl Fn(&str) -> bool, found: impl Fn(&str) -> bool) -> Option<bool> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(path).ok()?)).ok()?;
    let names = zip.file_names().flatten().filter(|name| is_wanted(name));
    let mut names: Vec<String> = names.map(|name| name.into_owned()).collect();
    names.sort();
    for name in names {
        let mut bytes = Vec::new();
        zip.by_name(&name).ok()?.take(MOST_BYTES).read_to_end(&mut bytes).ok()?;
        if found(&String::from_utf8_lossy(&bytes)) {
            return Some(true);
        }
    }
    Some(false)
}

fn open_text(xml: &str) -> String {
    let mut out = String::new();
    for piece in markup::pieces(xml) {
        if matches!(piece.tag.as_str(), "/p" | "/h" | "s" | "tab" | "line-break") {
            out.push('\n');
        }
        out.push_str(&markup::unescape(piece.text));
    }
    out
}

/// 그림은 버리면서 읽는다. 글을 찾는 데는 쓰지 않는데, 들고 있으면 스캔한 파일은 크기의 두 배만큼 메모리를 쓴다.
fn open_pdf(path: &Path) -> Option<Document> {
    let file = Document::load_with_options(path, LoadOptions::with_filter(no_pictures)).ok()?;
    if file.page_iter().next().is_some() || file.trailer.has(b"Encrypt") {
        return Some(file);
    }
    // 쪽의 목록이 망가진 파일은 모두 읽을 때만 고쳐서 읽어 준다.
    Document::load(path).ok()
}

fn no_pictures(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    let kind = object.as_stream().and_then(|stream| stream.dict.get(b"Subtype")).and_then(Object::as_name);
    let is_picture = kind.is_ok_and(|kind| kind == b"Image");
    (!is_picture).then(|| (id, object.clone()))
}

/// PDF의 첫 쪽에 적힌 글. 스캔해서 그림뿐이거나 `most`보다 큰 파일이면 없다.
pub fn first_page(path: &Path, most: u64) -> Option<String> {
    if path.metadata().ok()?.len() > most {
        return None;
    }
    let file = open_pdf(path)?;
    let page = file.get_pages().into_keys().next()?;
    let text: String = file.extract_text_chunks_with_limit(&[page], MOST_PAGE).into_iter().flatten().collect();
    Some(text).filter(|text| !text.trim().is_empty())
}

fn pdf(path: &Path, wanted: &Needle, cancelled: Cancelled) -> Option<bool> {
    if path.metadata().ok()?.len() > MOST_PDF {
        return None;
    }
    let file = open_pdf(path)?;
    let mut tail = String::new();
    let pages: Vec<u32> = file.get_pages().into_keys().collect();
    for pages in pages.chunks(PAGES) {
        if cancelled() {
            return None;
        }
        // 읽지 못하는 글꼴이나 쪽이 있어도 나머지는 본다.
        let text: String = file.extract_text_chunks_with_limit(pages, MOST_PAGE).into_iter().flatten().collect();
        if wanted.is_in(&text) || wanted.is_in(&format!("{tail}{text}")) {
            return Some(true);
        }
        let skip = text.chars().count().saturating_sub(wanted.text.chars().count() * 2);
        tail = text.chars().skip(skip).collect();
    }
    Some(false)
}

// ── 한글 문서 ─────────────────────────────────────────────────

/// 문단의 글이 든 자리의 번호
const PARAGRAPH: u32 = 67;

/// 본문은 `BodyText`의 구역마다 압축되어 있다. 배포용 문서는 본문이 잠겨 있어 앞부분을 옮겨 적은 것만 읽는다.
fn hwp(path: &Path, wanted: &Needle, cancelled: Cancelled) -> Option<bool> {
    let mut file = cfb::open(path).ok()?;
    let mut head = [0; 40];
    file.open_stream("FileHeader").ok()?.read_exact(&mut head).ok()?;
    let marks = u32::from_le_bytes(head[36..40].try_into().ok()?);
    let (packed, locked, given) = (marks & 1 != 0, marks & 2 != 0, marks & 4 != 0);
    if locked {
        return None;
    }
    if given {
        let mut bytes = Vec::new();
        file.open_stream("PrvText").ok()?.read_to_end(&mut bytes).ok()?;
        return Some(wanted.is_in(&UTF_16LE.decode_without_bom_handling(&bytes).0));
    }
    for section in 0.. {
        if cancelled() {
            return None;
        }
        let Ok(stream) = file.open_stream(format!("BodyText/Section{section}")) else { break };
        let mut bytes = Vec::new();
        // 끝이 잘린 문서도 읽은 데까지는 본다.
        let _ = if packed {
            DeflateDecoder::new(stream).take(MOST_BYTES).read_to_end(&mut bytes)
        } else {
            stream.take(MOST_BYTES).read_to_end(&mut bytes)
        };
        if wanted.is_in(&hwp_text(&bytes)) {
            return Some(true);
        }
    }
    Some(false)
}

fn hwp_text(mut bytes: &[u8]) -> String {
    let long = |bytes: &[u8]| bytes.first_chunk().map(|four| u32::from_le_bytes(*four));
    let mut out = String::new();
    while let Some(head) = long(bytes) {
        bytes = &bytes[4..];
        let mut size = (head >> 20) as usize;
        if size == 0xFFF {
            let Some(real) = long(bytes) else { break };
            size = real as usize;
            bytes = &bytes[4..];
        }
        let (record, rest) = bytes.split_at(size.min(bytes.len()));
        if head & 0x3FF == PARAGRAPH {
            paragraph(record, &mut out);
            out.push('\n');
        }
        bytes = rest;
    }
    out
}

/// 글 사이에 표나 그림이 놓인 자리는 여덟 글자만큼을 차지한다.
fn paragraph(record: &[u8], out: &mut String) {
    let units: Vec<u16> = record.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
    let mut plain = Vec::with_capacity(units.len());
    let mut at = 0;
    while let Some(unit) = units.get(at) {
        at += match unit {
            0 | 10 | 13 | 24..=31 => {
                plain.push(u16::from(b' '));
                1
            }
            1..=23 => {
                plain.push(u16::from(b' '));
                8
            }
            _ => {
                plain.push(*unit);
                1
            }
        };
    }
    out.push_str(&String::from_utf16_lossy(&plain));
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::DeflateEncoder, Compression};
    use std::{fs, io::Write, path::PathBuf};
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn has(path: &Path, text: &str) -> bool {
        let kind = kind_of(&path.extension().unwrap().to_string_lossy()).unwrap();
        holds(path, kind, &Needle::new(text).unwrap(), &|| false)
    }

    fn zip(path: PathBuf, parts: &[(&str, &str)]) -> PathBuf {
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, text) in parts {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    /// 문단 하나가 든 한글 문서. 글 앞에 표가 놓인 자리를 하나 둔다.
    fn hwp_file(path: PathBuf, marks: u32, text: &str) -> PathBuf {
        let units: Vec<u16> = [11, 0, 0, 0, 0, 0, 0, 11].into_iter().chain(text.encode_utf16()).chain([13]).collect();
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut section = Vec::new();
        for (tag, body) in [(66, &[0; 22][..]), (PARAGRAPH, &bytes)] {
            section.extend((tag | 0xFFF << 20u32).to_le_bytes());
            section.extend((body.len() as u32).to_le_bytes());
            section.extend(body);
        }
        if marks & 1 != 0 {
            let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
            packed.write_all(&section).unwrap();
            section = packed.finish().unwrap();
        }
        let mut head = b"HWP Document File".to_vec();
        head.resize(36, 0);
        head.extend(marks.to_le_bytes());
        let shown: Vec<u8> = "미리 보는 글".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut file = cfb::create(&path).unwrap();
        file.create_storage("BodyText").unwrap();
        for (name, bytes) in [("FileHeader", head), ("BodyText/Section0", section), ("PrvText", shown)] {
            file.create_stream(name).unwrap().write_all(&bytes).unwrap();
        }
        file.flush().unwrap();
        path
    }

    #[test]
    fn spaces_and_case_do_not_matter() {
        let is_in = |wanted: &str, text: &str| Needle::new(wanted).unwrap().is_in(text);
        assert!(is_in("계약 조건", "계약\n조건을"));
        assert!(is_in("계약조건", "계약 조\n건"));
        assert!(is_in("Annual  report", "the ANNUAL\nREPORT of"));
        // 영어는 띄어쓰기가 낱말을 가른다.
        assert!(!is_in("is land", "island"));
        assert!(is_in("회의록", &"회의록".nfd().collect::<String>()));
        assert!(Needle::new("  ").is_none());
    }

    #[test]
    fn text_is_found_across_the_parts_of_a_big_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("큰 기록.log");
        // 4MB마다 나누어 읽으므로, 그 자리에 걸치게 채운다. 빈칸에서 나뉜다.
        let mut text = "가".repeat((4 << 20) / 3 - 3);
        text.push_str("찾는 말");
        text.push_str(&"나".repeat(100));
        fs::write(&path, &text).unwrap();
        assert!(has(&path, "찾는 말"));
        assert!(!has(&path, "없는 말"));
        fs::write(tmp.path().join("옛.txt"), encoding_rs::EUC_KR.encode("옛 글자로 적은 메모").0).unwrap();
        assert!(has(&tmp.path().join("옛.txt"), "적은 메모"));
    }

    #[test]
    fn hangul_documents_are_read() {
        let tmp = tempfile::tempdir().unwrap();
        for marks in [0, 1] {
            let path = hwp_file(tmp.path().join(format!("{marks}.hwp")), marks, "임대차 계약서를 보냅니다");
            assert!(has(&path, "계약서"), "{marks}");
            assert!(!has(&path, "견적서"), "{marks}");
        }
        // 암호를 건 것은 읽지 않고, 배포용은 앞부분을 옮겨 적은 것만 본다.
        assert!(!has(&hwp_file(tmp.path().join("잠김.hwp"), 3, "계약서"), "계약서"));
        let given = hwp_file(tmp.path().join("배포용.hwp"), 5, "계약서");
        assert!(has(&given, "미리 보는") && !has(&given, "계약서"));
        let section = "<hs:sec><hp:p><hp:run><hp:t>둘째 구역의 </hp:t></hp:run><hp:run><hp:t>계약 &amp; 조건</hp:t></hp:run></hp:p></hs:sec>";
        let path =
            zip(tmp.path().join("새.hwpx"), &[("Contents/section0.xml", "<a/>"), ("Contents/section1.xml", section)]);
        assert!(has(&path, "구역의 계약 & 조건"));
    }

    #[test]
    fn office_documents_are_read() {
        let tmp = tempfile::tempdir().unwrap();
        let word = "<w:document><w:body><w:p><w:r><w:t>분기 </w:t></w:r><w:r><w:t>보고서</w:t></w:r></w:p></w:body></w:document>";
        assert!(has(&zip(tmp.path().join("a.docx"), &[("word/document.xml", word)]), "분기 보고서"));
        let open = "<office:text><text:p>회의<text:s/>기록</text:p><text:p>끝</text:p></office:text>";
        assert!(has(&zip(tmp.path().join("a.odt"), &[("content.xml", open)]), "회의 기록"));
        let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../e2e/files");
        for name in ["sales.xls", "sales.xlsb"] {
            let first = sheets::first_text(&files.join(name)).unwrap().unwrap();
            assert!(has(&files.join(name), &first), "{name}");
            assert!(!has(&files.join(name), "여기에 없는 말"), "{name}");
        }
        for name in ["plan.doc", "menu.ppt"] {
            let line =
                words::read(&files.join(name)).unwrap().iter().flat_map(|part| part.lines.clone()).last().unwrap();
            assert!(has(&files.join(name), &line), "{name}");
        }
        // 잠기거나 깨진 것은 없는 것으로 본다.
        assert!(!has(&files.join("locked.doc"), "가"));
        fs::write(tmp.path().join("깨짐.docx"), b"PK\x03\x04").unwrap();
        assert!(!has(&tmp.path().join("깨짐.docx"), "가"));
    }

    #[test]
    fn a_long_pdf_is_read_to_the_end() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("긴 책.pdf");
        let texts: Vec<String> = (1..=40).map(|page| format!("page {page} of the book")).collect();
        crate::convert::pdf::tests::write_book(&path, &texts.iter().map(String::as_str).collect::<Vec<_>>());
        for page in [1, 16, 17, 40] {
            assert!(has(&path, &format!("page {page} of")), "{page}");
        }
        // 한 번에 읽는 쪽이 갈리는 자리에 걸친 말
        assert!(has(&path, "book page 17") || has(&path, "bookpage 17"));
        assert!(!has(&path, "page 41"));
    }

    #[test]
    fn pictures_in_a_pdf_are_not_held() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("스캔.pdf");
        let mut book = crate::convert::pdf::tests::book(&["scanned page"]);
        for kind in ["Image", "Form"] {
            let dict = lopdf::dictionary! { "Type" => "XObject", "Subtype" => kind };
            let id = book.document.add_object(lopdf::Stream::new(dict, vec![7; 1000]));
            book.catalog().set(kind, id);
        }
        book.document.save(&path).unwrap();
        let kinds = |file: &Document| {
            let streams = file.objects.values().filter_map(|object| object.as_stream().ok());
            streams.filter_map(|one| Some(one.dict.get(b"Subtype").ok()?.as_name().ok()?.to_vec())).collect::<Vec<_>>()
        };
        assert_eq!(kinds(&Document::load(&path).unwrap()).len(), 2);
        assert_eq!(kinds(&open_pdf(&path).unwrap()), [b"Form"]);
        assert!(has(&path, "scanned page"));
    }

    #[test]
    fn a_pdf_whose_list_points_to_the_wrong_places_is_still_read() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("어긋남.pdf");
        crate::convert::pdf::tests::write_book(&path, &["first page", "second page"]);
        let whole = fs::read(&path).unwrap();
        // 머리말 뒤에 한 줄이 끼어들어, 목록에 적힌 자리가 모두 그만큼 어긋난다.
        let after = whole.iter().position(|&byte| byte == b'\n').unwrap() + 1;
        let end = whole.windows(9).rposition(|part| part == b"startxref").unwrap();
        let line = b"% a line that came in later\n";
        let at: usize = String::from_utf8_lossy(&whole[end + 9..]).split_whitespace().next().unwrap().parse().unwrap();
        let tail = format!("startxref\n{}\n%%EOF", at + line.len());
        fs::write(&path, [&whole[..after], line, &whole[after..end], tail.as_bytes()].concat()).unwrap();
        let picked = Document::load_with_options(&path, LoadOptions::with_filter(no_pictures)).unwrap();
        assert_eq!(picked.page_iter().count(), 0, "걸러 읽으면 고쳐 주지 않는다");
        assert!(has(&path, "second page"));
        assert_eq!(first_page(&path, MOST_PDF).unwrap().trim(), "first page");
    }

    #[test]
    fn pdf_text_is_found_even_across_pages() {
        use lopdf::{dictionary, Document, Object, Stream};
        let tmp = tempfile::tempdir().unwrap();
        let mut file = Document::with_version("1.5");
        let pages = file.new_object_id();
        // 한글은 글꼴에 든 번호로 적히고, 번호가 어느 글자인지는 따로 적혀 있다.
        let map = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapName /A def\n/CMapType 2 def\n\
                   1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
                   3 beginbfchar\n<0001> <ACC4>\n<0002> <C57D>\n<0003> <C11C>\nendbfchar\n\
                   endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend";
        let map = file.add_object(Stream::new(dictionary! {}, map.as_bytes().to_vec()));
        let inner = file.add_object(dictionary! { "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "A",
            "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 } });
        let font = file.add_object(
            dictionary! { "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "A", "Encoding" => "Identity-H",
            "DescendantFonts" => vec![inner.into()], "ToUnicode" => map },
        );
        let kids: Vec<Object> = ["<00010002>", "<0003>"]
            .into_iter()
            .map(|text| {
                let content = format!("BT /F1 12 Tf 50 700 Td {text} Tj ET");
                let content = file.add_object(Stream::new(dictionary! {}, content.into_bytes()));
                file.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => content,
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] })
                    .into()
            })
            .collect();
        file.objects.insert(pages, dictionary! { "Type" => "Pages", "Count" => 2, "Kids" => kids }.into());
        let root = file.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        file.trailer.set("Root", root);
        let path = tmp.path().join("계약.pdf");
        file.save(&path).unwrap();
        assert!(has(&path, "계약"));
        assert!(has(&path, "계약서"));
        assert!(!has(&path, "견적"));
    }
}
