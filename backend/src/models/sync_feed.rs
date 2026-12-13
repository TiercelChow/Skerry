use crate::models::sync::{SyncEntityChange, SyncIdentity};
use serde::{Deserialize, Serialize};
pub const TASK_TEXT_SCOPE: &str = "tasks-text-v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncSubscriptions {
    pub tasks: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncHandshakeRequest {
    pub protocol: u32,
    pub device_id: String,
    pub client_schema: u32,
    pub known_identity: Option<SyncIdentity>,
    pub subscriptions: SyncSubscriptions,
}
#[derive(Serialize)]
pub struct SyncHandshakeResponse {
    pub protocol: u32,
    pub instance_id: String,
    pub identity: SyncIdentity,
    pub scope_version: String,
    pub capabilities: Vec<String>,
    pub max_page_bytes: usize,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncSession {
    pub identity: SyncIdentity,
    pub device_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncPullRequest {
    pub identity: SyncIdentity,
    pub device_id: String,
    pub cursor: String,
    #[serde(default)]
    pub ack_cursor: Option<String>,
    pub limit: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncReceiptRequest {
    pub identity: SyncIdentity,
    pub device_id: String,
    pub operation_ids: Vec<String>,
    #[serde(default)]
    pub include_failures: bool,
}
#[derive(Serialize)]
pub struct SyncBootstrapSummary {
    pub identity: SyncIdentity,
    pub scope_version: String,
    pub bootstrap_id: String,
    pub cursor: String,
    pub record_count: usize,
    pub chunk_count: usize,
    pub byte_count: usize,
    pub snapshot_sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncPageQuery {
    pub dataset_id: String,
    pub generation: String,
    pub device_id: String,
    pub page: usize,
}
#[derive(Serialize)]
pub struct SyncBootstrapPage {
    pub identity: SyncIdentity,
    pub scope_version: String,
    pub bootstrap_id: String,
    pub cursor: String,
    pub page_index: usize,
    pub chunk_count: usize,
    pub next_page: Option<usize>,
    pub fragment: String,
    pub fragment_sha256: String,
    pub snapshot_sha256: String,
}
#[derive(Serialize, Deserialize)]
pub struct SyncFeedTransaction {
    pub server_seq: String,
    pub transaction_id: String,
    pub operation_id: String,
    pub aggregate_id: String,
    pub changes: Vec<SyncEntityChange>,
}
#[derive(Serialize)]
pub struct SyncPullResponse {
    pub identity: SyncIdentity,
    pub scope_version: String,
    pub transactions: Vec<SyncFeedTransaction>,
    pub next_cursor: String,
    pub has_more: bool,
}
