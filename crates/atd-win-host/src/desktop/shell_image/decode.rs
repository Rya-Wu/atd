// Decode installed Windows image formats on the existing import worker.
// The WebView receives only the bounded first frame, never a local path.
use windows::{
    Graphics::Imaging::*,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

pub(super) fn first_frame(bytes: &[u8]) -> Result<(Vec<u8>, bool), &'static str> {
    // SAFETY: this fresh file worker releases every interface before uninitializing WinRT.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).map_err(|_| "无法初始化图片解码器")?;
        let result = decode(bytes);
        RoUninitialize();
        result.map_err(|_| "无法解码此图片。请检查图片完整性或安装对应的 Windows 图像扩展。")
    }
}

fn decode(bytes: &[u8]) -> windows::core::Result<(Vec<u8>, bool)> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(bytes)?;
    stream.WriteAsync(&writer.DetachBuffer()?)?.join()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let multiple = decoder.FrameCount()? > 1;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    if w == 0 || h == 0 || w.max(h) > 65535 || u64::from(w) * u64::from(h) > 100_000_000 {
        return Err(windows::core::Error::from(
            windows::Win32::Foundation::E_INVALIDARG,
        ));
    }
    let transform = BitmapTransform::new()?;
    let scale = (w.max(h) as f64 / 1536.).max(1.);
    let width = ((w as f64 / scale) as u32).max(1);
    let height = ((h as f64 / scale) as u32).max(1);
    transform.SetScaledWidth(width)?;
    transform.SetScaledHeight(height)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )?
        .join()?
        .DetachPixelData()?;
    let (width, height) = if decoder.OrientedPixelWidth()? != w {
        (height, width)
    } else {
        (width, height)
    };
    let mut result = Vec::new();
    let mut encoder = png::Encoder::new(&mut result, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels))
        .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    Ok((result, multiple))
}
