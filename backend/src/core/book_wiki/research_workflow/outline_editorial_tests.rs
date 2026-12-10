use super::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

struct OutlineGateRuntime {
    calls: Arc<Mutex<Vec<String>>>,
    interrupt_once: Mutex<bool>,
    never_approve: AtomicBool,
    unchanged: bool,
}

#[async_trait]
impl AgentRuntime for OutlineGateRuntime {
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
        let count = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(phase.into());
            calls
                .iter()
                .filter(|value| value.as_str() == "report_outline")
                .count()
        };
        if phase == "plan" {
            return Ok(phase_contract("plan").to_string());
        }
        if phase == "section" {
            return Ok(json!({"summary":"保存机制与案例","content_md":"复用可减少重复准备，实验条件只约束该案例。","findings":[{"finding":"机制需保留条件","status":"partial","citation_indices":[],"limitations":["没有独立实测"]}]}).to_string());
        }
        if phase == "report_outline_review" {
            assert!(scope.get("research_coverage").is_none());
            if std::mem::take(&mut *self.interrupt_once.lock().unwrap()) {
                return Err(SkerryError::Internal("模拟大纲审查中断".into()));
            }
            let outline = &scope["candidate_outline"];
            let bad = self.never_approve.load(Ordering::Relaxed)
                || outline["chapters"][0]["title"]
                    .as_str()
                    .unwrap()
                    .contains("PRIVATE_AUDIT_FRAME");
            return Ok(json!({"verdict":if bad {"revise"} else {"pass"},
                "checks":(["reader_goal","progression","selection","scope"].map(|criterion|json!({"criterion":criterion,"passed":!bad,"reason":"按真实任务检查章节职责与细节取舍"}))),
                "issues":if bad {vec![json!({"chapter_ids":[outline["chapters"][0]["id"]],"problem":"旧实验审计替代了原理解释","correction":"围绕原成本、改动与收益来源组织本章，实验案例仅在需要处说明"})]} else {vec![]}}).to_string());
        }
        let mut output: Value =
            serde_json::from_str(&tests::authored_report_answer(&request.prompt).unwrap()).unwrap();
        if phase == "report_outline" {
            if self.unchanged && scope["outline_revision"].is_object() {
                return Ok(scope["outline_revision"]["previous_outline"].to_string());
            }
            output["chapters"][0]["title"] = json!(if count == 1
                || self.never_approve.load(Ordering::Relaxed)
            {
                "PRIVATE_AUDIT_FRAME"
            } else {
                "机制解释"
            });
            output["chapters"][0]["purpose"] = json!(if count == 1
                || self.never_approve.load(Ordering::Relaxed)
            {
                format!("PENDING_READER_DUTY_{count}")
            } else {
                "APPROVED_READER_DUTY".into()
            });
        }
        if phase == "report_chapter" && scope["chapter"]["title"] == "PRIVATE_AUDIT_FRAME" {
            return Err(SkerryError::Internal("未审查的大纲不应进入正文".into()));
        }
        if phase == "report_chapter" {
            assert_eq!(
                scope["chapter"]["purpose"], "APPROVED_READER_DUTY",
                "the approved reading duty must reach the chapter author"
            );
        }
        Ok(output.to_string())
    }
}

fn fixture(
    interrupt: bool,
    never_approve: bool,
) -> (
    tempfile::TempDir,
    BookWikiService,
    KnowledgeTask,
    Arc<Mutex<Vec<String>>>,
) {
    let (dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(OutlineGateRuntime {
            calls: calls.clone(),
            interrupt_once: Mutex::new(interrupt),
            never_approve: AtomicBool::new(never_approve),
            unchanged: false,
        }),
    );
    (dir, service, task, calls)
}

#[tokio::test]
async fn test_outline_is_revised_and_approved_before_any_chapter_is_written() {
    let (_dir, service, task, calls) = fixture(false, false);
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("机制解释"));
    assert!(!report.contains("PRIVATE_AUDIT_FRAME"));
    let calls = calls.lock().unwrap();
    assert!(
        calls
            .iter()
            .position(|phase| phase == "report_outline_review")
            .unwrap()
            < calls
                .iter()
                .position(|phase| phase == "report_chapter")
                .unwrap()
    );
    assert_eq!(
        calls
            .iter()
            .filter(|phase| phase.as_str() == "report_outline")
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
async fn test_outline_review_resume_reuses_evidence_and_saved_outline() {
    let (_dir, service, task, calls) = fixture(true, false);
    assert!(service
        .execute_research_workflow(&task)
        .await
        .unwrap_err()
        .to_string()
        .contains("模拟大纲审查中断"));
    assert!(!calls
        .lock()
        .unwrap()
        .iter()
        .any(|phase| phase == "report_chapter"));
    service.execute_research_workflow(&task).await.unwrap();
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
            .filter(|phase| phase.as_str() == "report_outline")
            .count(),
        2
    );
}

#[tokio::test]
async fn test_outline_blockers_stop_before_writing_and_keep_saved_evidence() {
    let (_dir, service, task, calls) = fixture(false, true);
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("research_outline_revision_limit"),
        "{error}"
    );
    assert!(!calls
        .lock()
        .unwrap()
        .iter()
        .any(|phase| phase == "report_chapter"));
    let workspace = service
        .store
        .get_research_workspace(&task.id)
        .unwrap()
        .unwrap();
    assert!(workspace
        .stages
        .iter()
        .filter(|stage| stage.kind == "section")
        .all(|stage| stage.status == "completed"));
}

#[tokio::test]
async fn test_manual_outline_resume_continues_latest_candidate_instead_of_replaying_exhausted_chain(
) {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let runtime = Arc::new(OutlineGateRuntime {
        calls: calls.clone(),
        interrupt_once: Mutex::new(false),
        never_approve: AtomicBool::new(true),
        unchanged: false,
    });
    let service = BookWikiService::new(original.store.clone(), runtime.clone());
    assert!(service
        .execute_research_workflow(&task)
        .await
        .unwrap_err()
        .to_string()
        .contains("research_outline_revision_limit"));
    runtime.never_approve.store(false, Ordering::Relaxed);
    let (_, report, _) = service.execute_research_workflow(&task).await.unwrap();
    assert!(report.contains("机制解释"));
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
            .filter(|phase| phase.as_str() == "report_outline")
            .count(),
        4
    );
}

#[tokio::test]
async fn test_ignored_outline_feedback_is_rejected_without_saving_a_fake_revision() {
    let (_dir, original, task, _) = tests::plan_repair_fixture(false);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let service = BookWikiService::new(
        original.store.clone(),
        Arc::new(OutlineGateRuntime {
            calls: calls.clone(),
            interrupt_once: Mutex::new(false),
            never_approve: AtomicBool::new(true),
            unchanged: true,
        }),
    );
    let error = service.execute_research_workflow(&task).await.unwrap_err();
    assert!(
        error.to_string().contains("research_outline_no_change"),
        "{error}"
    );
    assert!(!calls
        .lock()
        .unwrap()
        .iter()
        .any(|phase| phase == "report_chapter"));
    let generation = service.store.research_author_generation(&task.id).unwrap();
    let (run, _) = service
        .store
        .latest_research_author_outline::<Value>(&task.id, &generation)
        .unwrap()
        .unwrap();
    assert_eq!(
        service.store.get_agent_run(&run).unwrap().input["research_author_checkpoint"]["slot"],
        "outline"
    );
}
