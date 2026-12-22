use super::{
    Archive, Result,
    create::{content, rel, relations},
    part,
};
use quick_xml::escape::escape;
use std::fmt::Write;

const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const GROUP: &str =
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;

fn shape(id: u32, line: &str, top: u32, height: u32, size: u32, color: &str) -> String {
    let mut paras = String::new();
    for field in line.split('\t') {
        write!(paras,r#"<a:p><a:r><a:rPr sz="{size}"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>"#,escape(field)).unwrap();
    }
    format!(
        r#"<p:sp>
<p:nvSpPr><p:cNvPr id="{id}" name="Text {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
<p:spPr><a:xfrm><a:off x="700000" y="{top}"/><a:ext cx="10700000" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>
<p:txBody><a:bodyPr><a:normAutofit/></a:bodyPr><a:lstStyle/>{paras}</p:txBody></p:sp>"#
    )
}

pub(super) fn presentation(zip: &mut Archive<'_>, text: &str, types: &mut String) -> Result<()> {
    let mut ids = String::new();
    let mut links = rel(1, "slideMaster", "slideMasters/slideMaster1.xml");
    for (index, line) in text.lines().enumerate() {
        if index >= 100 || line.len() > 4096 || line.split('\t').count() > 32 {
            return Err("Use up to 100 slides with 4096 bytes and 32 paragraphs each".into());
        }
        let n = index + 1;
        let (title, body) = line.split_once('\t').unwrap_or((line, ""));
        let heading = shape(2, title, 500000, 1350000, 3200, "153B67");
        let detail = shape(3, body, 1970000, 4200000, 2000, "263648");
        let name = format!("slides/slide{n}.xml");
        part(
            zip,
            &format!("ppt/{name}"),
            format!(
                r#"<p:sld {NS}><p:cSld><p:spTree>{GROUP}{heading}{detail}</p:spTree></p:cSld></p:sld>"#
            ),
        )?;
        relations(
            zip,
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            &rel(1, "slideLayout", "../slideLayouts/slideLayout1.xml"),
        )?;
        links.push_str(&rel(n + 1, "slide", &name));
        write!(ids, r#"<p:sldId id="{}" r:id="rId{}"/>"#, 255 + n, n + 1).unwrap();
        types.push_str(&content(&format!("ppt/{name}"), "presentationml.slide"));
    }
    part(
        zip,
        "ppt/presentation.xml",
        format!(
            r#"<p:presentation {NS}>
<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
<p:sldIdLst>{ids}</p:sldIdLst>
<p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
        ),
    )?;
    relations(zip, "ppt/_rels/presentation.xml.rels", &links)?;
    let master = "ppt/slideMasters/slideMaster1.xml";
    let layout = "ppt/slideLayouts/slideLayout1.xml";
    types.push_str(&content(master, "presentationml.slideMaster"));
    types.push_str(&content(layout, "presentationml.slideLayout"));
    types.push_str(&content("ppt/theme/theme1.xml", "theme"));
    part(
        zip,
        master,
        format!(
            r#"<p:sldMaster {NS}>
<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></p:bgPr></p:bg><p:spTree>{GROUP}</p:spTree></p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
        ),
    )?;
    relations(
        zip,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &(rel(1, "slideLayout", "../slideLayouts/slideLayout1.xml")
            + &rel(2, "theme", "../theme/theme1.xml")),
    )?;
    part(
        zip,
        layout,
        format!(
            r#"<p:sldLayout {NS} type="blank"><p:cSld name="Blank"><p:spTree>{GROUP}</p:spTree></p:cSld></p:sldLayout>"#
        ),
    )?;
    relations(
        zip,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &rel(1, "slideMaster", "../slideMasters/slideMaster1.xml"),
    )?;
    part(zip, "ppt/theme/theme1.xml", theme())
}

fn theme() -> String {
    let mut colors = String::new();
    for (key, color) in [
        ("dk1", "000000"),
        ("lt1", "FFFFFF"),
        ("dk2", "263648"),
        ("lt2", "F4F8FC"),
        ("accent1", "153B67"),
        ("accent2", "227C85"),
        ("accent3", "275DAD"),
        ("accent4", "A35324"),
        ("accent5", "72538F"),
        ("accent6", "457F3E"),
        ("hlink", "175DB8"),
        ("folHlink", "694A9B"),
    ] {
        write!(colors, r#"<a:{key}><a:srgbClr val="{color}"/></a:{key}>"#).unwrap();
    }
    let font = r#"<a:latin typeface="Calibri"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface="Arial"/>"#;
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let lines = format!(r#"<a:ln w="12700">{fill}</a:ln>"#).repeat(3);
    let fills = fill.repeat(3);
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        r#"<a:theme {NS} name="Piu"><a:themeElements>
<a:clrScheme name="Piu">{colors}</a:clrScheme>
<a:fontScheme name="Piu"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme>
<a:fmtScheme name="Piu"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme>
</a:themeElements></a:theme>"#
    )
}
