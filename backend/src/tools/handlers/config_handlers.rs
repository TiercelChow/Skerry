//! 系统配置工具处理器

use async_trait::async_trait;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::error::SkerryError;
use crate::tools::definitions;
use crate::tools::traits::ToolHandler;
use crate::AppContext;

const CONFIG_KEY: &str = "system_config";

/// 获取系统配置
pub struct GetConfigHandler;

#[async_trait]
impl ToolHandler for GetConfigHandler {
    fn name(&self) -> &str {
        "get_config"
    }
    fn description(&self) -> &str {
        "获取系统配置"
    }
    fn input_schema(&self) -> Value {
        definitions::get_config_schema()
    }
    fn module(&self) -> &str {
        "system"
    }

    async fn handle(&self, _args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        let mut data = json!({});
        let storage = ctx.memo_manager.images.stats().await?;
        data["timeline"] = json!({"cache_limit_mb":storage.cache_limit_bytes/(1024*1024)});
        Ok(data)
    }
}

/// 保存系统配置
pub struct SaveConfigHandler;

#[async_trait]
impl ToolHandler for SaveConfigHandler {
    fn name(&self) -> &str {
        "save_config"
    }
    fn description(&self) -> &str {
        "保存系统配置；图片缓存容量立即生效"
    }
    fn input_schema(&self) -> Value {
        definitions::save_config_schema()
    }
    fn module(&self) -> &str {
        "system"
    }

    async fn handle(&self, args: Value, ctx: &Arc<AppContext>) -> Result<Value, SkerryError> {
        if args.get("llm").is_some() {
            return Err(SkerryError::ConfigError(
                "模型配置已迁移到原生 dsh 设置".into(),
            ));
        }
        if let Some(mb) = args
            .get("timeline")
            .and_then(|v| v.get("cache_limit_mb"))
            .and_then(Value::as_u64)
        {
            let bytes = mb * 1024 * 1024;
            ctx.db
                .set_state("timeline_cache_limit_bytes", &bytes.to_string())?;
            ctx.memo_manager.images.set_budget(bytes).await?;
        }
        let mut saved = ctx
            .db
            .get_state(CONFIG_KEY)?
            .map(|v| serde_json::from_str::<Value>(&v))
            .transpose()
            .map_err(|e| SkerryError::ConfigError(e.to_string()))?
            .unwrap_or_else(|| json!({}));
        if let Some(object) = saved.as_object_mut() {
            if ctx.db.get_state("timeline_legacy_directory")?.is_none() {
                if let Some(path) = object
                    .get("vault")
                    .and_then(|v| v.get("path"))
                    .and_then(Value::as_str)
                    .filter(|p| !p.is_empty())
                {
                    ctx.db.set_state("timeline_legacy_directory", path)?;
                }
            }
            object.remove("obsidian");
            object.remove("vault");
        }
        ctx.db.set_state(CONFIG_KEY, &saved.to_string())?;
        tracing::info!("系统配置已保存，图片缓存上限立即生效");

        Ok(json!({
            "saved": true,
            "message": "配置已保存；缓存上限立即生效",
        }))
    }
}
