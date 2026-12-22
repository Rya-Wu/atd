use atd_win_contracts::document::decode_text;
use calamine::{Reader, Xlsx};
use quick_xml::events::Event;
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::Path,
};
use zip::ZipArchive;

const MAX_TEXT: usize = 48 * 1024;
const MAX_XML: u64 = 16 * 1024 * 1024;

#[derive(Default)]
struct Text(String);
impl Text {
    fn add(&mut self, s: &str) -> bool {
        if self.0.len() + s.len() > MAX_TEXT {
            self.0
                .push_str(&s[..s.floor_char_boundary(MAX_TEXT - self.0.len())]);
            self.0
                .push_str("\n[Truncated at 48 KiB. Remaining text and later sections omitted.]");
            false
        } else {
            self.0.push_str(s);
            true
        }
    }
}

fn pdf(file: File) -> Result<String, String> {
    let document = lopdf::Document::load_from(file).map_err(|e| e.to_string())?;
    if document.is_encrypted() {
        return Err("Encrypted PDF unsupported".into());
    }
    let mut out = Text::default();
    let pages = document.get_pages();
    for &page in pages.keys().take(256) {
        let content = match document.extract_text(&[page]) {
            Ok(text) if !text.trim().is_empty() => text,
            _ => "[Skipped: no readable text layer]".to_string(),
        };
        if !out.add(&format!("\nPage {page}/{}\n{content}", pages.len())) {
            return Ok(out.0);
        }
    }
    if pages.len() > 256 {
        out.add("\n[Pages after 256 omitted]");
    }
    Ok(out.0)
}

fn workbook(file: File) -> Result<String, String> {
    let mut book = Xlsx::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut out = Text::default();
    out.add("[Cell values only. Cached results may be stale. Formatting and charts omitted.]\n");
    for sheet in book.sheet_names() {
        if !out.add(&format!("\nSheet: {sheet}\n")) {
            break;
        }
        let mut cells = match book.worksheet_cells_reader(&sheet) {
            Ok(c) => c,
            Err(_) => {
                if !out.add("[Skipped: unreadable worksheet]") {
                    break;
                }
                continue;
            }
        };
        while let Some(cell) = cells.next_cell().map_err(|e| e.to_string())? {
            let (row, col) = cell.get_position();
            if !out.add(&format!(
                "R{}C{}: {}\n",
                row + 1,
                col + 1,
                calamine::Data::from(cell.get_value().clone())
            )) {
                return Ok(out.0);
            }
        }
    }
    Ok(out.0)
}

fn paragraphs(input: impl Read, out: &mut Text) -> Result<bool, String> {
    let mut xml = quick_xml::Reader::from_reader(BufReader::new(input.take(MAX_XML)));
    let mut buf = Vec::new();
    let mut text = false;
    loop {
        let event = xml.read_event_into(&mut buf).map_err(|e| e.to_string())?;
        let piece = match event {
            Event::Eof => return Ok(true),
            Event::Start(tag) if tag.local_name().as_ref() == "t" => {
                text = true;
                ""
            }
            Event::End(tag) if tag.local_name().as_ref() == "t" => {
                text = false;
                ""
            }
            Event::End(tag) if tag.local_name().as_ref() == "p" => "\n",
            Event::Empty(tag) if tag.local_name().as_ref() == "tab" => "\t",
            Event::Empty(tag) if tag.local_name().as_ref() == "br" => "\n",
            Event::Text(ref t) if text => t.as_ref(),
            Event::GeneralRef(r) if text => {
                let name = r.as_ref();
                let value = quick_xml::escape::unescape(&format!("&{name};"))
                    .map_err(|e| e.to_string())?
                    .into_owned();
                if !out.add(&value) {
                    return Ok(false);
                }
                ""
            }
            _ => "",
        };
        if !out.add(piece) {
            return Ok(false);
        }
        buf.clear();
    }
}

fn office(file: File, format: &str) -> Result<String, String> {
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    if zip.len() > 4096 {
        return Err("Too many document parts".into());
    }
    let mut expanded = 0u64;
    for i in 0..zip.len() {
        let size = zip.by_index_raw(i).map_err(|e| e.to_string())?.size();
        expanded = expanded.saturating_add(size);
        if expanded > 32 * 1024 * 1024 || size > MAX_XML {
            return Err("Document exceeds decompression budget".into());
        }
    }
    if format == "xlsx" {
        let mut file = zip.into_inner();
        file.rewind().map_err(|e| e.to_string())?;
        return workbook(file);
    }
    let mut out = Text::default();
    out.add("[Body text only. Images, ancillary content and speaker notes omitted.]\n");
    if format == "docx" {
        paragraphs(
            zip.by_name("word/document.xml")
                .map_err(|e| e.to_string())?,
            &mut out,
        )?;
    } else {
        let mut parts: Vec<u32> = zip
            .file_names()
            .filter_map(|p| {
                p.ok()?
                    .strip_prefix("ppt/slides/slide")?
                    .strip_suffix(".xml")?
                    .parse()
                    .ok()
            })
            .collect();
        parts.sort_unstable();
        if parts.is_empty() {
            return Err("Presentation has no slides".into());
        }
        for part in parts {
            if !out.add(&format!("\nSlide part {part}\n")) {
                break;
            }
            let slide = zip
                .by_name(&format!("ppt/slides/slide{part}.xml"))
                .map_err(|e| e.to_string())?;
            if !paragraphs(slide, &mut out)? {
                break;
            }
        }
    }
    Ok(out.0)
}

pub(super) fn load(path: &Path, file: File) -> Result<String, String> {
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" | "xlsx" | "docx" | "pptx" if size > 12 * 1024 * 1024 => {
            Err("Document exceeds 12 MiB input budget".into())
        }
        "pdf" => pdf(file),
        "docx" | "pptx" | "xlsx" => office(file, &ext),
        _ => {
            let mut bytes = Vec::new();
            file.take(MAX_TEXT as u64 + 4)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.contains(&0) {
                return Err("Binary or non-UTF-8 file".into());
            }
            let mut text = Text::default();
            let decoded = match std::str::from_utf8(&bytes) {
                Ok(t) => t,
                Err(e) if e.error_len().is_none() && e.valid_up_to() > MAX_TEXT => {
                    std::str::from_utf8(&bytes[..e.valid_up_to()]).map_err(|e| e.to_string())?
                }
                Err(_) => return Err("Text files must use UTF-8".into()),
            };
            text.add(decoded);
            Ok(text.0)
        }
    }
}

pub(super) fn input_text(file: File, size: u64) -> Result<String, String> {
    let mut bytes = Vec::new();
    file.take(MAX_TEXT as u64 + 4)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let partial = (bytes.len() as u64) < size;
    if let Some(text) = decode_text(&bytes, partial) {
        let mut out = Text::default();
        if out.add(&text) && partial {
            out.0.push_str("\n[已截取开头部分]");
        }
        return Ok(out.0);
    }
    let head = &bytes[..bytes.len().min(32)];
    Ok(format!(
        "[二进制或未知编码，{size} 字节。仅提供文件头（十六进制），未解析正文。]\n{head:02X?}"
    ))
}

pub(super) fn listing(names: &str) -> String {
    let mut out = Text::default();
    out.add("[压缩包目录，未读取文件内容]\n");
    out.add(names);
    out.0
}

/// Never unpack to disk or recursively open embedded archives. Both the
/// amount decompressed and the returned text are bounded independently.
pub(super) fn archive(file: File) -> Result<String, String> {
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut out = Text::default();
    out.add(&format!(
        "[ZIP 共 {} 项。仅预览可读文本，跳过加密文件、链接和二进制内容。]\n",
        zip.len()
    ));
    // List first, so a long README cannot hide every other filename.
    for i in 0..zip.len() {
        let entry = zip.by_index_data(i).map_err(|e| e.to_string())?;
        let name = entry
            .name()
            .unwrap_or_else(|_| String::from_utf8_lossy(entry.name_raw()));
        if !out.add(&format!("{name:?} ({} bytes)\n", entry.size())) {
            return Ok(out.0);
        }
    }
    let mut remaining = 2 * 1024 * 1024;
    for i in 0..zip.len() {
        if remaining == 0 {
            out.add("\n[其余条目仅列出文件名和大小]");
            break;
        }
        let entry = zip.by_index_data(i).map_err(|e| e.to_string())?;
        let size = entry.size();
        if !entry.is_file() || entry.encrypted() || size == 0 {
            continue;
        }
        let Ok(reader) = zip.by_index(i) else {
            continue;
        };
        let name = reader
            .name()
            .unwrap_or_else(|_| String::from_utf8_lossy(reader.name_raw()))
            .into_owned();
        let mut bytes = Vec::new();
        let limit = remaining.min(8192).min(size);
        remaining -= limit;
        if reader.take(limit).read_to_end(&mut bytes).is_err() {
            continue;
        }
        let partial = size > bytes.len() as u64;
        if let Some(text) = decode_text(&bytes, partial)
            && (!out.add(&format!("\n{name:?}\n"))
                || !out.add(&text)
                || (partial && !out.add("\n[节选]")))
        {
            break;
        }
    }
    Ok(out.0)
}
