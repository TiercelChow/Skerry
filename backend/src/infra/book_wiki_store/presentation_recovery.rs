use super::*;
use crate::models::book_wiki::AgentRun;

impl BookWikiStore {
    /// Release a completed planning subphase without completing the delivery.
    /// Its immutable model response remains inspectable and can be replayed.
    pub(crate) fn checkpoint_presentation_phase(
        &self,
        claim: &ResearchStageClaim,
        run: &str,
        report_run: &str,
        progress: &str,
    ) -> Result<(), SkerryError> {
        let now = Utc::now().to_rfc3339();
        self.db.transaction(|conn| {
            let (base, kind) = owned_stage(conn, claim, false)?;
            if kind != "presentation" { return Err(invalid("编排断点必须属于演示阶段")); }
            check_run(conn, claim, run, true)?;
            let report = read_content(conn, &claim.task_id, "report")?;
            if report.content_run_id.as_deref() != Some(report_run) {
                return Err(conflict("演示编排所依据的报告已经变化"));
            }
            for reference in &report.evidence {
                if !current_reference(conn, &base, reference)? {
                    return Err(conflict("演示编排期间原文版本已变化"));
                }
            }
            let written=conn.execute("UPDATE agent_runs SET output_json=json_set(output_json,'$.presentation_checkpoint_report',?2)
                WHERE id=?1 AND task_type='knowledge_task_presentation_plan' AND json_extract(input_json,'$.research_run_id')=?2",
                params![run,report_run])?;
            if written!=1 {return Err(conflict("编排运行不属于当前报告，不能保存断点"));}
            preserve(conn, &claim.task_id, &claim.stage_key, &now)?;
            conn.execute("UPDATE knowledge_research_stages SET status='pending',summary=?3,
                claim_id=NULL,claimed_attempt=NULL,revision=revision+1,updated_at=?4
                WHERE task_id=?1 AND stage_key=?2",
                params![claim.task_id,claim.stage_key,progress,now])?;
            Ok(())
        })
    }

    pub(crate) fn cached_presentation_phase(
        &self,
        claim: &ResearchStageClaim,
        report_run: &str,
        phase: &str,
        prompt_hash: &str,
    ) -> Result<Option<AgentRun>, SkerryError> {
        self.find_presentation_phase(claim, report_run, phase, prompt_hash, true)
    }

    pub(crate) fn truncated_presentation_phase(
        &self,
        claim: &ResearchStageClaim,
        report_run: &str,
        phase: &str,
        prompt_hash: &str,
    ) -> Result<Option<AgentRun>, SkerryError> {
        self.find_presentation_phase(claim, report_run, phase, prompt_hash, false)
    }

    fn find_presentation_phase(
        &self,
        claim: &ResearchStageClaim,
        report_run: &str,
        phase: &str,
        prompt_hash: &str,
        completed: bool,
    ) -> Result<Option<AgentRun>, SkerryError> {
        let id = self.db.with_connection(|conn| {
            let (base, kind) = owned_stage(conn, claim, false)?;
            let report = read_content(conn, &claim.task_id, "report")?;
            if kind != "presentation" || report.content_run_id.as_deref() != Some(report_run) {
                return Err(conflict("编排断点与当前演示报告不一致"));
            }
            for reference in &report.evidence {
                if !current_reference(conn, &base, reference)? {
                    return Err(conflict("原文已变化，不能复用演示编排"));
                }
            }
            conn.query_row("SELECT r.id FROM agent_runs r JOIN agent_run_inspections i ON i.run_id=r.id
                WHERE r.knowledge_base_id=?1 AND r.task_type='knowledge_task_presentation_plan'
                AND json_extract(r.input_json,'$.knowledge_task_id')=?2
                AND json_extract(r.input_json,'$.research_run_id')=?3
                AND ((?6 AND r.status='completed' AND json_extract(r.output_json,'$.presentation_checkpoint_report')=?3)
                    OR (NOT ?6 AND r.status='failed' AND instr(r.error,'stop_reason=max_tokens')>0))
                AND json_extract(r.input_json,'$.presentation_phase')=?4
                AND ((?4='render_spec' AND json_extract(r.input_json,'$.presentation_render_contract_hash')=?5)
                    OR (?4<>'render_spec' AND i.prompt_hash=?5))
                ORDER BY r.created_at DESC,r.rowid DESC LIMIT 1",
                params![base,claim.task_id,report_run,phase,prompt_hash,completed],|row|row.get::<_,String>(0))
                .optional().map_err(SkerryError::from)
        })?;
        id.map(|id| self.get_agent_run(&id)).transpose()
    }

    /// Materialization is an application run, never a rewrite of the model's
    /// patch or the previous plan. It remains a candidate until all checks pass.
    pub(crate) fn compose_research_presentation_plan(
        &self,
        claim: &ResearchStageClaim,
        seed: &str,
        repair: &str,
        answer: &str,
    ) -> Result<String, SkerryError> {
        self.materialize_research_presentation_plan(claim, seed, Some(repair), answer)
    }

    pub(crate) fn replay_research_presentation_plan(
        &self,
        claim: &ResearchStageClaim,
        seed: &str,
        answer: &str,
    ) -> Result<String, SkerryError> {
        self.materialize_research_presentation_plan(claim, seed, None, answer)
    }

    fn materialize_research_presentation_plan(
        &self,
        claim: &ResearchStageClaim,
        seed: &str,
        repair: Option<&str>,
        answer: &str,
    ) -> Result<String, SkerryError> {
        let now = Utc::now().to_rfc3339();
        self.db.transaction(|conn| {
            let (base,kind)=owned_stage(conn,claim,false)?;
            if kind!="presentation" {return Err(invalid("策划局部合并必须属于演示阶段"))}
            if let Some(repair)=repair {validate_artifact_write(conn,&claim.task_id,repair)?;}
            let report=read_content(conn,&claim.task_id,"report")?;
            for reference in &report.evidence {
                if !current_reference(conn,&base,reference)? {return Err(conflict("演示恢复期间原文版本已变化"))}
            }
            let source=repair.unwrap_or(seed);
            let raw:String=conn.query_row("SELECT input_json FROM agent_runs WHERE id=?1 AND status='completed' AND task_type='knowledge_task_presentation_plan'",[source],|row|row.get(0))?;
            let mut input:Value=decode(&raw)?;
            if (repair.is_some()&&(input["presentation_seed_run_id"]!=seed||input["presentation_repair_mode"]!="page_patch"))
                ||input["research_run_id"].as_str()!=report.content_run_id.as_deref() {
                return Err(conflict("局部修复和当前策划、报告版本不一致"));
            }
            let valid:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM agent_runs WHERE id=?1 AND knowledge_base_id=?2
                AND status='completed' AND task_type='knowledge_task_presentation_plan'
                AND json_extract(input_json,'$.knowledge_task_id')=?3 AND json_extract(input_json,'$.research_run_id')=?4)",
                params![seed,base,claim.task_id,report.content_run_id],|row|row.get(0))?;
            if !valid {return Err(conflict("原策划不属于当前任务或报告"))}
            let value:Value=decode(answer)?;
            if value["schema_version"]!="2.0"||!value["slides"].is_array() {return Err(invalid("合并后的策划缺少完整页面"))}
            let run=uuid::Uuid::new_v4().to_string();
            input["knowledge_task_id"]=json!(claim.task_id);
            input["research_stage_key"]=json!(claim.stage_key);
            input["research_claim_id"]=json!(claim.claim_id);
            input["research_claim_attempt"]=json!(claim.attempt);
            input["presentation_seed_run_id"]=json!(seed);
            input["presentation_repair_materialized"]=json!(repair.is_some());
            input["presentation_repair_model_run_id"]=json!(repair);
            input["application_phase"]=json!(true);
            let output=json!({"answer":answer,"presentation_seed_run_id":seed,
                "presentation_repair_model_run_id":repair,"billing_usage":"not_applicable"});
            conn.execute("INSERT INTO agent_runs(id,knowledge_base_id,runtime,task_type,status,input_json,output_json,started_at,finished_at,created_at,usage_source)
                VALUES(?1,?2,'application','knowledge_task_presentation_plan','completed',?3,?4,?5,?5,?5,'unavailable')",
                params![run,base,encode(&input)?,encode(&output)?,now])?;
            let copied=conn.execute("INSERT INTO agent_run_inspections(run_id,prompt_text,prompt_hash,prompt_characters,skill_snapshots_json,config_snapshots_json,tool_names_json,evidence_refs_json,created_at)
                SELECT ?1,prompt_text,prompt_hash,prompt_characters,skill_snapshots_json,config_snapshots_json,'[]',
                    json_set(evidence_refs_json,'$.presentation_seed_run_id',?3,'$.presentation_materialized_from_run_id',?2),?4
                FROM agent_run_inspections WHERE run_id=?2",params![run,source,seed,now])?;
            if copied!=1 {return Err(invalid("局部修复缺少可回看的运行快照"))}
            let updated=conn.execute("UPDATE knowledge_research_stages SET run_id=?3 WHERE task_id=?1 AND stage_key=?2 AND run_id IS ?4",
                params![claim.task_id,claim.stage_key,run,repair])?;
            if updated!=1 {return Err(conflict("演示阶段已有其他运行，拒绝替换检查点"))}
            insert_agent_run_event(conn,&run,"run.completed",Some("validating"),"已合并指定页面并保留其余策划，仍须通过完整交付校验",
                &encode(&json!({"seed_run_id":seed,"repair_run_id":repair,"billing_usage":"not_applicable"}))?,&now)?;
            Ok(run)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_presentation_subphase_checkpoint_is_fenced_and_cache_requires_same_report_and_prompt() {
        let (store, _dir, base, task, report, validation_claim, validation) =
            super::super::tests::report_review_fixture();
        store
            .check_research_report(&validation_claim, &validation, None)
            .unwrap();
        store.db.with_connection(|conn|{
            conn.execute("INSERT INTO knowledge_research_stages(task_id,stage_key,title,kind,ordinal,status,updated_at)
                VALUES(?1,'presentation','演示','presentation',99,'pending',?2)",params![task,Utc::now().to_rfc3339()])?;Ok(())
        }).unwrap();
        let claim = store.claim_research_stage(&task, "presentation").unwrap();
        let input = json!({"knowledge_task_id":task,"research_stage_key":"presentation","research_claim_id":claim.claim_id,
            "research_claim_attempt":claim.attempt,"research_run_id":report,"presentation_phase":"storyboard"});
        let run = store
            .start_agent_run(
                &base,
                "deepseek_harness",
                "knowledge_task_presentation_plan",
                &input,
            )
            .unwrap();
        store.attach_research_stage_run(&claim, &run.id).unwrap();
        let raw = json!({"answer":"{\"pages\":[]}"});
        store.complete_agent_run(&run.id, &raw).unwrap();
        store
            .save_agent_run_inspection(
                &run.id,
                "complete story prompt",
                &json!([]),
                &json!([]),
                &[],
                &json!({}),
            )
            .unwrap();
        let hash = stable_id("prompt", "complete story prompt");
        assert!(
            store
                .cached_presentation_phase(&claim, &report, "storyboard", &hash)
                .unwrap()
                .is_none(),
            "未通过应用校验的模型输出不能冒充断点"
        );
        assert!(store
            .cached_presentation_phase(&claim, &report, "storyboard", "changed prompt")
            .unwrap()
            .is_none());
        assert!(store
            .cached_presentation_phase(&claim, &report, "storyboard_coherence", &hash)
            .unwrap()
            .is_none());
        assert!(store
            .cached_presentation_phase(&claim, "different-report", "storyboard", &hash)
            .is_err());
        store
            .checkpoint_presentation_phase(&claim, &run.id, &report, "已保存故事板")
            .unwrap();
        assert!(store
            .checkpoint_presentation_phase(&claim, &run.id, &report, "旧执行覆盖")
            .is_err());
        assert!(store
            .cached_presentation_phase(&claim, &report, "storyboard", &hash)
            .is_err());
        let resumed = store.claim_research_stage(&task, "presentation").unwrap();
        let cached = store
            .cached_presentation_phase(&resumed, &report, "storyboard", &hash)
            .unwrap()
            .unwrap();
        assert_eq!(cached.id, run.id);
        assert_eq!(cached.output.as_ref().unwrap()["answer"], raw["answer"]);
        assert_eq!(
            cached.output.as_ref().unwrap()["presentation_checkpoint_report"],
            report
        );
        assert_eq!(
            store
                .get_research_stage_content(&task, "presentation", None)
                .unwrap()
                .stage
                .status,
            "running"
        );
        let mut failed_input = input.clone();
        failed_input["research_claim_id"] = json!(resumed.claim_id);
        failed_input["request_max_output_tokens"] = json!(8192);
        failed_input["presentation_phase"] = json!("storyboard_coherence");
        let truncated = store
            .start_agent_run(
                &base,
                "deepseek_harness",
                "knowledge_task_presentation_plan",
                &failed_input,
            )
            .unwrap();
        store
            .attach_research_stage_run(&resumed, &truncated.id)
            .unwrap();
        store
            .save_agent_run_inspection(
                &truncated.id,
                "complete review prompt",
                &json!([]),
                &json!([]),
                &[],
                &json!({}),
            )
            .unwrap();
        store
            .fail_agent_run(&truncated.id, "stop_reason=max_tokens")
            .unwrap();
        let review_hash = stable_id("prompt", "complete review prompt");
        assert!(store
            .cached_presentation_phase(&resumed, &report, "storyboard_coherence", &review_hash)
            .unwrap()
            .is_none());
        assert_eq!(
            store
                .truncated_presentation_phase(
                    &resumed,
                    &report,
                    "storyboard_coherence",
                    &review_hash
                )
                .unwrap()
                .unwrap()
                .id,
            truncated.id
        );
        assert!(store
            .truncated_presentation_phase(&resumed, &report, "storyboard", &review_hash)
            .unwrap()
            .is_none());
    }

    #[test]
    fn test_page_repair_composition_is_attempt_fenced_and_keeps_model_output_immutable() {
        let (store, _dir, base, task, report, validation_claim, validation) =
            super::super::tests::report_review_fixture();
        store
            .check_research_report(&validation_claim, &validation, None)
            .unwrap();
        store.db.with_connection(|conn| {
            conn.execute("INSERT INTO knowledge_research_stages(task_id,stage_key,title,kind,ordinal,status,updated_at)
                VALUES(?1,'presentation','演示','presentation',99,'pending',?2)",params![task,Utc::now().to_rfc3339()])?;Ok(())
        }).unwrap();
        let claim = store.claim_research_stage(&task, "presentation").unwrap();
        let input = json!({"knowledge_task_id":task,"research_stage_key":"presentation","research_claim_id":claim.claim_id,
            "research_claim_attempt":claim.attempt,"research_run_id":report,"model":"test","provider_id":"test"});
        let seed = store
            .start_agent_run(
                &base,
                "deepseek_harness",
                "knowledge_task_presentation_plan",
                &input,
            )
            .unwrap();
        let seed_answer =
            json!({"schema_version":"2.0","slides":[{"title":"原始候选页"}]}).to_string();
        store
            .save_agent_run_inspection(
                &seed.id,
                "原始策划合同",
                &json!([]),
                &json!([]),
                &[],
                &json!({}),
            )
            .unwrap();
        store
            .complete_agent_run(&seed.id, &json!({"answer":seed_answer}))
            .unwrap();
        let replay = store
            .replay_research_presentation_plan(&claim, &seed.id, &seed_answer)
            .unwrap();
        assert_eq!(store.get_agent_run(&replay).unwrap().runtime, "application");
        assert!(store
            .replay_research_presentation_plan(&claim, &seed.id, &seed_answer)
            .is_err());
        store
            .fail_research_stage(&claim, "虚构的待修字段", false)
            .unwrap();
        let claim = store.claim_research_stage(&task, "presentation").unwrap();
        let mut input = input;
        input["research_claim_id"] = json!(claim.claim_id);
        input["presentation_seed_run_id"] = json!(seed.id);
        input["presentation_repair_mode"] = json!("page_patch");
        let repair = store
            .start_agent_run(
                &base,
                "deepseek_harness",
                "knowledge_task_presentation_plan",
                &input,
            )
            .unwrap();
        store.attach_research_stage_run(&claim, &repair.id).unwrap();
        store
            .save_agent_run_inspection(
                &repair.id,
                "只修改指定页",
                &json!([]),
                &json!([]),
                &[],
                &json!({}),
            )
            .unwrap();
        store
            .complete_agent_run_with_usage(
                &repair.id,
                &json!({"answer":"只返回页面修补"}),
                &crate::models::book_wiki::AgentTokenUsage::estimated(20, 10),
            )
            .unwrap();
        let answer =
            json!({"schema_version":"2.0","slides":[{"title":"合并后的候选页"}]}).to_string();
        let mut wrong = claim.clone();
        wrong.attempt += 1;
        assert!(store
            .compose_research_presentation_plan(&wrong, &seed.id, &repair.id, &answer)
            .is_err());
        assert!(store
            .compose_research_presentation_plan(&claim, "another-seed", &repair.id, &answer)
            .is_err());
        let composed = store
            .compose_research_presentation_plan(&claim, &seed.id, &repair.id, &answer)
            .unwrap();
        let run = store.get_agent_run(&composed).unwrap();
        assert_eq!(run.runtime, "application");
        store
            .db
            .with_connection(|conn| {
                let usage: (i64, i64, String) = conn.query_row(
                    "SELECT input_tokens,output_tokens,usage_source FROM agent_runs WHERE id=?1",
                    [&composed],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )?;
                assert_eq!(usage, (0, 0, "unavailable".into()));
                Ok(())
            })
            .unwrap();
        assert_eq!(run.output.unwrap()["answer"], answer);
        assert_eq!(
            store.get_agent_run(&repair.id).unwrap().output.unwrap()["answer"],
            "只返回页面修补"
        );
        assert_eq!(
            store
                .get_research_stage_content(&task, "presentation", None)
                .unwrap()
                .stage
                .run_id
                .as_deref(),
            Some(composed.as_str())
        );
        assert!(store
            .compose_research_presentation_plan(&claim, &seed.id, &repair.id, &answer)
            .is_err());
    }
}
