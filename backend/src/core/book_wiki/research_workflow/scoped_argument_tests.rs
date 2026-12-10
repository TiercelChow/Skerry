use super::*;
use async_trait::async_trait;
use std::sync::Mutex;

struct ScopedArgumentRuntime {
    calls: Arc<Mutex<Vec<Value>>>,
    interrupt_b_once: Mutex<bool>,
}

#[async_trait]
impl AgentRuntime for ScopedArgumentRuntime {
    async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
        if request
            .prompt
            .contains("<research_phase>plan</research_phase>")
        {
            return Ok(phase_contract("plan").to_string());
        }
        if request
            .prompt
            .contains("<research_phase>section</research_phase>")
        {
            return Ok(json!({"summary":"已取证机制", "content_md":"原路径与新路径的比较条件已保存。", "findings":[{"finding":"明确前后共同基准","status":"partial","citation_indices":[],"limitations":["没有性能实测"]}]}).to_string());
        }
        let role_path = request.cwd.join("report-review.patch.json");
        assert!(
            role_path.is_file(),
            "independent review must replace the native coding-agent role"
        );
        let role: Value =
            serde_json::from_str(&std::fs::read_to_string(role_path).unwrap()).unwrap();
        assert_eq!(role[0]["config"]["includeHarnessIdentity"], false);
        assert_eq!(role[0]["config"]["includeRuntimeContext"], false);
        if let Some(path) = request.patch_paths.iter().find(|path| {
            path.file_name()
                .is_some_and(|name| name == "model-provider.patch.json")
        }) {
            let patch: Value =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            let provider = patch[0]["config"]["providers"]
                .as_object()
                .unwrap()
                .values()
                .next()
                .unwrap();
            assert_eq!(
                provider["reasoning"], "low",
                "the audited request must actually carry the selected argument-review effort"
            );
        }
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
        assert!(!request.prompt.contains("PRIVATE_NOTE_GLOSSARY"));
        if request
            .prompt
            .contains("<research_phase>report_editorial_review</research_phase>")
        {
            self.calls.lock().unwrap().push(scope.clone());
            return Ok(json!({"verdict":"pass","summary":"完整正文围绕任务说明机制与条件。",
                "checks":(["goal_alignment","argument_flow","readability","consistency"].into_iter().map(|criterion|(criterion.to_owned(),json!({"passed":true,"reason":"核对实际正文的解释顺序与阅读目标"}))).collect::<serde_json::Map<_,_>>()),
                "chapters":scope["manuscript"].as_array().unwrap().iter().map(|chapter|json!({"id":chapter["id"],"title":chapter["title"],"transition":"","omit_repeated_intro":false,"full_rewrite":false,"revision_instructions":[]})).collect::<Vec<_>>(),
                "section_checks":[]}).to_string());
        }
        let kind = scope["argument_review_scope"]["kind"]
            .as_str()
            .expect("each review must declare its bounded responsibility");
        let manuscript = scope["manuscript"].as_array().unwrap();
        self.calls.lock().unwrap().push(scope.clone());
        if kind == "chapter"
            && manuscript[0]["id"] == "b"
            && std::mem::take(&mut *self.interrupt_b_once.lock().unwrap())
        {
            return Err(SkerryError::Internal("bounded review interrupted".into()));
        }
        let issue = manuscript.iter().find(|chapter| {
            chapter["content_md"]
                .as_str()
                .unwrap()
                .contains(if kind == "cross_chapter" {
                    "CROSS_CONTRADICTION"
                } else {
                    "LOCAL_WRONG"
                })
        });
        Ok(json!({"verdict":if issue.is_some() {"revise"} else {"pass"},
            "reviewed_chapters":manuscript.iter().map(|chapter|chapter["id"].clone()).collect::<Vec<_>>(),
            "checks":(["comparison_baseline","objects_and_units","direction_and_conditions","cross_section_scope"].map(|criterion|json!({"criterion":criterion,"passed":issue.is_none(),"reason":"只检查本轮指定范围，其他职责由独立关口承担"}))),
            "issues":issue.map(|chapter|json!({"chapter_id":chapter["id"],"quote":chapter["content_md"],"problem":"比较结论不成立","test_case":"相同前后基准下检验","correction":"限定结论的实际适用范围"})).into_iter().collect::<Vec<_>>()}).to_string())
    }
}

async fn scoped_argument_fixture(
    interrupt: bool,
) -> (
    tempfile::TempDir,
    BookWikiService,
    KnowledgeTask,
    ResearchPlan,
    Arc<Mutex<Vec<Value>>>,
) {
    let (dir, original, task, _) = super::super::tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(vec![]));
    let original = BookWikiService::new(
        original.store,
        Arc::new(ScopedArgumentRuntime {
            calls: calls.clone(),
            interrupt_b_once: Mutex::new(interrupt),
        }),
    );
    let profile = original.active_runtime_profile().unwrap();
    let plan = original
        .persist_model_research_phase(
            ResearchPhase {
                task: &task,
                profile: &profile,
                key: "plan".into(),
                phase: "plan",
                payload: json!({}),
                resources: ResearchResources::new(&profile, None, None, 0),
                evidence: vec![],
            },
            |claim, run, answer| {
                let plan: ResearchPlan = parse_phase(answer)?;
                original.store.save_research_plan(claim, run, &plan)?;
                Ok(plan)
            },
        )
        .await
        .unwrap();
    for question in &plan.questions {
        original
            .persist_model_research_phase(
                ResearchPhase {
                    task: &task,
                    profile: &profile,
                    key: format!("section:{}", question.id),
                    phase: "section",
                    payload: json!({"plan":plan,"question":question}),
                    resources: ResearchResources::new(&profile, Some(&plan), Some(question), 0),
                    evidence: vec![],
                },
                |claim, run, answer| {
                    let section: ResearchSectionOutput = parse_phase(answer)?;
                    original.store.save_research_section(claim, run, &section)
                },
            )
            .await
            .unwrap();
    }
    (dir, original, task, plan, calls)
}

fn scoped_argument_chapters() -> Vec<(String, String, ResearchChapter)> {
    ["a", "b"]
        .map(|id| {
            (
                id.into(),
                format!("run-{id}"),
                ResearchChapter {
                    title: format!("机制 {id}"),
                    summary: String::new(),
                    content_md: format!("独立机制 {id} 按共同基准解释成本与条件。"),
                    findings: vec![],
                },
            )
        })
        .into()
}

#[tokio::test]
async fn test_scoped_argument_local_credentials_keep_config_fence_and_use_request_effort() {
    use crate::infra::credential_store::{
        tests::MemoryProviderCredentialStore, ProviderCredentialStore,
    };
    let (dir, service, task, plan, calls) = scoped_argument_fixture(false).await;
    let provider = service
        .store
        .save_model_provider_profile(
            "review-local",
            "Local test",
            "openai-completions",
            "https://www.micuapi.ai/v1",
            "deepseek-v4.1-flash",
            "local_file",
            "",
            true,
            true,
            None,
            Some(32768),
            "auto",
            0,
        )
        .unwrap();
    let before = service.active_runtime_profile().unwrap();
    service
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
        .set(&provider.provider_id, "dummy-local-file-only")
        .unwrap();
    let service = service.with_credential_store(credentials);
    let profile = service.active_runtime_profile().unwrap();
    let author = ReportAuthor {
        service: &service,
        task: &task,
        profile: &profile,
        review_profile: manuscript_review_profile(&profile),
        plan: &plan,
        manifest: json!({"sections":[]}),
        generation: service.store.research_author_generation(&task.id).unwrap(),
        requested_body: 6000,
    };
    let review = author
        .review_arguments(&scoped_argument_chapters())
        .await
        .unwrap();
    assert!(review.passed());
    assert_eq!(calls.lock().unwrap().len(), 3);
    let mut chapters = scoped_argument_chapters();
    for (id, _, chapter) in &mut chapters {
        chapter.title = format!("机制 {id}");
    }
    let checkpoint = author.checkpoint("editorial:local-credentials");
    let phase = author
        .phase(
            "report_editorial_review",
            &checkpoint,
            1750,
            json!({"manuscript":editorial_manuscript(&chapters)}),
        )
        .unwrap();
    service
        .persist_model_research_phase(phase, |claim, run, answer| {
            let review: EditorialReview = parse_phase(answer)?;
            review.validate(&chapters)?;
            service.store.save_research_author_checkpoint(
                claim,
                run,
                &checkpoint,
                &review,
                None,
                "阅读检查已保存",
            )?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(calls.lock().unwrap().len(), 4);
    assert_eq!(
        service
            .store
            .get_model_provider_profile(&provider.provider_id)
            .unwrap()
            .reasoning_policy,
        "auto"
    );
    let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    let recorded:i64=db.query_row("SELECT COUNT(*) FROM agent_runs WHERE status='completed' AND json_extract(input_json,'$.knowledge_task_id')=?1 AND json_extract(input_json,'$.research_author_checkpoint.slot') LIKE 'arguments:%' AND json_extract(input_json,'$.request_reasoning_policy')='low'",[&task.id],|row|row.get(0)).unwrap();
    assert_eq!(recorded, 3);
    let recorded_reader:i64=db.query_row("SELECT COUNT(*) FROM agent_runs WHERE status='completed' AND json_extract(input_json,'$.knowledge_task_id')=?1 AND json_extract(input_json,'$.research_phase')='report_editorial_review' AND json_extract(input_json,'$.request_reasoning_policy')='low'",[&task.id],|row|row.get(0)).unwrap();
    assert_eq!(recorded_reader, 1);
    let mut tampered = profile.clone();
    tampered.provider_config.as_mut().unwrap().reasoning_policy = "high".into();
    let error = service
        .read_runtime_credential(&tampered)
        .await
        .err()
        .unwrap();
    assert!(
        error.to_string().contains("模型供应商配置已变化"),
        "an actual stale/tampered canonical profile must still be rejected"
    );
}

#[tokio::test]
async fn test_scoped_argument_resume_reuses_completed_chapters_and_rechecks_changed_body() {
    let (_dir, service, task, mut plan, calls) = scoped_argument_fixture(true).await;
    plan.terminology = vec!["PRIVATE_NOTE_GLOSSARY".into()];
    let profile = service.active_runtime_profile().unwrap();
    let author = ReportAuthor {
        service: &service,
        task: &task,
        profile: &profile,
        review_profile: manuscript_review_profile(&profile),
        plan: &plan,
        manifest: json!({"sections":[]}),
        generation: service.store.research_author_generation(&task.id).unwrap(),
        requested_body: 6000,
    };
    let mut chapters = scoped_argument_chapters();
    let first = author.review_arguments(&chapters).await.err().unwrap();
    assert!(first.to_string().contains("bounded review interrupted"));
    assert!(author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(
        calls.lock().unwrap().len(),
        4,
        "chapter a is cached while interrupted b is retried, then one cross-chapter check"
    );
    chapters[1].2.content_md.push_str("局部增加一个适用条件。");
    assert!(author.review_arguments(&chapters).await.unwrap().passed());
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls.len(),
        6,
        "only changed b and complete cross-chapter scope run again"
    );
    assert_eq!(calls[4]["argument_review_scope"]["kind"], "chapter");
    assert_eq!(calls[4]["manuscript"][0]["id"], "b");
    assert_eq!(calls[4]["manuscript"].as_array().unwrap().len(), 1);
    assert_eq!(calls[5]["argument_review_scope"]["kind"], "cross_chapter");
    assert_eq!(calls[5]["manuscript"].as_array().unwrap().len(), 2);
    assert!(calls[5]["manuscript"][1]["content_md"]
        .as_str()
        .unwrap()
        .contains("局部增加"));
    assert_eq!(calls[5]["manuscript_is_complete"], true);
}

#[tokio::test]
async fn test_scoped_argument_local_block_skips_cross_check_and_cross_block_cannot_be_waived() {
    let (_dir, service, task, plan, calls) = scoped_argument_fixture(false).await;
    let profile = service.active_runtime_profile().unwrap();
    let author = ReportAuthor {
        service: &service,
        task: &task,
        profile: &profile,
        review_profile: manuscript_review_profile(&profile),
        plan: &plan,
        manifest: json!({"sections":[]}),
        generation: service.store.research_author_generation(&task.id).unwrap(),
        requested_body: 6000,
    };
    let mut chapters = scoped_argument_chapters();
    chapters[1]
        .2
        .content_md
        .push_str("LOCAL_WRONG：把不同基准混为一谈。");
    let local = author.review_arguments(&chapters).await.unwrap();
    assert!(!local.passed());
    local.validate(&chapters).unwrap();
    assert!(!local.instructions("b").is_empty());
    assert_eq!(
        calls.lock().unwrap().len(),
        2,
        "do not pay for cross-check before local blockers are repaired"
    );
    chapters[1].2.content_md = "CROSS_CONTRADICTION：本章分类与前章互相排斥。".into();
    let cross = author.review_arguments(&chapters).await.unwrap();
    assert!(!cross.passed());
    cross.validate(&chapters).unwrap();
    assert!(!cross.instructions("b").is_empty());
    assert_eq!(calls.lock().unwrap().len(), 4);
    assert!(
        calls.lock().unwrap().last().unwrap()["manuscript"][0]["content_md"]
            .as_str()
            .unwrap()
            .contains("独立机制 a")
    );
}

#[tokio::test]
async fn test_scoped_argument_rechecks_rejected_body_after_new_editor_submission() {
    let (_dir, service, task, plan, calls) = scoped_argument_fixture(false).await;
    let profile = service.active_runtime_profile().unwrap();
    let author = ReportAuthor {
        service: &service,
        task: &task,
        profile: &profile,
        review_profile: manuscript_review_profile(&profile),
        plan: &plan,
        manifest: json!({"sections":[]}),
        generation: service.store.research_author_generation(&task.id).unwrap(),
        requested_body: 6000,
    };
    let mut chapters = scoped_argument_chapters();
    chapters[0]
        .2
        .content_md
        .push_str("LOCAL_WRONG：需要独立复核的结论。");
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(
        calls.lock().unwrap().len(),
        2,
        "resume the same submission without another paid call"
    );

    // A source-checked local edit may reject a mistaken critique and retain the
    // prose. It is a new submission, not permission to waive the old blocker.
    chapters[0].1 = "run-a-after-local-edit".into();
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(
        calls.lock().unwrap().len(),
        3,
        "a rejected new submission must receive a real recheck while passed b stays cached"
    );
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(calls.lock().unwrap().len(), 3);

    chapters[0].2.content_md = "机制 a 的实际适用条件已澄清。".into();
    assert!(author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(
        calls.lock().unwrap().len(),
        5,
        "a repaired chapter still needs both local approval and the complete cross-check"
    );
    chapters[0].1 = "run-a-rebased-with-identical-passed-prose".into();
    assert!(author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(
        calls.lock().unwrap().len(),
        5,
        "passed content is reusable across equivalent editor submissions"
    );

    chapters[1].2.content_md = "CROSS_CONTRADICTION：只在完整正文中可见的冲突。".into();
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(calls.lock().unwrap().len(), 7);
    chapters[1].1 = "run-b-after-local-edit".into();
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(calls.lock().unwrap().len(), 8, "passed chapters stay cached but a rejected cross-check must independently reconsider a new submission");
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(calls.lock().unwrap().len(), 8);
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .all(|scope| scope.get("argument_review_submission").is_none()),
        "internal submission identity is audited without entering the model prompt"
    );
}

#[tokio::test]
async fn test_scoped_argument_legacy_rejection_is_rechecked_once_for_current_submission() {
    let (dir, service, task, plan, calls) = scoped_argument_fixture(false).await;
    let profile = service.active_runtime_profile().unwrap();
    let author = ReportAuthor {
        service: &service,
        task: &task,
        profile: &profile,
        review_profile: manuscript_review_profile(&profile),
        plan: &plan,
        manifest: json!({"sections":[]}),
        generation: service.store.research_author_generation(&task.id).unwrap(),
        requested_body: 6000,
    };
    let mut chapters = scoped_argument_chapters();
    chapters.truncate(1);
    chapters[0].2.content_md.push_str("LOCAL_WRONG：尚待修正。");
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    let db = rusqlite::Connection::open(dir.path().join("phase-repair.db")).unwrap();
    assert_eq!(db.execute("UPDATE agent_runs SET input_json=json_remove(input_json,'$.argument_review_submission') WHERE json_extract(input_json,'$.knowledge_task_id')=?1 AND json_type(input_json,'$.argument_review_submission')='array'", [&task.id]).unwrap(), 1);
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert!(!author.review_arguments(&chapters).await.unwrap().passed());
    assert_eq!(
        calls.lock().unwrap().len(),
        2,
        "legacy rejection must not cause an endless paid recheck on unchanged resume"
    );
}
