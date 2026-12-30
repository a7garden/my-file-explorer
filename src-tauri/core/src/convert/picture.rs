//! 사진을 JPG나 PNG로 바꾸고 크기를 줄인다. 찍은 때와 곳 같은 기록은 그대로 옮긴다.

use crate::{
    error::{AppError, ErrorCode, Result},
    model::PictureFormat,
    platform,
};
use exif::{experimental::Writer, Context, Field, In, Reader, Tag, Value};
use png::{BitDepth, ColorType, Compression, Encoder, Info};
use std::{fs, io::Cursor, path::Path};

/// 눈으로는 원본과 가릴 수 없는 정도. 100이면 가장 좋지만 파일이 몇 배로 커진다
const QUALITY: u8 = 92;

/// 위에서부터 적은 BGRA와 가로, 세로
pub type Pixels = (Vec<u8>, u32, u32);

/// 사진을 어떻게 바꿀지
#[derive(Debug, Clone, Copy)]
pub struct Order {
    pub format: PictureFormat,
    /// 긴 쪽의 길이. 이보다 크면 줄이고, 작으면 그대로 둔다
    pub longest: Option<u32>,
}

/// 파일의 겉에 적힌 이름이 아니라 내용이 그 형식인지
pub fn same(bytes: &[u8], format: PictureFormat) -> bool {
    match format {
        PictureFormat::Jpeg => bytes.starts_with(b"\xFF\xD8\xFF"),
        PictureFormat::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
    }
}

pub fn extension(format: PictureFormat) -> &'static str {
    match format {
        PictureFormat::Jpeg => ".jpg",
        PictureFormat::Png => ".png",
    }
}

/// 바꾼 사진의 내용. 이미 그 형식이고 줄일 것도 없으면 화질이 나빠지지 않도록 다시 누르지 않고 그대로 돌려준다.
pub fn convert(path: &Path, order: Order) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    let pixels = platform::pixels(&bytes, order.format, order.longest).map_err(|error| reason(&bytes, error))?;
    let Some(mut pixels) = pixels else { return Ok(bytes) };
    let taken = record(&bytes);
    match order.format {
        PictureFormat::Jpeg => {
            on_white(&mut pixels.0);
            Ok(with_record(platform::jpeg(&pixels, QUALITY)?, taken))
        }
        PictureFormat::Png => png(pixels, taken).ok_or_else(|| AppError::other("사진을 적지 못했습니다")),
    }
}

/// 풀지 못한 까닭. Windows가 알려 주는 것은 영어이거나 숫자뿐이라 알아듣게 고친다.
pub(super) fn reason(bytes: &[u8], error: AppError) -> AppError {
    match (error.code, missing(bytes)) {
        (ErrorCode::Unsupported | ErrorCode::Cancelled, _) => error,
        (_, Some(name)) => AppError::unsupported(format!("{name} 확장이 없거나 손상된 사진입니다")),
        (_, None) => AppError::unsupported("손상되었거나 사진이 아니라서 읽을 수 없습니다"),
    }
}

/// 풀려면 Windows에 따로 설치해야 하는 것
fn missing(bytes: &[u8]) -> Option<&'static str> {
    match (bytes.get(..4)?, bytes.get(4..8)?, bytes.get(8..12)?) {
        (_, b"ftyp", b"avif" | b"avis") => Some("HEIF와 AV1"),
        (_, b"ftyp", _) => Some("HEIF와 HEVC"),
        (b"RIFF", _, b"WEBP") => Some("WebP"),
        _ => None,
    }
}

/// 비치는 데를 흰색으로 채운다. JPG에는 비치는 데가 없어서 그냥 두면 검게 나온다.
pub(super) fn on_white(pixels: &mut [u8]) {
    // 투명도를 적지 않는 프로그램은 모두 0으로 남겨 둔다.
    if pixels.chunks_exact(4).all(|pixel| pixel[3] == 0) {
        return;
    }
    for pixel in pixels.chunks_exact_mut(4).filter(|pixel| pixel[3] != 255) {
        let alpha = u32::from(pixel[3]);
        for color in &mut pixel[..3] {
            *color = ((u32::from(*color) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
        }
        pixel[3] = 255;
    }
}

fn png((mut pixels, width, height): Pixels, record: Option<Vec<u8>>) -> Option<Vec<u8>> {
    pixels.chunks_exact_mut(4).for_each(|pixel| pixel.swap(0, 2));
    let alphas = || pixels.chunks_exact(4).map(|pixel| pixel[3]);
    let solid = alphas().all(|alpha| alpha == 255) || alphas().all(|alpha| alpha == 0);
    if solid {
        pixels = pixels.chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    }
    let mut info = Info::with_size(width, height);
    info.color_type = if solid { ColorType::Rgb } else { ColorType::Rgba };
    info.bit_depth = BitDepth::Eight;
    info.exif_metadata = record.map(Into::into);
    let mut out = Vec::new();
    let mut encoder = Encoder::with_info(&mut out, info).ok()?;
    encoder.set_compression(Compression::Balanced);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&pixels)).ok()?;
    Some(out)
}

/// 찍은 때, 곳, 카메라처럼 옮겨도 맞는 기록. 바로 세우고 크기를 바꾸면 틀리게 되는 것은 뺀다.
fn record(bytes: &[u8]) -> Option<Vec<u8>> {
    const ABOUT: [Tag; 7] =
        [Tag::ImageDescription, Tag::Make, Tag::Model, Tag::Software, Tag::DateTime, Tag::Artist, Tag::Copyright];
    // 제조사가 적은 것은 원래 자리에 있어야만 읽힌다.
    const STALE: [Tag; 5] =
        [Tag::MakerNote, Tag::ColorSpace, Tag::PixelXDimension, Tag::PixelYDimension, Tag::RelatedSoundFile];
    let exif = Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let is_kept = |field: &&Field| {
        field.ifd_num == In::PRIMARY
            && !matches!(field.value, Value::Unknown(..))
            && match field.tag.context() {
                Context::Tiff => ABOUT.contains(&field.tag),
                Context::Exif => !STALE.contains(&field.tag),
                Context::Gps => true,
                _ => false,
            }
    };
    let mut writer = Writer::new();
    exif.fields().filter(is_kept).for_each(|field| writer.push_field(field));
    let mut out = Cursor::new(Vec::new());
    writer.write(&mut out, false).ok()?;
    Some(out.into_inner())
}

/// JPG의 맨 앞에 기록을 넣는다.
fn with_record(jpeg: Vec<u8>, record: Option<Vec<u8>>) -> Vec<u8> {
    const NAME: &[u8] = b"Exif\0\0";
    let Some(record) = record else { return jpeg };
    // 한 조각에 담을 수 있는 크기를 넘으면 사진만 남긴다.
    let Ok(length) = u16::try_from(2 + NAME.len() + record.len()) else { return jpeg };
    [&jpeg[..2], b"\xFF\xE1", &length.to_be_bytes(), NAME, &record, &jpeg[2..]].concat()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use exif::Rational;
    use std::path::PathBuf;

    const JPG: Order = Order { format: PictureFormat::Jpeg, longest: None };
    const PNG: Order = Order { format: PictureFormat::Png, longest: None };

    /// 가로로 네 칸, 세로로 두 칸으로 나눠 칠한 사진. 오른쪽 아래만 비친다.
    pub fn sample(width: u32, height: u32) -> Vec<u8> {
        let color = |x: u32, y: u32| match (x * 4 / width, y * 2 / height) {
            (0 | 1, 0) => [0, 0, 255, 255],
            (0 | 1, _) => [0, 255, 0, 255],
            (_, 0) => [255, 0, 0, 255],
            _ => [0, 0, 0, 0],
        };
        let pixels = (0..height).flat_map(|y| (0..width).flat_map(move |x| color(x, y))).collect();
        png((pixels, width, height), None).unwrap()
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn field(tag: Tag, value: Value) -> Field {
        Field { tag, ifd_num: In::PRIMARY, value }
    }

    fn text(value: &str) -> Value {
        Value::Ascii(vec![value.as_bytes().to_vec()])
    }

    /// 사진에 남은 기록
    fn read(bytes: &[u8]) -> Vec<(Tag, String)> {
        let exif = Reader::new().read_from_container(&mut Cursor::new(bytes)).unwrap();
        exif.fields().map(|field| (field.tag, field.display_value().to_string())).collect()
    }

    fn with_camera_record() -> Vec<u8> {
        let degrees = |n: u32| Value::Rational(vec![Rational { num: n, denom: 1 }; 3]);
        let fields = [
            field(Tag::Make, text("Apple")),
            field(Tag::Orientation, Value::Short(vec![6])),
            field(Tag::DateTimeOriginal, text("2024:05:03 14:13:20")),
            field(Tag::PixelXDimension, Value::Long(vec![4000])),
            field(Tag::MakerNote, Value::Undefined(vec![1, 2, 3, 4, 5], 0)),
            field(Tag::GPSLatitudeRef, text("N")),
            field(Tag::GPSLatitude, degrees(37)),
        ];
        let mut writer = Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));
        let mut out = Cursor::new(Vec::new());
        writer.write(&mut out, true).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_png_becomes_a_jpg_on_white() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write(tmp.path(), "그림.png", &sample(80, 40));
        let made = convert(&path, JPG).unwrap();
        assert!(same(&made, PictureFormat::Jpeg));
        let mut pixels = platform::pixels(&sample(80, 40), PictureFormat::Jpeg, None).unwrap().unwrap();
        on_white(&mut pixels.0);
        let at = |x: usize, y: usize| &pixels.0[(y * 80 + x) * 4..][..4];
        assert_eq!((pixels.1, pixels.2), (80, 40));
        assert_eq!(
            (at(5, 5), at(5, 35), at(75, 5), at(75, 35)),
            (&[0, 0, 255, 255][..], &[0, 255, 0, 255][..], &[255, 0, 0, 255][..], &[255, 255, 255, 255][..])
        );
        assert_eq!(fs::read(&path).unwrap(), sample(80, 40), "원본은 그대로다");
    }

    #[test]
    fn half_see_through_is_mixed_with_white_and_unmarked_is_left() {
        let mut half = [0, 0, 0, 128, 10, 20, 30, 255];
        on_white(&mut half);
        assert_eq!(half, [127, 127, 127, 255, 10, 20, 30, 255]);
        let mut unmarked = [10, 20, 30, 0];
        on_white(&mut unmarked);
        assert_eq!(unmarked, [10, 20, 30, 0]);
    }

    #[test]
    fn large_pictures_shrink_and_small_ones_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write(tmp.path(), "그림.png", &sample(80, 40));
        let size = |bytes: &[u8]| png::Decoder::new(Cursor::new(bytes)).read_info().unwrap().info().size();
        assert_eq!(size(&convert(&path, Order { longest: Some(20), ..PNG }).unwrap()), (20, 10));
        // 이미 PNG이고 작으면 다시 누르지 않고 그대로다.
        assert_eq!(convert(&path, Order { longest: Some(80), ..PNG }).unwrap(), sample(80, 40));
        assert_eq!(convert(&path, PNG).unwrap(), sample(80, 40));
        // 이름과 달리 속이 JPG면 그대로 옮긴다.
        let made = convert(&path, JPG).unwrap();
        let path = write(tmp.path(), "이름만.png", &made);
        assert_eq!(convert(&path, JPG).unwrap(), made);
    }

    #[test]
    fn what_the_camera_wrote_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let pixels = platform::pixels(&sample(80, 40), PictureFormat::Jpeg, None).unwrap().unwrap();
        let path = write(tmp.path(), "사진.png", &png(pixels, Some(with_camera_record())).unwrap());
        for order in [JPG, Order { longest: Some(20), ..PNG }] {
            let kept = read(&convert(&path, order).unwrap());
            let has = |tag: Tag, value: &str| kept.contains(&(tag, value.to_string()));
            assert!(has(Tag::Make, "\"Apple\"") && has(Tag::DateTimeOriginal, "2024-05-03 14:13:20"), "{kept:?}");
            assert!(has(Tag::GPSLatitude, "37 deg 37 min 37 sec"), "{kept:?}");
            // 바로 세워서 만들었으므로, 돌려서 보라는 기록이 남으면 다시 눕는다.
            for gone in [Tag::Orientation, Tag::PixelXDimension, Tag::MakerNote] {
                assert!(!kept.iter().any(|(tag, _)| *tag == gone), "{gone}");
            }
        }
    }

    #[test]
    fn what_is_not_a_picture_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write(tmp.path(), "가짜.png", b"not a picture");
        assert!(convert(&path, JPG).is_err());
        assert_eq!(convert(&tmp.path().join("없음.png"), JPG).unwrap_err().code, ErrorCode::NotFound);
        let path = write(tmp.path(), "가짜.heic", b"\0\0\0\x18ftypheic\0\0\0\0");
        assert_eq!(convert(&path, JPG).unwrap_err().code, ErrorCode::Unsupported);
    }
}
