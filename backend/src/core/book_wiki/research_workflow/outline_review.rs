use super::*;

pub(super) const RULES: &str = include_str!("../../../../prompts/wiki/report-outline-review.md");
const CRITERIA: [&str; 4] = ["reader_goal", "progression", "selection", "scope"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OutlineReview {
    verdict: String,
    checks: Vec<OutlineCheck>,
    issues: Vec<OutlineIssue>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct OutlineCheck {
    criterion: String,
    passed: bool,
    reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct OutlineIssue {
    chapter_ids: Vec<String>,
    problem: String,
    correction: String,
}

pub(super) fn contract() -> Value {
    json!({"verdict":"revise","checks":CRITERIA.map(|criterion|json!({"criterion":criterion,"passed":false,"reason":"候选大纲中具体的阅读职责或问题"})),
        "issues":[{"chapter_ids":[],"problem":"实际主线或章节职责的阻断问题","correction":"需要重排、合并或舍弃的具体展开"}]})
}

impl OutlineReview {
    pub(super) fn passed(&self) -> bool {
        self.verdict == "pass"
    }

    pub(super) fn validate(&self, outline: &WritingOutline) -> Result<(), SkerryError> {
        let actual = self
            .checks
            .iter()
            .map(|check| check.criterion.as_str())
            .collect::<HashSet<_>>();
        if self.checks.len() != CRITERIA.len()
            || actual != CRITERIA.into_iter().collect::<HashSet<_>>()
        {
            return Err(validation("大纲审查需要完整且不重复的四项判断"));
        }
        for check in &self.checks {
            validate_internal_text("outline_check.reason", &check.reason, 1500)?;
        }
        let all_passed = self.checks.iter().all(|check| check.passed);
        match self.verdict.as_str() {
            "pass" if all_passed && self.issues.is_empty() => {}
            "revise" if !all_passed && !self.issues.is_empty() && self.issues.len() <= 24 => {}
            _ => return Err(validation("大纲审查的结论、逐项判断与修订意见互相矛盾")),
        }
        let ids = outline
            .chapters
            .iter()
            .map(|chapter| chapter.id.as_str())
            .collect::<HashSet<_>>();
        for issue in &self.issues {
            let selected = issue
                .chapter_ids
                .iter()
                .map(String::as_str)
                .collect::<HashSet<_>>();
            if selected.len() != issue.chapter_ids.len() || !selected.is_subset(&ids) {
                return Err(validation("大纲意见只能指向实际章节且不能重复"));
            }
            validate_internal_text("outline_issue.problem", &issue.problem, 1500)?;
            validate_internal_text("outline_issue.correction", &issue.correction, 2000)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_outline_review_requires_consistent_complete_checks_and_real_chapters() {
        let outline: WritingOutline =
            parse_phase(&output_contract("report_outline").unwrap().to_string()).unwrap();
        let mut value = contract();
        value["verdict"] = json!("pass");
        value["issues"] = json!([]);
        for check in value["checks"].as_array_mut().unwrap() {
            check["passed"] = json!(true);
        }
        parse_phase::<OutlineReview>(&value.to_string())
            .unwrap()
            .validate(&outline)
            .unwrap();
        value["issues"] = json!([{"chapter_ids":["not-a-chapter"],"problem":"范围偏离","correction":"回到真实读者任务"}]);
        assert!(parse_phase::<OutlineReview>(&value.to_string())
            .unwrap()
            .validate(&outline)
            .is_err());
        value["verdict"] = json!("revise");
        value["checks"][0]["passed"] = json!(false);
        assert!(parse_phase::<OutlineReview>(&value.to_string())
            .unwrap()
            .validate(&outline)
            .is_err());
        value["issues"][0]["chapter_ids"] = json!([]);
        parse_phase::<OutlineReview>(&value.to_string())
            .unwrap()
            .validate(&outline)
            .unwrap();
        value["checks"][1]["criterion"] = json!("reader_goal");
        assert!(parse_phase::<OutlineReview>(&value.to_string())
            .unwrap()
            .validate(&outline)
            .is_err());
    }
}
