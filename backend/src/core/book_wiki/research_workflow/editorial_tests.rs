use super::*;
use async_trait::async_trait;
use std::sync::Mutex;

struct EditorialRuntime {
    calls: Arc<Mutex<Vec<String>>>,
    fail_rewrite_once: Arc<Mutex<bool>>,
    never_approve: bool,
    dedup_only: bool,
    budget_blind_pass: bool,
}

struct ArgumentOnlyRuntime {
    calls: Arc<Mutex<Vec<String>>>,
    interrupt_argument_once: Mutex<bool>,
}

struct TemporaryUpstreamRuntime {
    inner: ArgumentOnlyRuntime,
    failures: Mutex<usize>,
}

#[async_trait]
impl AgentRuntime for TemporaryUpstreamRuntime {
    async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
        if request
            .prompt
            .contains("<research_phase>report_argument_review</research_phase>")
        {
            let mut remaining = self.failures.lock().unwrap();
            if *remaining > 0 {
                *remaining -= 1;
                return Err(SkerryError::LlmApiError {
                    provider: "deepseek_harness".into(),
                    detail:
                        "ACP 调用失败: Internal error: turn failed: 上游服务暂不可用，请稍后重试"
                            .into(),
                });
            }
        }
        self.inner.prompt(request).await
    }
}

struct ObservedProgressRuntime {
    inner: ArgumentOnlyRuntime,
    store: BookWikiStore,
    task: String,
    summaries: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl AgentRuntime for ObservedProgressRuntime {
    async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
        if request
            .prompt
            .contains("<research_phase>report_argument_review</research_phase>")
        {
            let stage = self
                .store
                .get_research_stage_content(&self.task, "synthesis", None)?;
            assert_eq!(stage.stage.status, "running");
            assert!(stage.stage.run_id.is_some());
            self.summaries.lock().unwrap().push(stage.stage.summary);
        }
        self.inner.prompt(request).await
    }
}

#[tokio::test]
async fn test_temporary_chinese_upstream_failure_requeues_only_unfinished_work_with_a_bound() {
    for failures in [1, usize::MAX] {
        let (dir, original, task, _) = tests::plan_repair_fixture(false);
        let calls = Arc::new(Mutex::new(Vec::new()));
        let service = BookWikiService::new(
            original.store,
            Arc::new(TemporaryUpstreamRuntime {
                inner: ArgumentOnlyRuntime {
                    calls: calls.clone(),
                    interrupt_argument_once: Mutex::new(false),
                },
                failures: Mutex::new(failures),
            }),
        );
        let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
        db.execute(
            "UPDATE knowledge_tasks SET max_attempts=3 WHERE id=?1",
            [&task.id],
        )
        .unwrap();
        let mut claimed = task.clone();
        for attempt in 1..=3 {
            let result = service.execute_claimed_task(claimed).await;
            let saved = service.store.get_task(&task.id).unwrap();
            if failures == 1 && attempt == 2 {
                assert!(result.is_ok());
                assert_eq!(saved.status, "completed");
                break;
            }
            assert!(result.is_err());
            assert_eq!(saved.status, if attempt < 3 { "queued" } else { "failed" }, "transient errors use the existing finite task retry, never an unbounded new phase loop");
            let next: Option<String> = db
                .query_row(
                    "SELECT next_attempt_at FROM knowledge_tasks WHERE id=?1",
                    [&task.id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(next.is_some(), attempt < 3);
            if attempt == 3 {
                break;
            }
            db.execute(
                "UPDATE knowledge_tasks SET next_attempt_at=NULL WHERE id=?1",
                [&task.id],
            )
            .unwrap();
            claimed = service.store.claim_next_queued_task().unwrap().unwrap();
        }
        let calls = calls.lock().unwrap();
        for phase in [
            "plan",
            "section",
            "report_outline",
            "report_outline_review",
            "report_chapter",
        ] {
            assert_eq!(
                calls
                    .iter()
                    .filter(|actual| actual.as_str() == phase)
                    .count(),
                1,
                "saved {phase} must survive a transient retry"
            );
        }
        assert_eq!(db.query_row("SELECT COUNT(*) FROM agent_runs WHERE json_extract(input_json,'$.knowledge_task_id')=?1 AND status='failed' AND error LIKE '%上游服务暂不可用%'", [&task.id], |row|row.get::<_,i64>(0)).unwrap(), if failures==1 {1} else {3}, "every actual failed request remains inspectable");
    }
}

#[tokio::test]
async fn test_active_argument_review_replaces_the_previous_phase_summary_before_model_call() {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let summaries = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(ObservedProgressRuntime {
            inner: ArgumentOnlyRuntime {
                calls: Arc::new(Mutex::new(Vec::new())),
                interrupt_argument_once: Mutex::new(false),
            },
            store: original.store,
            task: task.id.clone(),
            summaries: summaries.clone(),
        }),
    );
    service.execute_research_workflow(&task).await.unwrap();
    let summaries = summaries.lock().unwrap();
    assert_eq!(summaries.len(), 2);
    assert!(
        summaries
            .iter()
            .all(|summary| summary.contains("正在复核正文推导")),
        "the active model call must not display a stale planning or writing summary: {summaries:?}"
    );
}

struct LocalPatchRuntime {
    inner: ArgumentOnlyRuntime,
    unseen_reference: bool,
    invalid_patch_once: Mutex<bool>,
    check_author_context: bool,
}

#[async_trait]
impl AgentRuntime for LocalPatchRuntime {
    async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
        let has_seed = request
            .prompt
            .split_once("<phase_seed_evidence>")
            .is_some_and(|(_, text)| {
                text.split("</phase_seed_evidence>")
                    .next()
                    .unwrap()
                    .contains("entry_id:")
            });
        let phase = request
            .prompt
            .split_once("<research_phase>")
            .map(|(_, text)| text.split_once("</research_phase>").unwrap().0.to_owned());
        if phase.as_deref() == Some("report_chapter") && self.check_author_context {
            assert!(request.prompt.contains("AUTHOR_CONTEXT_ONLY"));
            assert!(request
                .patch_paths
                .iter()
                .any(|path| path.ends_with("wiki-skills.patch.json")));
        }
        if phase.as_deref() == Some("report_patch") {
            assert!(
                !request.prompt.contains("AUTHOR_CONTEXT_ONLY"),
                "a local edit must not inherit general research configuration"
            );
            assert!(
                !request.prompt.contains("AUTHOR_SKILL_ONLY"),
                "a local edit must not inherit authoring instructions"
            );
            assert!(
                !request
                    .patch_paths
                    .iter()
                    .any(|path| path.ends_with("wiki-skills.patch.json")),
                "a local edit must not load authoring Skills"
            );
            let native: Value = serde_json::from_str(
                &std::fs::read_to_string(request.cwd.join("report-review.patch.json"))
                    .expect("a local edit needs its own native role"),
            )
            .unwrap();
            assert_eq!(native[0]["config"]["includeHarnessIdentity"], false);
            assert_eq!(native[0]["config"]["includeRuntimeContext"], false);
            assert!(native[0]["config"]["personaPrefix"]
                .as_str()
                .unwrap()
                .contains("局部"));
            if let Some(path) = request
                .patch_paths
                .iter()
                .find(|path| path.ends_with("model-provider.patch.json"))
            {
                let patch: Value =
                    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
                assert_eq!(
                    patch[0]["config"]["providers"]
                        .as_object()
                        .unwrap()
                        .values()
                        .next()
                        .unwrap()["reasoning"],
                    "low"
                );
            }
            self.inner.calls.lock().unwrap().push("report_patch".into());
            let scope: Value = serde_json::from_str(
                request
                    .prompt
                    .split_once("<phase_scope>\n")
                    .unwrap()
                    .1
                    .split_once("\n</phase_scope>")
                    .unwrap()
                    .0,
            )
            .unwrap();
            assert!(
                scope.get("research_coverage").is_none(),
                "old research terminology must not become extra patch instructions"
            );
            let sources = scope["patch_sources"].as_array().expect(
                "a local editor must see the original cited evidence, not only a critic's proposal",
            );
            assert!(
                sources.iter().any(|source| source["citation"] == "[S1]"
                    && source["content_md"].as_str().is_some_and(
                        |text| text.contains("SOURCE_ONLY: 候选保留宽度为7，完整词表维度为29")
                    )),
                "source-specific definitions must not be inferred from reviewer suggestions"
            );
            let reference = if self.unseen_reference {
                "[S999]"
            } else {
                "[S1]"
            };
            let mut answer = json!({"edits":[{"quote":"CRITICAL_MIDDLE: 原来串行a+b，改成max(a,b)，所以a小于b时没有收益。[S1]",
                "replacement":format!("串行a+b改为max(a,b)，理想节省min(a,b)；已重叠后缩短非关键段是另一个比较。FIXED_CAUSAL_DIRECTION{reference}")}],
                "summary":null,"findings":null,"resolution":"只修正指定推导，其他文字与原引用保持"});
            if std::mem::take(&mut *self.invalid_patch_once.lock().unwrap()) {
                answer["edits_note"] = json!("额外说明仍应触发严格合同校验，再进行一次格式修复");
            }
            return Ok(answer.to_string());
        }
        let raw = self.inner.prompt(request).await?;
        let mut output: Value = serde_json::from_str(&raw).unwrap();
        if phase.as_deref() == Some("section") && has_seed {
            output["content_md"] = json!(format!("{}[S1]", output["content_md"].as_str().unwrap()));
            output["findings"][0]["citation_indices"] = json!([1]);
        } else if phase.as_deref() == Some("report_chapter") {
            assert_eq!(output["findings"][0]["citation_indices"], json!([1]));
            output["content_md"] = json!(format!(
                "{}[S1]\n\nUNCHANGED_PARAGRAPH: 独有事实与条件保持。",
                output["content_md"].as_str().unwrap()
            ));
        } else if phase.as_deref() == Some("report_rewrite") {
            output["content_md"] = json!(format!(
                "{}\n\nUNRELATED_CHANGED: 不应被整章重写替换的段落。",
                output["content_md"].as_str().unwrap()
            ));
        } else if phase.as_deref() == Some("report_editorial_review") {
            for chapter in output["chapters"].as_array_mut().unwrap() {
                chapter.as_object_mut().unwrap().remove("full_rewrite");
            }
        }
        Ok(output.to_string())
    }
}

fn local_patch_fixture(
    unseen_reference: bool,
) -> (
    tempfile::TempDir,
    BookWikiService,
    KnowledgeTask,
    Arc<Mutex<Vec<String>>>,
) {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    std::fs::write(dir.path().join("mechanism.md"),
        "# 报告主题标题\n一个可完成、对整体目标有贡献的明确问题。原路径串行a+b，优化后重叠max(a,b)，只有固定比较前提才能解释收益。\nSOURCE_ONLY: 候选保留宽度为7，完整词表维度为29。"
    ).unwrap();
    original.sync(&task.knowledge_base_id).unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(LocalPatchRuntime {
            inner: ArgumentOnlyRuntime {
                calls: calls.clone(),
                interrupt_argument_once: Mutex::new(false),
            },
            unseen_reference,
            invalid_patch_once: Mutex::new(false),
            check_author_context: false,
        }),
    );
    (dir, service, task, calls)
}

#[tokio::test]
async fn test_local_patch_format_repair_uses_frozen_sources_without_author_context_or_config_changes(
) {
    use crate::infra::credential_store::{
        tests::MemoryProviderCredentialStore, ProviderCredentialStore,
    };
    let (dir, original, task, calls) = local_patch_fixture(false);
    let document = original
        .store
        .list_config_documents(Some(&task.knowledge_base_id))
        .unwrap()
        .remove(0);
    original
        .store
        .save_config_document(
            &document.id,
            "AUTHOR_CONTEXT_ONLY：通用研究配置只用于取证和整章写作。",
            document.revision,
        )
        .unwrap();
    let skill = original
        .store
        .save_custom_wiki_skill(
            None,
            "author-context-test",
            "写作上下文测试",
            "仅用于本地回归",
            "AUTHOR_SKILL_ONLY：按用户任务组织取证与正文。",
            None,
        )
        .unwrap();
    original
        .store
        .set_wiki_skill_binding(&task.knowledge_base_id, &skill.id, true, "research")
        .unwrap();
    let provider = original
        .store
        .save_model_provider_profile(
            "local-edit-test",
            "Local edit test",
            "openai-completions",
            "https://www.micuapi.ai/v1",
            "deepseek-v4.1-flash",
            "local_file",
            "",
            true,
            true,
            None,
            None,
            "auto",
            0,
        )
        .unwrap();
    let before = original.active_runtime_profile().unwrap();
    original
        .store
        .save_runtime_profile(
            &before.id,
            &before.executable,
            &provider.model,
            Some(&provider.provider_id),
            true,
            before.revision,
        )
        .unwrap();
    let credentials = Arc::new(MemoryProviderCredentialStore::default());
    credentials
        .set(&provider.provider_id, "dummy-local-edit-credential")
        .unwrap();
    let service = BookWikiService::new(
        original.store,
        Arc::new(LocalPatchRuntime {
            inner: ArgumentOnlyRuntime {
                calls: calls.clone(),
                interrupt_argument_once: Mutex::new(false),
            },
            unseen_reference: false,
            invalid_patch_once: Mutex::new(true),
            check_author_context: true,
        }),
    )
    .with_credential_store(credentials);
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION") && report.contains("UNCHANGED_PARAGRAPH"));
    assert_eq!(
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|phase| phase.as_str() == "report_patch")
            .count(),
        2
    );
    assert_eq!(
        service
            .store
            .get_model_provider_profile(&provider.provider_id)
            .unwrap()
            .reasoning_policy,
        "auto"
    );
    let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    let input:Value=serde_json::from_str(&db.query_row("SELECT input_json FROM agent_runs WHERE json_extract(input_json,'$.knowledge_task_id')=?1 AND json_extract(input_json,'$.research_phase')='report_patch' ORDER BY rowid DESC LIMIT 1",[&task.id],|row|row.get::<_,String>(0)).unwrap()).unwrap();
    assert_eq!(input["request_reasoning_policy"], "low");
    assert_eq!(input["format_repair_attempt"], 1);
    assert_eq!(input["skill_ids"], json!([]));
    assert_eq!(input["external_research"]["enabled"], false);
}

fn budget_history_run(
    service: &BookWikiService,
    task: &KnowledgeTask,
    generation: &str,
    slot: &str,
    source: Option<&str>,
) -> String {
    let mut input = json!({"knowledge_task_id":task.id,
        "research_author_checkpoint":{"generation":generation,"slot":slot}});
    if let Some(source) = source {
        input["research_patch_source_run_id"] = json!(source);
    }
    let run = service
        .store
        .start_agent_run(
            &task.knowledge_base_id,
            "deepseek_harness",
            "knowledge_task_research",
            &input,
        )
        .unwrap();
    service
        .store
        .complete_agent_run(&run.id, &json!({"answer":"fixture"}))
        .unwrap();
    run.id
}

#[test]
fn test_full_rewrite_budget_survives_later_literal_patch_chain() {
    let (_dir, service, task, _) = local_patch_fixture(false);
    let generation = "budget-generation";
    let full = budget_history_run(
        &service,
        &task,
        generation,
        "chapter:reader_main:edit:compressed",
        None,
    );
    let first = budget_history_run(
        &service,
        &task,
        generation,
        "chapter:reader_main:edit:first",
        Some(&full),
    );
    let second = budget_history_run(
        &service,
        &task,
        generation,
        "chapter:reader_main:edit:second",
        Some(&first),
    );
    assert!(long_report::chapter_was_wholly_rewritten(
        &service.store,
        &task.id,
        generation,
        "reader_main",
        &second
    )
    .unwrap());
}

#[test]
fn test_rewrite_budget_rejects_foreign_generation_owner_and_cyclic_lineage() {
    let (dir, service, task, _) = local_patch_fixture(false);
    let foreign = budget_history_run(
        &service,
        &task,
        "another-generation",
        "chapter:reader_main",
        None,
    );
    let local = budget_history_run(
        &service,
        &task,
        "current",
        "chapter:reader_main:edit:local",
        Some(&foreign),
    );
    assert!(long_report::chapter_was_wholly_rewritten(
        &service.store,
        &task.id,
        "current",
        "reader_main",
        &local
    )
    .is_err());
    let other = service
        .store
        .create_task(&task.knowledge_base_id, "另一个任务", "", "research")
        .unwrap();
    let foreign = budget_history_run(&service, &other, "current", "chapter:reader_main", None);
    let local = budget_history_run(
        &service,
        &task,
        "current",
        "chapter:reader_main:edit:local",
        Some(&foreign),
    );
    assert!(long_report::chapter_was_wholly_rewritten(
        &service.store,
        &task.id,
        "current",
        "reader_main",
        &local
    )
    .is_err());
    let conn = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    conn.execute("UPDATE agent_runs SET input_json=json_set(input_json,'$.research_patch_source_run_id',?1) WHERE id=?1",[&local]).unwrap();
    assert!(long_report::chapter_was_wholly_rewritten(
        &service.store,
        &task.id,
        "current",
        "reader_main",
        &local
    )
    .is_err());
}

#[tokio::test]
async fn test_local_patch_inherits_only_original_references_and_rejects_unseen_numbers() {
    let (_dir, service, task, calls) = local_patch_fixture(true);
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(error.to_string().contains("未分配的引用 [S999]"));
    let stage = service
        .store
        .get_research_stage_content(&task.id, "synthesis", None)
        .unwrap();
    assert_eq!(stage.stage.status, "failed");
    assert!(stage.content_md.is_empty());
    assert_eq!(
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|phase| phase.as_str() == "report_patch")
            .count(),
        2
    );
}

#[tokio::test]
async fn test_targeted_argument_patch_preserves_unrelated_paragraphs_and_original_draft() {
    let (dir, service, task, calls) = local_patch_fixture(false);
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(report.contains("UNCHANGED_PARAGRAPH: 独有事实与条件保持。"));
    assert!(!report.contains("UNRELATED_CHANGED"));
    assert!(
        report.contains("[S1]"),
        "inherited references must remain real references"
    );
    let generation = service.store.research_author_generation(&task.id).unwrap();
    let (latest, _) = service
        .store
        .latest_research_author_chapter(&task.id, &generation, "reader_main")
        .unwrap()
        .unwrap();
    assert!(
        !long_report::chapter_was_wholly_rewritten(
            &service.store,
            &task.id,
            &generation,
            "reader_main",
            &latest,
        )
        .unwrap(),
        "a literal correction must not tighten the untouched chapter's body budget"
    );
    let conn = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    let original:String=conn.query_row("SELECT json_extract(output_json,'$.research_author_deliverable.content_md') FROM agent_runs
        WHERE json_extract(input_json,'$.knowledge_task_id')=?1 AND json_extract(input_json,'$.research_author_checkpoint.slot')='chapter:reader_main'",[&task.id],|row|row.get(0)).unwrap();
    assert!(original.contains("CRITICAL_MIDDLE") && original.contains("UNCHANGED_PARAGRAPH"));
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_patch")
            .count(),
        1
    );
    assert!(!calls.iter().any(|phase| phase == "report_rewrite"));
}

#[async_trait]
impl AgentRuntime for ArgumentOnlyRuntime {
    async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
        if request.prompt.contains("<report_review>") {
            return Ok(json!({"issues":[]}).to_string());
        }
        let phase = request
            .prompt
            .split_once("<research_phase>")
            .unwrap()
            .1
            .split_once("</research_phase>")
            .unwrap()
            .0;
        let native_role = request.cwd.join("report-review.patch.json");
        assert_eq!(native_role.is_file(),is_independent_research_review(phase),"native review identity must follow the actual phase, while authors keep their own role");
        let scope: Value = serde_json::from_str(
            request
                .prompt
                .split_once("<phase_scope>\n")
                .unwrap()
                .1
                .split_once("\n</phase_scope>")
                .unwrap()
                .0,
        )
        .unwrap();
        if phase == "report_editorial_review" {
            assert!(
                scope.get("argument_review").is_none(),
                "reader review must judge the manuscript independently of the argument review's diagnosis"
            );
        }
        self.calls.lock().unwrap().push(phase.into());
        if phase == "plan" {
            return Ok(phase_contract("plan").to_string());
        }
        if phase == "section" {
            return Ok(json!({"summary":"保存比较前提","content_md":"原路径与改动已取证，但端到端收益未测。",
                "findings":[{"finding":"已保存机制范围","status":"partial","citation_indices":[],"limitations":["没有端到端测量"]}]}).to_string());
        }
        if phase == "report_argument_review" {
            if std::mem::take(&mut *self.interrupt_argument_once.lock().unwrap()) {
                return Err(SkerryError::Internal("模拟独立推导复核中断".into()));
            }
            let wrong = scope["manuscript"]
                .as_array()
                .unwrap()
                .iter()
                .any(|chapter| {
                    chapter["content_md"]
                        .as_str()
                        .unwrap()
                        .contains("CRITICAL_MIDDLE")
                });
            let checks = ["comparison_baseline","objects_and_units","direction_and_conditions","cross_section_scope"].into_iter().map(|criterion|json!({"criterion":criterion,"passed":!wrong,"reason":"已按正文共同基准检查原路径与新路径"})).collect::<Vec<_>>();
            return Ok(json!({"verdict":if wrong {"revise"} else {"pass"},
                "reviewed_chapters":scope["manuscript"].as_array().unwrap().iter().map(|chapter|chapter["id"].clone()).collect::<Vec<_>>(),
                "checks":checks,
                "issues":if wrong {vec![json!({"chapter_id":"reader_main","quote":"CRITICAL_MIDDLE: 原来串行a+b，改成max(a,b)，所以a小于b时没有收益。",
                    "problem":"把已重叠后的局部优化结论套到从串行改成重叠的结构变化",
                    "test_case":"a=2、b=8：原来10，重叠后8，仍节省2。",
                    "correction":"区分两个比较基准，保留串行到重叠节省min(a,b)，仅在已经重叠的结构中说明非关键段局部缩短可能无收益。"})]} else {vec![]}}).to_string());
        }
        let mut output: Value =
            serde_json::from_str(&tests::authored_report_answer(&request.prompt).unwrap()).unwrap();
        if phase == "report_chapter" {
            output["content_md"] =
                json!("CRITICAL_MIDDLE: 原来串行a+b，改成max(a,b)，所以a小于b时没有收益。");
        } else if phase == "report_rewrite" {
            let instructions = scope["editorial_revision"]["instructions"].to_string();
            assert!(instructions.contains("a=2") && instructions.contains("两个比较基准"));
            output["content_md"] = json!("串行a+b改为max(a,b)，理想节省min(a,b)。已经重叠后，缩短非关键段可能不改变总时间。FIXED_CAUSAL_DIRECTION");
        }
        Ok(output.to_string())
    }
}

#[tokio::test]
async fn test_reader_approval_cannot_waive_argument_counterexample_and_actual_rewrite() {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(ArgumentOnlyRuntime {
            calls: calls.clone(),
            interrupt_argument_once: Mutex::new(false),
        }),
    );
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(!report.contains("CRITICAL_MIDDLE"));
    let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    let inherited_skills: i64 = db.query_row("SELECT COUNT(*) FROM agent_runs WHERE json_extract(input_json,'$.knowledge_task_id')=?1
        AND (json_extract(input_json,'$.research_author_checkpoint.slot') LIKE 'arguments:%' OR json_extract(input_json,'$.research_author_checkpoint.slot') LIKE 'editorial:%')
        AND json_array_length(json_extract(input_json,'$.skill_ids'))>0",[&task.id],|row|row.get(0)).unwrap();
    assert_eq!(
        inherited_skills, 0,
        "reviewers must not load authoring Skills through their runtime workspace"
    );
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_argument_review")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_rewrite")
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "section")
            .count(),
        1
    );
}

#[tokio::test]
async fn test_argument_review_interruption_exposes_saved_draft_and_resumes_without_recollecting() {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(ArgumentOnlyRuntime {
            calls: calls.clone(),
            interrupt_argument_once: Mutex::new(true),
        }),
    );
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(error.to_string().contains("模拟独立推导复核中断"));
    let stage = service
        .store
        .get_research_stage_content(&task.id, "synthesis", None)
        .unwrap();
    assert_eq!(stage.stage.status, "failed");
    let draft = service
        .store
        .get_research_unpublished_output(
            &task.id,
            "synthesis",
            None,
            stage.stage.run_id.as_deref().unwrap(),
        )
        .unwrap()
        .unwrap();
    assert_eq!(draft.kind, "author_draft");
    assert!(draft.text.contains("CRITICAL_MIDDLE"));
    assert!(stage.content_md.is_empty());
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(!report.contains("CRITICAL_MIDDLE"));
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "section")
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_chapter")
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_argument_review")
            .count(),
        3
    );
}

#[tokio::test]
async fn test_written_report_resume_keeps_approved_outline_over_later_unapproved_candidates() {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store,
        Arc::new(ArgumentOnlyRuntime {
            calls: calls.clone(),
            interrupt_argument_once: Mutex::new(true),
        }),
    );
    assert!(service.execute_research_workflow(&task).await.is_err());
    let generation = service.store.research_author_generation(&task.id).unwrap();
    let (_, mut later) = service
        .store
        .latest_research_author_outline::<Value>(&task.id, &generation)
        .unwrap()
        .unwrap();
    later["chapters"][0]["purpose"] =
        json!("UNAPPROVED_LATER_PURPOSE：与已经完成的章节不同的写作职责");
    let run=service.store.start_agent_run(&task.knowledge_base_id,"deepseek_harness","knowledge_task_research",
        &json!({"knowledge_task_id":task.id,"research_stage_key":"synthesis","research_author_checkpoint":{"generation":generation,"slot":"outline:edit:later-candidate"}})).unwrap();
    service
        .store
        .complete_agent_run(
            &run.id,
            &json!({"research_author_deliverable":later,"research_author_evidence":[]}),
        )
        .unwrap();
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert_eq!(calls.lock().unwrap().iter().filter(|phase|phase.as_str()=="report_outline_review").count(),1,"after writing starts, recovery must retain the outline actually approved before those chapters, not reopen planning and mix in a later candidate");
    let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM agent_runs WHERE id=?1 AND status='completed'",
            [&run.id],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        1,
        "the later candidate remains inspectable history"
    );
}

#[tokio::test]
async fn test_written_report_without_durable_outline_approval_stops_before_new_model_calls() {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store,
        Arc::new(ArgumentOnlyRuntime {
            calls: calls.clone(),
            interrupt_argument_once: Mutex::new(true),
        }),
    );
    assert!(service.execute_research_workflow(&task).await.is_err());
    let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    db.execute("UPDATE agent_runs SET status='failed' WHERE json_extract(input_json,'$.knowledge_task_id')=?1 AND json_extract(input_json,'$.research_author_checkpoint.slot') LIKE 'outline-editorial:%'",[&task.id]).unwrap();
    let count = calls.lock().unwrap().len();
    let Err(error) = service.execute_research_workflow(&task).await else {
        panic!("saved chapters cannot establish a missing approval by silently replanning");
    };
    assert!(error.to_string().contains("批准大纲"), "{error}");
    assert_eq!(calls.lock().unwrap().len(), count);
}

#[async_trait]
impl AgentRuntime for EditorialRuntime {
    async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
        if request.prompt.contains("<report_review>") {
            return Ok(json!({"issues":[]}).to_string());
        }
        let phase = request
            .prompt
            .split_once("<research_phase>")
            .unwrap()
            .1
            .split_once("</research_phase>")
            .unwrap()
            .0;
        let scope: Value = serde_json::from_str(
            request
                .prompt
                .split_once("<phase_scope>\n")
                .unwrap()
                .1
                .split_once("\n</phase_scope>")
                .unwrap()
                .0,
        )
        .unwrap();
        self.calls.lock().unwrap().push(phase.into());
        if phase == "plan" {
            let mut plan = phase_contract("plan");
            plan["questions"][0]["expected_output_tokens"] = json!(768);
            return Ok(plan.to_string());
        }
        if phase == "section" {
            return Ok(json!({"summary":"案例记录与缺口","content_md":"已保存取证；只有案例没有独立测量。",
                "findings":[{"finding":"机制解释需要保持方向一致","status":"partial","citation_indices":[],"limitations":["未提供独立测量"]}]}).to_string());
        }
        let mut answer: Value =
            serde_json::from_str(&tests::authored_report_answer(&request.prompt).unwrap()).unwrap();
        if phase == "report_outline" {
            let mut context = answer["chapters"][0].clone();
            context["id"] = json!("reader_context");
            context["title"] = json!("成本问题的整体位置");
            answer["chapters"]
                .as_array_mut()
                .unwrap()
                .insert(0, context);
            answer["chapters"][1]["depends_on"] = json!(["reader_context"]);
        }
        if phase == "report_chapter" && scope["chapter"]["id"] == "reader_main" {
            answer["content_md"] = json!(format!(
                "{}\n\nCRITICAL_MIDDLE: 示例向上取整后却建议增大间隔，方向矛盾。\n\n{}\n最终条件。",
                "必要背景。".repeat(900),
                "机制细节。".repeat(900)
            ));
        }
        if phase == "report_chapter" && self.dedup_only {
            answer["content_md"] = json!(if scope["chapter"]["id"] == "reader_main" {
                "再次从另一种表述解释同一种等待成本。\n\nCRITICAL_MIDDLE: 重复概念铺垫；本节独有事实、条件与机制必须保留。"
            } else {
                "先解释一项等待成本的来源。\n\n前节完成成本定义。"
            });
        }
        if phase == "report_rewrite" {
            assert!(
                scope["editorial_revision"]["current_chapter"]["content_md"]
                    .as_str()
                    .unwrap()
                    .contains("CRITICAL_MIDDLE")
                    || scope["editorial_revision"]["current_chapter"]["content_md"]
                        .as_str()
                        .unwrap()
                        .contains("FIXED_CAUSAL_DIRECTION")
                    || self.never_approve
            );
            if self.budget_blind_pass {
                assert!(scope["editorial_revision"]["instructions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|instruction| instruction.as_str().unwrap().contains("程序正文规划检查")));
            } else if self.dedup_only {
                let instructions = scope["editorial_revision"]["instructions"]
                    .as_array()
                    .unwrap();
                assert_eq!(instructions.len(), 1);
                assert!(instructions[0].as_str().unwrap().contains("概念重复的开场"));
                assert!(instructions[0]
                    .as_str()
                    .unwrap()
                    .contains("保留本节独有事实、条件和引用"));
            } else {
                assert_eq!(
                    scope["editorial_revision"]["instructions"][0],
                    "改写中间案例的推论，说明更密集的候选点如何减少向上取整的浪费；合并重复说明。"
                );
            }
            let mut pending = self.fail_rewrite_once.lock().unwrap();
            if *pending {
                *pending = false;
                return Err(SkerryError::Internal("模拟编辑改写中断".into()));
            }
            answer["content_md"] = json!("已解释原有成本、改动及方向一致的机制；减少浪费与测量收益分别说明。FIXED_CAUSAL_DIRECTION");
        }
        if phase == "report_editorial_review" && self.budget_blind_pass {
            assert!(scope["body_budget"]["chapters"].as_array().is_some());
            assert!(
                scope["editorial_policy"]["consistency_checks"]
                    .as_array()
                    .unwrap()
                    .len()
                    >= 3
            );
            return Ok(answer.to_string());
        }
        if phase == "report_editorial_review" {
            assert_eq!(scope["manuscript_is_complete"], true);
            let main = scope["manuscript"]
                .as_array()
                .unwrap()
                .iter()
                .find(|chapter| chapter["id"] == "reader_main")
                .unwrap();
            if self.never_approve
                || main["content_md"]
                    .as_str()
                    .unwrap()
                    .contains("CRITICAL_MIDDLE")
            {
                answer["verdict"] = json!("revise");
                answer["checks"]["consistency"] = json!({"passed":false,"reason":"机制的可核验范围中间段案例与建议方向矛盾，需要实质改写"});
                let edit = answer["chapters"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|chapter| chapter["id"] == "reader_main")
                    .unwrap();
                edit["revision_instructions"] = json!([
                    "改写中间案例的推论，说明更密集的候选点如何减少向上取整的浪费；合并重复说明。"
                ]);
                if self.dedup_only {
                    edit["omit_repeated_intro"] = json!(true);
                    edit["revision_instructions"] = json!([]);
                    answer["checks"]["consistency"] =
                        json!({"passed":true,"reason":"机制方向一致"});
                    answer["checks"]["readability"] = json!({"passed":false,"reason":"两节开场以不同字句重讲同一概念，需要重写衔接而非直接删除"});
                }
            } else {
                assert!(main["content_md"]
                    .as_str()
                    .unwrap()
                    .contains("FIXED_CAUSAL_DIRECTION"));
            }
        }
        Ok(answer.to_string())
    }
}

#[tokio::test]
async fn test_full_editorial_rewrite_resume_keeps_notes_outline_and_unaffected_chapter() {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(true)),
            never_approve: false,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(error.to_string().contains("模拟编辑改写中断"));
    let workspace = service
        .store
        .get_research_workspace(&task.id)
        .unwrap()
        .unwrap();
    let note = workspace
        .stages
        .iter()
        .find(|stage| stage.kind == "section")
        .unwrap()
        .clone();
    assert_eq!(note.status, "completed");
    assert_eq!(
        workspace
            .stages
            .iter()
            .find(|stage| stage.kind == "synthesis")
            .unwrap()
            .status,
        "failed"
    );
    let failed = workspace
        .stages
        .iter()
        .find(|stage| stage.kind == "synthesis")
        .unwrap();
    let failed_run = failed.run_id.as_deref().unwrap();
    let diagnostic = service
        .store
        .get_research_unpublished_output(&task.id, "synthesis", None, failed_run)
        .unwrap()
        .unwrap();
    assert_eq!(diagnostic.kind, "author_draft");
    assert_eq!(diagnostic.author_chapters.len(), 2);
    assert!(diagnostic.text.contains("CRITICAL_MIDDLE"));
    assert!(diagnostic.text.contains("未审定成稿"));
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(!report.contains("CRITICAL_MIDDLE"));
    let after = service
        .store
        .get_research_stage_content(&task.id, &note.stage_key, None)
        .unwrap();
    assert_eq!(after.stage.run_id, note.run_id);
    assert_eq!(after.stage.revision, note.revision);
    let historical = service
        .store
        .get_research_unpublished_output(&task.id, "synthesis", Some(failed.revision), failed_run)
        .unwrap()
        .unwrap();
    assert!(
        historical.text.contains("CRITICAL_MIDDLE"),
        "historical failure cannot borrow future rewritten text"
    );
    assert!(!historical.text.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(service
        .store
        .get_research_unpublished_output(&task.id, "plan", None, failed_run)
        .is_err());
    let calls = calls.lock().unwrap();
    for phase in ["plan", "section", "report_outline"] {
        assert_eq!(
            calls.iter().filter(|call| call.as_str() == phase).count(),
            1,
            "{phase} must remain saved"
        );
    }
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_chapter")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_rewrite")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_editorial_review")
            .count(),
        2,
        "saved first review is reused after the rewrite interruption"
    );
}

#[tokio::test]
async fn test_editorial_blocker_after_bounded_rewrites_is_saved_and_never_published() {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: true,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(error
        .to_string()
        .contains("research_editorial_revision_limit"));
    let synthesis = service
        .store
        .get_research_stage_content(&task.id, "synthesis", None)
        .unwrap();
    assert_eq!(synthesis.stage.status, "failed");
    assert!(synthesis.content_md.is_empty());
    let report = service
        .store
        .get_research_stage_content(&task.id, "report", None)
        .unwrap();
    assert_ne!(report.stage.status, "completed");
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_editorial_review")
            .count(),
        3
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_rewrite")
            .count(),
        2
    );
}

#[tokio::test]
async fn test_manual_editorial_resume_continues_latest_valid_rewrite_instead_of_replaying_initial_draft(
) {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let blocked = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: true,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    let error = blocked.execute_research_workflow(&task).await.unwrap_err();
    assert!(error
        .to_string()
        .contains("research_editorial_revision_limit"));
    let workspace = original
        .store
        .get_research_workspace(&task.id)
        .unwrap()
        .unwrap();
    let note = workspace
        .stages
        .iter()
        .find(|stage| stage.kind == "section")
        .unwrap();
    let resumed = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: false,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    let (_, report, _) = resumed.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(!report.contains("CRITICAL_MIDDLE"));
    let after = original
        .store
        .get_research_stage_content(&task.id, &note.stage_key, None)
        .unwrap();
    assert_eq!(after.stage.revision, note.revision);
    assert_eq!(after.stage.run_id, note.run_id);
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_chapter")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "section")
            .count(),
        1
    );
}

#[tokio::test]
async fn test_latest_author_draft_excludes_unvalidated_output_other_generation_task_and_similar_ids(
) {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: Arc::new(Mutex::new(Vec::new())),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: false,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    service.execute_research_workflow(&task).await.unwrap();
    let generation = service.store.research_author_generation(&task.id).unwrap();
    let (expected, _) = service
        .store
        .latest_research_author_chapter(&task.id, &generation, "reader_main")
        .unwrap()
        .unwrap();
    let conn = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    for (index, slot, version, owner, receipt, status) in [
        (
            0,
            "chapter:reader_main_extra:edit:new",
            generation.as_str(),
            task.id.as_str(),
            true,
            "completed",
        ),
        (
            1,
            "chapter:readerXmain:edit:new",
            generation.as_str(),
            task.id.as_str(),
            true,
            "completed",
        ),
        (
            2,
            "chapter:reader_main:edit:new",
            "other-generation",
            task.id.as_str(),
            true,
            "completed",
        ),
        (
            3,
            "chapter:reader_main:edit:new",
            generation.as_str(),
            "other-task",
            true,
            "completed",
        ),
        (
            4,
            "chapter:reader_main:edit:new",
            generation.as_str(),
            task.id.as_str(),
            false,
            "completed",
        ),
        (
            5,
            "chapter:reader_main:edit:new",
            generation.as_str(),
            task.id.as_str(),
            true,
            "failed",
        ),
    ] {
        conn.execute("INSERT INTO agent_runs(id,knowledge_base_id,runtime,task_type,status,input_json,output_json,created_at)
            SELECT ?1,knowledge_base_id,runtime,task_type,?7,
            json_set(input_json,'$.knowledge_task_id',?4,'$.research_author_checkpoint.generation',?3,'$.research_author_checkpoint.slot',?2),
            CASE WHEN ?5 THEN output_json ELSE json_remove(output_json,'$.research_author_deliverable') END,created_at
            FROM agent_runs WHERE id=?6", rusqlite::params![format!("invalid-resume-{index}"), slot, version, owner, receipt, expected, status]).unwrap();
    }
    let selected = service
        .store
        .latest_research_author_chapter(&task.id, &generation, "reader_main")
        .unwrap()
        .unwrap();
    assert_eq!(selected.0, expected);
    assert!(selected.1.content_md.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(service
        .store
        .latest_research_author_chapter(&task.id, &generation, "missing")
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn test_full_editorial_capacity_failure_keeps_all_draft_chapters_visible_without_model_review(
) {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let provider = original
        .store
        .save_model_provider_profile(
            "editorial-small-context",
            "全篇编辑容量护栏",
            "openai-completions",
            "https://example.com/v1",
            "test-model",
            "environment",
            "PATH",
            false,
            true,
            // Reviewers now have a smaller independent prompt. Keep this
            // fixture below the complete-manuscript capacity boundary.
            Some(24576),
            Some(8192),
            "off",
            0,
        )
        .unwrap();
    let current = original.active_runtime_profile().unwrap();
    original
        .store
        .save_runtime_profile(
            &current.id,
            &current.executable,
            &provider.model,
            Some(&provider.provider_id),
            true,
            current.revision,
        )
        .unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: false,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(
        error.to_string().contains("research_editorial_input_limit"),
        "{error}"
    );
    assert!(!calls
        .lock()
        .unwrap()
        .iter()
        .any(|phase| phase == "report_editorial_review"));
    let stage = service
        .store
        .get_research_stage_content(&task.id, "synthesis", None)
        .unwrap();
    assert_eq!(stage.stage.status, "failed");
    assert!(stage.content_md.is_empty());
    let run = stage.stage.run_id.as_deref().unwrap();
    let saved = service.store.get_agent_run(run).unwrap();
    assert_eq!(saved.runtime, "application");
    let draft = service
        .store
        .get_research_unpublished_output(&task.id, "synthesis", None, run)
        .unwrap()
        .unwrap();
    assert_eq!(draft.kind, "author_draft");
    assert_eq!(draft.author_chapters.len(), 2);
    assert!(draft.text.contains("CRITICAL_MIDDLE"));
}

#[tokio::test]
async fn test_conceptual_dedup_critique_is_saved_once_and_rewrites_the_chapter_before_pass() {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: false,
            dedup_only: true,
            budget_blind_pass: false,
        }),
    );
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("前节完成成本定义"));
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(!report.contains("CRITICAL_MIDDLE"));
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_editorial_review")
            .count(),
        2,
        "an actionable critique must not spend a format repair"
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_rewrite")
            .count(),
        1
    );
    let conn = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    let raw: String = conn
        .query_row(
            "SELECT json_extract(output_json,'$.research_author_deliverable') FROM agent_runs
        WHERE json_extract(input_json,'$.knowledge_task_id')=?1
          AND json_extract(input_json,'$.research_author_checkpoint.slot') LIKE 'editorial:%'
          AND json_extract(output_json,'$.research_author_deliverable.model_review.verdict')='revise'",
            [&task.id],
            |row| row.get(0),
        )
        .unwrap();
    let saved: Value = serde_json::from_str(&raw).unwrap();
    let edit = saved["model_review"]["chapters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|chapter| chapter["id"] == "reader_main")
        .unwrap();
    assert_eq!(edit["omit_repeated_intro"], true);
    assert!(
        edit["revision_instructions"].as_array().unwrap().is_empty(),
        "the saved intent is kept intact, and converted only when drafting the rewrite"
    );
}

#[tokio::test]
async fn test_body_budget_overrules_model_readability_pass_and_preserves_full_initial_draft() {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(false)),
            never_approve: false,
            dedup_only: false,
            budget_blind_pass: true,
        }),
    );
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    assert!(!report.contains("CRITICAL_MIDDLE"));
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_rewrite")
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_editorial_review")
            .count(),
        2
    );
    let conn = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    let draft:String=conn.query_row("SELECT json_extract(output_json,'$.research_author_deliverable.content_md') FROM agent_runs
        WHERE json_extract(input_json,'$.knowledge_task_id')=?1
          AND json_extract(input_json,'$.research_author_checkpoint.slot')='chapter:reader_main'",[&task.id],|row|row.get(0)).unwrap();
    assert!(draft.contains("CRITICAL_MIDDLE"));
    assert!(
        draft.ends_with("最终条件。"),
        "the length gate cannot truncate the saved initial draft"
    );
    let decision:String=conn.query_row("SELECT json_extract(output_json,'$.research_author_deliverable') FROM agent_runs
        WHERE json_extract(input_json,'$.knowledge_task_id')=?1
          AND json_extract(output_json,'$.research_author_deliverable.application_review.readability.passed')=0",[&task.id],|row|row.get(0)).unwrap();
    let decision: Value = serde_json::from_str(&decision).unwrap();
    assert_eq!(
        decision["model_review"]["verdict"], "pass",
        "the model's original judgment remains intact"
    );
    assert_eq!(
        decision["application_review"]["source"],
        "application_body_budget"
    );
    assert_eq!(
        decision["application_review"]["chapter_revisions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn test_editorial_policy_upgrade_rechecks_saved_initial_draft_without_recollecting_notes() {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(EditorialRuntime {
            calls: calls.clone(),
            fail_rewrite_once: Arc::new(Mutex::new(true)),
            never_approve: false,
            dedup_only: false,
            budget_blind_pass: false,
        }),
    );
    let first = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(first.to_string().contains("模拟编辑改写中断"));
    let before = service
        .store
        .get_research_workspace(&task.id)
        .unwrap()
        .unwrap();
    let notes = before
        .stages
        .iter()
        .filter(|stage| stage.kind == "section")
        .map(|stage| {
            (
                stage.stage_key.clone(),
                stage.revision,
                stage.run_id.clone(),
            )
        })
        .collect::<Vec<_>>();
    let conn = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    // Simulate a completed critique saved under the previous policy's key.
    // Its chapters and evidence remain available; only the policy cache differs.
    let changed = conn
        .execute(
            "UPDATE agent_runs SET input_json=json_set(input_json,
        '$.research_author_checkpoint.slot','editorial:previous-policy-fingerprint')
        WHERE json_extract(input_json,'$.knowledge_task_id')=?1
          AND json_extract(input_json,'$.research_author_checkpoint.slot') LIKE 'editorial:%'
          AND json_type(output_json,'$.research_author_deliverable.model_review')='object'",
            [&task.id],
        )
        .unwrap();
    assert_eq!(changed, 1);
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("FIXED_CAUSAL_DIRECTION"));
    for (key, revision, run) in notes {
        let current = service
            .store
            .get_research_stage_content(&task.id, &key, None)
            .unwrap();
        assert_eq!(current.stage.revision, revision);
        assert_eq!(current.stage.run_id, run);
    }
    let calls = calls.lock().unwrap();
    for phase in ["plan", "section", "report_outline"] {
        assert_eq!(
            calls.iter().filter(|call| call.as_str() == phase).count(),
            1
        );
    }
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_chapter")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.as_str() == "report_editorial_review")
            .count(),
        3,
        "previous-policy critique must not bypass a current full-manuscript review"
    );
}
