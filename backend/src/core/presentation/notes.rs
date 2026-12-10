use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PresentationSourceNote {
    pub citation: String,
    pub title: String,
    pub location: String,
    pub version: String,
}

pub(super) fn validate_notes(field: &str, slide: &PresentationSlide) -> Result<(), SkerryError> {
    validate_text(
        &format!("{field}.speaker_notes"),
        &slide.speaker_notes,
        3_000,
        true,
    )?;
    let mut seen = HashSet::new();
    for (index, source) in slide.source_notes.iter().enumerate() {
        let name = format!("{field}.source_notes[{index}]");
        if !slide.citations.contains(&source.citation) || !seen.insert(&source.citation) {
            return Err(validation_error(&format!(
                "{name} 需要对应本页未重复的出处编号"
            )));
        }
        validate_text(&format!("{name}.title"), &source.title, 200, false)?;
        validate_text(&format!("{name}.location"), &source.location, 600, false)?;
        validate_text(&format!("{name}.version"), &source.version, 160, false)?;
    }
    Ok(())
}

pub(super) fn content(slide: &PresentationSlide) -> Vec<String> {
    let mut paragraphs = vec![slide.title.clone()];
    let notes = if slide.speaker_notes.trim().is_empty() {
        // Old presentation specifications remain readable and editable.
        &slide.takeaway
    } else {
        &slide.speaker_notes
    };
    paragraphs.extend(notes.lines().map(str::to_owned));
    if !slide.source_notes.is_empty() {
        paragraphs.push(String::new());
        paragraphs.push("资料出处（编排时冻结的版本）".into());
        for source in &slide.source_notes {
            paragraphs.push(format!("[{}] {}", source.citation, source.title));
            paragraphs.push(format!("位置：{}", source.location));
            paragraphs.push(format!("版本：{}", source.version));
        }
    } else if !slide.citations.is_empty() {
        paragraphs.push(format!("报告中的出处编号：{}", slide.citations.join("、")));
    }
    paragraphs
}

pub(super) fn document(paragraphs: &[String]) -> String {
    let paragraphs = paragraphs.iter().map(|line| format!(
        r#"<a:p><a:r><a:rPr lang="zh-CN" sz="1200"/><a:t>{}</a:t></a:r><a:endParaRPr lang="zh-CN"/></a:p>"#,
        xml_escape(line)
    )).collect::<String>();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr><p:sp><p:nvSpPr><p:cNvPr id="2" name="讲者说明与资料出处"/><p:cNvSpPr txBox="1"/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="685800"/><a:ext cx="5486400" cy="7772400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{paragraphs}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
    )
}

pub(super) fn slide_relationships(number: usize) -> String {
    SLIDE_RELS.replace("</Relationships>", &format!(r#"<Relationship Id="rIdNotes" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{number}.xml"/></Relationships>"#))
}

pub(super) fn relationships(number: usize) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="../notesMasters/notesMaster1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide{number}.xml"/></Relationships>"#
    )
}

pub(super) const MASTER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" bg1="lt1" bg2="lt2" folHlink="folHlink" hlink="hlink" tx1="dk1" tx2="dk2"/><p:notesStyle><a:lvl1pPr><a:defRPr sz="1200"/></a:lvl1pPr></p:notesStyle></p:notesMaster>"#;

pub(super) const MASTER_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/></Relationships>"#;
