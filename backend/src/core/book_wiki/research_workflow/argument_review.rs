use super::*;

pub(super) const RULES: &str = include_str!("../../../../prompts/wiki/report-arguments.md");
const CRITERIA: [&str; 4] = [
    "comparison_baseline",
    "objects_and_units",
    "direction_and_conditions",
    "cross_section_scope",
];

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ArgumentReview {
    verdict: String,
    reviewed_chapters: Vec<String>,
    checks: Vec<ArgumentCheck>,
    issues: Vec<ArgumentIssue>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ArgumentCheck {
    criterion: String,
    passed: bool,
    reason: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ArgumentIssue {
    chapter_id: String,
    quote: String,
    problem: String,
    test_case: String,
    correction: String,
}

pub(super) fn policy() -> Value {
    json!({"version":"scoped-independent-argument-review-v4","prompt_hash":hash_text(RULES),
        "native_reviewer":manuscript_review_config(),
        "visible_quote_matching":"strong-markup-and-unique-text-v2",
        "reasoning_policy":"已确认的DeepSeek路由在auto模式下为有界推导审查选择low，保留推理；显式配置及其他路由不变。实际级别、输出上限及模型路由参与断点身份。读者编辑与事实审校仍独立执行，结构通过不代表内容通过。",
        "scope_policy":"多章先逐章核对局部推导并保存断点；全部通过后独立读取完整正文，只查跨章基准、对象、条件与外推。一章报告使用完整检查。局部失败时跨章检查尚未通过，不能交付。缓存只绑定实际审查输入、读者目标、审查策略及模型路由。",
        "role":"独立模型推导复核，不冒充形式证明或来源事实审校；具体问题必须进入章节改写，读者编辑不能覆盖其阻断意见。"})
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ReviewScope {
    Chapter,
    CrossChapter,
    Complete,
}

impl ReviewScope {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Chapter => "chapter",
            Self::CrossChapter => "cross_chapter",
            Self::Complete => "complete",
        }
    }

    pub(super) fn input(self, chapters: &[(String, String, ResearchChapter)]) -> Value {
        json!({
            "argument_review_scope":{
                "kind":self.key(),
                "responsibility":match self {
                    Self::Chapter => "只检查所附章节内可验证的因果推导。技术描述作为本轮前提，来源真伪和首次定义另由独立关口检查。本轮cross_section_scope只检查该章的外推边界，不声称已读全文。",
                    Self::CrossChapter => "已完成逐章推导复核。本轮必须读取所附完整正文，只核对章节之间是否偷换比较基准、符号/对象/单位、条件，以及总览/结尾是否把局部结论扩大或与机制章节冲突。不要重复逐一复算所有章内推导，不做润色、事实检索或风格建议；四项checks分别记录跨章关系的检查。",
                    Self::Complete => "本报告只有一章，完整检查本章推导及其范围，不遗漏任何四项检查。",
                },
            },
            "manuscript":editorial_manuscript(chapters),
            "manuscript_is_complete":self != Self::Chapter,
            "argument_policy":policy(),
        })
    }
}

/// Per-chapter approval is never substituted for the full-body cross check.
pub(super) fn combine(
    chapters: &[(String, String, ResearchChapter)],
    local: &[ArgumentReview],
    cross: Option<ArgumentReview>,
) -> Result<ArgumentReview, SkerryError> {
    if local.len() != chapters.len() || chapters.len() < 2 {
        return Err(validation("分章推导复核缺少实际章节结果"));
    }
    for (chapter, review) in chapters.iter().zip(local) {
        review.validate(std::slice::from_ref(chapter))?;
    }
    let local_pass = local.iter().all(ArgumentReview::passed);
    if local_pass != cross.is_some() {
        return Err(validation(
            "章内问题须先修正，全部通过后仍须完成完整正文的跨章检查",
        ));
    }
    if let Some(review) = &cross {
        review.validate(chapters)?;
    }
    let passed = local_pass && cross.as_ref().is_some_and(ArgumentReview::passed);
    let checks = CRITERIA
        .map(|criterion| {
            let local_ok = criterion == "cross_section_scope"
                || local.iter().all(|review| {
                    review
                        .checks
                        .iter()
                        .any(|check| check.criterion == criterion && check.passed)
                });
            let cross_ok = cross.as_ref().is_some_and(|review| {
                review
                    .checks
                    .iter()
                    .any(|check| check.criterion == criterion && check.passed)
            });
            ArgumentCheck {
                criterion: criterion.into(),
                passed: local_ok && cross_ok,
                reason: format!(
                    "{} 章的逐章结果已保存；{}。具体诊断见对应范围的独立审查运行。",
                    chapters.len(),
                    if cross.is_none() {
                        "存在章内阻断意见，跨章检查尚未执行"
                    } else if cross_ok {
                        "完整正文跨章关系已核对通过"
                    } else {
                        "完整正文跨章关系仍有阻断意见"
                    }
                ),
            }
        })
        .into();
    let issues = match cross {
        Some(review) => review.issues,
        None => local
            .iter()
            .flat_map(|review| review.issues.clone())
            .collect(),
    };
    let review = ArgumentReview {
        verdict: if passed { "pass" } else { "revise" }.into(),
        reviewed_chapters: chapters.iter().map(|chapter| chapter.0.clone()).collect(),
        checks,
        issues,
    };
    review.validate(chapters)?;
    Ok(review)
}

pub(super) fn contract() -> Value {
    json!({"verdict":"revise","reviewed_chapters":["实际章节ID"],
        "checks":CRITERIA.map(|criterion|json!({"criterion":criterion,"passed":criterion!="comparison_baseline","reason":"已核对的具体关系与适用范围"})),
        "issues":[{"chapter_id":"实际章节ID","quote":"该章正文中的逐字短句","problem":"比较基准、对象或方向的具体问题",
            "test_case":"一个最小检验或反例，不添加材料之外的事实","correction":"需要实际重写的关系与必要前提"}]})
}

fn quote_key(value: &str) -> String {
    let mut text = value.replace("〔旧引文 S", "[S");
    for index in crate::core::book_wiki::topic_pages::citation_numbers(&text) {
        text = text.replace(&format!("[S{index}]"), "");
    }
    let mut formatting = HashSet::new();
    for (event, range) in pulldown_cmark::Parser::new(&text).into_offset_iter() {
        if !matches!(
            event,
            pulldown_cmark::Event::Start(pulldown_cmark::Tag::Strong)
        ) {
            continue;
        }
        let prefix = &text[..range.start];
        // The Markdown parser does not understand math. Preserve operators in
        // dollar/LaTeX math instead of treating powers as emphasis delimiters.
        let math = prefix.matches("$$").count() % 2 == 1
            || prefix.replace("$$", "").matches('$').count() % 2 == 1
            || prefix.rfind("\\(") > prefix.rfind("\\)")
            || prefix.rfind("\\[") > prefix.rfind("\\]");
        let raw = &text[range.clone()];
        if !math
            && range.len() >= 4
            && ((raw.starts_with("**") && raw.ends_with("**"))
                || (raw.starts_with("__") && raw.ends_with("__")))
        {
            formatting.extend([range.start, range.start + 1, range.end - 2, range.end - 1]);
        }
    }
    text.char_indices()
        .filter_map(|(offset, ch)| {
            (!formatting.contains(&offset) && !ch.is_whitespace() && ch != '`').then_some(ch)
        })
        .collect()
}

fn locates_visible_quote(view: &str, quote: &str) -> bool {
    let exact = view.contains(quote);
    // Review quotes locate feedback; they do not apply edits or allocate
    // evidence. Only citation/code/bold delimiters and whitespace may differ.
    // Literal patch application still requires the unique original byte range.
    let view = quote_key(view);
    let quote = quote_key(quote);
    if quote.chars().count() < 8 && !exact {
        return false;
    }
    let Some(start) = view.find(&quote) else {
        return false;
    };
    let next = start + quote.chars().next().map_or(0, char::len_utf8);
    view.get(next..)
        .is_some_and(|remaining| !remaining.contains(&quote))
}

impl ArgumentReview {
    pub(super) fn passed(&self) -> bool {
        self.verdict == "pass"
    }

    pub(super) fn validate(
        &self,
        chapters: &[(String, String, ResearchChapter)],
    ) -> Result<(), SkerryError> {
        let ids = chapters
            .iter()
            .map(|chapter| chapter.0.as_str())
            .collect::<HashSet<_>>();
        let reviewed = self
            .reviewed_chapters
            .iter()
            .map(String::as_str)
            .collect::<HashSet<_>>();
        if reviewed != ids || reviewed.len() != self.reviewed_chapters.len() {
            return Err(validation("推导复核须覆盖全部实际章节，不能重复或遗漏"));
        }
        let criteria = self
            .checks
            .iter()
            .map(|check| check.criterion.as_str())
            .collect::<HashSet<_>>();
        if self.checks.len() != CRITERIA.len()
            || criteria != CRITERIA.into_iter().collect::<HashSet<_>>()
        {
            return Err(validation("推导复核需要完整且不重复的四项检查"));
        }
        for check in &self.checks {
            validate_internal_text("argument_check.reason", &check.reason, 2000)?;
        }
        let all_passed = self.checks.iter().all(|check| check.passed);
        match self.verdict.as_str() {
            "pass" if all_passed && self.issues.is_empty() => {}
            "revise" if !all_passed && !self.issues.is_empty() && self.issues.len() <= 64 => {}
            _ => return Err(validation(
                "推导复核的结论、检查与问题互相矛盾；revise需要可执行问题，pass不能留下阻断意见",
            )),
        }
        let mut seen = HashSet::new();
        for (index, issue) in self.issues.iter().enumerate() {
            let chapter = chapters
                .iter()
                .find(|chapter| chapter.0 == issue.chapter_id)
                .ok_or_else(|| validation("推导问题指向不存在的章节"))?;
            for (field, text, limit) in [
                ("quote", &issue.quote, 1200),
                ("problem", &issue.problem, 2000),
                ("test_case", &issue.test_case, 2000),
                ("correction", &issue.correction, 2000),
            ] {
                validate_internal_text(field, text, limit)?;
            }
            let view = neutral_citations(
                &crate::infra::book_wiki_store::research_chapter_reader_view(
                    &chapter.2.title,
                    &chapter.2.content_md,
                ),
            );
            if !locates_visible_quote(&view, &issue.quote) {
                return Err(validation(&format!(
                    "issues[{index}] 在 {} 无法唯一定位原句「{}」；只允许忽略引用标签、行内代码、加粗标记与空白，不能改词、数字、运算符或拼接分散文本，请从该章当前正文重新选取短句",
                    issue.chapter_id,issue.quote
                )));
            }
            if !seen.insert((&issue.chapter_id, quote_key(&issue.quote))) {
                return Err(validation(&format!(
                    "issues[{index}] 与同章已有意见重复定位同一原句，请合并问题"
                )));
            }
        }
        Ok(())
    }

    pub(super) fn instructions(&self, chapter: &str) -> Vec<String> {
        self.issues.iter().filter(|issue|issue.chapter_id==chapter).map(|issue|format!(
            "独立推导复核：原句「{}」。问题：{}。最小检验：{}。改写要求：{}。保留已核实事实，澄清实际比较基准和成立条件，不把审稿记录或检验日志写进正文。",
            issue.quote,issue.problem,issue.test_case,issue.correction)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "local diagnostic: replay a saved review against its exact submitted manuscript without adding private content to the repository"]
    fn test_validate_saved_private_argument_review() {
        let path = std::env::var("SKERRY_ARGUMENT_REPLAY_FIXTURE").unwrap();
        let input: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let chapters = input["manuscript"]
            .as_array()
            .unwrap()
            .iter()
            .map(|chapter| {
                (
                    chapter["id"].as_str().unwrap().to_owned(),
                    "replay".to_owned(),
                    ResearchChapter {
                        title: chapter["title"].as_str().unwrap().to_owned(),
                        summary: String::new(),
                        content_md: chapter["content_md"].as_str().unwrap().to_owned(),
                        findings: vec![],
                    },
                )
            })
            .collect::<Vec<_>>();
        parse_phase::<ArgumentReview>(&input["review"].to_string())
            .unwrap()
            .validate(&chapters)
            .unwrap();
    }
    #[test]
    fn test_argument_locator_accepts_visible_bold_without_weakening_math_or_uniqueness() {
        let view = "低精度减少 producer→consumer 的一次**暂存拷贝**，并非同一条测量结论。";
        assert!(locates_visible_quote(
            view,
            "producer→consumer 的一次暂存拷贝"
        ));
        assert!(!locates_visible_quote(
            view,
            "producer→consumer 的两次暂存拷贝"
        ));
        assert!(!locates_visible_quote(
            &format!("{view}\n\nproducer→consumer 的一次暂存拷贝。"),
            "producer→consumer 的一次暂存拷贝"
        ));
        assert!(!locates_visible_quote(
            "公式 `cost_a*2+cost_b` 不变。",
            "cost_a2+cost_b"
        ));
        assert!(!locates_visible_quote("公式 $a**b+c**d$ 不变。", "$ab+cd$"));
        assert!(locates_visible_quote(
            "对象为 __保留候选宽度__，数值不等于完整维度。",
            "对象为保留候选宽度，数值不等于完整维度。"
        ));
    }
    fn fixture() -> (Vec<(String, String, ResearchChapter)>, Value) {
        let chapters = vec![(
            "mechanism".into(),
            "run".into(),
            ResearchChapter {
                title: "原理".into(),
                summary: "结论".into(),
                content_md: "原来串行a+b，改为max(a,b)，因此a小于b时没有收益。".into(),
                findings: vec![],
            },
        )];
        let mut review = contract();
        review["reviewed_chapters"] = json!(["mechanism"]);
        review["verdict"] = json!("pass");
        review["issues"] = json!([]);
        review["checks"][0]["passed"] = json!(true);
        (chapters, review)
    }
    #[test]
    fn test_argument_review_requires_complete_coverage_checks_and_consistent_verdict() {
        let (chapters, mut value) = fixture();
        parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .unwrap();
        value["reviewed_chapters"] = json!([]);
        assert!(parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .is_err());
        value["reviewed_chapters"] = json!(["mechanism"]);
        value["checks"][0]["passed"] = json!(false);
        assert!(parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .is_err());
        value["checks"][0]["passed"] = json!(true);
        value["checks"].as_array_mut().unwrap().pop();
        assert!(parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .is_err());
    }
    #[test]
    fn test_argument_revision_needs_actual_quote_counterexample_and_actionable_correction() {
        let (chapters, mut value) = fixture();
        value["verdict"] = json!("revise");
        value["checks"][0]["passed"] = json!(false);
        value["issues"] = json!([{"chapter_id":"mechanism","quote":chapters[0].2.content_md,
            "problem":"比较基准被替换","test_case":"a=2,b=8时由10降到8","correction":"说明结构重叠与局部加速是两个基准"}]);
        let review = parse_phase::<ArgumentReview>(&value.to_string()).unwrap();
        review.validate(&chapters).unwrap();
        assert!(review.instructions("mechanism")[0].contains("a=2"));
        assert!(review.instructions("missing").is_empty());
        value["issues"][0]["quote"] = json!("正文里不存在的句子");
        assert!(parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .is_err());
        value["issues"][0]["quote"] = json!(chapters[0].2.content_md);
        value["issues"][0]["test_case"] = json!("");
        assert!(parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .is_err());
    }

    #[test]
    fn test_argument_locator_accepts_only_unique_visible_text_without_citation_or_inline_markup() {
        let (mut chapters, mut value) = fixture();
        chapters[0].2.content_md = "固定请求下比较 `传输字节` 与耗时 [S2]，不能将两者互换。".into();
        value["verdict"] = json!("revise");
        value["checks"][0]["passed"] = json!(false);
        value["issues"] = json!([{"chapter_id":"mechanism",
            "quote":"固定请求下比较传输字节与耗时，不能将两者互换。",
            "problem":"需要澄清计量对象","test_case":"相同请求集合分别比较字节与时间",
            "correction":"补清两种量的区别"}]);
        parse_phase::<ArgumentReview>(&value.to_string())
            .unwrap()
            .validate(&chapters)
            .unwrap();
        value["issues"][0]["quote"] = json!("固定请求下减少传输字节必然减少耗时");
        assert!(
            parse_phase::<ArgumentReview>(&value.to_string())
                .unwrap()
                .validate(&chapters)
                .is_err(),
            "format normalization must not admit changed words or invented claims"
        );
        value["issues"][0]["quote"] = json!("固定请求下比较传输字节与耗时，不能将两者互换。");
        chapters[0]
            .2
            .content_md
            .push_str("\n\n固定请求下比较 传输字节 与耗时 [S3]，不能将两者互换。");
        assert!(
            parse_phase::<ArgumentReview>(&value.to_string())
                .unwrap()
                .validate(&chapters)
                .is_err(),
            "a normalized locator must remain unambiguous"
        );
    }
}
