use crate::error::SkerryError;
use crate::tools::traits::ToolHandler;
use crate::AppContext;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;
pub struct ListBookKnowledgeBasesHandler;
#[async_trait]
impl ToolHandler for ListBookKnowledgeBasesHandler {
    fn name(&self) -> &str {
        "list_book_knowledge_bases"
    }

    fn description(&self) -> &str {
        "列出阅境轩书架及每本书对应的数据库知识库状态"
    }

    fn input_schema(&self) -> Value {
        empty_schema()
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, _args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        Ok(json!({
            "items": ctx.book_wiki_service.store().list_book_cards()?
        }))
    }
}
pub struct InitializeBookKnowledgeBaseHandler;
#[async_trait]
impl ToolHandler for InitializeBookKnowledgeBaseHandler {
    fn name(&self) -> &str {
        "initialize_book_knowledge_base"
    }

    fn description(&self) -> &str {
        "为书架中的一本书建立独立知识库，并可立即扫描来源"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "book_id": { "type": "string" },
                "sync": { "type": "boolean", "default": true }
            },
            "required": ["book_id"],
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let book_id = required_string(&args, "book_id")?.to_string();
        let should_sync = args.get("sync").and_then(Value::as_bool).unwrap_or(true);
        let service = ctx.book_wiki_service.clone();
        if should_sync {
            let result = tokio::task::spawn_blocking(move || service.initialize_and_sync(&book_id))
                .await
                .map_err(|error| {
                    SkerryError::Internal(format!("知识库初始化任务失败: {error}"))
                })??;
            serde_json::to_value(result)
                .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
        } else {
            Ok(json!({
                "knowledge_base": ctx.book_wiki_service.store().initialize_base(&book_id)?,
                "scanned_sources": 0,
                "indexed_entries": 0,
                "requires_harness": false,
                "message": "知识库已创建，尚未扫描来源"
            }))
        }
    }
}
pub struct SyncBookKnowledgeBaseHandler;
#[async_trait]
impl ToolHandler for SyncBookKnowledgeBaseHandler {
    fn name(&self) -> &str {
        "sync_book_knowledge_base"
    }

    fn description(&self) -> &str {
        "重新扫描一本书的来源，并刷新数据库中的章节实体"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("knowledge_base_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let base_id = required_string(&args, "knowledge_base_id")?.to_string();
        let service = ctx.book_wiki_service.clone();
        let result = tokio::task::spawn_blocking(move || service.sync(&base_id))
            .await
            .map_err(|error| SkerryError::Internal(format!("知识库同步任务失败: {error}")))??;
        serde_json::to_value(result)
            .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
    }
}
pub struct GetBookKnowledgeBaseHandler;
#[async_trait]
impl ToolHandler for GetBookKnowledgeBaseHandler {
    fn name(&self) -> &str {
        "get_book_knowledge_base"
    }

    fn description(&self) -> &str {
        "获取单个书籍知识库的状态与统计"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("knowledge_base_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let base_id = required_string(&args, "knowledge_base_id")?;
        serde_json::to_value(ctx.book_wiki_service.store().get_base(base_id)?)
            .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
    }
}
pub struct SetBookKnowledgeBaseLifecycleHandler;
#[async_trait]
impl ToolHandler for SetBookKnowledgeBaseLifecycleHandler {
    fn name(&self) -> &str {
        "set_book_knowledge_base_lifecycle"
    }
    fn description(&self) -> &str {
        "暂停、恢复或归档一本书的知识库"
    }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "knowledge_base_id": { "type": "string" },
                "lifecycle": { "type": "string", "enum": ["active", "paused", "archived"] }
            },
            "required": ["knowledge_base_id", "lifecycle"],
            "additionalProperties": false
        })
    }
    fn module(&self) -> &str {
        "book_wiki"
    }
    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(ctx.book_wiki_service.store().set_base_lifecycle(
            required_string(&args, "knowledge_base_id")?,
            required_string(&args, "lifecycle")?,
        )?)
        .map_err(|error| SkerryError::Internal(format!("生命周期结果序列化失败: {error}")))
    }
}
pub struct DeleteBookKnowledgeBaseHandler;
#[async_trait]
impl ToolHandler for DeleteBookKnowledgeBaseHandler {
    fn name(&self) -> &str {
        "delete_book_knowledge_base"
    }
    fn description(&self) -> &str {
        "删除知识库生成数据；阅境轩原书和书架条目不会被删除"
    }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "knowledge_base_id": { "type": "string" },
                "confirmation": { "type": "string", "maxLength": 300 }
            },
            "required": ["knowledge_base_id", "confirmation"],
            "additionalProperties": false
        })
    }
    fn module(&self) -> &str {
        "book_wiki"
    }
    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        ctx.book_wiki_service.store().delete_base(
            required_string(&args, "knowledge_base_id")?,
            required_string(&args, "confirmation")?,
        )?;
        Ok(json!({ "deleted": true }))
    }
}
pub struct ListKnowledgeEntriesHandler;
#[async_trait]
impl ToolHandler for ListKnowledgeEntriesHandler {
    fn name(&self) -> &str {
        "list_knowledge_entries"
    }

    fn description(&self) -> &str {
        "浏览或检索一本书知识库中的实体与来源章节"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "knowledge_base_id": { "type": "string" },
                "query": { "type": "string" },
                "entry_type": { "type": "string" },
                "include_stale": { "type": "boolean", "default": false, "description": "工作台复核时包含过期知识；不用于问答证据召回" },
                "offset": { "type": "integer", "minimum": 0, "maximum": 100000, "default": 0 },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 60 }
            },
            "required": ["knowledge_base_id"],
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let base_id = required_string(&args, "knowledge_base_id")?;
        let query = args.get("query").and_then(Value::as_str);
        let entry_type = args.get("entry_type").and_then(Value::as_str);
        let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(60) as usize;
        let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
        serde_json::to_value(
            ctx.book_wiki_service.store().list_entries_page_with_stale(
                base_id,
                query,
                entry_type,
                offset,
                limit,
                args.get("include_stale")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            )?,
        )
        .map_err(|error| SkerryError::Internal(format!("实体分页结果序列化失败: {error}")))
    }
}
pub struct GetKnowledgeEntryHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeEntryHandler {
    fn name(&self) -> &str {
        "get_knowledge_entry"
    }

    fn description(&self) -> &str {
        "读取一个知识实体的 Markdown 内容与来源引用"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("entry_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let entry_id = required_string(&args, "entry_id")?;
        serde_json::to_value(ctx.book_wiki_service.store().get_entry(entry_id)?)
            .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
    }
}
pub struct ProposeReaderSelectionHandler;
#[async_trait]
impl ToolHandler for ProposeReaderSelectionHandler {
    fn name(&self) -> &str {
        "propose_reader_selection"
    }

    fn description(&self) -> &str {
        "把阅境轩 Markdown 原文中的选区保存为带原文引用的 Wiki 草稿"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "knowledge_base_id": { "type": "string" },
                "source_path": { "type": "string", "maxLength": 2000 },
                "selection": { "type": "string", "maxLength": 5000 },
                "title": { "type": "string", "maxLength": 1000 }
            },
            "required": ["knowledge_base_id", "source_path", "selection"],
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(ctx.book_wiki_service.draft_reader_selection(
            required_string(&args, "knowledge_base_id")?,
            required_string(&args, "source_path")?,
            required_string(&args, "selection")?,
            args.get("title").and_then(Value::as_str),
        )?)
        .map_err(|error| SkerryError::Internal(format!("阅境轩 Wiki 草稿序列化失败: {error}")))
    }
}
pub struct ListKnowledgeConversationsHandler;
#[async_trait]
impl ToolHandler for ListKnowledgeConversationsHandler {
    fn name(&self) -> &str {
        "list_knowledge_conversations"
    }

    fn description(&self) -> &str {
        "列出一本书知识库中持久化的问答会话"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "knowledge_base_id": { "type": "string" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 30 }
            },
            "required": ["knowledge_base_id"],
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        Ok(json!({
            "conversations": ctx.book_wiki_service.store().list_conversations(
                required_string(&args, "knowledge_base_id")?,
                args.get("limit").and_then(Value::as_u64).unwrap_or(30) as usize,
            )?
        }))
    }
}
pub struct GetKnowledgeConversationHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeConversationHandler {
    fn name(&self) -> &str {
        "get_knowledge_conversation"
    }

    fn description(&self) -> &str {
        "读取问答会话的历史消息与来源引用"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("conversation_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(
            ctx.book_wiki_service
                .store()
                .get_conversation(required_string(&args, "conversation_id")?)?,
        )
        .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
    }
}
pub struct ListKnowledgeTasksHandler;
#[async_trait]
impl ToolHandler for ListKnowledgeTasksHandler {
    fn name(&self) -> &str {
        "list_knowledge_tasks"
    }

    fn description(&self) -> &str {
        "列出书籍知识库的研究、刷新与审核任务"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "knowledge_base_id": { "type": "string" }
            },
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let base_id = args.get("knowledge_base_id").and_then(Value::as_str);
        Ok(json!({
            "tasks": ctx.book_wiki_service.store().list_tasks(base_id)?
        }))
    }
}
pub struct GetKnowledgeTaskResultHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeTaskResultHandler {
    fn name(&self) -> &str {
        "get_knowledge_task_result"
    }

    fn description(&self) -> &str {
        "读取已完成研究任务的报告、运行记录与当前仍可访问的来源证据"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("task_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(
            ctx.book_wiki_service
                .get_task_result(required_string(&args, "task_id")?)?,
        )
        .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
    }
}
pub struct GetKnowledgeResearchWorkspaceHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeResearchWorkspaceHandler {
    fn name(&self) -> &str {
        "get_knowledge_research_workspace"
    }
    fn description(&self) -> &str {
        "读取持久研究目标与阶段元数据，不加载全部章节正文；旧任务返回 null，不补造历史"
    }
    fn input_schema(&self) -> Value {
        required_id_schema("task_id")
    }
    fn module(&self) -> &str {
        "book_wiki"
    }
    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(
            ctx.book_wiki_service
                .store()
                .get_research_workspace(required_string(&args, "task_id")?)?,
        )
        .map_err(|error| SkerryError::Internal(format!("研究工作区序列化失败: {error}")))
    }
}
pub struct GetKnowledgeResearchStageHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeResearchStageHandler {
    fn name(&self) -> &str {
        "get_knowledge_research_stage"
    }
    fn description(&self) -> &str {
        "按需读取一个研究阶段的完整成果、证据矩阵与版本；不给未完成阶段伪造结果"
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{"task_id":{"type":"string","minLength":1},"stage_key":{"type":"string","minLength":1,"maxLength":128},"revision":{"type":"integer","minimum":1}},"required":["task_id","stage_key"],"additionalProperties":false})
    }
    fn module(&self) -> &str {
        "book_wiki"
    }
    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(ctx.book_wiki_service.store().get_research_stage_content(
            required_string(&args, "task_id")?,
            required_string(&args, "stage_key")?,
            args.get("revision").and_then(Value::as_i64),
        )?)
        .map_err(|error| SkerryError::Internal(format!("研究阶段序列化失败: {error}")))
    }
}
pub struct GetKnowledgeResearchUnpublishedOutputHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeResearchUnpublishedOutputHandler {
    fn name(&self) -> &str {
        "get_knowledge_research_unpublished_output"
    }
    fn description(&self) -> &str {
        "仅供本地界面按任务、阶段、版本和 Run 查看未保存的诊断正文；不返回 Prompt 或完整检查记录"
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{"task_id":{"type":"string","minLength":1},"stage_key":{"type":"string","minLength":1,"maxLength":128},"run_id":{"type":"string","minLength":1},"revision":{"type":"integer","minimum":1}},"required":["task_id","stage_key","run_id"],"additionalProperties":false})
    }
    fn module(&self) -> &str {
        "book_wiki"
    }
    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(
            ctx.book_wiki_service
                .store()
                .get_research_unpublished_output(
                    required_string(&args, "task_id")?,
                    required_string(&args, "stage_key")?,
                    args.get("revision").and_then(Value::as_i64),
                    required_string(&args, "run_id")?,
                )?,
        )
        .map_err(|error| SkerryError::Internal(format!("未保存研究输出序列化失败: {error}")))
    }
}
pub struct ListKnowledgeBackupsHandler;
#[async_trait]
impl ToolHandler for ListKnowledgeBackupsHandler {
    fn name(&self) -> &str {
        "list_knowledge_backups"
    }

    fn description(&self) -> &str {
        "列出 SQLite Online Backup 创建的一致性数据库快照"
    }

    fn input_schema(&self) -> Value {
        empty_schema()
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, _args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        Ok(json!({
            "backups": ctx.db.list_managed_backups()?,
            "retention": ctx.db.backup_retention()
        }))
    }
}
pub struct CreateKnowledgeBackupHandler;
#[async_trait]
impl ToolHandler for CreateKnowledgeBackupHandler {
    fn name(&self) -> &str {
        "create_knowledge_backup"
    }

    fn description(&self) -> &str {
        "立即创建包含当前 WAL 写入的一致性数据库快照"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "reason": { "type": "string", "maxLength": 80, "default": "manual" }
            },
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let db = ctx.db.clone();
        let reason = args
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("manual")
            .to_string();
        let backup = tokio::task::spawn_blocking(move || {
            db.create_managed_backup(&reason, db.backup_retention())
        })
        .await
        .map_err(|error| SkerryError::Internal(format!("备份任务失败: {error}")))??;
        serde_json::to_value(backup)
            .map_err(|error| SkerryError::Internal(format!("备份结果序列化失败: {error}")))
    }
}
pub struct RestoreKnowledgeBackupHandler;
#[async_trait]
impl ToolHandler for RestoreKnowledgeBackupHandler {
    fn name(&self) -> &str {
        "restore_knowledge_backup"
    }

    fn description(&self) -> &str {
        "从应用管理的快照安全恢复数据库，并重建派生全文索引"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "filename": { "type": "string", "minLength": 1, "maxLength": 180 },
                "confirmation": { "type": "string", "const": "RESTORE" }
            },
            "required": ["filename", "confirmation"],
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let filename = required_string(&args, "filename")?;
        let confirmation = required_string(&args, "confirmation")?.to_string();
        let path = ctx.db.managed_backup_path(filename)?;
        let db = ctx.db.clone();
        let _image_guard = ctx.memo_manager.images.mutation.lock().await;
        let report = tokio::task::spawn_blocking(move || {
            db.restore_database_file(&path, &confirmation, db.backup_retention())
        })
        .await
        .map_err(|error| SkerryError::Internal(format!("恢复任务失败: {error}")))??;
        ctx.book_wiki_service
            .store()
            .rebuild_knowledge_search_indexes()?;
        let budget = ctx
            .db
            .get_state("timeline_cache_limit_bytes")?
            .and_then(|value| value.parse().ok())
            .unwrap_or(crate::infra::timeline_images::DEFAULT_CACHE_BYTES);
        ctx.memo_manager.images.set_budget(budget).await?;
        Ok(json!({ "validation": report }))
    }
}
pub struct GetAgentRunEventsHandler;
#[async_trait]
impl ToolHandler for GetAgentRunEventsHandler {
    fn name(&self) -> &str {
        "get_agent_run_events"
    }

    fn description(&self) -> &str {
        "按序读取 Agent 运行的持久化进度、完成或失败事件"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("run_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        Ok(json!({
            "events": ctx.book_wiki_service.store().list_agent_run_events(
                required_string(&args, "run_id")?
            )?
        }))
    }
}
pub struct GetAgentRunInspectionHandler;
#[async_trait]
impl ToolHandler for GetAgentRunInspectionHandler {
    fn name(&self) -> &str {
        "get_agent_run_inspection"
    }

    fn description(&self) -> &str {
        "读取 Agent 运行、阶段事件、有效 Prompt、Skill/配置快照和工具白名单"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("run_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        serde_json::to_value(
            ctx.book_wiki_service
                .store()
                .get_agent_run_inspection(required_string(&args, "run_id")?)?,
        )
        .map_err(|error| SkerryError::Internal(format!("Agent 运行检查信息序列化失败: {error}")))
    }
}
pub struct GetAgentRunCitationHandler;
#[async_trait]
impl ToolHandler for GetAgentRunCitationHandler {
    fn name(&self) -> &str {
        "get_agent_run_citation"
    }
    fn description(&self) -> &str {
        "按本次运行的引用编号读取冻结证据与已读范围，不替换为当前实体版本"
    }
    fn module(&self) -> &str {
        "book_wiki"
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{"run_id":{"type":"string"},"source_index":{"type":"integer","minimum":0}},"required":["run_id","source_index"],"additionalProperties":false})
    }
    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let index = args
            .get("source_index")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .ok_or_else(|| {
                SkerryError::KnowledgeValidation("source_index 必须是非负整数".into())
            })?;
        serde_json::to_value(
            ctx.book_wiki_service
                .store()
                .get_agent_run_citation(required_string(&args, "run_id")?, index)?,
        )
        .map_err(|error| SkerryError::Internal(format!("引用快照序列化失败: {error}")))
    }
}
pub struct GetKnowledgeTaskActivityHandler;
#[async_trait]
impl ToolHandler for GetKnowledgeTaskActivityHandler {
    fn name(&self) -> &str {
        "get_knowledge_task_activity"
    }

    fn description(&self) -> &str {
        "读取研究任务最近一次 Agent 运行及其原生进度事件"
    }

    fn input_schema(&self) -> Value {
        required_id_schema("task_id")
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let run = ctx
            .book_wiki_service
            .store()
            .get_latest_task_run(required_string(&args, "task_id")?)?;
        let events = match &run {
            Some(run) => ctx
                .book_wiki_service
                .store()
                .list_agent_run_events(&run.id)?,
            None => Vec::new(),
        };
        Ok(json!({ "run": run, "events": events }))
    }
}
pub struct SaveBookWikiConfigDocumentHandler;
#[async_trait]
impl ToolHandler for SaveBookWikiConfigDocumentHandler {
    fn name(&self) -> &str {
        "save_book_wiki_config_document"
    }

    fn description(&self) -> &str {
        "保存数据库中的知识库 Markdown 配置文档"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "document_id": { "type": "string" },
                "content_md": { "type": "string" },
                "expected_revision": { "type": "integer", "minimum": 1 }
            },
            "required": ["document_id", "content_md", "expected_revision"],
            "additionalProperties": false
        })
    }

    fn module(&self) -> &str {
        "book_wiki"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let document = ctx.book_wiki_service.store().save_config_document(
            required_string(&args, "document_id")?,
            args.get("content_md").and_then(Value::as_str).unwrap_or(""),
            args.get("expected_revision")
                .and_then(Value::as_i64)
                .ok_or_else(|| {
                    SkerryError::KnowledgeValidation("缺少 expected_revision".to_string())
                })?,
        )?;
        serde_json::to_value(document)
            .map_err(|error| SkerryError::Internal(format!("结果序列化失败: {error}")))
    }
}
fn required_string<'a>(args: &'a Value, key: &str) -> Result<&'a str, SkerryError> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| SkerryError::KnowledgeValidation(format!("缺少必需参数 {key}")))
}
fn empty_schema() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false
    })
}
fn required_id_schema(key: &str) -> Value {
    json!({
        "type": "object",
        "properties": {
            (key): { "type": "string" }
        },
        "required": [key],
        "additionalProperties": false
    })
}
