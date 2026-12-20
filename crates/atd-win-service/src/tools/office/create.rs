use super::{Archive, Result, part, slides};
use quick_xml::escape::escape;
use std::fmt::Write;

pub(super) fn rel(id: usize, kind: &str, target: &str) -> String {
    format!(
        r#"<Relationship Id="rId{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#
    )
}

pub(super) fn relations(zip: &mut Archive<'_>, path: &str, body: &str) -> Result<()> {
    part(
        zip,
        path,
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
        ),
    )
}

pub(super) fn content(name: &str, kind: &str) -> String {
    format!(
        r#"<Override PartName="/{name}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>"#
    )
}

pub(super) fn document(zip: &mut Archive<'_>, ext: &str, text: &str) -> Result<()> {
    let mut types = String::from(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#,
    );
    let (name, kind) = match ext {
        "docx" => {
            let mut doc = String::from(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
            );
            for line in text.lines() {
                doc.push_str("<w:p><w:r>");
                for (i, field) in line.split('\t').enumerate() {
                    if i > 0 {
                        doc.push_str("<w:tab/>");
                    }
                    write!(doc, r#"<w:t xml:space="preserve">{}</w:t>"#, escape(field)).unwrap();
                }
                doc.push_str("</w:r></w:p>");
            }
            doc.push_str("</w:body></w:document>");
            part(zip, "word/document.xml", doc)?;
            ("word/document.xml", "wordprocessingml.document.main")
        }
        "xlsx" => {
            workbook(zip, text)?;
            types.push_str(&content(
                "xl/worksheets/sheet1.xml",
                "spreadsheetml.worksheet",
            ));
            ("xl/workbook.xml", "spreadsheetml.sheet.main")
        }
        "pptx" => {
            slides::presentation(zip, text, &mut types)?;
            ("ppt/presentation.xml", "presentationml.presentation.main")
        }
        _ => return Err("Unknown document format".into()),
    };
    types.push_str(&content(name, kind));
    types.push_str("</Types>");
    part(zip, "[Content_Types].xml", types)?;
    relations(zip, "_rels/.rels", &rel(1, "officeDocument", name))
}

fn workbook(zip: &mut Archive<'_>, text: &str) -> Result<()> {
    part(
        zip,
        "xl/workbook.xml",
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    )?;
    relations(
        zip,
        "xl/_rels/workbook.xml.rels",
        &rel(1, "worksheet", "worksheets/sheet1.xml"),
    )?;
    let mut sheet = String::from(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    );
    let mut cells = 0;
    for (row, line) in text.lines().enumerate() {
        write!(sheet, r#"<row r="{}">"#, row + 1).unwrap();
        for (col, field) in line.split('\t').enumerate() {
            cells += 1;
            if cells > 10000 || field.encode_utf16().count() > 32767 {
                return Err("Excel limit: 10000 cells and 32767 characters per cell".into());
            }
            let mut index = col + 1;
            let mut label = String::new();
            while index != 0 {
                index -= 1;
                label.insert(0, (b'A' + (index % 26) as u8) as char);
                index /= 26;
            }
            write!(
                sheet,
                r#"<c r="{label}{}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                row + 1,
                escape(field)
            )
            .unwrap();
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    part(zip, "xl/worksheets/sheet1.xml", sheet)
}
