//! Page-scoped repairs keep a completed deck candidate stable across failures.

use super::{
    model_json, run_uses_active_model_route, BookWikiService, KnowledgeTask, RuntimeProfile,
};
use crate::error::SkerryError;
use crate::models::book_wiki::ResearchStageContent;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn invalid(message: impl Into<String>) -> SkerryError {
    SkerryError::KnowledgeValidation(message.into())
}

fn same_saved_contract(current: &str, saved: &str) -> bool {
    let Some((head, tail)) = current.split_once("\n<evidence_catalog>\n") else {
        return false;
    };
    let Some((_, report)) = tail.split_once("</evidence_catalog>\n\n") else {
        return false;
    };
    // Quantity labels are derived hints and may improve with the parser. The
    // instructions, brief and exact report tail must remain the same; caller
    // also binds the immutable report Run and revalidates the whole candidate.
    saved.starts_with(head) && saved.contains(&format!("</evidence_catalog>\n\n{report}"))
}

pub(super) fn page_repair_indices(error: &str, count: usize) -> Vec<usize> {
    let mut indices = BTreeSet::new();
    for part in error.split("slides[").skip(1) {
        let Some((index, _)) = part.split_once(']') else {
            return Vec::new();
        };
        let Ok(index) = index.parse::<usize>() else {
            return Vec::new();
        };
        if index >= count {
            return Vec::new();
        }
        indices.insert(index);
    }
    indices.into_iter().collect()
}

pub(super) fn build_page_repair_prompt(
    base: &str,
    previous: &str,
    error: &str,
    indices: &[usize],
) -> Result<String, SkerryError> {
    let (value, _) = model_json::single_json_object(previous)?;
    let slides = value["slides"]
        .as_array()
        .ok_or_else(|| invalid("待修复策划缺少页面数组"))?;
    let selected = indices
        .iter()
        .map(|&index| {
            slides
                .get(index)
                .map(|slide| json!({"index":index,"slide":slide}))
                .ok_or_else(|| invalid("待修复页码超出已保存策划"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{base}\n\n本轮为局部页面修复，下面的返回合同取代上文整稿输出要求。只修复指定页面，不重写其他页面、封面、主题或页数。保留材料中的重要条件与事实，不得通过省略关键内容或伪造来源绕过检查。若使用其他引用，必须确认它支持本页的口径。\n<page_repair>\n{}\n</page_repair>\n只返回 {{\"slides\":[{{\"index\":指定的零起始索引,\"slide\":该页完整对象}}]}}，必须覆盖全部指定索引，不得增加索引或输出其他字段、围栏、说明。",
        json!({"error":error,"slides":selected})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageRepairResponse {
    slides: Vec<PageRepair>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageRepair {
    index: usize,
    slide: Value,
}

pub(super) fn merge_page_repairs(
    previous: &str,
    allowed: &[usize],
    response: &str,
) -> Result<String, SkerryError> {
    let (mut value, _) = model_json::single_json_object(previous)?;
    let (patch, _) = model_json::single_json_object(response)?;
    let patch: PageRepairResponse = serde_json::from_value(patch)
        .map_err(|error| invalid(format!("页面修复合同无效：{error}")))?;
    let expected = allowed.iter().copied().collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    if expected.is_empty() || patch.slides.len() != expected.len() {
        return Err(invalid("页面修复必须恰好覆盖指定页面"));
    }
    let before = value.clone();
    let slides = value["slides"]
        .as_array_mut()
        .ok_or_else(|| invalid("已保存策划没有页面数组"))?;
    for item in patch.slides {
        if !expected.contains(&item.index) || !seen.insert(item.index) || !item.slide.is_object() {
            return Err(invalid("页面修复包含重复、越界或无效页面"));
        }
        let slot = slides
            .get_mut(item.index)
            .ok_or_else(|| invalid("页面修复超出已保存策划"))?;
        *slot = item.slide;
    }
    if value == before {
        return Err(invalid("页面修复没有产生有效变化"));
    }
    serde_json::to_string(&value)
        .map_err(|error| SkerryError::Internal(format!("页面修复序列化失败：{error}")))
}

impl BookWikiService {
    pub(super) fn saved_presentation_candidate(
        &self,
        task: &KnowledgeTask,
        report: &str,
        profile: &RuntimeProfile,
        prompt: &str,
        stage: &ResearchStageContent,
    ) -> Result<Option<(String, String)>, SkerryError> {
        if !matches!(stage.stage.status.as_str(), "failed" | "cancelled") {
            return Ok(None);
        }
        let mut current = stage.stage.run_id.clone();
        for _ in 0..3 {
            let Some(id) = current else { break };
            let run = self.store.get_agent_run(&id)?;
            if run.status != "completed"
                || run.task_type != "knowledge_task_presentation_plan"
                || run.input["knowledge_task_id"] != task.id
                || run.input["research_run_id"] != report
                || !run_uses_active_model_route(&run.input, profile)
                || run
                    .input
                    .get("presentation_model_route")
                    .is_some_and(|route| {
                        route
                            != &serde_json::json!(super::presentation_storyboard::model_route(
                                profile
                            ))
                    })
            {
                return Ok(None);
            }
            let inspection = self.store.get_agent_run_inspection(&id)?;
            if !inspection
                .snapshot
                .is_some_and(|snapshot| same_saved_contract(prompt, &snapshot.prompt_text))
            {
                return Ok(None);
            }
            if let Some(answer) = run
                .output
                .as_ref()
                .and_then(|output| output["answer"].as_str())
            {
                if let Ok((value, _)) = model_json::single_json_object(answer) {
                    if value["schema_version"].as_str() == Some("2.0") && value["slides"].is_array()
                    {
                        return Ok(Some((id, value.to_string())));
                    }
                }
            }
            current = run.input["presentation_seed_run_id"]
                .as_str()
                .map(str::to_string);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_saved_candidate_contract_binds_instructions_and_report_not_derived_quantity_labels() {
        let current="合同与分页\n<evidence_catalog>\n新量词标签\n</evidence_catalog>\n\n<research_report>完整同一报告</research_report>";
        let saved = current.replace("新量词标签", "旧量词标签") + "\n修复附录";
        assert!(same_saved_contract(current, &saved));
        assert!(!same_saved_contract(
            current,
            &saved.replace("合同与分页", "另一合同")
        ));
        assert!(!same_saved_contract(
            current,
            &saved.replace("完整同一报告", "另一份报告")
        ));
    }

    #[test]
    #[ignore = "local diagnostic: validate a saved complete deck against frozen sources"]
    fn test_revalidate_saved_presentation_candidate() {
        let path = std::path::PathBuf::from(std::env::var("WIKI_PRESENTATION_CASE").unwrap())
            .canonicalize()
            .unwrap();
        assert!(
            path.starts_with("/private/tmp")
                || path.starts_with(std::env::temp_dir().canonicalize().unwrap())
        );
        let case: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut spec = crate::core::presentation::parse_presentation_spec(
            &case["spec"].to_string(),
            case["sources"].as_object().unwrap().len(),
        )
        .unwrap();
        let originals = case["sources"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, text)| (id.parse::<usize>().unwrap(), text.as_str().unwrap()))
            .collect();
        let checks =
            crate::core::presentation::validate_presentation_grounding(&spec, &originals).unwrap();
        let output = path.with_file_name("candidate-presentation.pptx");
        crate::core::presentation::render_pptx(&spec, &output).unwrap();
        let rendered = crate::core::presentation::validate_pptx(&output).unwrap();
        assert_eq!(rendered.slide_count, spec.slides.len() + 1);
        spec.slides[17].body.push("延迟为 7.654321 ms".into());
        let error = crate::core::presentation::validate_presentation_grounding(&spec, &originals)
            .unwrap_err()
            .to_string();
        assert!(error.contains("7.654321ms"), "{error}");
        println!("saved presentation: {} actual pages, {} grounded values; five false positives cleared, foreign measurement still rejected; rendered to {}",rendered.slide_count,checks.numbers,output.display());
    }

    #[test]
    fn test_page_repair_keeps_unaffected_slides_and_rejects_scope_changes() {
        let original=json!({"schema_version":"2.0","title":"原题","slides":[{"title":"保留"},{"title":"待修"},{"title":"保留尾页"}]}).to_string();
        let repaired = merge_page_repairs(
            &original,
            &[1],
            &json!({"slides":[{"index":1,"slide":{"title":"修正"}}]}).to_string(),
        )
        .unwrap();
        let repaired: serde_json::Value = serde_json::from_str(&repaired).unwrap();
        assert_eq!(repaired["title"], "原题");
        assert_eq!(repaired["slides"][0]["title"], "保留");
        assert_eq!(repaired["slides"][1]["title"], "修正");
        assert_eq!(repaired["slides"][2]["title"], "保留尾页");
        for patch in [
            json!({"slides":[{"index":0,"slide":{"title":"越界"}}]}),
            json!({"slides":[{"index":1,"slide":{}},{"index":1,"slide":{}}]}),
            json!({"title":"偷偷换题","slides":[{"index":1,"slide":{}}]}),
            json!({"slides":[]}),
            json!({"slides":[{"index":1,"slide":{"title":"待修"}}]}),
        ] {
            assert!(merge_page_repairs(&original, &[1], &patch.to_string()).is_err());
        }
    }

    #[test]
    fn test_page_repair_targets_late_slides_and_includes_their_complete_content() {
        let deck = json!({"schema_version":"2.0","slides":(0..23).map(|i|json!({"title":format!("第{i}页"),"body":"材料".repeat(600)})).collect::<Vec<_>>()});
        let answer = deck.to_string();
        assert!(answer.chars().count() > 8000);
        let indices = page_repair_indices(
            "slides[21].body 过长；slides[17] 引用不足；slides[21] 的数值无法核对",
            23,
        );
        assert_eq!(indices, vec![17, 21]);
        assert!(page_repair_indices("slides[30] 错误", 23).is_empty());
        let prompt = build_page_repair_prompt("合同", &answer, "原错误", &indices).unwrap();
        assert!(prompt.contains("第21页"));
        assert!(prompt.contains(&"材料".repeat(600)));
        assert!(!prompt.contains("第0页"));
    }
}
