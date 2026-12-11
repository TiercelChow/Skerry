-- Knowledge drafts can be imported without manufacturing Agent Runs.
DROP VIEW IF EXISTS wiki_topic_stale_revisions;
CREATE TABLE wiki_topic_revisions_native (
 id TEXT PRIMARY KEY,
 page_id TEXT NOT NULL REFERENCES wiki_topic_pages(id) ON DELETE CASCADE,
 parent_id TEXT REFERENCES wiki_topic_revisions(id) ON DELETE SET NULL,
 run_id TEXT REFERENCES agent_runs(id) ON DELETE CASCADE,
 input_hash TEXT NOT NULL,
 markdown TEXT NOT NULL,
 created_at TEXT NOT NULL,
 published_at TEXT,
 links_json TEXT NOT NULL DEFAULT '[]'
);
INSERT INTO wiki_topic_revisions_native
 SELECT id,page_id,parent_id,run_id,input_hash,markdown,created_at,published_at,links_json
 FROM wiki_topic_revisions;
DROP TABLE wiki_topic_revisions;
ALTER TABLE wiki_topic_revisions_native RENAME TO wiki_topic_revisions;
CREATE INDEX wiki_topic_revisions_page ON wiki_topic_revisions(page_id,created_at DESC);
CREATE VIEW wiki_topic_stale_revisions AS
 SELECT refs.revision_id FROM wiki_topic_revision_sources refs
 LEFT JOIN source_documents doc ON doc.id=refs.source_document_id
 WHERE doc.current_version_id IS NOT refs.source_version_id OR doc.sync_status IS NOT 'current';
CREATE TABLE IF NOT EXISTS wiki_topic_revision_citations (
 revision_id TEXT NOT NULL REFERENCES wiki_topic_revisions(id) ON DELETE CASCADE,
 citation_index INTEGER NOT NULL,
 source_document_id TEXT NOT NULL REFERENCES source_documents(id),
 source_span_id TEXT NOT NULL REFERENCES source_spans(id),
 source_version_id TEXT NOT NULL REFERENCES source_versions(id),
 offset_chars INTEGER NOT NULL,
 length_chars INTEGER NOT NULL,
 PRIMARY KEY(revision_id,citation_index)
);

-- One-time retirement of operational leases. Preserve all saved inputs,
-- outputs, citations, report bodies, artifacts and completed historical rows.
-- Tasks have no error column: retain their result_summary verbatim and put
-- the reason in a separate archival ledger rather than replacing report text.
CREATE TABLE IF NOT EXISTS legacy_execution_retirements (
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    prior_status TEXT NOT NULL,
    reason TEXT NOT NULL,
    retired_at TEXT NOT NULL,
    PRIMARY KEY(kind, object_id)
);
INSERT OR IGNORE INTO legacy_execution_retirements
SELECT 'task',id,status,
       'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。',CURRENT_TIMESTAMP
FROM knowledge_tasks WHERE status IN ('queued','running');
INSERT OR IGNORE INTO legacy_execution_retirements
SELECT 'run',id,status,
       'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。',CURRENT_TIMESTAMP
FROM agent_runs WHERE status IN ('queued','running');
INSERT OR IGNORE INTO legacy_execution_retirements
SELECT 'research_stage',json_array(task_id,stage_key),status,
       'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。',CURRENT_TIMESTAMP
FROM knowledge_research_stages WHERE status='running';
INSERT OR IGNORE INTO legacy_execution_retirements
SELECT 'topic_build',attempt_id,status,
       'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。',CURRENT_TIMESTAMP
FROM wiki_topic_book_builds WHERE status='running';
INSERT OR IGNORE INTO legacy_execution_retirements
SELECT 'topic_compile',id,'running',
       'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。',CURRENT_TIMESTAMP
FROM wiki_topic_pages WHERE running_attempt IS NOT NULL OR attempt_deadline IS NOT NULL;
INSERT OR IGNORE INTO legacy_execution_retirements
SELECT 'skill_benchmark',id,status,
       'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。',CURRENT_TIMESTAMP
FROM skill_benchmark_runs WHERE status IN ('queued','running');

UPDATE knowledge_tasks
SET status='cancelled',cancel_requested=1,
    next_attempt_at=NULL,lease_expires_at=NULL,last_heartbeat_at=NULL,
    artifact_state=CASE WHEN artifact_state='pending' THEN 'failed' ELSE artifact_state END,
    updated_at=CURRENT_TIMESTAMP
WHERE status IN ('queued','running');
UPDATE agent_runs
SET status='cancelled',finished_at=COALESCE(finished_at,CURRENT_TIMESTAMP),
    error=CASE WHEN length(COALESCE(error,''))>0 THEN error || char(10) ELSE '' END
          || 'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。'
WHERE status IN ('queued','running');
UPDATE agent_run_capabilities SET revoked_at=CURRENT_TIMESTAMP
WHERE revoked_at IS NULL AND run_id IN (
    SELECT object_id FROM legacy_execution_retirements WHERE kind='run'
);
UPDATE knowledge_research_stages
SET status='cancelled',claim_id=NULL,claimed_attempt=NULL,updated_at=CURRENT_TIMESTAMP,
    error=CASE WHEN length(COALESCE(error,''))>0 THEN error || char(10) ELSE '' END
          || 'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。'
WHERE status='running';
UPDATE wiki_topic_book_builds
SET status='failed',stop_requested=1,updated_at=CURRENT_TIMESTAMP,
    state_json=json_set(state_json,'$.status','failed','$.phase','retired','$.stop_requested',json('true'),
        '$.error',CASE WHEN length(COALESCE(json_extract(state_json,'$.error'),''))>0
                      THEN json_extract(state_json,'$.error') || char(10) ELSE '' END
                  || 'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。')
WHERE status='running';
UPDATE wiki_topic_pages
SET running_attempt=NULL,attempt_deadline=NULL,
    last_error=CASE WHEN length(COALESCE(last_error,''))>0 THEN last_error || char(10) ELSE '' END
               || 'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。'
WHERE running_attempt IS NOT NULL OR attempt_deadline IS NOT NULL;
UPDATE skill_benchmark_runs
SET status='failed',completed_at=COALESCE(completed_at,CURRENT_TIMESTAMP),
    error=CASE WHEN length(COALESCE(error,''))>0 THEN error || char(10) ELSE '' END
          || 'Skerry 服务端 Agent 执行已退役；请在原生 dsh 中继续，已保存内容保留。'
WHERE status IN ('queued','running');
