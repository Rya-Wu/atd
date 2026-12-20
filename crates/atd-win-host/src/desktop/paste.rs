use base64::{Engine, engine::general_purpose::STANDARD};

pub fn validate(text: &str) -> Result<(), &'static str> {
    let bytes = STANDARD.decode(text).map_err(|_| "图片编码无效")?;
    if bytes.len() > 4_000_000 {
        return Err("图片超过 4 MB，请缩小后粘贴");
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = decoder.read_info().map_err(|_| "无法读取 PNG 图片")?;
    let info = reader.info();
    if u64::from(info.width) * u64::from(info.height) > 4_000_000
        || info.animation_control.is_some()
    {
        return Err("请使用不超过 400 万像素的静态图片");
    }
    Ok(())
}
