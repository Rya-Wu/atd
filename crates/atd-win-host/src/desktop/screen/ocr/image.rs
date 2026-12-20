use base64::{Engine, engine::general_purpose::STANDARD};

pub(super) struct Gray {
    pub(super) data: Vec<u8>,
    pub(super) width: usize,
    pub(super) height: usize,
}

fn intensity(pixel: &[u8]) -> u8 {
    let luma = match pixel {
        [r, g, b, ..] => {
            ((77 * u32::from(*r) + 150 * u32::from(*g) + 29 * u32::from(*b)) >> 8) as u8
        }
        [y, ..] => *y,
        [] => return 255,
    };
    let alpha = match pixel {
        [_, a] | [_, _, _, a] => *a,
        _ => 255,
    };
    255 - ((u16::from(255 - luma) * u16::from(alpha)) / 255) as u8
}
impl Gray {
    pub(super) fn rgb(rgb: Vec<u8>, width: usize, height: usize) -> Self {
        Self {
            data: rgb
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| intensity(p))
                .collect(),
            width,
            height,
        }
    }
    pub(super) fn from_png(encoded: &str) -> Result<Self, String> {
        let file = STANDARD.decode(encoded).map_err(|_| "图片编码无效")?;
        if file.len() > 4_000_000 {
            return Err("图片超过 4 MB".into());
        }
        let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|_| "无法读取 PNG 图片")?;
        let info = reader.info();
        if u64::from(info.width) * u64::from(info.height) > 4_000_000
            || info.animation_control.is_some()
        {
            return Err("请使用不超过 400 万像素的静态图片".into());
        }
        let mut buf = vec![0; reader.output_buffer_size().ok_or("无法读取图片尺寸")?];
        let output = reader.next_frame(&mut buf).map_err(|_| "图片解码失败")?;
        let data = buf[..output.buffer_size()]
            .chunks_exact(output.color_type.samples())
            .map(intensity)
            .collect();
        Ok(Self {
            width: output.width as usize,
            height: output.height as usize,
            data,
        })
    }

    pub(super) fn prepare(&self, limit: usize) -> Self {
        let span = self.width.max(self.height);
        let invert = self.data.iter().filter(|&&x| x < 128).count() > self.data.len() / 2;
        let zoom = if self.data.len() <= 1_000_000 && span <= limit / 2 {
            2
        } else {
            1
        };
        let width = (self.width * zoom * limit / span.max(limit)).max(1);
        let height = (self.height * zoom * limit / span.max(limit)).max(1);
        let stride = width.next_multiple_of(4).min(limit);
        let mut data = vec![255; stride * height];
        for y in 0..height {
            let src = (y * self.height / height) * self.width;
            for x in 0..width {
                let value = self.data[src + x * self.width / width];
                data[y * stride + x] = if invert { 255 - value } else { value };
            }
        }
        Self {
            data,
            width: stride,
            height,
        }
    }
}
