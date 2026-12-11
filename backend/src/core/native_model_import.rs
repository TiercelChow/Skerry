//! One-time data projection into native dsh settings. No model requests occur here.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    error::SkerryError, infra::book_wiki_store::BookWikiStore,
    models::book_wiki::ModelProviderProfile,
};

fn invalid(message: &str) -> SkerryError {
    SkerryError::ConfigError(message.into())
}
fn private_directory(path: &Path) -> Result<(), SkerryError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(invalid("模型迁移目录必须是普通本地目录"))
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(path)?
        }
        Err(error) => return Err(error.into()),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
fn regular_file(path: &Path) -> Result<bool, SkerryError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(invalid("模型迁移文件不能是符号链接或特殊文件"))
        }
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), SkerryError> {
    let parent = path.parent().ok_or_else(|| invalid("模型迁移目录无效"))?;
    private_directory(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}
/// Keep ordinary existing slugs readable, while avoiding collisions among the
/// case-sensitive IDs and dot/underscore spellings accepted by the old store.
fn native_id(legacy: &str) -> String {
    if !legacy.is_empty()
        && legacy.len() <= 48
        && !legacy.starts_with('-')
        && !legacy.ends_with('-')
        && legacy
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return format!("skerry-{legacy}");
    }
    let safe = legacy
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    let prefix = safe.trim_matches('-').chars().take(36).collect::<String>();
    let hash = hex::encode(Sha256::digest(legacy.as_bytes()));
    format!(
        "skerry-{}-{}",
        if prefix.is_empty() {
            "provider"
        } else {
            &prefix
        },
        &hash[..12]
    )
}
/// These exact endpoint/model dialects were already supported by the old
/// provider projection. Never infer a gateway's wire behavior from its alias.
fn thinking_format(provider: &ModelProviderProfile) -> Option<&'static str> {
    if provider.api_protocol != "openai-completions" {
        return None;
    }
    let url = reqwest::Url::parse(&provider.base_url).ok()?;
    if url.scheme() != "https" || url.port_or_known_default() != Some(443) {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let host = url.host_str()?;
    if (host == "api.deepseek.com"
        && matches!(path, "" | "/v1")
        && matches!(
            provider.model.as_str(),
            "deepseek-chat" | "deepseek-flash" | "deepseek-v4-pro"
        ))
        || (host == "www.micuapi.ai" && path == "/v1" && provider.model == "deepseek-v4.1-flash")
    {
        return Some("deepseek");
    }
    if (matches!(
        host,
        "dashscope.aliyuncs.com" | "dashscope-intl.aliyuncs.com" | "dashscope-us.aliyuncs.com"
    ) || host.ends_with(".maas.aliyuncs.com"))
        && matches!(
            provider.model.as_str(),
            "deepseek-v3.1"
                | "deepseek-v3.2"
                | "deepseek-v3.2-exp"
                | "deepseek-v4.1-flash"
                | "deepseek-v4-flash"
                | "deepseek-v4-pro"
                | "deepseek-v4-flash-0731"
                | "deepseek-v4-pro-0813"
        )
    {
        return Some("qwen");
    }
    None
}
fn project(provider: &ModelProviderProfile, secrets: &BTreeMap<String, String>) -> Option<Value> {
    if !provider.enabled
        || !matches!(
            provider.api_protocol.as_str(),
            "openai-completions" | "openai-responses" | "anthropic-messages"
        )
    {
        return None;
    }
    let id = native_id(&provider.provider_id);
    let reference = if provider.credential_source == "local_file" {
        format!(
            "SKERRY_IMPORTED_{}",
            id.strip_prefix("skerry-")
                .unwrap_or(&id)
                .replace('-', "_")
                .to_ascii_uppercase()
        )
    } else {
        provider.api_key_env.clone()
    };
    let secret = if provider.credential_source == "local_file" {
        secrets
            .get(&provider.provider_id)
            .filter(|key| !key.is_empty())
            .cloned()
    } else {
        None
    };
    let mut model = json!({"id":provider.model,"name":provider.model});
    if let Some(value) = provider.context_window {
        model["contextWindow"] = json!(value);
    }
    if let Some(value) = provider.max_output_tokens {
        model["maxTokens"] = json!(value);
    }
    let mut profile = json!({"displayName":provider.display_name,"api":provider.api_protocol,"baseURL":provider.base_url,"apiKeyEnv":reference});
    let format = thinking_format(provider);
    // Preserve only the previously declared policy; auto keeps native defaults.
    if provider.reasoning_policy == "off" {
        profile["reasoning"] = json!("off");
        if let Some(format) = format {
            // false would turn off the capability and suppress the vendor's
            // explicit thinking-disable field in pi-ai's OpenAI adapter.
            model["reasoningEfforts"] = json!({"off":null,"high":"high"});
            profile["compat"] = json!({"thinkingFormat":format,"supportsDeveloperRole":false,"maxTokensField":"max_tokens"});
        } else {
            model["reasoningEfforts"] = json!(false);
        }
    } else if provider.reasoning_policy != "auto" {
        let level = &provider.reasoning_policy;
        model["reasoningEfforts"] = json!({level:level});
        profile["reasoning"] = json!(level);
        if let Some(format) = format {
            profile["compat"] = json!({"thinkingFormat":format,"supportsDeveloperRole":false,"supportsReasoningEffort":true,"maxTokensField":"max_tokens"});
        }
    } else if format == Some("deepseek") {
        // Preserve the exact route's pre-existing max-token wire spelling.
        profile["compat"] = json!({"maxTokensField":"max_tokens"});
    }
    profile["models"] = json!([model]);
    Some(json!({"id":id,"legacy_id":provider.provider_id,"secret":secret,"profile":profile}))
}

pub fn prepare_native_model_import(
    store: &BookWikiStore,
    data_dir: &Path,
) -> Result<Option<PathBuf>, SkerryError> {
    let directory = data_dir.join("dsh");
    private_directory(&directory)?;
    let completed = directory.join("model-import.done.json");
    if regular_file(&completed)? {
        return Ok(None);
    }
    let credentials = data_dir.join("model-credentials.json");
    let secrets = if regular_file(&credentials)? {
        let bytes = zeroize::Zeroizing::new(std::fs::read(&credentials)?);
        serde_json::from_slice::<BTreeMap<String, String>>(&bytes)
            .map_err(|_| invalid("本地模型凭据文件损坏，已保留原文件，请先检查"))?
    } else {
        BTreeMap::new()
    };
    let mut providers = Vec::new();
    let mut skipped = Vec::new();
    let mut warnings = Vec::new();
    for provider in store.list_model_provider_profiles()? {
        match project(&provider, &secrets) {
            Some(value) => {
                if provider.credential_source == "local_file" && value["secret"].is_null() {
                    warnings.push(json!({"provider_id":provider.provider_id,"reason":"missing_local_credential"}));
                }
                providers.push(value);
            }
            None if provider.enabled => skipped
                .push(json!({"provider_id":provider.provider_id,"reason":"unsupported_protocol"})),
            None => {}
        }
    }
    if providers.is_empty() && skipped.is_empty() {
        return Ok(None);
    }
    let source = directory.join("model-import.private.json");
    write_private(
        &source,
        &serde_json::to_vec(&json!({"providers":providers,"skipped":skipped,"warnings":warnings}))
            .map_err(|e| SkerryError::Internal(e.to_string()))?,
    )?;
    let plugin = directory.join("native-model-import.mjs");
    write_private(
        &plugin,
        include_bytes!("../../plugins/skerry-native-model-import.mjs"),
    )?;
    let patch = directory.join("model-import.patch.json");
    write_private(&patch,&serde_json::to_vec(&json!([{"insert":[{"id":"skerry-native-model-import","name":plugin,"config":{"source":source,"completed":completed}}]}])).map_err(|e|SkerryError::Internal(e.to_string()))?)?;
    Ok(Some(patch))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn provider() -> ModelProviderProfile {
        ModelProviderProfile {
            provider_id: "fixture-provider".into(),
            display_name: "Fixture".into(),
            api_protocol: "openai-completions".into(),
            base_url: "http://127.0.0.1:19992/v1".into(),
            model: "fictional".into(),
            credential_source: "local_file".into(),
            api_key_env: String::new(),
            api_key_configured: true,
            enabled: true,
            context_window: Some(32768),
            max_output_tokens: Some(2048),
            reasoning_policy: "auto".into(),
            revision: 1,
            updated_at: String::new(),
        }
    }
    #[test]
    fn test_import_projection_preserves_protocol_and_known_capabilities() {
        let provider = provider();
        let result = project(
            &provider,
            &BTreeMap::from([("fixture-provider".into(), "fictional-secret".into())]),
        )
        .unwrap();
        assert_eq!(result["profile"]["api"], "openai-completions");
        assert_eq!(result["profile"]["models"][0]["contextWindow"], 32768);
        assert_eq!(result["secret"], "fictional-secret");
        assert_eq!(
            result["profile"]["apiKeyEnv"],
            "SKERRY_IMPORTED_FIXTURE_PROVIDER"
        );
        let mut unknown = provider;
        unknown.api_protocol = "unrecognized".into();
        assert!(project(&unknown, &BTreeMap::new()).is_none());
    }
    #[test]
    fn test_env_import_does_not_copy_or_invent_a_secret_or_unknown_capacity() {
        let mut provider = provider();
        provider.api_protocol = "anthropic-messages".into();
        provider.credential_source = "environment".into();
        provider.api_key_env = "EXISTING_KEY".into();
        provider.context_window = None;
        provider.max_output_tokens = None;
        let result = project(&provider, &BTreeMap::new()).unwrap();
        assert!(result["secret"].is_null());
        assert_eq!(result["profile"]["apiKeyEnv"], "EXISTING_KEY");
        assert!(result["profile"]["models"][0]
            .get("contextWindow")
            .is_none());
    }
    #[test]
    fn test_route_identity_cannot_alias_case_dots_underscores_or_long_ids() {
        let ids = [
            "a_b",
            "a.b",
            "a-b",
            "A-B",
            "-a-b-",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ];
        let mapped = ids
            .iter()
            .map(|id| native_id(id))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(mapped.len(), ids.len());
        assert!(mapped.iter().all(|id| id.len() <= 64));
        assert_eq!(native_id("a-b"), "skerry-a-b");
    }
    #[test]
    fn test_explicit_reasoning_policy_preserved_without_model_alias_inference() {
        let mut p = provider();
        p.model = "deepseek-v4-pro".into();
        assert!(
            project(&p, &BTreeMap::new()).unwrap()["profile"]["models"][0]
                .get("reasoningEfforts")
                .is_none()
        );
        p.reasoning_policy = "high".into();
        let declared = project(&p, &BTreeMap::new()).unwrap();
        assert_eq!(declared["profile"]["reasoning"], "high");
        assert_eq!(
            declared["profile"]["models"][0]["reasoningEfforts"],
            json!({"high":"high"})
        );
        assert!(declared["profile"].get("compat").is_none());
        p.base_url = "https://api.deepseek.com/v1".into();
        p.reasoning_policy = "off".into();
        let hybrid = project(&p, &BTreeMap::new()).unwrap();
        assert_eq!(hybrid["profile"]["reasoning"], "off");
        assert_eq!(hybrid["profile"]["compat"]["thinkingFormat"], "deepseek");
        assert_eq!(
            hybrid["profile"]["models"][0]["reasoningEfforts"],
            json!({"off":null,"high":"high"})
        );
        p.base_url = "https://dashscope.aliyuncs.com/compatible-mode/v1".into();
        let qwen = project(&p, &BTreeMap::new()).unwrap();
        assert_eq!(qwen["profile"]["compat"]["thinkingFormat"], "qwen");
    }
    #[cfg(unix)]
    #[test]
    fn test_import_refuses_symlink_directories_and_private_credential_sources() {
        use crate::infra::sqlite_store::SqliteStore;
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let db = BookWikiStore::new(Arc::new(
            SqliteStore::new(&dir.path().join("test.db")).unwrap(),
        ));
        let target = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(target.path(), dir.path().join("dsh")).unwrap();
        assert!(prepare_native_model_import(&db, dir.path()).is_err());
        std::fs::remove_file(dir.path().join("dsh")).unwrap();
        let secret = target.path().join("secret");
        std::fs::write(&secret, "{}").unwrap();
        std::os::unix::fs::symlink(&secret, dir.path().join("model-credentials.json")).unwrap();
        assert!(prepare_native_model_import(&db, dir.path()).is_err());
        assert_eq!(std::fs::read_to_string(secret).unwrap(), "{}");
    }
}
