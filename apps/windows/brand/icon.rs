use std::fs;

// ICO accepts PNG frames directly. Package the original app artwork without resampling.
pub fn icon(dir: &str) -> Vec<u8> {
    let mut bytes = vec![0, 0, 1, 0, 5, 0];
    let mut images = Vec::new();
    for size in [16, 32, 64, 128, 256] {
        let path = format!("{dir}/{size}.png");
        println!("cargo:rerun-if-changed={path}");
        let image = fs::read(path).expect("Piu icon");
        bytes.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        bytes.extend((image.len() as u32).to_le_bytes());
        bytes.extend(((86 + images.len()) as u32).to_le_bytes());
        images.extend(image);
    }
    bytes.extend(images);
    bytes
}
