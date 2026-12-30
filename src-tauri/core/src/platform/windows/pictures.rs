//! 화면(웹뷰)이 스스로 풀지 못하는 사진을 Windows의 기능으로 푼다.

use crate::{
    convert::picture::{same, Pixels},
    error::{AppError, Result},
    model::PictureFormat,
    preview::picture::{bmp, png},
};
use std::{fs, path::Path};
use windows::{
    core::{Interface, GUID},
    Foundation::{PropertyType, PropertyValue},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapPropertySet,
        BitmapTransform, BitmapTypedValue, ColorManagementMode, ExifOrientationMode, IBitmapFrame,
    },
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
};

/// 화면에 내보내는 사진의 가장 긴 변. 더 크면 줄인다.
const LONGEST: u32 = 4096;

/// 찍은 방향대로 돌리고 색을 맞춘 BMP를 만든다. 아이폰 사진(HEIC)은 Windows에 HEIF와 HEVC 확장이 있어야 풀린다.
pub fn decode_picture(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    let (pixels, width, height) = apart(|| decode(&open(&bytes)?, LONGEST, BitmapAlphaMode::Ignore))?;
    bmp(&pixels, width, height).ok_or_else(unreadable)
}

/// 사진을 직접 읽어서 작게 줄인다(PNG).
pub fn small_picture(path: &Path, side: u32) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    let (pixels, width, height) = apart(|| decode(&open(&bytes)?, side, BitmapAlphaMode::Straight))?;
    png(pixels, width, height).ok_or_else(unreadable)
}

/// 바꿀 사진을 푼다. 이미 `format`이고 줄일 것도 없으면 풀지 않고 `None`을 돌려준다.
pub fn pixels(bytes: &[u8], format: PictureFormat, longest: Option<u32>) -> Result<Option<Pixels>> {
    apart(|| {
        let picture = open(bytes)?;
        let codec = picture.DecoderInformation()?.CodecId()?;
        // 아이폰 사진은 작은 사진을 함께 담고 있어도 한 장이다.
        let is_album = codec == BitmapDecoder::TiffDecoderId()?
            || codec == BitmapDecoder::GifDecoderId()?
            || codec == BitmapDecoder::WebpDecoderId()?;
        if is_album && picture.FrameCount()? > 1 {
            return Err(AppError::unsupported("여러 장이 든 파일은 바꿀 수 없습니다"));
        }
        let most = longest.unwrap_or(u32::MAX);
        if same(bytes, format) && picture.PixelWidth()?.max(picture.PixelHeight()?) <= most {
            return Ok(None);
        }
        decode(&picture, most, BitmapAlphaMode::Straight).map(Some)
    })
}

/// 든 사진을 긴 쪽이 `most`를 넘지 않게 풀어 `take`에 넘긴다. 여러 쪽을 스캔한 TIF면 한 장씩 모두 넘긴다.
pub fn pages(bytes: &[u8], most: u32, take: &mut (dyn FnMut(Pixels) -> Result<()> + Send)) -> Result<()> {
    apart(|| {
        let picture = open(bytes)?;
        let codec = picture.DecoderInformation()?.CodecId()?;
        let count = picture.FrameCount()?;
        if codec == BitmapDecoder::TiffDecoderId()? {
            for at in 0..count {
                take(decode(&picture.GetFrameAsync(at)?.join()?, most, BitmapAlphaMode::Straight)?)?;
            }
            return Ok(());
        }
        let can_move = codec == BitmapDecoder::GifDecoderId()? || codec == BitmapDecoder::WebpDecoderId()?;
        if can_move && count > 1 {
            return Err(AppError::unsupported("움직이는 사진은 넣을 수 없습니다"));
        }
        take(decode(&picture, most, BitmapAlphaMode::Straight)?)
    })
}

/// JPG로 적는다. `pixels`는 위에서부터 적은 BGRA이고, `quality`는 100이 가장 좋다.
pub fn jpeg(pixels: &Pixels, quality: u8) -> Result<Vec<u8>> {
    encode(BitmapEncoder::JpegEncoderId, &[pixels], quality)
}

fn encode(
    kind: impl FnOnce() -> windows::core::Result<GUID> + Send,
    pages: &[&Pixels],
    quality: u8,
) -> Result<Vec<u8>> {
    apart(|| {
        let kind = kind()?;
        let options = BitmapPropertySet::new()?;
        // TIFF에는 화질이 없다.
        if kind != BitmapEncoder::TiffEncoderId()? {
            let quality = PropertyValue::CreateSingle(f32::from(quality) / 100.0)?;
            let quality = BitmapTypedValue::Create(&quality, PropertyType::Single)?;
            options.Insert(&"ImageQuality".into(), &quality)?;
        }
        let stream = InMemoryRandomAccessStream::new()?;
        let encoder = BitmapEncoder::CreateWithEncodingOptionsAsync(kind, &stream, &options)?.join()?;
        for (at, (pixels, width, height)) in pages.iter().enumerate() {
            if at > 0 {
                encoder.GoToNextFrameAsync()?.join()?;
            }
            let (format, alpha) = (BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore);
            encoder.SetPixelData(format, alpha, *width, *height, 96.0, 96.0, pixels)?;
        }
        encoder.FlushAsync()?.join()?;
        let size = u32::try_from(stream.Size()?).map_err(|_| unreadable())?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.join()?;
        let mut made = vec![0; size as usize];
        reader.ReadBytes(&mut made)?;
        Ok(made)
    })
}

fn unreadable() -> AppError {
    AppError::other("사진을 풀지 못했습니다")
}

/// 기다리는 동안 다른 창의 일을 막지 않도록 따로 띄운 스레드에서 한다.
fn apart<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    let run = || {
        let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let done = work();
        if ready.is_ok() {
            unsafe { CoUninitialize() };
        }
        done
    };
    std::thread::scope(|scope| scope.spawn(run).join()).unwrap_or_else(|_| Err(unreadable()))
}

fn open(bytes: &[u8]) -> Result<BitmapDecoder> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    Ok(BitmapDecoder::CreateAsync(&stream)?.join()?)
}

/// `picture`는 파일이거나 그 안의 한 장이다.
fn decode(picture: &impl Interface, most: u32, alpha: BitmapAlphaMode) -> Result<Pixels> {
    let picture: IBitmapFrame = picture.cast()?;
    let (width, height) = (picture.PixelWidth()?, picture.PixelHeight()?);
    let shrink = |side: u32| {
        let longest = width.max(height).max(1);
        if longest <= most {
            side
        } else {
            (u64::from(side) * u64::from(most) / u64::from(longest)).max(1) as u32
        }
    };
    let transform = BitmapTransform::new()?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    transform.SetScaledWidth(shrink(width))?;
    transform.SetScaledHeight(shrink(height))?;
    let pixels = picture
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            alpha,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )?
        .join()?
        .DetachPixelData()?;
    // 옆으로 돌린 사진은 가로와 세로가 바뀐다.
    let turned = picture.OrientedPixelWidth()? != width;
    let (width, height) = if turned { (shrink(height), shrink(width)) } else { (shrink(width), shrink(height)) };
    Ok((pixels.to_vec(), width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        convert::{
            pdf,
            photos::tests::taken,
            picture::{convert, tests::sample, Order},
        },
        error::ErrorCode,
    };
    use lopdf::Document;

    const JPG: Order = Order { format: PictureFormat::Jpeg, longest: None };

    fn color_at((pixels, width, _): &Pixels, x: u32, y: u32) -> [u8; 3] {
        let at = ((y * width + x) * 4) as usize;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    }

    fn is_near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 24)
    }

    #[test]
    fn an_iphone_picture_becomes_a_jpg_and_shrinks() {
        let tmp = tempfile::tempdir().unwrap();
        let source = pixels(&sample(640, 320), PictureFormat::Jpeg, None).unwrap().unwrap();
        // HEVC 확장이 없는 컴퓨터에서는 만들어 볼 수 없다.
        let Ok(heic) = encode(BitmapEncoder::HeifEncoderId, &[&source], 92) else {
            eprintln!("HEIC를 적을 수 없는 컴퓨터라 건너뜀");
            return;
        };
        let path = tmp.path().join("IMG_0001.HEIC");
        fs::write(&path, &heic).unwrap();
        for (longest, size) in [(None, (640, 320)), (Some(160), (160, 80))] {
            let made = convert(&path, Order { longest, ..JPG }).unwrap();
            assert!(same(&made, PictureFormat::Jpeg));
            let made = pixels(&made, PictureFormat::Png, None).unwrap().unwrap();
            assert_eq!((made.1, made.2), size);
            assert!(is_near(color_at(&made, size.0 / 8, size.1 / 8), [0, 0, 255]));
            assert!(is_near(color_at(&made, size.0 / 8, size.1 * 7 / 8), [0, 255, 0]));
            assert!(is_near(color_at(&made, size.0 * 7 / 8, size.1 / 8), [255, 0, 0]));
        }
        assert_eq!(fs::read(&path).unwrap(), heic);
    }

    #[test]
    fn an_album_in_one_file_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let page = pixels(&sample(80, 40), PictureFormat::Jpeg, None).unwrap().unwrap();
        let path = tmp.path().join("스캔.tif");
        fs::write(&path, tiff(&[&page])).unwrap();
        assert!(same(&convert(&path, JPG).unwrap(), PictureFormat::Jpeg));
        fs::write(&path, tiff(&[&page, &page])).unwrap();
        let error = convert(&path, JPG).unwrap_err();
        assert_eq!(
            (error.code, error.message.as_str()),
            (ErrorCode::Unsupported, "여러 장이 든 파일은 바꿀 수 없습니다")
        );
    }

    fn tiff(pages: &[&Pixels]) -> Vec<u8> {
        encode(BitmapEncoder::TiffEncoderId, pages, 92).unwrap()
    }

    #[test]
    fn a_jpg_that_lies_down_stands_up_when_shrunk() {
        let tmp = tempfile::tempdir().unwrap();
        let made = convert_sideways(tmp.path(), Order { longest: Some(40), ..JPG });
        let made = pixels(&made, PictureFormat::Png, None).unwrap().unwrap();
        // 옆으로 누운 80 × 40을 오른쪽으로 돌려 세웠다. 왼쪽 위에 있던 빨강이 오른쪽 위로 간다.
        assert_eq!((made.1, made.2), (20, 40));
        assert!(is_near(color_at(&made, 16, 4), [0, 0, 255]) && is_near(color_at(&made, 4, 4), [0, 255, 0]));
        // 줄이지 않으면 다시 누르지 않고 그대로 둔다.
        let whole = convert_sideways(tmp.path(), JPG);
        assert_eq!(whole, fs::read(tmp.path().join("누운 사진.jpg")).unwrap());
    }

    /// 돌려서 보라고 적은 JPG를 바꾼다.
    fn convert_sideways(dir: &Path, order: Order) -> Vec<u8> {
        let page = pixels(&sample(80, 40), PictureFormat::Jpeg, None).unwrap().unwrap();
        let jpeg = jpeg(&page, 92).unwrap();
        // 항목 하나짜리 기록. 방향(0x0112)은 6이다.
        let turn = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let path = dir.join("누운 사진.jpg");
        fs::write(&path, [&jpeg[..2], turn, &jpeg[2..]].concat()).unwrap();
        convert(&path, order).unwrap()
    }

    /// 사진들을 묶어 만든 PDF에 든 그림
    fn bound(dir: &Path, files: &[(&str, Vec<u8>)]) -> Vec<Vec<u8>> {
        let paths: Vec<_> = files.iter().map(|(name, _)| dir.join(name)).collect();
        paths.iter().zip(files).for_each(|(path, (_, bytes))| fs::write(path, bytes).unwrap());
        let to = dir.join("묶음");
        let failed = pdf::merge(&paths, &[], 1, &to, &mut |_, _| true).unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        let made = Document::load(&to).unwrap();
        let picture = |page| {
            let list = made.get_page_images(page).unwrap();
            assert_eq!(list.len(), 1);
            list[0].content.to_vec()
        };
        made.page_iter().map(picture).collect()
    }

    #[test]
    fn a_jpg_put_in_a_document_keeps_its_look_but_not_its_record() {
        let tmp = tempfile::tempdir().unwrap();
        let decoded = |bytes: &[u8]| pixels(bytes, PictureFormat::Png, None).unwrap().unwrap();
        let (upright, lying, mirrored) = (taken(200, 100, 1), taken(200, 100, 6), taken(200, 100, 2));
        let made = bound(tmp.path(), &[("a.jpg", upright.clone()), ("b.jpg", lying), ("c.jpg", mirrored.clone())]);
        // 돌리는 것은 PDF가 하므로, 누운 사진도 점은 하나도 바뀌지 않는다.
        assert!(decoded(&made[0]) == decoded(&upright) && made[0] == made[1] && made[0].len() < upright.len());
        assert!(!made.iter().any(|bytes| bytes.windows(6).any(|part| part == b"secret")));
        // 뒤집힌 것은 풀어서 바로잡는다. 원래는 오른쪽으로 갈수록 붉다.
        let (made, before) = (decoded(&made[2]), decoded(&mirrored));
        assert!(color_at(&made, 10, 50)[2] > color_at(&made, 190, 50)[2] + 100, "{:?}", color_at(&made, 10, 50));
        assert!(is_near(color_at(&made, 10, 50), color_at(&before, 10, 50)));
    }

    #[test]
    fn every_page_of_a_scan_gets_its_own_page() {
        let tmp = tempfile::tempdir().unwrap();
        let page = |side: u32| pixels(&sample(side, 40), PictureFormat::Jpeg, None).unwrap().unwrap();
        let (a, b, c) = (page(80), page(60), page(100));
        assert_eq!(bound(tmp.path(), &[("스캔.tif", tiff(&[&a, &b, &c])), ("한 장.tif", tiff(&[&b]))]).len(), 4);
    }

    #[test]
    fn a_large_photo_shrinks_to_what_the_paper_shows() {
        let tmp = tempfile::tempdir().unwrap();
        let made = bound(tmp.path(), &[("큰 사진.jpg", taken(4000, 3000, 6))]);
        let (_, width, height) = pixels(&made[0], PictureFormat::Png, None).unwrap().unwrap();
        // 풀면서 바로 세운다.
        assert!((3500..3700).contains(&height) && width * 4 / 3 <= height + 2 && width < height, "{width} × {height}");
    }
}
