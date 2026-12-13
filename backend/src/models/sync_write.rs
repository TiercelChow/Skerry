use crate::models::sync::{SyncCommand, SyncIdentity, SyncReceipt};
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncPushRequest {
    pub protocol: u32,
    pub identity: SyncIdentity,
    pub device_id: String,
    #[serde(default)]
    pub durable_failures: bool,
    pub operations: Vec<SyncCommand>,
}
#[derive(Serialize)]
pub struct SyncPushResult {
    pub operation_id: String,
    pub status: String,
    pub receipt: Option<SyncReceipt>,
    pub error_code: Option<String>,
    pub message: Option<String>,
}
#[derive(Serialize)]
pub struct SyncPushResponse {
    pub identity: SyncIdentity,
    pub results: Vec<SyncPushResult>,
}
