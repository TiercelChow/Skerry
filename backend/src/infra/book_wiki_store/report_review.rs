use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReportReviewEdit {
    pub start: usize,
    pub end: usize,
    pub expected: String,
    pub replacement: String,
    pub source_indices: std::collections::BTreeSet<usize>,
}

pub(crate) struct ReportReviewApproval {
    pub report_run_id: String,
    pub runs: Vec<String>,
    pub reviewed_blocks: usize,
    pub excerpts_limited: bool,
    pub edits: Vec<ReportReviewEdit>,
}

pub(crate) fn apply_report_review_edits(
    markdown: &str,
    edits: &[ReportReviewEdit],
) -> Result<String, SkerryError> {
    let mut result = String::with_capacity(markdown.len());
    let mut offset = 0;
    for edit in edits {
        if offset > edit.start
            || edit.start >= edit.end
            || markdown.get(edit.start..edit.end) != Some(edit.expected.as_str())
        {
            return Err(invalid("报告审稿的修改位置重叠或原文段落已改变"));
        }
        result.push_str(&markdown[offset..edit.start]);
        result.push_str(&edit.replacement);
        offset = edit.end;
    }
    result.push_str(&markdown[offset..]);
    let mut available = body_indices(markdown)?;
    available.extend(
        edits
            .iter()
            .flat_map(|edit| edit.source_indices.iter().copied()),
    );
    if !report_markup(markdown).eq(report_markup(&result))
        || !body_indices(&result)?.is_subset(&available)
    {
        return Err(invalid("报告审稿的局部修改改变了章节结构或正式引用"));
    }
    Ok(result)
}

fn report_markup(markdown: &str) -> impl Iterator<Item = Event<'_>> {
    Parser::new_ext(markdown, Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES).filter(|event| {
        !matches!(
            event,
            Event::Text(_)
                | Event::Start(Tag::Emphasis | Tag::Strong)
                | Event::End(pulldown_cmark::TagEnd::Emphasis | pulldown_cmark::TagEnd::Strong)
                | Event::Code(_)
        )
    })
}

pub(crate) struct ReportReviewReplay<'a> {
    pub source_run: &'a str,
    pub prompt: &'a str,
    pub input: &'a Value,
}

impl BookWikiStore {
    /// Fork the report's numbered evidence into this validation attempt. Full
    /// bodies are candidates only: the caller records only ranges actually
    /// included in a review request, leaving the saved manuscript immutable.
    pub(crate) fn prepare_report_review_sources(
        &self,
        claim: &ResearchStageClaim,
        validation: &str,
        report: &str,
    ) -> Result<Vec<crate::infra::book_wiki_store::AgentRunCitation>, SkerryError> {
        self.db.transaction(|conn| {
            current_review_report(conn, claim, validation, Some(report))?;
            conn.execute("INSERT OR IGNORE INTO agent_run_citations(run_id,citation_index,kind,object_id,version_id,snapshot_json,created_at)
                SELECT ?1,citation_index,kind,object_id,version_id,snapshot_json,created_at FROM agent_run_citations WHERE run_id=?2",
                params![validation,report])?;
            Ok(())
        })?;
        let mut sources = self.list_agent_run_citations(report)?;
        let base = self
            .get_agent_run(report)?
            .knowledge_base_id
            .ok_or_else(|| invalid("报告来源缺少知识库"))?;
        for source in &mut sources {
            match source.kind.as_str() {
                "entry" => {
                    let detail = self.get_entry(&source.object_id)?;
                    if detail.entry.knowledge_base_id != base
                        || detail.revision.to_string() != source.version_id
                        || matches!(detail.entry.status.as_str(), "stale" | "archived")
                        || detail.source_impact_count > 0
                    {
                        return Err(conflict("补读的报告来源版本已变化"));
                    }
                    source.content_md = detail.content_md;
                }
                "source_span" => {
                    let span = self.get_current_source_span(&base, &source.object_id)?;
                    if span.source_version_id != source.version_id {
                        return Err(conflict("补读的报告原文版本已变化"));
                    }
                    source.content_md = span.content;
                }
                _ => {}
            }
        }
        Ok(sources)
    }

    pub(crate) fn find_saved_report_review_packets(
        &self,
        task: &str,
        report: &str,
        round: i64,
        prompt: &str,
    ) -> Result<Vec<crate::models::book_wiki::AgentRun>, SkerryError> {
        let runs = self.db.with_connection(|conn| {
            conn.prepare("SELECT r.id FROM agent_runs r JOIN agent_run_inspections i ON i.run_id=r.id
                JOIN knowledge_tasks t ON t.id=?1 AND t.knowledge_base_id=r.knowledge_base_id
                WHERE r.status='completed' AND r.runtime<>'application' AND r.task_type='knowledge_task_report_review'
                  AND json_extract(r.input_json,'$.knowledge_task_id')=t.id
                  AND json_extract(r.input_json,'$.reviewed_report_run_id')=?2
                  AND json_extract(r.input_json,'$.report_review_round')=?3 AND i.prompt_hash=?4
                ORDER BY r.created_at DESC LIMIT 8")?
                .query_map(params![task,report,round,super::super::stable_id("prompt",prompt)],|row|row.get::<_,String>(0))?
                .collect::<Result<Vec<_>,_>>().map_err(Into::into)
        })?;
        runs.iter().map(|run| self.get_agent_run(run)).collect()
    }

    pub(crate) fn replay_report_review_packet(
        &self,
        claim: &ResearchStageClaim,
        validation: &str,
        report: &str,
        replay: ReportReviewReplay<'_>,
    ) -> Result<String, SkerryError> {
        let now = Utc::now().to_rfc3339();
        self.db.transaction(|conn| {
            let (base,_) = current_review_report(conn,claim,validation,Some(report))?;
            let valid:bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM agent_runs r JOIN agent_run_inspections i ON i.run_id=r.id
                WHERE r.id=?1 AND r.knowledge_base_id=?2 AND r.status='completed' AND r.runtime<>'application'
                  AND r.task_type='knowledge_task_report_review' AND json_extract(r.input_json,'$.knowledge_task_id')=?3
                  AND json_extract(r.input_json,'$.reviewed_report_run_id')=?4
                  AND json_extract(r.input_json,'$.report_review_round')=?5 AND i.prompt_hash=?6)",
                params![replay.source_run,base,claim.task_id,report,replay.input["report_review_round"].as_i64(),super::super::stable_id("prompt",replay.prompt)],|row|row.get(0))?;
            if !valid {return Err(conflict("已保存审稿与当前报告、轮次或输入不一致，不能复用"))}
            let run = uuid::Uuid::new_v4().to_string();
            let mut input = replay.input.clone();
            input["knowledge_task_id"] = json!(claim.task_id);
            input["research_claim_attempt"] = json!(claim.attempt);
            input["validation_run_id"] = json!(validation);
            input["reviewed_report_run_id"] = json!(report);
            input["revalidated_review_run_id"] = json!(replay.source_run);
            conn.execute("INSERT INTO agent_runs(id,knowledge_base_id,runtime,task_type,status,input_json,output_json,started_at,finished_at,created_at,usage_source)
                SELECT ?1,knowledge_base_id,'application',task_type,'completed',?2,
                  json_set(output_json,'$.revalidated_review_run_id',?3,'$.billing_usage','not_applicable'),?4,?4,?4,'unavailable'
                FROM agent_runs WHERE id=?3",params![run,encode(&input)?,replay.source_run,now])?;
            conn.execute("INSERT INTO agent_run_inspections(run_id,prompt_text,prompt_hash,prompt_characters,skill_snapshots_json,config_snapshots_json,tool_names_json,evidence_refs_json,created_at)
                SELECT ?1,prompt_text,prompt_hash,prompt_characters,skill_snapshots_json,config_snapshots_json,'[]',
                  json_set(evidence_refs_json,'$.revalidated_review_run_id',?2),?3 FROM agent_run_inspections WHERE run_id=?2",
                params![run,replay.source_run,now])?;
            insert_agent_run_event(conn,&run,"run.completed",Some("validating"),"本地复验并复用已保存的审稿分组，未调用模型",&encode(&json!({"revalidated_review_run_id":replay.source_run,"billing_usage":"not_applicable"}))?,&now)?;
            Ok(run)
        })
    }
}

fn current_review_report(
    conn: &Connection,
    claim: &ResearchStageClaim,
    validation_run: &str,
    expected_report: Option<&str>,
) -> Result<(String, ResearchStageContent), SkerryError> {
    let (base, kind) = owned_stage(conn, claim, false)?;
    if kind != "validation" {
        return Err(invalid("报告审稿必须在交付校验阶段执行"));
    }
    check_run(conn, claim, validation_run, false)?;
    let report = read_content(conn, &claim.task_id, "report")?;
    if report.stage.status != "completed"
        || expected_report
            .is_some_and(|expected| report.content_run_id.as_deref() != Some(expected))
    {
        return Err(conflict("报告已更新，拒绝在旧稿上继续审稿"));
    }
    for reference in &report.evidence {
        if !current_reference(conn, &base, reference)? {
            return Err(conflict("报告的原文依据已变化，请复核对应章节"));
        }
    }
    let visible = report
        .evidence
        .iter()
        .map(|reference| reference.citation_index)
        .collect::<HashSet<_>>();
    if !body_indices(&report.content_md)?.is_subset(&visible) {
        return Err(invalid("报告存在未实际读取的引用"));
    }
    Ok((base, report))
}

impl BookWikiStore {
    pub(crate) fn ensure_report_review_is_current(
        &self,
        claim: &ResearchStageClaim,
        validation_run: &str,
        expected_report: &str,
    ) -> Result<(), SkerryError> {
        self.db
            .with_connection(|conn| {
                current_review_report(conn, claim, validation_run, Some(expected_report))
            })
            .map(|_| ())
    }
}

pub(super) fn report_for_validation(
    conn: &Connection,
    claim: &ResearchStageClaim,
    validation_run: &str,
    review: Option<&ReportReviewApproval>,
    now: &str,
) -> Result<ResearchStageContent, SkerryError> {
    let (base, mut report) = current_review_report(
        conn,
        claim,
        validation_run,
        review.map(|review| review.report_run_id.as_str()),
    )?;
    let Some(review) = review else {
        return Ok(report);
    };
    if review.reviewed_blocks == 0 || review.runs.is_empty() {
        return Err(invalid("缺少可回看的报告审稿记录"));
    }
    let mut confirmed_patch = false;
    let mut seen = HashSet::new();
    for run in &review.runs {
        let round: Option<i64> = conn
            .query_row(
                "SELECT json_extract(input_json,'$.report_review_round') FROM agent_runs
                 WHERE id=?1 AND status='completed' AND task_type='knowledge_task_report_review'
                   AND knowledge_base_id=?2 AND json_extract(input_json,'$.knowledge_task_id')=?3
                   AND json_extract(input_json,'$.validation_run_id')=?4
                   AND json_extract(input_json,'$.reviewed_report_run_id')=?5",
                params![
                    run,
                    base,
                    claim.task_id,
                    validation_run,
                    review.report_run_id
                ],
                |row| row.get(0),
            )
            .optional()?;
        if !matches!(round, Some(1..=3)) || !seen.insert(run) {
            return Err(conflict("独立审稿记录和当前报告或研究阶段不匹配"));
        }
        confirmed_patch |= round == Some(2);
    }
    if !review.edits.is_empty() && !confirmed_patch {
        return Err(invalid("局部修订需要通过第二轮独立核对才能发布"));
    }

    let old_run = &review.report_run_id;
    let mut output: Value = decode(&conn.query_row(
        "SELECT output_json FROM agent_runs WHERE id=?1 AND task_type='knowledge_task_report'",
        [old_run],
        |row| row.get::<_, String>(0),
    )?)?;
    if output["authored_report"] != true {
        return Err(invalid("早期报告缺少独立的成稿章节和版本，不能自动修订"));
    }
    let body = apply_report_review_edits(&report.content_md, &review.edits)?;
    let frozen = report
        .evidence
        .iter()
        .map(|reference| reference.citation_index)
        .collect();
    if !body_indices(&body)?.is_subset(&frozen) {
        return Err(invalid("报告审稿修订须使用当前报告已读取的原文"));
    }
    if !review.edits.is_empty() {
        update_editorial_ranges(&mut output, &mut report.findings, &review.edits)?;
    }
    output["answer"] = json!(body);
    output["amended_report_run_id"] = json!(old_run);
    output["report_review_runs"] = json!(review.runs);
    output["review_source_run_id"] = json!(validation_run);
    output["billing_usage"] = json!("not_applicable");

    let revised_run = uuid::Uuid::new_v4().to_string();
    let input = json!({"knowledge_task_id":claim.task_id,"research_stage_key":"report",
        "reviewed_report_run_id":old_run,"validation_run_id":validation_run,"application_phase":true});
    conn.execute(
        "INSERT INTO agent_runs(id,knowledge_base_id,runtime,task_type,status,input_json,output_json,started_at,finished_at,created_at)
         VALUES(?1,?2,'application','knowledge_task_report','completed',?3,?4,?5,?5,?5)",
        params![revised_run, base, encode(&input)?, encode(&output)?, now],
    )?;
    conn.execute(
        "INSERT INTO agent_run_citations(run_id,citation_index,kind,object_id,version_id,snapshot_json,created_at)
         SELECT ?1,citation_index,kind,object_id,version_id,snapshot_json,?3 FROM agent_run_citations WHERE run_id=?2",
        params![revised_run, validation_run, now],
    )?;
    conn.execute(
        "INSERT INTO agent_run_evidence(run_id,kind,object_id,version_id,snapshot_json,created_at)
         SELECT ?1,kind,object_id,version_id,snapshot_json,?3 FROM agent_run_evidence WHERE run_id=?2",
        params![revised_run, old_run, now],
    )?;
    conn.execute(
        "INSERT INTO agent_run_evidence(run_id,kind,object_id,version_id,snapshot_json,created_at)
         SELECT ?1,kind,object_id,version_id,snapshot_json,?3 FROM agent_run_evidence WHERE run_id=?2",
        params![revised_run, validation_run, now],
    )?;
    for reference in &mut report.evidence {
        reference.run_id = revised_run.clone();
        let raw: String = conn.query_row(
            "SELECT snapshot_json FROM agent_run_citations
            WHERE run_id=?1 AND citation_index=?2 AND kind=?3 AND object_id=?4 AND version_id=?5",
            params![
                revised_run,
                reference.citation_index,
                reference.kind,
                reference.object_id,
                reference.version_id
            ],
            |row| row.get(0),
        )?;
        reference.snapshot_hash = stable_id("research-evidence", &raw);
        if !current_reference(conn, &base, reference)? {
            return Err(conflict("审稿补读的来源和报告版本不一致"));
        }
    }
    preserve(conn, &claim.task_id, "report", now)?;
    conn.execute(
        "UPDATE knowledge_research_stages SET content_md=?2,findings_json=?3,evidence_json=?4,run_id=?5,content_run_id=?5,revision=revision+1,updated_at=?6 WHERE task_id=?1 AND stage_key='report'",
        params![claim.task_id, body, encode(&report.findings)?, encode(&report.evidence)?, revised_run, now],
    )?;
    preserve(conn, &claim.task_id, "report", now)?;
    let presentation_ready: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM knowledge_research_stages WHERE task_id=?1 AND stage_key='presentation' AND status='completed')",
        [&claim.task_id],
        |row| row.get(0),
    )?;
    if presentation_ready {
        preserve(conn, &claim.task_id, "presentation", now)?;
        conn.execute(
            "UPDATE knowledge_research_stages SET status='stale',error=NULL,revision=revision+1,updated_at=?2 WHERE task_id=?1 AND stage_key='presentation'",
            params![claim.task_id, now],
        )?;
    }
    insert_agent_run_event(
        conn,
        &revised_run,
        "run.completed",
        Some("completed"),
        "报告已核对并保存局部修订",
        &encode(&json!({"source_report_run":old_run,"edits":review.edits.len()}))?,
        now,
    )?;
    read_content(conn, &claim.task_id, "report")
}

fn update_editorial_ranges(
    output: &mut Value,
    findings: &mut [ResearchFinding],
    edits: &[ReportReviewEdit],
) -> Result<(), SkerryError> {
    let invalid_range = || invalid("报告章节边界无法应用独立审稿修订");
    let ranges = output["section_ranges"]
        .as_array_mut()
        .ok_or_else(invalid_range)?;
    for range in ranges {
        let offset = |key| {
            range[key]
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .ok_or_else(invalid_range)
        };
        let (start, end) = (offset("byte_start")?, offset("byte_end")?);
        let finding_range = offset("finding_start")?..offset("finding_end")?;
        let section_findings = findings.get_mut(finding_range).ok_or_else(invalid_range)?;
        let shifted = |boundary: usize| {
            edits
                .iter()
                .filter(|edit| edit.end <= boundary)
                .try_fold(boundary, |sum, edit| {
                    sum.checked_add(edit.replacement.len())?
                        .checked_sub(edit.expected.len())
                })
                .ok_or_else(invalid_range)
        };
        range["byte_start"] = json!(shifted(start)?);
        range["byte_end"] = json!(shifted(end)?);
        for edit in edits
            .iter()
            .filter(|edit| start < edit.end && edit.start < end)
        {
            if edit.start < start || edit.end > end {
                return Err(invalid_range());
            }
            for key in ["title", "summary"] {
                if let Some(text) = range[key].as_str() {
                    range[key] = json!(text.replace(&edit.expected, &edit.replacement));
                }
            }
            for finding in section_findings.iter_mut() {
                finding.finding = finding.finding.replace(&edit.expected, &edit.replacement);
                for limitation in &mut finding.limitations {
                    *limitation = limitation.replace(&edit.expected, &edit.replacement);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod checkpoint_tests {
    use super::*;

    #[test]
    fn test_report_review_can_read_the_same_source_version_without_mutating_the_report() {
        let (store, _dir, base, task, report, claim, validation) =
            super::super::tests::report_review_fixture();
        let before = store.list_agent_run_citations(&report).unwrap();
        let citation = before
            .iter()
            .find(|item| item.kind == "source_span")
            .unwrap();
        let suffix = "补充区间中的写回条件。";
        store
            .db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE source_spans SET content=content||?2 WHERE id=?1",
                    params![citation.object_id, suffix],
                )?;
                Ok(())
            })
            .unwrap();
        let sources = store
            .prepare_report_review_sources(&claim, &validation, &report)
            .unwrap();
        let expanded = sources
            .iter()
            .find(|item| item.citation_index == citation.citation_index)
            .unwrap();
        assert!(expanded.content_md.ends_with(suffix));
        let inherited = store
            .get_agent_run_citation(&validation, citation.citation_index - 1)
            .unwrap();
        assert_eq!(
            inherited.content_md, citation.content_md,
            "补读前不能声明完整来源已读"
        );
        let offset = expanded.content_md.chars().count() - suffix.chars().count();
        let index = store
            .record_visible_agent_evidence(
                &validation,
                &citation.kind,
                &citation.object_id,
                &citation.version_id,
                &json!({"content_md":suffix,"offset_chars":offset,"origin":"report_review"}),
            )
            .unwrap();
        assert_eq!(index, citation.citation_index);
        assert!(store
            .get_agent_run_citation(&validation, index - 1)
            .unwrap()
            .content_md
            .ends_with(suffix));
        assert_eq!(
            store
                .get_agent_run_citation(&report, index - 1)
                .unwrap()
                .content_md,
            citation.content_md
        );
        assert!(store
            .prepare_report_review_sources(&claim, &report, &report)
            .is_err());
        store.db.with_connection(|conn| {
            conn.execute("UPDATE source_documents SET sync_status='missing' WHERE knowledge_base_id=(SELECT knowledge_base_id FROM agent_runs WHERE id=?1)",[&report])?;
            Ok(())
        }).unwrap();
        assert!(store
            .prepare_report_review_sources(&claim, &validation, &report)
            .is_err());
        store.db.with_connection(|conn| {
            conn.execute("UPDATE source_documents SET sync_status='current' WHERE knowledge_base_id=?1",[&base])?;
            conn.execute("UPDATE agent_runs SET task_type='knowledge_task_report',output_json=json_set(output_json,'$.authored_report',json('true')) WHERE id=?1",[&report])?;
            Ok(())
        }).unwrap();
        let audit = store.start_agent_run(&base,"deepseek_harness","knowledge_task_report_review",
            &json!({"knowledge_task_id":task,"validation_run_id":validation,"reviewed_report_run_id":report,"report_review_round":3})).unwrap();
        store
            .complete_agent_run(&audit.id, &json!({"answer":"{\"issues\":[]}"}))
            .unwrap();
        store
            .check_research_report(
                &claim,
                &validation,
                Some(&ReportReviewApproval {
                    report_run_id: report.clone(),
                    runs: vec![audit.id],
                    reviewed_blocks: 1,
                    excerpts_limited: false,
                    edits: vec![],
                }),
            )
            .unwrap();
        let saved = store
            .get_research_stage_content(&task, "report", None)
            .unwrap();
        let revised = saved.content_run_id.unwrap();
        assert_ne!(revised, report);
        assert!(store
            .get_agent_run_citation(&revised, index - 1)
            .unwrap()
            .content_md
            .ends_with(suffix));
        assert_eq!(
            store
                .get_agent_run_citation(&report, index - 1)
                .unwrap()
                .content_md,
            citation.content_md
        );
        let reference = saved
            .evidence
            .iter()
            .find(|reference| reference.citation_index == index)
            .unwrap();
        store
            .db
            .with_connection(|conn| {
                assert!(current_reference(conn, &base, reference)?);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn test_report_review_replay_is_input_bound_and_rebinds_the_current_attempt_without_model_usage(
    ) {
        let (store, _dir, base, task, report, old_claim, old_validation) =
            super::super::tests::report_review_fixture();
        let input = json!({"knowledge_task_id":task,"validation_run_id":old_validation,"reviewed_report_run_id":report,"report_review_round":1,"research_claim_attempt":old_claim.attempt});
        let source = store
            .start_agent_run(
                &base,
                "deepseek_harness",
                "knowledge_task_report_review",
                &input,
            )
            .unwrap();
        let prompt = "同一份报告和实际原文，逐段核对。";
        store
            .save_agent_run_inspection(&source.id, prompt, &json!([]), &json!([]), &[], &json!({}))
            .unwrap();
        store
            .complete_agent_run_with_usage(
                &source.id,
                &json!({"answer":"{\"issues\":[]}"}),
                &crate::models::book_wiki::AgentTokenUsage::estimated(42, 9),
            )
            .unwrap();
        assert_eq!(
            store
                .find_saved_report_review_packets(&task, &report, 1, prompt)
                .unwrap()
                .len(),
            1
        );
        for (candidate, round, text) in [
            (&*report, 2, prompt),
            ("another-report", 1, prompt),
            (&*report, 1, "changed source or instructions"),
        ] {
            assert!(store
                .find_saved_report_review_packets(&task, candidate, round, text)
                .unwrap()
                .is_empty());
        }
        store
            .fail_research_task(&task, old_claim.attempt, "后续分组连接中断", false)
            .unwrap();
        store.queue_task_execution(&task).unwrap();
        store
            .db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE knowledge_tasks SET next_attempt_at=NULL WHERE id=?1",
                    [&task],
                )?;
                Ok(())
            })
            .unwrap();
        store.claim_next_queued_task().unwrap().unwrap();
        let claim = store.claim_research_stage(&task, "validation").unwrap();
        let validation_input = json!({"knowledge_task_id":task,"research_stage_key":"validation","research_claim_id":claim.claim_id,"research_claim_attempt":claim.attempt});
        let validation = store
            .start_agent_run(
                &base,
                "application",
                "knowledge_task_validation",
                &validation_input,
            )
            .unwrap();
        store
            .attach_research_stage_run(&claim, &validation.id)
            .unwrap();
        let request = || ReportReviewReplay {
            source_run: &source.id,
            prompt,
            input: &input,
        };
        assert!(store
            .replay_report_review_packet(&old_claim, &old_validation, &report, request())
            .is_err());
        let replay = store
            .replay_report_review_packet(&claim, &validation.id, &report, request())
            .unwrap();
        let run = store.get_agent_run(&replay).unwrap();
        assert_eq!(run.runtime, "application");
        assert_eq!(run.status, "completed");
        assert_eq!(run.input["research_claim_attempt"], claim.attempt);
        assert_eq!(run.input["validation_run_id"], validation.id);
        assert_eq!(run.output.unwrap()["revalidated_review_run_id"], source.id);
        assert_eq!(
            store.get_agent_run(&source.id).unwrap().input["validation_run_id"],
            old_validation
        );
        assert_eq!(
            store
                .get_agent_run_inspection(&replay)
                .unwrap()
                .snapshot
                .unwrap()
                .prompt_text,
            prompt
        );
        let usage: (Option<i64>, Option<i64>, String) = store
            .db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT input_tokens,output_tokens,usage_source FROM agent_runs WHERE id=?1",
                    [&replay],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(usage, (Some(0), Some(0), "unavailable".into()));
    }
}
