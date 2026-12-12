//! Versioned command boundary; not yet advertised as a complete sync capability.
use crate::error::SkerryError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub(crate) fn decode_sync_json<T: serde::de::DeserializeOwned>(
    raw: &[u8],
    limit: usize,
) -> Result<T, SkerryError> {
    if raw.len() > limit {
        return Err(failure("LIMIT_EXCEEDED", "同步请求超过上限"));
    }
    let strict: strict_json::StrictValue =
        serde_json::from_slice(raw).map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
    serde_json::from_value(strict.0).map_err(|e| failure("VALIDATION_FAILED", e.to_string()))
}

pub fn failure(code: &'static str, detail: impl Into<String>) -> SkerryError {
    SkerryError::SyncProtocol {
        code,
        detail: detail.into(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncIdentity {
    pub dataset_id: String,
    pub generation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum SyncBase {
    Revision { server_revision: u64 },
    Operation { operation_id: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncCommand {
    pub operation_id: String,
    pub kind: String,
    pub entity_id: String,
    pub aggregate_id: String,
    pub base: Option<SyncBase>,
    pub depends_on: Vec<String>,
    pub preconditions: Value,
    pub patch: Value,
    pub client_time: String,
}

impl SyncCommand {
    pub fn decode(raw: &str) -> Result<Self, SkerryError> {
        if raw.len() > 1024 * 1024 {
            return Err(failure("LIMIT_EXCEEDED", "命令超过 1 MiB 基础协议上限"));
        }
        let strict: strict_json::StrictValue =
            serde_json::from_str(raw).map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
        if strict.0.get("base").is_none() {
            return Err(failure("VALIDATION_FAILED", "缺少基线字段"));
        }
        let command: Self = serde_json::from_value(strict.0)
            .map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
        command.validate()?;
        Ok(command)
    }
    pub fn validate(&self) -> Result<(), SkerryError> {
        validate_uuid(&self.operation_id)?;
        const KINDS: &[&str] = &[
            "memo.create",
            "memo.update",
            "memo.delete",
            "task.create",
            "task.update",
            "task.set_status",
            "task.move",
            "task.archive",
            "task.delete",
            "task.add_subtask",
            "task.add_progress",
            "attachment.attach",
            "attachment.detach",
            "reader.book.update",
            "reader.book.remove",
            "reader.bookmark.create",
            "reader.bookmark.update",
            "reader.bookmark.delete",
            "reader.position.record",
        ];
        if !KINDS.contains(&self.kind.as_str())
            || self.entity_id.trim().is_empty()
            || self.entity_id.len() > 512
            || self.aggregate_id.trim().is_empty()
            || self.aggregate_id.len() > 512
            || !self.preconditions.is_object()
            || !self.patch.is_object()
            || self.depends_on.len() > 100
        {
            return Err(failure("VALIDATION_FAILED", "命令类型、实体或字段格式无效"));
        }
        chrono::DateTime::parse_from_rfc3339(&self.client_time)
            .map_err(|_| failure("VALIDATION_FAILED", "记录时间无效"))?;
        let mut seen = std::collections::HashSet::new();
        for dependency in &self.depends_on {
            validate_uuid(dependency)?;
            if dependency == &self.operation_id || !seen.insert(dependency) {
                return Err(failure("VALIDATION_FAILED", "操作依赖重复或自循环"));
            }
        }
        match &self.base {
            Some(SyncBase::Revision { server_revision })
                if *server_revision == 0 || *server_revision > 9_007_199_254_740_991 =>
            {
                return Err(failure("VALIDATION_FAILED", "服务器版本无效"))
            }
            Some(SyncBase::Operation { operation_id }) => {
                validate_uuid(operation_id)?;
                if !self.depends_on.contains(operation_id) {
                    return Err(failure("VALIDATION_FAILED", "基线操作必须声明为依赖"));
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn request_hash(&self) -> Result<String, SkerryError> {
        self.validate()?;
        let canonical = serde_json_canonicalizer::to_vec(self)
            .map_err(|e| failure("VALIDATION_FAILED", e.to_string()))?;
        if canonical.len() > 1024 * 1024 {
            return Err(failure("LIMIT_EXCEEDED", "命令超过 1 MiB 基础协议上限"));
        }
        Ok(hex::encode(Sha256::digest(canonical)))
    }
    pub fn canonical_patch(&self) -> Result<String, SkerryError> {
        serde_json_canonicalizer::to_string(&self.patch)
            .map_err(|e| failure("VALIDATION_FAILED", e.to_string()))
    }
}

pub fn validate_uuid(value: &str) -> Result<(), SkerryError> {
    let id = uuid::Uuid::parse_str(value)
        .map_err(|_| failure("VALIDATION_FAILED", "操作、设备或身份 UUID 无效"))?;
    if id.is_nil() || id.to_string() != value {
        return Err(failure(
            "VALIDATION_FAILED",
            "UUID 必须使用规范的小写形式且不能全零",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncEntityChange {
    pub kind: String,
    pub entity_id: String,
    pub revision: i64,
    pub deleted: bool,
    pub payload: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncReceipt {
    pub operation_id: String,
    pub status: String,
    pub server_seq: String,
    pub server_revision: i64,
    pub transaction_id: String,
    pub canonical_changes: Vec<SyncEntityChange>,
    pub result: Value,
}

// serde_json::Value normally accepts duplicate map keys. Reject them recursively
// before deriving the command, including inside patch and preconditions.
mod strict_json {
    use serde::{
        de::{self, MapAccess, SeqAccess, Visitor},
        Deserialize, Deserializer,
    };
    use serde_json::{Map, Number, Value};
    use std::fmt;
    pub(super) struct StrictValue(pub Value);
    impl<'de> Deserialize<'de> for StrictValue {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            d.deserialize_any(StrictVisitor)
        }
    }
    struct StrictVisitor;
    impl<'de> Visitor<'de> for StrictVisitor {
        type Value = StrictValue;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("JSON without duplicate keys")
        }
        fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
            Ok(StrictValue(Value::Bool(v)))
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            if v.unsigned_abs() > 9_007_199_254_740_991 {
                return Err(E::custom("large integer must be a string"));
            }
            Ok(StrictValue(Value::Number(v.into())))
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            if v > 9_007_199_254_740_991 {
                return Err(E::custom("large integer must be a string"));
            }
            Ok(StrictValue(Value::Number(v.into())))
        }
        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
            Number::from_f64(v)
                .map(|n| StrictValue(Value::Number(n)))
                .ok_or_else(|| E::custom("invalid number"))
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(StrictValue(Value::String(v.into())))
        }
        fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(StrictValue(Value::String(v)))
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(StrictValue(Value::Null))
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut values = Vec::new();
            while let Some(v) = a.next_element::<StrictValue>()? {
                values.push(v.0);
            }
            Ok(StrictValue(Value::Array(values)))
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut values = Map::new();
            while let Some(key) = a.next_key::<String>()? {
                if values.contains_key(&key) {
                    return Err(de::Error::custom(format!("duplicate key: {key}")));
                }
                values.insert(key, a.next_value::<StrictValue>()?.0);
            }
            Ok(StrictValue(Value::Object(values)))
        }
    }
}
