use super::*;
use serde_json::{json, Value};

fn short_deck() -> Value {
    json!({
        "schema_version":"2.0", "title":"等待如何被隐藏", "subtitle":"机制解释",
        "audience":"研发团队", "core_message":"把准备与执行重叠，减少暴露的等待。",
        "slides":[
            {"layout":"statement", "role":"claim", "estimated_seconds":40,
             "title":"串行准备使设备等待", "takeaway":"准备工作位于设备执行的关键路径。",
             "body":["准备与执行串行发生。"], "citations":["S1"]},
            {"layout":"summary", "role":"summary", "estimated_seconds":30,
             "title":"等待减少来自依赖重排", "takeaway":"能否重叠取决于数据依赖。",
             "body":["先核对准备与执行是否独立。"], "citations":["S1"]}
        ]
    })
}

fn read_part(path: &Path, name: &str) -> String {
    let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn keep_fixture(path: &Path) {
    if let Some(directory) = std::env::var_os("SKERRY_PPT_LAYOUT_FIXTURE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::copy(path, directory.join(path.file_name().unwrap())).unwrap();
    }
}

#[test]
fn test_pptx_contains_speaker_notes_and_frozen_source_locations() {
    let mut payload = short_deck();
    payload["slides"][0]["speaker_notes"] =
        json!("先解释原有依赖，再说明哪些准备可提前。更快的实测结论需要单独的性能证据。");
    payload["slides"][0]["source_notes"] = json!([
        {"citation":"S1", "title":"执行时序", "location":"架构书 / 调度与执行", "version":"revision-2026-11"}
    ]);
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("notes.pptx");
    render_pptx(&spec, &output).unwrap();
    keep_fixture(&output);
    let notes = read_part(&output, "ppt/notesSlides/notesSlide2.xml");
    assert!(notes.contains("先解释原有依赖"));
    assert!(
        notes.contains("S1")
            && notes.contains("架构书 / 调度与执行")
            && notes.contains("revision-2026-11")
    );
    let slide_rels = read_part(&output, "ppt/slides/_rels/slide2.xml.rels");
    assert!(
        slide_rels.contains("notesSlide") && slide_rels.contains("../notesSlides/notesSlide2.xml")
    );
    let note_rels = read_part(&output, "ppt/notesSlides/_rels/notesSlide2.xml.rels");
    assert!(note_rels.contains("../slides/slide2.xml") && note_rels.contains("notesMaster"));
    assert!(read_part(&output, "[Content_Types].xml").contains("notesSlide+xml"));
}

#[test]
fn test_timeline_renders_overlapping_work_and_wait_without_measured_time() {
    let mut payload = short_deck();
    let slide = &mut payload["slides"][0];
    slide["layout"] = json!("timeline");
    slide["body"] = json!([]);
    slide["timeline"] = json!({
        "context":"后续准备与当前执行可以独立进行",
        "columns":["准备", "执行", "继续执行"],
        "lanes":[
            {"label":"CPU", "blocks":[{"start":0,"span":1,"label":"准备当前请求","kind":"work"}, {"start":1,"span":2,"label":"准备后续请求","kind":"work"}]},
            {"label":"设备", "blocks":[{"start":0,"span":1,"label":"等待准备","kind":"wait"}, {"start":1,"span":2,"label":"执行当前请求","kind":"work"}]}
        ]
    });
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("timeline.pptx");
    render_pptx(&spec, &output).unwrap();
    keep_fixture(&output);
    let xml = read_part(&output, "ppt/slides/slide2.xml");
    for label in [
        "CPU",
        "设备",
        "准备后续请求",
        "等待准备",
        "执行当前请求",
        "非耗时刻度",
    ] {
        assert!(xml.contains(label), "missing {label}");
    }
    // The lanes share the same grid; their simultaneous blocks are editable
    // shapes rather than a prose list that implies sequential execution.
    assert!(xml.contains("泳道工作") && xml.contains("泳道等待"));
    let mut malformed = payload.clone();
    malformed["slides"][0]["timeline"]["lanes"][0]["blocks"][1]["start"] = json!(0);
    assert!(parse_presentation_spec(&malformed.to_string(), 1)
        .unwrap_err()
        .to_string()
        .contains("重叠"));
    malformed = payload;
    malformed["slides"][0]["timeline"]["lanes"][0]["blocks"][1]["span"] = json!(4);
    assert!(parse_presentation_spec(&malformed.to_string(), 1)
        .unwrap_err()
        .to_string()
        .contains("范围"));
}

#[test]
fn test_state_change_explains_the_change_between_named_before_and_after_states() {
    let mut payload = short_deck();
    payload["slides"][0]["layout"] = json!("state_change");
    payload["slides"][0]["body"] = json!([]);
    payload["slides"][0]["state_change"] = json!({
        "before":{"title":"每次全量搬运", "points":["未使用的数据也进入设备"]},
        "after":{"title":"只搬运被选择的数据", "points":["保留完整索引以定位后续请求"]},
        "change":"把选择放在搬运之前", "effect":"减少传输的数据，选择开销需要计入总成本"
    });
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("change.pptx");
    render_pptx(&spec, &output).unwrap();
    keep_fixture(&output);
    let xml = read_part(&output, "ppt/slides/slide2.xml");
    for label in [
        "每次全量搬运",
        "只搬运被选择的数据",
        "把选择放在搬运之前",
        "减少传输的数据",
    ] {
        assert!(xml.contains(label), "missing {label}");
    }
    payload["slides"][0]["state_change"]["effect"] = json!("");
    assert!(parse_presentation_spec(&payload.to_string(), 1)
        .unwrap_err()
        .to_string()
        .contains("effect"));
}

#[test]
fn test_full_timeline_gives_each_editable_object_a_unique_office_identity() {
    let mut payload = short_deck();
    payload["slides"][0]["layout"] = json!("timeline");
    payload["slides"][0]["body"] = json!([]);
    payload["slides"][0]["timeline"] = json!({
        "context":"资源之间的依赖顺序", "columns":["甲","乙","丙","丁","戊","己"],
        "lanes":(0..4).map(|lane| json!({"label":format!("资源 {lane}"),
            "blocks":(0..6).map(|start| json!({"start":start,"span":1,"label":"执行","kind":"work"})).collect::<Vec<_>>()
        })).collect::<Vec<_>>()
    });
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let palette = Palette::for_theme(spec.theme);
    let xml = slide_document(
        palette.background,
        &content_slide_shapes(&spec.slides[0], &palette),
        2,
        3,
    );
    let ids = regex::Regex::new(r#"<p:cNvPr id="(\d+)""#).unwrap();
    let mut seen = HashSet::new();
    for captures in ids.captures_iter(&xml) {
        assert!(
            seen.insert(captures[1].to_owned()),
            "duplicate office object ID: {}",
            &captures[1]
        );
    }
}

#[test]
fn test_state_change_rejects_overloaded_prose_instead_of_shrinking_diagram_type() {
    let mut payload = short_deck();
    payload["slides"][0]["layout"] = json!("state_change");
    payload["slides"][0]["body"] = json!([]);
    payload["slides"][0]["state_change"] = json!({
        "before":{"title":"串行准备", "points":["原有工作承担必要的数据准备与同步。".repeat(5)]},
        "after":{"title":"独立准备", "points":["把独立的数据准备提前。"]},
        "change":"重排数据依赖", "effect":"减少关键路径上的等待"
    });
    let error = parse_presentation_spec(&payload.to_string(), 1)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("状态解释") && error.contains("可读字号"),
        "{error}"
    );
}

#[test]
fn test_speaker_note_facts_are_grounded_but_source_metadata_is_not_treated_as_measurement() {
    let mut payload = short_deck();
    payload["slides"][0]["speaker_notes"] = json!("单次耗时为 99 ms。");
    payload["slides"][0]["source_notes"] = json!([
        {"citation":"S1","title":"调度机制","location":"章节 2048 / 附录","version":"2026-11"}
    ]);
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let originals = BTreeMap::from([(1, "准备与执行可重叠。")]);
    assert!(validate_presentation_grounding(&spec, &originals).is_err());
    payload["slides"][0]["speaker_notes"] = json!("准备与执行可重叠。");
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    assert!(validate_presentation_grounding(&spec, &originals).is_ok());
}

#[test]
fn test_readable_process_body_does_not_fall_back_to_tiny_columns() {
    let mut payload = short_deck();
    payload["slides"][0]["layout"] = json!("process");
    payload["slides"][0]["body"] = json!([]);
    payload["slides"][0]["steps"] = json!([
        {"title":"识别依赖", "detail":"确定准备工作实际依赖哪些数据"},
        {"title":"移动准备", "detail":"把独立准备移出设备的等待路径"},
        {"title":"核对成本", "detail":"把准备本身的额外成本一并计入"}
    ]);
    let spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let palette = Palette::for_theme(spec.theme);
    let shapes = content_slide_shapes(&spec.slides[0], &palette);
    let body: Vec<_> = shapes
        .iter()
        .filter(|s| s.xml.contains("步骤内容") || s.xml.contains("步骤说明"))
        .collect();
    assert_eq!(body.len(), 3);
    for shape in body {
        assert!(
            shape.xml.contains("sz=\"1800\""),
            "process explanatory text should stay at 18 pt"
        );
    }
}

#[test]
fn test_editing_notes_replaces_only_the_selected_slide_and_its_notes() {
    let payload = short_deck();
    let mut spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original.pptx");
    let revised = dir.path().join("revised.pptx");
    render_pptx(&spec, &original).unwrap();
    edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([
            ("/title".into(), "重新安排准备工作".into()),
            (
                "/speaker_notes".into(),
                "先核对准备依赖，再解释可重叠的工作。".into(),
            ),
        ]),
    )
    .unwrap();
    render_pptx_page_revision(&spec, &original, &revised, 2).unwrap();
    assert!(read_part(&revised, "ppt/notesSlides/notesSlide2.xml").contains("先核对准备依赖"));
    let mut before = ZipArchive::new(File::open(&original).unwrap()).unwrap();
    let mut after = ZipArchive::new(File::open(&revised).unwrap()).unwrap();
    assert_eq!(before.len(), after.len());
    for index in 0..before.len() {
        let mut source = before.by_index(index).unwrap();
        let name = source.name().to_owned();
        if matches!(
            name.as_str(),
            "ppt/slides/slide2.xml" | "ppt/notesSlides/notesSlide2.xml"
        ) {
            continue;
        }
        let mut source_bytes = Vec::new();
        let mut result_bytes = Vec::new();
        source.read_to_end(&mut source_bytes).unwrap();
        after
            .by_name(&name)
            .unwrap()
            .read_to_end(&mut result_bytes)
            .unwrap();
        assert_eq!(
            source_bytes, result_bytes,
            "changed an unrelated part: {name}"
        );
    }
}

#[test]
fn test_new_visuals_expose_text_edits_but_keep_timing_and_source_identity_fixed() {
    let mut payload = short_deck();
    payload["slides"][0]["layout"] = json!("state_change");
    payload["slides"][0]["body"] = json!([]);
    payload["slides"][0]["state_change"] = json!({
        "before":{"title":"原有状态", "points":["同步准备"]},
        "after":{"title":"新的状态", "points":["独立准备"]},
        "change":"重排依赖", "effect":"暴露的等待减少"
    });
    let mut spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([
            (
                "/state_change/change".into(),
                "把独立准备移到执行之前".into(),
            ),
            (
                "/state_change/after/points/0".into(),
                "提前准备独立的数据".into(),
            ),
        ]),
    )
    .unwrap();
    assert_eq!(
        spec.slides[0].state_change.as_ref().unwrap().change,
        "把独立准备移到执行之前"
    );
    assert!(edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([("/source_notes/0/version".into(), "另一个版本".into())])
    )
    .is_err());
    payload["slides"][0]
        .as_object_mut()
        .unwrap()
        .remove("state_change");
    payload["slides"][0]["layout"] = json!("timeline");
    payload["slides"][0]["timeline"] = json!({
        "context":"依赖关系", "columns":["准备","执行"],
        "lanes":[
            {"label":"CPU", "blocks":[{"start":0,"span":2,"label":"准备任务","kind":"work"}]},
            {"label":"设备", "blocks":[{"start":0,"span":1,"label":"等待","kind":"wait"},{"start":1,"span":1,"label":"执行","kind":"work"}]}
        ]
    });
    let mut spec = parse_presentation_spec(&payload.to_string(), 1).unwrap();
    edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([(
            "/timeline/lanes/0/blocks/0/label".into(),
            "准备独立任务".into(),
        )]),
    )
    .unwrap();
    assert!(edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([("/timeline/lanes/0/blocks/0/start".into(), "1".into())])
    )
    .is_err());
}

#[test]
fn test_adding_notes_to_an_old_package_preserves_other_slide_bytes() {
    let mut spec = parse_presentation_spec(&short_deck().to_string(), 1).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let current = dir.path().join("current.pptx");
    let legacy = dir.path().join("legacy.pptx");
    let revised = dir.path().join("revised.pptx");
    render_pptx(&spec, &current).unwrap();
    // A package produced before speaker notes were supported has no notes parts,
    // master link, note relationship or content type declaration.
    let mut source = ZipArchive::new(File::open(&current).unwrap()).unwrap();
    let mut destination = ZipWriter::new(File::create(&legacy).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let declarations = regex::Regex::new(r#"<Override[^>]*notes[^>]*/>|<Relationship[^>]*notes[^>]*/>|<p:notesMasterIdLst>.*?</p:notesMasterIdLst>"#).unwrap();
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        if entry.name().starts_with("ppt/notes") {
            continue;
        }
        let name = entry.name().to_owned();
        let mut text = String::new();
        entry.read_to_string(&mut text).unwrap();
        let cleaned = declarations.replace_all(&text, "");
        write_part(&mut destination, options, &name, &cleaned).unwrap();
    }
    destination.finish().unwrap();
    edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([(
            "/speaker_notes".into(),
            "新的讲解也适用于旧版本演示。".into(),
        )]),
    )
    .unwrap();
    render_pptx_page_revision(&spec, &legacy, &revised, 2).unwrap();
    assert!(read_part(&revised, "ppt/notesSlides/notesSlide2.xml").contains("新的讲解"));
    assert!(read_part(&revised, "ppt/presentation.xml").contains("notesMasterId"));
    assert!(read_part(&revised, "[Content_Types].xml").contains("/ppt/notesSlides/notesSlide2.xml"));
    for name in ["ppt/slides/slide1.xml", "ppt/slides/slide3.xml"] {
        assert_eq!(read_part(&legacy, name), read_part(&revised, name));
    }
    assert_eq!(validate_pptx(&revised).unwrap().slide_count, 3);
}

#[test]
fn test_saved_v2_read_and_unrelated_page_edit_do_not_reject_old_dense_geometry() {
    let mut payload = short_deck();
    // This amount of prose fitted the previous renderer after shrinking body
    // type. New drafts must be shortened, but unchanged saved pages keep their
    // original package XML and remain available to the reader.
    payload["slides"][0]["body"] = json!(vec![
        "解释原有等待如何进入执行的关键路径。".repeat(6);
        3
    ]);
    assert!(parse_presentation_spec(&payload.to_string(), 1)
        .unwrap_err()
        .to_string()
        .contains("可读字号"));
    let mut saved = parse_saved_presentation_spec(&payload.to_string(), 1).unwrap();
    edit_page_text(
        &mut saved,
        3,
        &BTreeMap::from([("/title".into(), "核对可重叠工作的依赖".into())]),
    )
    .unwrap();
    assert!(validate_edited_presentation_spec(&saved, 1, 3).is_ok());
    assert!(validate_edited_presentation_spec(&saved, 1, 2)
        .unwrap_err()
        .to_string()
        .contains("可读字号"));
    assert!(validate_saved_presentation_spec(&saved, 1).is_ok());
    payload["slides"][0]["citations"] = json!(["S9"]);
    assert!(
        parse_saved_presentation_spec(&payload.to_string(), 1).is_err(),
        "saved artifacts still enforce source identity"
    );
}

#[test]
fn test_notes_only_revision_preserves_the_selected_visual_page_byte_for_byte() {
    let mut spec = parse_presentation_spec(&short_deck().to_string(), 1).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("original.pptx");
    let revised = dir.path().join("revised.pptx");
    render_pptx(&spec, &original).unwrap();
    edit_page_text(
        &mut spec,
        2,
        &BTreeMap::from([(
            "/speaker_notes".into(),
            "说明准备与设备执行之间的数据依赖。".into(),
        )]),
    )
    .unwrap();
    render_pptx_notes_revision(&spec, &original, &revised, 2).unwrap();
    for page in 1..=3 {
        let part = format!("ppt/slides/slide{page}.xml");
        assert_eq!(read_part(&original, &part), read_part(&revised, &part));
    }
    assert!(read_part(&revised, "ppt/notesSlides/notesSlide2.xml").contains("说明准备与设备执行"));
}
