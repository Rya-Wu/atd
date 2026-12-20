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
