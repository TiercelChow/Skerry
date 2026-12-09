use super::*;

fn running_task() -> (BookWikiStore, tempfile::TempDir, String, String) {
    let (store, dir) = tests::test_store();
    store
        .save_reader_books(&[tests::sample_book("recovery", "/tmp/recovery")])
        .unwrap();
    let base = store.initialize_base("recovery").unwrap();
    let task = store
        .create_task(&base.id, "恢复中的研究", "", "research")
        .unwrap();
    store.start_task_execution(&task.id).unwrap();
    store.ensure_research_workspace(&task.id).unwrap();
    let claim = store.claim_research_stage(&task.id, "plan").unwrap();
    let run = store.start_agent_run(&base.id, "mock", "knowledge_task_research", &serde_json::json!({
        "knowledge_task_id":task.id,"research_stage_key":"plan","research_claim_id":claim.claim_id,"research_claim_attempt":claim.attempt,
    })).unwrap();
    store.attach_research_stage_run(&claim, &run.id).unwrap();
    store
        .append_agent_run_event(
            &run.id,
            "run.text_delta",
            None,
            "",
            &serde_json::json!({"delta":"崩溃前保存的正文"}),
        )
        .unwrap();
    (store, dir, task.id, run.id)
}

#[test]
fn test_restart_keeps_partial_output_and_closes_the_interrupted_stage() {
    let (store, _dir, task, run) = running_task();
    let base = store.get_task(&task).unwrap().knowledge_base_id;
    let grant = store
        .issue_agent_run_capability(&run, &[base], &["book_get_context".into()], 60)
        .unwrap();
    store.recover_interrupted_tasks().unwrap();
    assert_eq!(store.get_task(&task).unwrap().status, "queued");
    let stage = store
        .get_research_stage_content(&task, "plan", None)
        .unwrap();
    assert_eq!(stage.stage.status, "failed");
    assert_eq!(stage.stage.run_id.as_deref(), Some(run.as_str()));
    assert_eq!(
        store.get_agent_run(&run).unwrap().output.unwrap()["partial_answer"],
        "崩溃前保存的正文"
    );
    assert!(store
        .get_research_unpublished_output(&task, "plan", None, &run)
        .unwrap()
        .is_some());
    assert!(store
        .validate_agent_run_capability(&grant.token, "book_get_context")
        .is_err());
    store.recover_interrupted_tasks().unwrap();
    assert_eq!(
        store
            .list_agent_run_events(&run)
            .unwrap()
            .iter()
            .filter(|event| event.event_type == "run.failed")
            .count(),
        1
    );
}

#[test]
fn test_restart_honors_cancellation_instead_of_resurrecting_the_task() {
    let (store, _dir, task, run) = running_task();
    store.request_task_cancel(&task).unwrap();
    store.recover_interrupted_tasks().unwrap();
    assert_eq!(store.get_task(&task).unwrap().status, "cancelled");
    assert_eq!(
        store
            .get_research_stage_content(&task, "plan", None)
            .unwrap()
            .stage
            .status,
        "cancelled"
    );
    assert!(store
        .get_research_unpublished_output(&task, "plan", None, &run)
        .unwrap()
        .is_some());
}

#[test]
fn test_expired_execution_closes_old_runs_before_another_attempt() {
    let (store, _dir, task, run) = running_task();
    let old = store
        .start_agent_run(
            &store.get_task(&task).unwrap().knowledge_base_id,
            "mock",
            "knowledge_task_research",
            &serde_json::json!({"knowledge_task_id":task,"research_claim_attempt":0}),
        )
        .unwrap();
    store
        .db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE knowledge_tasks SET lease_expires_at='2000-01-01' WHERE id=?1",
                [&task],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(store.recover_expired_task_leases().unwrap(), 1);
    assert_eq!(store.get_agent_run(&run).unwrap().status, "failed");
    assert_eq!(store.get_agent_run(&old.id).unwrap().status, "failed");
    assert_eq!(
        store
            .get_research_stage_content(&task, "plan", None)
            .unwrap()
            .stage
            .status,
        "failed"
    );
    assert!(store
        .complete_agent_run(&run, &serde_json::json!({"answer":"迟到的结果"}))
        .is_err());
}

#[test]
fn test_repeated_crashes_stop_requeuing_at_the_attempt_limit() {
    let (store, _dir, task, _) = running_task();
    store
        .db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE knowledge_tasks SET attempt_count=max_attempts WHERE id=?1",
                [&task],
            )?;
            Ok(())
        })
        .unwrap();
    store.recover_interrupted_tasks().unwrap();
    assert_eq!(store.get_task(&task).unwrap().status, "failed");
    assert_eq!(store.queue_task_execution(&task).unwrap().status, "queued");
}

#[test]
#[ignore = "local diagnostic: requires an isolated incident database and saved manuscript run"]
fn test_revalidate_saved_manuscript_in_isolated_database() {
    let database = std::path::PathBuf::from(std::env::var("WIKI_RECOVERY_DATABASE").unwrap())
        .canonicalize()
        .unwrap();
    let temporary_root = std::env::temp_dir().canonicalize().unwrap();
    assert!(
        database.starts_with(temporary_root) || database.starts_with("/private/tmp"),
        "the diagnostic must never mutate a production database"
    );
    let task = std::env::var("WIKI_RECOVERY_TASK_ID").unwrap();
    let original_run = std::env::var("WIKI_RECOVERY_RUN_ID").unwrap();
    let store = BookWikiStore::new(Arc::new(SqliteStore::new(&database).unwrap()));
    let original = store.get_agent_run(&original_run).unwrap();
    assert_eq!(original.input["knowledge_task_id"], task);
    assert_eq!(original.status, "completed");
    let output = original.output.unwrap();
    let answer = output["answer"].as_str().unwrap();
    let manuscript: ResearchManuscript = serde_json::from_str(answer).unwrap();
    let before = store.get_research_workspace(&task).unwrap().unwrap();
    if store.get_task(&task).unwrap().status != "queued" {
        store.queue_task_execution(&task).unwrap();
    }
    assert_eq!(store.claim_next_queued_task().unwrap().unwrap().id, task);
    let claim = store.claim_research_stage(&task, "synthesis").unwrap();
    let mut input = original.input;
    input["research_claim_id"] = serde_json::json!(claim.claim_id);
    input["research_claim_attempt"] = serde_json::json!(claim.attempt);
    let run = store
        .start_agent_run(
            original.knowledge_base_id.as_deref().unwrap(),
            "offline_revalidation",
            "knowledge_task_research",
            &input,
        )
        .unwrap();
    store.attach_research_stage_run(&claim, &run.id).unwrap();
    store
        .import_research_author_sources(&run.id, &task, &input["research_frozen_sources"])
        .unwrap();
    store
        .complete_agent_run(
            &run.id,
            &serde_json::json!({"answer":answer,"offline_revalidation_of":original_run}),
        )
        .unwrap();
    store
        .save_research_manuscript(&claim, &run.id, &manuscript)
        .unwrap();
    let report_claim = store.claim_research_stage(&task, "report").unwrap();
    let report_input = serde_json::json!({"knowledge_task_id":task,"research_stage_key":"report","research_claim_id":report_claim.claim_id,"research_claim_attempt":report_claim.attempt});
    let report_run = store
        .start_agent_run(
            original.knowledge_base_id.as_deref().unwrap(),
            "offline_revalidation",
            "knowledge_task_research",
            &report_input,
        )
        .unwrap();
    store
        .attach_research_stage_run(&report_claim, &report_run.id)
        .unwrap();
    let report = store
        .assemble_research_report(&report_claim, &report_run.id)
        .unwrap();
    let after = store.get_research_workspace(&task).unwrap().unwrap();
    for note in before.stages.iter().filter(|stage| stage.kind == "section") {
        let current = after
            .stages
            .iter()
            .find(|stage| stage.stage_key == note.stage_key)
            .unwrap();
        assert_eq!(current.revision, note.revision);
        assert_eq!(current.run_id, note.run_id);
        assert_eq!(current.status, "completed");
    }
    println!("offline revalidation: {} chapters, {} findings, {} report characters, {} citations; saved notes unchanged", manuscript.chapters.len(), report.findings.len(), report.content_md.chars().count(), report.evidence.len());
}
