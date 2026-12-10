use super::*;

pub(super) const RULES: &str = include_str!("../../../../prompts/wiki/report-patch.md");

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChapterPatch {
    edits: Vec<TextEdit>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    findings: Option<Vec<crate::models::book_wiki::ResearchFinding>>,
    resolution: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TextEdit {
    quote: String,
    replacement: String,
}

pub(super) fn contract() -> Value {
    json!({"edits":[{"quote":"原稿中唯一的逐字短句","replacement":"修正后的同一范围文字；其余正文不变"}],
        "summary":null,"findings":null,"resolution":"实际修正、条件与不成立意见的简要处理"})
}

fn references(chapter: &ResearchChapter) -> HashSet<usize> {
    let mut references = crate::core::book_wiki::topic_pages::citation_numbers(&chapter.content_md)
        .into_iter()
        .collect::<HashSet<_>>();
    references.extend(crate::core::book_wiki::topic_pages::citation_numbers(
        &chapter.summary,
    ));
    for finding in &chapter.findings {
        references.extend(finding.citation_indices.iter().copied());
        references.extend(crate::core::book_wiki::topic_pages::citation_numbers(
            &finding.finding,
        ));
        for limit in &finding.limitations {
            references.extend(crate::core::book_wiki::topic_pages::citation_numbers(limit));
        }
    }
    references
}

impl ChapterPatch {
    pub(super) fn apply(&self, original: &ResearchChapter) -> Result<ResearchChapter, SkerryError> {
        validate_internal_text("patch.resolution", &self.resolution, 3000)?;
        if self.edits.len() > 32 {
            return Err(validation("局部修订最多32处，整章重组应使用完整改写"));
        }
        let mut ranges = Vec::new();
        let mut changed = 0usize;
        for edit in &self.edits {
            validate_internal_text("patch.quote", &edit.quote, 4000)?;
            if edit.replacement.contains('\0')
                || edit.replacement.chars().count() > 6000
                || edit.replacement == edit.quote
            {
                return Err(validation("局部替换须有实际变化且不能过长"));
            }
            let positions = original
                .content_md
                .match_indices(&edit.quote)
                .map(|(start, _)| start)
                .collect::<Vec<_>>();
            if positions.len() != 1 {
                return Err(validation(
                    "局部修订的原句必须在原稿中唯一出现，不能模糊匹配",
                ));
            }
            let start = positions[0];
            ranges.push((start, start + edit.quote.len(), edit.replacement.as_str()));
            changed = changed.saturating_add(edit.quote.chars().count());
        }
        ranges.sort_by_key(|range| range.0);
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(validation("局部修订不能重叠"));
        }
        if changed.saturating_mul(4) > original.content_md.chars().count().saturating_mul(3) {
            return Err(validation(
                "局部修订覆盖超过正文四分之三，请按实际结构需求完整改写",
            ));
        }
        let mut result = original.clone();
        for (start, end, replacement) in ranges.into_iter().rev() {
            result.content_md.replace_range(start..end, replacement);
        }
        if result.content_md.trim().is_empty() {
            return Err(validation("局部修订不能清空正文"));
        }
        if let Some(summary) = &self.summary {
            validate_internal_text("patch.summary", summary, 4000)?;
            result.summary = summary.clone();
        }
        if let Some(findings) = &self.findings {
            if findings.len() != original.findings.len() {
                return Err(validation("局部修订不能增删发现，需保留原证据身份"));
            }
            for (updated, old) in findings.iter().zip(&original.findings) {
                if updated.citation_indices != old.citation_indices
                    || updated.baseline_entry_id != old.baseline_entry_id
                    || updated.baseline_claim_id != old.baseline_claim_id
                    || (updated.status == "supported" && old.status != "supported")
                {
                    return Err(validation(
                        "局部修订不能改变发现的引用与核验对象或提升证据状态",
                    ));
                }
            }
            result.findings = findings.clone();
        }
        if !references(&result).is_subset(&references(original)) {
            return Err(validation(
                "局部修订不能新增引用；必须继承原章节的真实来源账本",
            ));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn original() -> ResearchChapter {
        ResearchChapter {
            title: "机制".into(),
            summary: "原理摘要".into(),
            content_md:
                "保留开头与条件。[S2]\n\n需要修正的结论。[S2]\n\n保留独有的中间机制与结尾。".into(),
            findings: vec![],
        }
    }
    fn patch(quote: &str, replacement: &str) -> ChapterPatch {
        parse_phase(&json!({"edits":[{"quote":quote,"replacement":replacement}],"summary":null,"findings":null,"resolution":"只改指定结论"}).to_string()).unwrap()
    }
    #[test]
    fn test_local_patch_keeps_other_text_source_labels_and_saved_original() {
        let old = original();
        let updated = patch("需要修正的结论。", "在相同工作量下限定结论。")
            .apply(&old)
            .unwrap();
        assert_eq!(
            updated.content_md,
            old.content_md
                .replace("需要修正的结论。", "在相同工作量下限定结论。")
        );
        assert_eq!(updated.title, old.title);
        assert_eq!(updated.summary, old.summary);
        assert!(old.content_md.contains("需要修正的结论。"));
        assert_eq!(references(&updated), HashSet::from([2]));
    }
    #[test]
    fn test_local_patch_rejects_ambiguous_missing_overlapping_and_new_source_edits() {
        let old = original();
        assert!(patch("不存在。", "改写").apply(&old).is_err());
        assert!(patch("[S2]", "[S3]").apply(&old).is_err());
        assert!(patch("需要修正的结论。", "新结论。[S99]")
            .apply(&old)
            .is_err());
        let overlap:ChapterPatch=parse_phase(&json!({"edits":[{"quote":"需要修正的结论。","replacement":"条件化结论。"},{"quote":"修正的结论。","replacement":"另一修订。"}],"resolution":"重叠不能应用"}).to_string()).unwrap();
        assert!(overlap.apply(&old).is_err());
        assert!(patch(&old.content_md, "整章替换").apply(&old).is_err());
    }
    #[test]
    fn test_rejected_editor_suggestion_can_leave_the_valid_chapter_unchanged() {
        let old = original();
        let patch: ChapterPatch = parse_phase(
            &json!({"edits":[],"summary":null,"findings":null,
            "resolution":"原稿已经限定该条件，审稿建议没有材料支持，保留原稿等待独立复审"})
            .to_string(),
        )
        .unwrap();
        assert_eq!(patch.apply(&old).unwrap().content_md, old.content_md);
    }

    #[test]
    fn test_local_finding_update_preserves_evidence_identity_and_cannot_upgrade_support() {
        let mut old = original();
        old.findings=serde_json::from_value(json!([{"finding":"原发现。[S2]","status":"partial","citation_indices":[2],"limitations":["尚未实测"]}])).unwrap();
        let mut findings = old.findings.clone();
        findings[0].finding = "保留条件的发现。[S2]".into();
        let mut value =
            json!({"edits":[],"findings":findings,"resolution":"限定发现但保留同一证据"});
        let patch: ChapterPatch = parse_phase(&value.to_string()).unwrap();
        assert_eq!(
            patch.apply(&old).unwrap().findings[0].citation_indices,
            vec![2]
        );
        value["findings"][0]["status"] = json!("supported");
        assert!(parse_phase::<ChapterPatch>(&value.to_string())
            .unwrap()
            .apply(&old)
            .is_err());
        value["findings"][0]["status"] = json!("partial");
        value["findings"][0]["citation_indices"] = json!([99]);
        assert!(parse_phase::<ChapterPatch>(&value.to_string())
            .unwrap()
            .apply(&old)
            .is_err());
    }
}
