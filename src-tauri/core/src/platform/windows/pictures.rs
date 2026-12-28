//! 화면(웹뷰)이 스스로 풀지 못하는 사진을 Windows의 기능으로 푼다.

use crate::{
    convert::picture::{same, Pixels},
    error::{AppError, Result},
    model::PictureFormat,
    preview::picture::{bmp, png},
};
use std::{fs, path::Path};
use windows::{
    core::GUID,
    Foundation::{PropertyType, PropertyValue},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapPropertySet,
        BitmapTransform, BitmapTypedValue, ColorManagementMode, ExifOrientationMode,
    },
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
};

/// 화면에 내보내는 사진의 가장 긴 변. 더 크면 줄인다.
const LONGEST: u32 = 4096;
/// 눈으로는 원본과 가릴 수 없는 정도. 1이면 가장 좋지만 파일이 몇 배로 커진다
const QUALITY: f32 = 0.92;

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

/// JPG로 적는다. `pixels`는 위에서부터 적은 BGRA다.
pub fn jpeg(pixels: &Pixels) -> Result<Vec<u8>> {
    encode(BitmapEncoder::JpegEncoderId, &[pixels])
}

fn encode(kind: impl FnOnce() -> windows::core::Result<GUID> + Send, pages: &[&Pixels]) -> Result<Vec<u8>> {
    apart(|| {
        let kind = kind()?;
        let options = BitmapPropertySet::new()?;
        // TIFF에는 화질이 없다.
        if kind != BitmapEncoder::TiffEncoderId()? {
            let quality = BitmapTypedValue::Create(&PropertyValue::CreateSingle(QUALITY)?, PropertyType::Single)?;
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

fn decode(picture: &BitmapDecoder, most: u32, alpha: BitmapAlphaMode) -> Result<Pixels> {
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
        convert::picture::{convert, tests::sample, Order},
        error::ErrorCode,
    };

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
        let Ok(heic) = encode(BitmapEncoder::HeifEncoderId, &[&source]) else {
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
        fs::write(&path, encode(BitmapEncoder::TiffEncoderId, &[&page]).unwrap()).unwrap();
        assert!(same(&convert(&path, JPG).unwrap(), PictureFormat::Jpeg));
        fs::write(&path, encode(BitmapEncoder::TiffEncoderId, &[&page, &page]).unwrap()).unwrap();
        let error = convert(&path, JPG).unwrap_err();
        assert_eq!(
            (error.code, error.message.as_str()),
            (ErrorCode::Unsupported, "여러 장이 든 파일은 바꿀 수 없습니다")
        );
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
        let jpeg = jpeg(&page).unwrap();
        // 항목 하나짜리 기록. 방향(0x0112)은 6이다.
        let turn = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let path = dir.join("누운 사진.jpg");
        fs::write(&path, [&jpeg[..2], turn, &jpeg[2..]].concat()).unwrap();
        convert(&path, order).unwrap()
    }
}
