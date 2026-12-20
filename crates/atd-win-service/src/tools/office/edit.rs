use super::{Archive, File, Result, err, part};
use quick_xml::{
    Reader,
    escape::{escape, unescape},
    events::Event,
};
use std::io::Read;
use zip::ZipArchive;

fn editable(ext: &str, name: &str) -> bool {
    if !name.ends_with(".xml") {
        return false;
    }
    match ext {
        "docx" => {
            name == "word/document.xml"
                || name.starts_with("word/header")
                || name.starts_with("word/footer")
        }
        "xlsx" => name == "xl/sharedStrings.xml" || name.starts_with("xl/worksheets/sheet"),
        "pptx" => name.starts_with("ppt/slides/slide"),
        _ => false,
    }
}

pub(super) fn replace(
    out: &mut Archive<'_>,
    file: File,
    ext: &str,
    find: &str,
    text: &str,
) -> Result<usize> {
    let position = super::position::Position::parse(ext, find)?;
    let mut src = ZipArchive::new(file).map_err(err)?;
    if src.len() > 1024 {
        return Err("Too many Office parts".into());
    }
    let mut budget = 16 * 1024 * 1024;
    let mut count = 0;
    let mut manifest = false;
    for i in 0..src.len() {
        let entry = src.by_index(i).map_err(err)?;
        let name = entry.name().map_err(err)?.into_owned();
        if entry.enclosed_name().is_none()
            || entry.is_symlink()
            || name.contains(['\\', ':'])
            || name.to_ascii_lowercase().contains("vbaproject")
            || name.starts_with("_xmlsignatures/")
        {
            return Err("Signed, macro-enabled or unsafe package".into());
        }
        if entry.is_dir() {
            continue;
        }
        let mut buf = Vec::new();
        entry
            .take(4 * 1024 * 1024 + 1)
            .read_to_end(&mut buf)
            .map_err(err)?;
        if buf.len() > 4 * 1024 * 1024 || buf.len() > budget {
            return Err("Office package exceeds expansion limit".into());
        }
        budget -= buf.len();
        if name == "[Content_Types].xml" {
            let types = std::str::from_utf8(&buf).map_err(err)?.to_ascii_lowercase();
            if types.contains("macroenabled") || types.contains("vbaproject") {
                return Err("Macros unsupported".into());
            }
            let expected = match ext {
                "docx" => "wordprocessingml.document.main+xml",
                "xlsx" => "spreadsheetml.sheet.main+xml",
                "pptx" => "presentationml.presentation.main+xml",
                _ => return Err("Unsupported Office format".into()),
            };
            if !types.contains(expected) {
                return Err("Office content does not match the requested format".into());
            }
            manifest = true;
        }
        if editable(ext, &name) {
            let xml = std::str::from_utf8(&buf).map_err(err)?;
            let (changed, n) = if let Some(pos) = &position {
                pos.edit(&name, xml, text, budget)?
            } else {
                replace_runs(xml, find, text, budget)?
            };
            budget -= changed.len().saturating_sub(buf.len());
            count += n;
            part(out, &name, changed)?;
        } else {
            part(out, &name, buf)?;
        }
    }
    if !manifest || count == 0 || (position.is_some() && count != 1) {
        return Err("No matching Office text runs. Split runs and formulas are excluded.".into());
    }
    Ok(count)
}

// Copy all bytes outside edited elements verbatim, preserving namespaces and formatting.
fn replace_runs(xml: &str, find: &str, text: &str, budget: usize) -> Result<(String, usize)> {
    let mut reader = Reader::from_str(xml);
    let mut output = String::new();
    let mut previous = 0;
    let mut count = 0;
    let replacement = escape(text);
    loop {
        match reader.read_event().map_err(err)? {
            Event::Start(tag) if tag.local_name().as_ref() == "t" => {
                let begin = reader.buffer_position() as usize;
                let range = reader.read_to_end(tag.name()).map_err(err)?;
                let end = range.end as usize;
                let raw = xml.get(begin..end).ok_or("Invalid XML text range")?;
                if raw.contains('<') {
                    continue;
                }
                let decoded = unescape(raw).map_err(err)?;
                let n = decoded.matches(find).count();
                if n == 0 {
                    continue;
                }
                let projected = n
                    .saturating_mul(replacement.len())
                    .saturating_add(decoded.len() - n * find.len());
                let limit = (xml.len() + budget).min(4 * 1024 * 1024);
                if projected > limit || output.len() + begin - previous + projected > limit {
                    return Err("Replacement too large".into());
                }
                output.push_str(&xml[previous..begin]);
                let mut pieces = decoded.split(find);
                output.push_str(&escape(pieces.next().unwrap_or_default()));
                for piece in pieces {
                    output.push_str(&replacement);
                    output.push_str(&escape(piece));
                    if output.len() > limit {
                        return Err("Replacement too large".into());
                    }
                }
                previous = end;
                count += n;
            }
            Event::DocType(_) => return Err("Office DTD unsupported".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if output.len() + xml.len() - previous > (xml.len() + budget).min(4 * 1024 * 1024) {
        return Err("Replacement too large".into());
    }
    output.push_str(&xml[previous..]);
    Ok((output, count))
}
