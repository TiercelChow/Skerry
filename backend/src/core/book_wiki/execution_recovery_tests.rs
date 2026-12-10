use super::*;
use crate::core::book_wiki::topic_page_tests::Fixture;
use async_trait::async_trait;

pub(super) struct PanickingRuntime;

struct PendingRuntime(Arc<tokio::sync::Notify>);

#[async_trait]
impl AgentRuntime for PendingRuntime {
    async fn prompt(&self, _: AgentPromptRequest) -> Result<String, SkerryError> {
        self.0.notify_one();
        std::future::pending().await
    }
}

#[tokio::test]
async fn test_dropped_execution_finishes_run_and_removes_its_cancellation_handle() {
    let fixture = Fixture::new();
    let store = fixture.service.store().clone();
    let started = Arc::new(tokio::sync::Notify::new());
    let service = BookWikiService::new(store.clone(), Arc::new(PendingRuntime(started.clone())));
    let task = store
        .create_task(&fixture.base, "中断执行", "", "research")
        .unwrap();
    let profile = service.active_runtime_profile().unwrap();
    let input = serde_json::json!({"knowledge_task_id":task.id});
    let mut execution = Box::pin(service.run_audited(
        &fixture.base,
        "knowledge_task_research",
        &input,
        &profile,
        "检查提前结束".into(),
        None,
    ));
    tokio::select! {
        _ = &mut execution => panic!("the runtime should still be pending"),
        _ = started.notified() => {}
    }
    let run = store.get_latest_task_run(&task.id).unwrap().unwrap();
    assert_eq!(run.status, "running");
    assert!(service
        .active_run_cancellations
        .lock()
        .unwrap()
        .contains_key(&task.id));
    drop(execution);
    assert_eq!(store.get_agent_run(&run.id).unwrap().status, "failed");
    assert!(!service
        .active_run_cancellations
        .lock()
        .unwrap()
        .contains_key(&task.id));
}

#[tokio::test]
async fn test_dropped_topic_compile_releases_the_page_immediately() {
    use crate::models::wiki_topics::{TopicCompileRequest, TopicSourceSelection};
    let fixture = Fixture::new();
    let store = fixture.service.store().clone();
    let started = Arc::new(tokio::sync::Notify::new());
    let service = BookWikiService::new(store.clone(), Arc::new(PendingRuntime(started.clone())));
    let request = TopicCompileRequest {
        page_id: None,
        title: "中断后可恢复的主题".into(),
        guidance: String::new(),
        sources: store
            .list_current_source_documents(&fixture.base)
            .unwrap()
            .into_iter()
            .map(|doc| TopicSourceSelection {
                document_id: doc.id,
                span_id: None,
                range: None,
            })
            .collect(),
    };
    let mut execution = Box::pin(service.compile_topic(&fixture.base, request.clone()));
    tokio::select! {
        _ = &mut execution => panic!("the runtime should still be pending"),
        _ = started.notified() => {}
    }
    assert!(store.list_topic_pages(&fixture.base).unwrap()[0].compiling);
    drop(execution);
    assert!(!store.list_topic_pages(&fixture.base).unwrap()[0].compiling);
    fixture
        .runtime
        .reply("## 机制\n\nCLOCK 平均延迟为 1.8 ms。[S1]");
    assert!(fixture
        .service
        .compile_topic(&fixture.base, request)
        .await
        .unwrap()
        .draft
        .is_some());
}

#[async_trait]
impl AgentRuntime for PanickingRuntime {
    async fn prompt(&self, _: AgentPromptRequest) -> Result<String, SkerryError> {
        panic!("injected runtime failure");
    }

    async fn prompt_with_events(
        &self,
        request: AgentPromptRequest,
        events: Option<tokio::sync::mpsc::UnboundedSender<AgentRuntimeEvent>>,
        _: tokio::sync::watch::Receiver<bool>,
    ) -> Result<String, SkerryError> {
        events
            .unwrap()
            .send(AgentRuntimeEvent::TextDelta {
                delta: "保存到中断之前的中文正文".into(),
            })
            .unwrap();
        self.prompt(request).await
    }
}

#[tokio::test]
async fn test_audited_runtime_panic_preserves_output_and_marks_the_run_failed() {
    let fixture = Fixture::new();
    let store = fixture.service.store().clone();
    let service = BookWikiService::new(store.clone(), Arc::new(PanickingRuntime));
    let profile = service.active_runtime_profile().unwrap();
    let mut run_id = String::new();
    let result = service
        .run_audited_with_started(
            &fixture.base,
            "wiki_topic_plan",
            &serde_json::json!({}),
            &profile,
            "核对来源".into(),
            AuditedRunObservers {
                stream: None,
                started_run_id: Some(&mut run_id),
                topic_evidence: None,
            },
        )
        .await;
    assert!(result.unwrap_err().to_string().contains("执行意外中止"));
    let run = store.get_agent_run(&run_id).unwrap();
    assert_eq!(run.status, "failed");
    assert_eq!(
        run.output.unwrap()["partial_answer"],
        "保存到中断之前的中文正文"
    );
    assert!(store
        .list_agent_run_events(&run_id)
        .unwrap()
        .iter()
        .any(|event| event.event_type == "run.failed"));
}

#[tokio::test]
async fn test_panicking_research_marks_the_stage_failed_and_accepts_a_manual_retry() {
    let fixture = Fixture::new();
    let store = fixture.service.store().clone();
    let service = BookWikiService::new(store.clone(), Arc::new(PanickingRuntime));
    let task = store
        .create_task(&fixture.base, "故障恢复", "检查执行中断", "research")
        .unwrap();
    service.execute_task(&task.id).await.unwrap_err();
    assert_eq!(store.get_task(&task.id).unwrap().status, "failed");
    let stage = store
        .get_research_stage_content(&task.id, "plan", None)
        .unwrap();
    assert_eq!(stage.stage.status, "failed");
    assert!(stage.stage.error.unwrap().contains("执行意外中止"));
    assert_eq!(service.queue_task(&task.id).unwrap().status, "queued");
}

#[tokio::test]
async fn test_pre_runtime_error_also_finishes_the_started_run() {
    let fixture = Fixture::new();
    let service = fixture.service;
    let profile = service.active_runtime_profile().unwrap();
    let mut run_id = String::new();
    let result = service
        .run_audited_with_started(
            &fixture.base,
            "knowledge_task_research",
            &serde_json::json!({"adaptive_budget":{"invalid":true}}),
            &profile,
            "读取原文".into(),
            AuditedRunObservers {
                stream: None,
                started_run_id: Some(&mut run_id),
                topic_evidence: None,
            },
        )
        .await;
    assert!(result.is_err());
    assert_eq!(
        service.store.get_agent_run(&run_id).unwrap().status,
        "failed"
    );
    assert!(fixture.runtime.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_panicking_topic_compile_releases_its_claim_and_allows_retry() {
    use crate::models::wiki_topics::{TopicCompileRequest, TopicSourceSelection};
    let fixture = Fixture::new();
    let store = fixture.service.store().clone();
    let service = BookWikiService::new(store.clone(), Arc::new(PanickingRuntime));
    let request = TopicCompileRequest {
        page_id: None,
        title: "时钟替换".into(),
        guidance: String::new(),
        sources: store
            .list_current_source_documents(&fixture.base)
            .unwrap()
            .into_iter()
            .map(|doc| TopicSourceSelection {
                document_id: doc.id,
                span_id: None,
                range: None,
            })
            .collect(),
    };
    assert!(service
        .compile_topic(&fixture.base, request.clone())
        .await
        .is_err());
    fixture
        .runtime
        .reply("## 机制\n\nCLOCK 平均延迟为 1.8 ms。[S1]");
    let page = fixture
        .service
        .compile_topic(&fixture.base, request)
        .await
        .unwrap();
    assert!(page.draft.is_some());
}

#[tokio::test]
async fn test_background_worker_keeps_claiming_tasks_after_a_task_panics() {
    let fixture = Fixture::new();
    let store = fixture.service.store().clone();
    let service = Arc::new(BookWikiService::new(
        store.clone(),
        Arc::new(PanickingRuntime),
    ));
    let first = store
        .create_task(&fixture.base, "第一次异常", "", "research")
        .unwrap();
    let next = store
        .create_task(&fixture.base, "下一项任务仍可执行", "", "research")
        .unwrap();
    service.queue_task(&first.id).unwrap();
    service.queue_task(&next.id).unwrap();
    service.start_task_worker().unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while store.get_task(&first.id).unwrap().status != "failed"
            || store.get_task(&next.id).unwrap().status != "failed"
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("one panicking task must not kill the worker");
    let stage = store
        .get_research_stage_content(&next.id, "plan", None)
        .unwrap();
    assert!(stage.stage.run_id.is_some());
    assert!(stage.stage.error.unwrap().contains("执行意外中止"));
}
