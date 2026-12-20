//! New Office files and copy-on-write edits. Never open Office or evaluate formulas.
mod create;
mod edit;
mod position;
mod slides;

use super::{arg, files};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Seek, Write},
    path::Path,
};
use zip::{ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, String>;
type Archive<'a> = ZipWriter<&'a mut File>;

pub(super) fn schema() -> Value {
    let s = json!({"type":"string"});
    super::schema(
        "office_file",
        "Save a new workspace .docx, .xlsx or .pptx file (never overwrite). To create use empty source and find, and text with lines for paragraphs, TSV rows or slides (title and body separated by tabs). To edit set source to same-format file, find to a literal in a single text run and text to its replacement. All matching runs affected. Or set find to @atd:paragraph:3 for Word paragraph 3, @atd:slide:2:1 for slide2.xml paragraph 1, or @atd:sheet:1:B2 for sheet1.xml cell B2. Positions start at 1 in XML order. Replaces existing contents with plain text. No formulas or macros.",
        json!({"path":s,"source":s,"find":s,"text":s}),
    )
}

struct Plan<'a> {
    target: files::Local,
    source: Option<File>,
    extension: String,
    find: &'a str,
    text: &'a str,
    preview: String,
}

fn extension(path: &Path) -> Result<String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" | "xlsx" | "pptx" => Ok(ext),
        _ => Err("Use .docx, .xlsx or .pptx".into()),
    }
}

fn plan<'a>(dir: &Path, root: &Path, args: &'a Value) -> Result<Plan<'a>> {
    let target = files::target(root, arg(args, "path")?, dir)?;
    let ext = extension(&target.path)?;
    if target.path.try_exists().map_err(err)? {
        return Err("Choose a new destination for the Office file".into());
    }
    let from = arg(args, "source")?;
    let find = arg(args, "find")?;
    let text = arg(args, "text")?;
    if text.len() + find.len() > 32768
        || text.chars().chain(find.chars()).any(|c| {
            matches!(c, '\u{fffe}' | '\u{ffff}')
                || (c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
        })
    {
        return Err("Expected XML text up to 32 KiB".into());
    }
    let mut preview = format!("Create {}\n", target.path.display());
    let source = if from.is_empty() {
        if !find.is_empty() || text.trim().is_empty() {
            return Err("New documents require text and an empty find field".into());
        }
        preview.push_str(text);
        None
    } else {
        let local = files::target(root, from, dir)?;
        if find.is_empty() || ext != extension(&local.path)? {
            return Err("Edits need nonempty find and matching formats".into());
        }
        let mut file = local.open()?;
        let meta = file.metadata().map_err(err)?;
        if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
            return Err("Edit source limited to 4 MiB".into());
        }
        let mut hash = Sha256::new();
        std::io::copy(&mut file, &mut hash).map_err(err)?;
        file.rewind().map_err(err)?;
        let operation = if position::Position::parse(&ext, find)?.is_some() {
            "Replace the entire specified XML paragraph or cell with plain text. Mixed text styling may change."
        } else {
            "Replace all matches within individual text runs."
        };
        preview.push_str(&format!("Copy {} (SHA-256 {:x}). Existing links and formulas retained. {operation}\n- {find}\n+ {text}",local.path.display(),hash.finalize()));
        Some(file)
    };
    Ok(Plan {
        target,
        source,
        extension: ext,
        find,
        text,
        preview,
    })
}

pub(super) fn preview(dir: &Path, root: &Path, args: &Value) -> Result<String> {
    Ok(plan(dir, root, args)?.preview)
}

pub(super) fn execute(dir: &Path, root: &Path, args: &Value, approved: &str) -> Result<String> {
    let plan = plan(dir, root, args)?;
    super::confirm(approved, &plan.preview)?;
    let parent = plan.target.path.parent().ok_or("Missing destination")?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
    let mut zip = ZipWriter::new(tmp.as_file_mut());
    let action = if let Some(file) = plan.source {
        let count = edit::replace(&mut zip, file, &plan.extension, plan.find, plan.text)?;
        format!("Replaced {count} occurrences in copy")
    } else {
        create::document(&mut zip, &plan.extension, plan.text)?;
        "Created document".into()
    };
    zip.finish().map_err(err)?.sync_all().map_err(err)?;
    tmp.persist_noclobber(&plan.target.path)
        .map_err(|e| err(e.error))?;
    Ok(action)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn part(zip: &mut Archive<'_>, name: &str, content: impl AsRef<[u8]>) -> Result<()> {
    zip.start_file(name, SimpleFileOptions::default())
        .map_err(err)?;
    zip.write_all(content.as_ref()).map_err(err)
}
