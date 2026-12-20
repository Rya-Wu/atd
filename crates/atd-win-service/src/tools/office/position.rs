//! Address individual OOXML parts without loading a document model or running Office.
use super::{Result, err};
use quick_xml::{Reader, escape::escape, events::Event};

pub(super) enum Position<'a> {
    Paragraph(String, usize),
    Cell(String, &'a str),
}
fn number(s: &str) -> Result<usize> {
    s.parse::<usize>()
        .ok()
        .filter(|v| (1..=1_048_576).contains(v))
        .ok_or_else(|| "Invalid Office position".into())
}
impl<'a> Position<'a> {
    pub fn parse(ext: &str, find: &'a str) -> Result<Option<Self>> {
        if !find.starts_with("@atd:") {
            return Ok(None);
        }
        let parts: Vec<_> = find.split(':').collect();
        Ok(Some(match (ext, parts.as_slice()) {
            ("docx", [_, "paragraph", n]) => {
                Self::Paragraph("word/document.xml".into(), number(n)?)
            }
            ("pptx", [_, "slide", slide, n]) => Self::Paragraph(
                format!("ppt/slides/slide{}.xml", number(slide)?),
                number(n)?,
            ),
            ("xlsx", [_, "sheet", sheet, cell]) => {
                let letters = cell.bytes().take_while(u8::is_ascii_uppercase).count();
                if !(1..=3).contains(&letters) {
                    return Err("Expected A1 cell reference".into());
                }
                number(&cell[letters..])?;
                Self::Cell(format!("xl/worksheets/sheet{}.xml", number(sheet)?), cell)
            }
            _ => return Err("Invalid Office position or format".into()),
        }))
    }
    pub fn edit(
        &self,
        part: &str,
        xml: &str,
        text: &str,
        budget: usize,
    ) -> Result<(String, usize)> {
        let path = match self {
            Self::Cell(path, _) | Self::Paragraph(path, _) => path,
        };
        if path != part {
            return Ok((xml.into(), 0));
        }
        let mut reader = Reader::from_str(xml);
        let mut paragraph = 0;
        let mut selected = false;
        let mut found = false;
        let mut out = String::new();
        let mut cursor = 0;
        let escaped = escape(text);
        loop {
            let start = reader.buffer_position() as usize;
            match reader.read_event().map_err(err)? {
                Event::DocType(_) => return Err("DTD unsupported".into()),
                Event::Start(tag) if tag.local_name().as_ref() == "c" => {
                    let Self::Cell(_, cell) = self else { continue };
                    if tag
                        .try_get_attribute("r")
                        .map_err(err)?
                        .is_none_or(|r| r.value.as_ref() != *cell)
                    {
                        continue;
                    }
                    if found || tag.name().as_ref() != "c" || text.encode_utf16().count() > 32767 {
                        return Err("Unsupported or duplicate cell".into());
                    }
                    let span = reader.read_to_end(tag.name()).map_err(err)?;
                    let mut contents =
                        Reader::from_str(&xml[span.start as usize..span.end as usize]);
                    loop {
                        match contents.read_event().map_err(err)? {
                            Event::Start(e) | Event::Empty(e)
                                if matches!(e.local_name().as_ref(), "f" | "extLst") =>
                            {
                                return Err("Formula or extension cell cannot be replaced".into());
                            }
                            Event::Eof => break,
                            _ => {}
                        }
                    }
                    let mut style = String::new();
                    if let Some(s) = tag.try_get_attribute("s").map_err(err)? {
                        let n = s.value.parse::<u32>().map_err(err)?;
                        style = format!(" s=\"{n}\"");
                    }
                    out.push_str(&xml[..start]);
                    out.push_str(&format!(r#"<c r="{cell}"{style} t="inlineStr"><is><t xml:space="preserve">{escaped}</t></is></c>"#));
                    found = true;
                    cursor = reader.buffer_position() as usize;
                }
                Event::Start(e) if e.local_name().as_ref() == "p" => {
                    paragraph += 1;
                    selected = matches!(self,Self::Paragraph(_,n) if *n==paragraph);
                }
                Event::End(e) if e.local_name().as_ref() == "p" => selected = false,
                Event::Start(e) if selected && e.local_name().as_ref() == "t" => {
                    let span = reader.read_to_end(e.name()).map_err(err)?;
                    out.push_str(&xml[cursor..span.start as usize]);
                    if !found {
                        out.push_str(&escaped);
                    }
                    found = true;
                    cursor = span.end as usize;
                }
                Event::Eof => break,
                _ => {}
            }
        }
        out.push_str(&xml[cursor..]);
        if out.len() > (xml.len() + budget).min(4 * 1024 * 1024) {
            return Err("Edited XML too large".into());
        }
        Ok((out, usize::from(found)))
    }
}
