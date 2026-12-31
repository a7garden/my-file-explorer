//! 사진을 PDF의 쪽으로 만든다.
//!
//! 종이는 A4이고 인쇄해서 보일 만큼만 남긴다. 이미 그만한 JPG는 다시 누르지 않고 그대로 넣는다. 서류는 남에게 보내는
//! 것이라, 찍은 곳처럼 사진에 따라오는 기록은 넣지 않는다.

use super::picture::{on_white, reason, same, Pixels};
use crate::{
    error::{AppError, Result},
    model::PictureFormat,
    platform,
};
use exif::{In, Reader, Tag};
use lopdf::{dictionary, Dictionary, Document, Object, Stream};
use png::{BitDepth, ColorType, Encoder, Filter};
use std::{
    collections::BTreeMap,
    fs,
    io::Cursor,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

/// 세운 A4의 가로와 세로. 72가 1인치다
const PAPER: (f32, f32) = (595.28, 841.89);
/// 한 쪽에 여러 장을 놓을 때 사진 사이와 가장자리에 띄우는 너비
const GAP: f32 = 20.0;
/// 1인치에 남기는 점의 수. 300으로 스캔한 A4를 몇 점 때문에 줄이지 않도록 조금 넉넉하게 둔다
const DOTS: f32 = 310.0;
/// 사진을 다시 누를 때의 화질
const QUALITY: u8 = 85;

/// 종이에 놓을 사진 한 장
pub struct Photo {
    /// 어떻게 눌렀고 어떤 색인지
    about: Dictionary,
    data: Vec<u8>,
    /// 색을 맞추는 데 쓰는 것
    profile: Option<Vec<u8>>,
    size: (u32, u32),
    /// 바로 보려면 오른쪽으로 몇 번 돌려야 하는지
    turn: u8,
}

impl Photo {
    fn new((width, height): (u32, u32), is_gray: bool, bits: u8, data: Vec<u8>, turn: u8) -> Self {
        let about = dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(width), "Height" => i64::from(height),
            "ColorSpace" => if is_gray { "DeviceGray" } else { "DeviceRGB" }, "BitsPerComponent" => i64::from(bits),
            "Filter" => "DCTDecode",
        };
        Self { about, data, profile: None, size: (width, height), turn }
    }

    /// 눌러 놓은 크기. PDF에도 이만큼 들어간다
    pub fn weight(&self) -> u64 {
        self.data.len() as u64
    }

    /// 바로 세웠을 때의 가로와 세로
    fn upright(&self) -> (f32, f32) {
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        if self.turn % 2 == 0 {
            (width, height)
        } else {
            (height, width)
        }
    }
}

/// 한 쪽에 `per`장씩 놓을 때 칸을 나누는 수. 가로와 세로다
fn grid(per: usize, is_wide: bool) -> (usize, usize) {
    match (per, is_wide) {
        (0 | 1, _) => (1, 1),
        (2, false) => (1, 2),
        (2, true) => (2, 1),
        _ => (2, 2),
    }
}

/// 칸 하나의 크기와 사이
fn cell(paper: (f32, f32), per: usize) -> ((f32, f32), f32) {
    let (columns, rows) = grid(per, paper.0 > paper.1);
    // 한 장이면 종이에 꽉 차게 놓는다.
    let gap = if per > 1 { GAP } else { 0.0 };
    let each = |length: f32, count: usize| (length - gap * (count + 1) as f32) / count as f32;
    ((each(paper.0, columns), each(paper.1, rows)), gap)
}

/// 칸에 들어가는 크기. 점 하나를 1/72인치보다 키우지 않는다. 더 키우면 흐려지기만 한다.
fn fit((width, height): (f32, f32), room: (f32, f32)) -> (f32, f32) {
    let scale = (room.0 / width).min(room.1 / height).min(1.0);
    (width * scale, height * scale)
}

/// 한 쪽에 `per`장씩 놓을 때 사진의 긴 쪽에 남길 점의 수
pub fn longest(per: usize) -> u32 {
    let ((width, height), _) = cell(PAPER, per);
    (width.max(height) / 72.0 * DOTS) as u32
}

/// 사진들을 놓은 한 쪽짜리 문서. `photos`는 `per`장까지다.
pub fn page(photos: Vec<Photo>, per: usize) -> Document {
    let wide = (PAPER.1, PAPER.0);
    let shown = |paper| -> f32 {
        let (room, _) = cell(paper, per);
        photos.iter().map(|photo| fit(photo.upright(), room)).map(|(width, height)| width * height).sum()
    };
    // 비슷하면 세운다.
    let paper = if shown(wide) > shown(PAPER) * 1.01 { wide } else { PAPER };
    let (room, gap) = cell(paper, per);
    let columns = grid(per, paper.0 > paper.1).0;

    let mut document = Document::with_version("1.5");
    let (mut list, mut content) = (Dictionary::new(), String::new());
    for (at, photo) in photos.into_iter().enumerate() {
        let (width, height) = fit(photo.upright(), room);
        let (column, row) = ((at % columns) as f32, (at / columns) as f32);
        // PDF는 왼쪽 아래에서부터 잰다.
        let x = gap + column * (room.0 + gap) + (room.0 - width) / 2.0;
        let y = paper.1 - (row + 1.0) * (room.1 + gap) + (room.1 - height) / 2.0;
        let place = match photo.turn % 4 {
            0 => [width, 0.0, 0.0, height, x, y],
            1 => [0.0, -height, width, 0.0, x, y + height],
            2 => [-width, 0.0, 0.0, -height, x + width, y + height],
            _ => [0.0, height, -width, 0.0, x + width, y],
        };
        let place = place.map(|number| format!("{number:.2}")).join(" ");
        content.push_str(&format!("q {place} cm /P{at} Do Q\n"));
        let mut about = photo.about;
        if let Some(profile) = photo.profile {
            let is_gray = about.get(b"ColorSpace").and_then(Object::as_name).is_ok_and(|color| color == b"DeviceGray");
            let channels = if is_gray { 1 } else { 3 };
            let profile = document.add_object(Stream::new(dictionary! { "N" => channels }, profile));
            about.set("ColorSpace", vec!["ICCBased".into(), profile.into()]);
        }
        let photo = document.add_object(Stream::new(about, photo.data));
        list.set(format!("P{at}"), photo);
    }
    let tree = document.new_object_id();
    let content = document.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
    let page = document.add_object(dictionary! {
        "Type" => "Page", "Parent" => tree, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), paper.0.into(), paper.1.into()],
        "Resources" => dictionary! { "XObject" => list },
    });
    let pages = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    document.objects.insert(tree, pages.into());
    let root = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    document.trailer.set("Root", root);
    document
}

/// 파일 여러 개를 함께 읽는다. 하나에 여러 장이 들어 있기도 하다. `go`가 멈추라고 하면 읽던 것도 그만둔다.
pub fn read_all(files: &[(&Path, u8)], longest: u32, go: &mut dyn FnMut() -> bool) -> Vec<Result<Vec<Photo>>> {
    let is_stopped = AtomicBool::new(false);
    thread::scope(|scope| {
        let (done, each) = channel();
        let start = |&(path, turn): &(_, u8)| {
            let (done, is_stopped) = (done.clone(), &is_stopped);
            scope.spawn(move || {
                let read = read(path, turn, longest, is_stopped);
                let _ = done.send(());
                read
            })
        };
        let running: Vec<_> = files.iter().map(start).collect();
        drop(done);
        let mut left = running.len();
        while left > 0 {
            match each.recv_timeout(Duration::from_millis(100)) {
                Ok(()) => left -= 1,
                Err(RecvTimeoutError::Timeout) => is_stopped.store(!go(), Ordering::Relaxed),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let broken = |_| Err(AppError::unsupported("손상되었거나 사진이 아니라서 읽을 수 없습니다"));
        running.into_iter().map(|one| one.join().unwrap_or_else(broken)).collect()
    })
}

/// 사진을 읽어 `turn`번 오른쪽으로 돌린다.
fn read(path: &Path, turn: u8, longest: u32, is_stopped: &AtomicBool) -> Result<Vec<Photo>> {
    let bytes = fs::read(path)?;
    let jpeg = plain(&bytes);
    // Windows는 있는 데까지만 그려 주어서, 아래쪽이 빈 서류를 모르고 보내게 된다.
    if matches!(jpeg, Err(Odd::Cut)) || is_cut_png(&bytes) {
        return Err(AppError::unsupported("끝까지 들어 있지 않은 사진이라 읽을 수 없습니다"));
    }
    if let Some(photo) = jpeg.ok().and_then(|jpeg| as_it_is(&bytes, jpeg, turn, longest)) {
        return Ok(vec![photo]);
    }
    // 이미 색을 뭉갠 사진은 그대로 눌러 봐야 커지기만 한다.
    let is_soft = same(&bytes, PictureFormat::Jpeg) || bytes.get(4..8) == Some(b"ftyp");
    let mut photos = Vec::new();
    let mut take = |mut pixels: Pixels| {
        if is_stopped.load(Ordering::Relaxed) {
            return Err(AppError::cancelled());
        }
        on_white(&mut pixels.0);
        photos.push(squeeze(&pixels, turn, is_soft)?);
        Ok(())
    };
    platform::pages(&bytes, longest, &mut take).map_err(|error| reason(&bytes, error))?;
    Ok(photos)
}

/// 푼 사진을 다시 누른다. 흑백으로 스캔한 것과 화면을 찍은 것은 JPG로 만들면 글자가 번지고 크기도 커진다.
fn squeeze(pixels: &Pixels, turn: u8, is_soft: bool) -> Result<Photo> {
    let sharp = if is_soft { None } else { sharp(pixels, turn) };
    if let Some((photo, BitDepth::One)) = sharp {
        return Ok(photo);
    }
    let soft = platform::jpeg(pixels, QUALITY)?;
    match sharp {
        Some((photo, _)) if photo.data.len() <= soft.len() => Ok(photo),
        _ => Ok(Photo::new((pixels.1, pixels.2), false, 8, soft, turn)),
    }
}

/// 한 점도 바꾸지 않고 누른다. PNG가 줄마다 쓰는 방법을 PDF도 그대로 읽는다.
fn sharp((pixels, width, height): &Pixels, turn: u8) -> Option<(Photo, BitDepth)> {
    let dots = || pixels.chunks_exact(4);
    let is_gray = dots().all(|dot| dot[0] == dot[1] && dot[1] == dot[2]);
    let is_two = is_gray && dots().all(|dot| matches!(dot[0], 0 | 255));
    let (color, bits, data): (_, _, Vec<u8>) = if is_two {
        // 여덟 점을 한 바이트에 담고, 줄이 바뀌면 새 바이트에서 시작한다.
        let pack = |dots: &[u8]| (0..8).fold(0, |byte, at| byte << 1 | dots.get(at * 4).map_or(0, |dot| dot & 1));
        let rows = pixels.chunks_exact(*width as usize * 4);
        (ColorType::Grayscale, BitDepth::One, rows.flat_map(|row| row.chunks(32).map(pack)).collect())
    } else if is_gray {
        (ColorType::Grayscale, BitDepth::Eight, dots().map(|dot| dot[0]).collect())
    } else {
        (ColorType::Rgb, BitDepth::Eight, dots().flat_map(|dot| [dot[2], dot[1], dot[0]]).collect())
    };
    let mut made = Vec::new();
    let mut encoder = Encoder::new(&mut made, *width, *height);
    encoder.set_color(color);
    encoder.set_depth(bits);
    if is_two {
        encoder.set_filter(Filter::NoFilter);
    }
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&data)).ok()?;
    let data: Vec<u8> = chunks(&made).filter(|(kind, _)| kind == b"IDAT").flat_map(|(_, part)| part).copied().collect();
    let mut photo = Photo::new((*width, *height), is_gray, bits as u8, data, turn);
    photo.about.set("Filter", "FlateDecode");
    photo.about.set(
        "DecodeParms",
        dictionary! {
            "Predictor" => 15, "Colors" => if is_gray { 1 } else { 3 }, "BitsPerComponent" => bits as i64,
            "Columns" => i64::from(*width),
        },
    );
    Some((photo, bits))
}

/// PNG를 이루는 조각의 이름과 내용. 끝까지 들어 있지 않은 조각에서 멈춘다.
fn chunks(png: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 8;
    std::iter::from_fn(move || {
        let length = u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?) as usize;
        let part = (png.get(at + 4..at + 8)?, png.get(at + 8..(at + 8).checked_add(length)?)?);
        at += 12 + length;
        Some(part)
    })
}

/// 받다가 끊긴 PNG인지
fn is_cut_png(bytes: &[u8]) -> bool {
    same(bytes, PictureFormat::Png) && !chunks(bytes).any(|(kind, _)| kind == b"IEND")
}

/// JPG를 다시 누르지 않고 넣는다. 너무 크거나 뒤집힌 것은 넣지 않는다.
fn as_it_is(bytes: &[u8], jpeg: Plain, turn: u8, longest: u32) -> Option<Photo> {
    if jpeg.size.0.max(jpeg.size.1) > longest {
        return None;
    }
    let exif = Reader::new().read_from_container(&mut Cursor::new(bytes)).ok();
    let lies = exif.and_then(|exif| exif.get_field(Tag::Orientation, In::PRIMARY)?.value.get_uint(0));
    let own = match lies {
        Some(6) => 1,
        Some(3) => 2,
        Some(8) => 3,
        // 거울에 비친 것처럼 뒤집힌 사진은 풀어서 바로잡는다.
        Some(2 | 4 | 5 | 7) => return None,
        _ => 0,
    };
    let mut photo = Photo::new(jpeg.size, jpeg.is_gray, 8, jpeg.data, (own + turn) % 4);
    photo.profile = jpeg.profile;
    Some(photo)
}

/// 그림을 그리는 데 쓰이는 것만 남긴 JPG
struct Plain {
    data: Vec<u8>,
    size: (u32, u32),
    is_gray: bool,
    profile: Option<Vec<u8>>,
}

/// JPG를 그대로 넣을 수 없는 까닭
#[derive(Debug, PartialEq)]
enum Odd {
    /// 끝까지 들어 있지 않다
    Cut,
    /// PDF에서 다르게 보이거나 보이지 않을 수 있다
    Rare,
}

/// JPG에서 그림이 아닌 것을 뺀다. 찍은 곳과 때, 작은 사진, 끝에 덧붙인 동영상 같은 것이다.
fn plain(jpeg: &[u8]) -> std::result::Result<Plain, Odd> {
    const PROFILE: &[u8] = b"ICC_PROFILE\0";
    if !same(jpeg, PictureFormat::Jpeg) {
        return Err(Odd::Rare);
    }
    let mut data = b"\xFF\xD8".to_vec();
    let (mut shape, mut profile) = (None, BTreeMap::new());
    let mut at = 2;
    loop {
        let kind = match jpeg.get(at..at + 2).ok_or(Odd::Cut)? {
            // 표시 앞에는 FF를 몇 개든 채울 수 있다.
            [0xFF, 0xFF] => {
                at += 1;
                continue;
            }
            [0xFF, kind] => *kind,
            _ => return Err(Odd::Rare),
        };
        if kind == 0xD9 {
            break;
        }
        let length = jpeg.get(at + 2..at + 4).ok_or(Odd::Cut)?;
        let mut end = at + 2 + usize::from(u16::from_be_bytes([length[0], length[1]]));
        let body = jpeg.get(at + 4..end.max(at + 4)).ok_or(Odd::Cut)?;
        let is_drawn = match kind {
            0xC0..=0xC2 => {
                let [8, a, b, c, d, count, parts @ ..] = body else { return Err(Odd::Rare) };
                let names: Vec<u8> = parts.chunks(3).map(|part| part[0]).collect();
                // 인쇄용 네 가지 색과, 이름으로만 빨강, 초록, 파랑이라고 적은 것은 보는 프로그램마다 다르게 읽는다.
                if !matches!(count, 1 | 3) || names == b"RGB" {
                    return Err(Odd::Rare);
                }
                let size = (u16::from_be_bytes([*c, *d]).into(), u16::from_be_bytes([*a, *b]).into());
                shape = Some((size, *count == 1));
                true
            }
            0xDA => {
                // 점은 다음 표시가 나올 때까지 이어진다. 점의 값이 FF면 뒤에 0을 붙여 표시와 가린다.
                let is_mark = |pair: &[u8]| pair[0] == 0xFF && !matches!(pair[1], 0 | 0xFF | 0xD0..=0xD7);
                end += jpeg.get(end..).ok_or(Odd::Cut)?.windows(2).position(is_mark).ok_or(Odd::Cut)?;
                true
            }
            // 색을 어떻게 적었는지는 그림을 그리는 데 쓰인다.
            0xC4 | 0xDB | 0xDD | 0xEE => true,
            0xE0..=0xEF | 0xFE => {
                if let (0xE2, Some([turn, _, part @ ..])) = (kind, body.strip_prefix(PROFILE)) {
                    profile.insert(*turn, part);
                }
                false
            }
            _ => return Err(Odd::Rare),
        };
        if is_drawn {
            data.extend(&jpeg[at..end]);
        }
        at = end;
    }
    data.extend(b"\xFF\xD9");
    let (size, is_gray) = shape.filter(|((width, height), _)| *width > 0 && *height > 0).ok_or(Odd::Rare)?;
    let profile = profile.into_values().collect::<Vec<_>>().concat();
    // 색의 수가 맞지 않는 것을 적으면 사진이 아예 보이지 않는다.
    let own: &[u8] = if is_gray { b"GRAY" } else { b"RGB " };
    let is_right = profile.get(16..20) == Some(own) && profile.get(36..40) == Some(b"acsp");
    Ok(Plain { data, size, is_gray, profile: is_right.then_some(profile) })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{convert::picture::tests::sample, error::ErrorCode};
    use exif::{experimental::Writer, Field, Value};

    fn go(dir: &Path, bytes: &[u8], turn: u8, longest: u32) -> Result<Photo> {
        let path = dir.join("사진");
        fs::write(&path, bytes).unwrap();
        read(&path, turn, longest, &AtomicBool::new(false)).map(|mut photos| photos.remove(0))
    }

    fn painted(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> Pixels {
        let dot = |x, y| {
            let [red, green, blue] = color(x, y);
            [blue, green, red, 255]
        };
        (
            (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| dot(x, y)).collect(),
            width,
            height,
        )
    }

    /// 돌려서 보라는 것과 찍은 곳을 적은 JPG. 끝에는 동영상을 덧붙였다.
    pub fn taken(width: u32, height: u32, lies: u16) -> Vec<u8> {
        let jpeg = platform::jpeg(&painted(width, height, |x, _| [(x % 256) as u8, 80, 20]), 90).unwrap();
        let field = |tag, value| Field { tag, ifd_num: In::PRIMARY, value };
        let fields = [
            field(Tag::Orientation, Value::Short(vec![lies])),
            field(Tag::Make, Value::Ascii(vec![b"secret camera".to_vec()])),
        ];
        let mut writer = Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));
        let mut record = Cursor::new(b"Exif\0\0".to_vec());
        record.set_position(6);
        let mut plain = Cursor::new(Vec::new());
        writer.write(&mut plain, false).unwrap();
        let record = [b"Exif\0\0".to_vec(), plain.into_inner()].concat();
        let part = |kind: u8, body: &[u8]| [&[0xFF, kind][..], &(body.len() as u16 + 2).to_be_bytes(), body].concat();
        let more = [part(0xE1, &record), part(0xFE, b"secret note"), part(0xE2, b"MPF\0secret list")].concat();
        [&jpeg[..2], &more, &jpeg[2..], b"secret film"].concat()
    }

    fn holds(data: &[u8], word: &[u8]) -> bool {
        data.windows(word.len()).any(|part| part == word)
    }

    #[test]
    fn a_small_jpg_goes_in_as_it_is_without_where_it_was_taken() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = taken(80, 40, 6);
        assert!(holds(&bytes, b"secret camera") && holds(&bytes, b"secret film"));
        let photo = go(tmp.path(), &bytes, 0, 100).unwrap();
        assert!(!holds(&photo.data, b"secret") && !holds(&photo.data, b"Exif"));
        assert!(photo.data.starts_with(b"\xFF\xD8") && photo.data.ends_with(b"\xFF\xD9"));
        // 그림을 그리는 조각은 하나도 바뀌지 않았다.
        let scan = bytes.windows(2).position(|pair| pair == b"\xFF\xDA").unwrap();
        assert!(holds(&photo.data, &bytes[scan..bytes.len() - b"secret film".len()]));
        assert_eq!((photo.size, photo.turn, photo.upright()), ((80, 40), 1, (40.0, 80.0)));
        // 누운 것을 바로 세운 다음에 더 돌린다.
        assert_eq!(go(tmp.path(), &bytes, 3, 100).unwrap().turn, 0);
    }

    #[test]
    fn a_picture_that_ends_too_soon_is_not_used() {
        let tmp = tempfile::tempdir().unwrap();
        for whole in [taken(80, 40, 1), sample(80, 40)] {
            assert!(go(tmp.path(), &whole, 0, 100).is_ok());
            for cut in [whole.len() / 2, whole.len() * 9 / 10 - b"secret film".len()] {
                let error = go(tmp.path(), &whole[..cut], 0, 100).err().unwrap();
                assert_eq!(error.code, ErrorCode::Unsupported);
            }
        }
    }

    #[test]
    fn colors_are_kept_only_when_they_fit() {
        let part = |own: &[u8]| {
            let mut profile = vec![0; 128];
            profile[16..20].copy_from_slice(own);
            profile[36..40].copy_from_slice(b"acsp");
            let body = [&b"ICC_PROFILE\0\x01\x01"[..], &profile].concat();
            [&[0xFF, 0xE2][..], &(body.len() as u16 + 2).to_be_bytes(), &body].concat()
        };
        let jpeg = platform::jpeg(&painted(8, 8, |_, _| [9, 9, 9]), 90).unwrap();
        let with = |own: &[u8]| plain(&[&jpeg[..2], &part(own), &jpeg[2..]].concat()).ok().unwrap().profile;
        assert_eq!(with(b"RGB ").map(|profile| profile.len()), Some(128));
        assert_eq!((with(b"CMYK"), plain(&jpeg).ok().unwrap().profile), (None, None));
    }

    fn unpacked(photo: &Photo) -> Vec<u8> {
        Stream::new(photo.about.clone(), photo.data.clone()).decompressed_content().unwrap()
    }

    #[test]
    fn writing_stays_sharp_and_photos_get_small() {
        // 흑백 스캔은 한 점을 1비트로 적는다. 1이 흰색이다.
        let scan = painted(10, 2, |x, y| if (x + y) % 3 == 0 { [0; 3] } else { [255; 3] });
        let photo = squeeze(&scan, 0, false).unwrap();
        assert_eq!(photo.about.get(b"BitsPerComponent").unwrap().as_i64().unwrap(), 1);
        assert_eq!(unpacked(&photo), [0b0110_1101, 0b1000_0000, 0b1101_1011, 0b0100_0000]);
        // 화면을 찍은 것은 한 점도 바뀌지 않는다.
        let screen = painted(200, 100, |x, _| if x < 100 { [250, 240, 230] } else { [10, 20, 30] });
        let photo = squeeze(&screen, 0, false).unwrap();
        assert_eq!(photo.about.get(b"Filter").unwrap().as_name().unwrap(), b"FlateDecode");
        assert_eq!(unpacked(&photo)[..3], [250, 240, 230]);
        assert_eq!(unpacked(&photo).len(), 200 * 100 * 3);
        // 색이 끝없이 바뀌는 사진은 JPG가 훨씬 작다.
        let noise = |x: u32, y: u32| [7, 11, 13].map(|by: u32| ((x * y * by) ^ (x * by) ^ (y * 31)) as u8);
        let photo = squeeze(&painted(200, 100, noise), 0, false).unwrap();
        assert_eq!(photo.about.get(b"Filter").unwrap().as_name().unwrap(), b"DCTDecode");
    }

    #[test]
    fn only_as_many_dots_as_the_paper_shows_are_left() {
        let tmp = tempfile::tempdir().unwrap();
        // 300으로 스캔한 A4는 줄이지 않는다.
        assert!(longest(1) > 3510 && longest(1) < 3700);
        assert!(longest(2) < longest(1) && longest(4) < longest(2));
        assert_eq!(go(tmp.path(), &sample(80, 40), 0, 80).unwrap().size, (80, 40));
        assert_eq!(go(tmp.path(), &sample(80, 40), 0, 20).unwrap().size, (20, 10));
    }

    type Box = (f32, f32, f32, f32);

    /// 종이의 크기와, 사진마다 놓인 자리와, 사진의 위쪽이 가리키는 방향
    fn placed(photos: Vec<Photo>, per: usize) -> ((f32, f32), Vec<(Box, (f32, f32))>) {
        let made = page(photos, per);
        let own = made.get_dictionary(made.page_iter().next().unwrap()).unwrap();
        let paper = own.get(b"MediaBox").unwrap().as_array().unwrap();
        let number = |object: &Object| object.as_float().unwrap() as f32;
        let text = made.get_object(own.get(b"Contents").unwrap().as_reference().unwrap()).unwrap();
        let text = String::from_utf8(text.as_stream().unwrap().content.clone()).unwrap();
        let places = text.lines().map(|line| {
            let n: Vec<f32> = line.split(' ').skip(1).take(6).map(|word| word.parse().unwrap()).collect();
            let (x, y) = ([n[4], n[4] + n[0] + n[2]], [n[5], n[5] + n[1] + n[3]]);
            ((x[0].min(x[1]), y[0].min(y[1]), x[0].max(x[1]), y[0].max(y[1])), (n[2].signum(), n[3].signum()))
        });
        ((number(&paper[2]), number(&paper[3])), places.collect())
    }

    #[test]
    fn photos_sit_inside_the_paper_without_touching() {
        let photo = |width: u32, height: u32, turn: u8| Photo::new((width, height), false, 8, Vec::new(), turn);
        // 크게 보이는 쪽으로 종이를 세우거나 눕힌다.
        assert!(placed(vec![photo(4000, 3000, 0)], 1).0 .0 > 800.0);
        assert!(placed(vec![photo(4000, 3000, 1)], 1).0 .0 < 600.0);
        let (_, places) = placed(vec![photo(3000, 4000, 0)], 1);
        assert!((places[0].0 .2 - places[0].0 .0 - 595.28).abs() < 0.1, "종이의 너비에 꽉 찬다");
        // 작은 사진은 키우지 않고 가운데에 둔다.
        let (paper, places) = placed(vec![photo(100, 50, 0)], 1);
        let (left, bottom, right, top) = places[0].0;
        assert!((right - left - 100.0).abs() < 0.1 && (top - bottom - 50.0).abs() < 0.1);
        assert!((left + right - paper.0).abs() < 0.1 && (top + bottom - paper.1).abs() < 0.1);
        for per in [1, 2, 4] {
            for count in 1..=per {
                for (width, height) in [(4000, 3000), (3000, 4000), (1000, 400)] {
                    let photos = (0..count).map(|at| photo(width, height, at as u8)).collect();
                    let (paper, places) = placed(photos, per);
                    assert_eq!(places.len(), count);
                    for (at, &((left, bottom, right, top), up)) in places.iter().enumerate() {
                        assert!(left > -0.1 && bottom > -0.1 && right < paper.0 + 0.1 && top < paper.1 + 0.1);
                        // 오른쪽으로 돌릴 때마다 사진의 위쪽이 위, 오른쪽, 아래, 왼쪽을 본다.
                        assert_eq!(up.0 * if at % 2 == 1 { 1.0 } else { 0.0 }, [0.0, 1.0, 0.0, -1.0][at % 4]);
                        assert_eq!(up.1 * if at % 2 == 0 { 1.0 } else { 0.0 }, [1.0, 0.0, -1.0, 0.0][at % 4]);
                        for &((l, b, r, t), _) in &places[..at] {
                            assert!(left >= r + 19.9 || right <= l - 19.9 || bottom >= t + 19.9 || top <= b - 19.9);
                        }
                    }
                }
            }
        }
        // 첫 장이 왼쪽 위에 오고, 그 오른쪽과 아래로 이어진다.
        let (_, places) = placed((0..4).map(|_| photo(300, 400, 0)).collect(), 4);
        assert!(places[0].0 .0 < places[1].0 .0 && places[0].0 .1 > places[2].0 .1 && places[2].0 .0 < places[3].0 .0);
    }

    #[test]
    fn reading_stops_when_told() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("사진.png");
        fs::write(&path, sample(80, 40)).unwrap();
        let read = read(&path, 0, 100, &AtomicBool::new(true));
        assert_eq!(read.err().unwrap().code, ErrorCode::Cancelled);
        let files = [(path.as_path(), 0), (tmp.path(), 0)];
        let read = read_all(&files, 100, &mut || true);
        assert_eq!(read.iter().map(Result::is_ok).collect::<Vec<_>>(), [true, false]);
    }
}
