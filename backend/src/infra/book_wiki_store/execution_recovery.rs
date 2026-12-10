use super::*;

pub(super) fn interrupt_runs(
    conn: &Connection,
    runs: &[String],
    reason: &str,
    now: &str,
) -> Result<(), SkerryError> {
    for run in runs {
        preserve_incomplete_run_output(conn, run, "interrupted")?;
        let updated = conn.execute(
            "UPDATE agent_runs SET status='failed',error=?2,finished_at=?3 WHERE id=?1 AND status='running'",
            params![run, reason, now],
        )?;
        if updated == 1 {
            insert_agent_run_event(
                conn,
                run,
                "run.failed",
                Some("failed"),
                reason,
                &serde_json::json!({"error":reason,"interrupted":true}).to_string(),
                now,
            )?;
            conn.execute("UPDATE agent_run_capabilities SET revoked_at=?2 WHERE run_id=?1 AND revoked_at IS NULL", params![run,now])?;
        }
    }
    Ok(())
}

// Call only while owning the task state transaction. Close older orphaned
// attempts too: no execution for this task may remain live after interruption.
pub(super) fn interrupt_task_runs(
    conn: &Connection,
    task: &str,
    reason: &str,
    now: &str,
) -> Result<(), SkerryError> {
    let runs = conn.prepare("SELECT id FROM agent_runs WHERE status='running' AND json_extract(input_json,'$.knowledge_task_id')=?1")?
        .query_map([task], |row| row.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?;
    interrupt_runs(conn, &runs, reason, now)
}

pub(super) fn recover_tasks(
    conn: &Connection,
    expired_only: bool,
    now: &str,
) -> Result<usize, SkerryError> {
    let mut statement = conn.prepare(
        "SELECT id,cancel_requested,attempt_count,max_attempts
         FROM knowledge_tasks WHERE status='running' AND (?1=0 OR
           (lease_expires_at IS NOT NULL AND julianday(lease_expires_at)<=julianday(?2)))",
    )?;
    let tasks = statement
        .query_map(params![expired_only, now], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, bool>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (task, cancelled, count, limit) in &tasks {
        let reason = if expired_only {
            "上一次执行租约已过期，已保存内容保留"
        } else {
            "服务重启中断了本次运行，已保存内容保留"
        };
        interrupt_task_runs(conn, task, reason, now)?;
        research::interrupt_research_stages(conn, task, reason, *cancelled, now)?;
        let status = if *cancelled {
            "cancelled"
        } else if count < limit {
            "queued"
        } else {
            "failed"
        };
        let summary = if status == "queued" {
            format!("{reason}，将从未完成阶段继续。")
        } else {
            format!("{reason}。请查看研究阶段，确认后可手动恢复。")
        };
        conn.execute(
            "UPDATE knowledge_tasks SET status=?2,result_summary=?3,next_attempt_at=CASE WHEN ?2='queued' THEN ?4 ELSE NULL END,
               lease_expires_at=NULL,last_heartbeat_at=NULL,updated_at=?4 WHERE id=?1 AND status='running'",
            params![task,status,summary,now],
        )?;
    }
    Ok(tasks.len())
}
