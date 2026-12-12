use super::*;
use crate::{
    infra::timeline_images::TimelineImages,
    models::sync::{SyncEntityChange, SyncIdentity},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoPage {
    identity: SyncIdentity,
    device_id: String,
    after: String,
}

pub(super) async fn pull(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<Value>, SkerryError> {
    guard(&headers)?;
    let req = body::<MemoPage>(bytes)?;
    let after = req
        .after
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0 && n.to_string() == req.after)
        .ok_or_else(|| failure("VALIDATION_FAILED", "小记游标无效"))?;
    run(move || read_page(&ctx, req, after)).await
}
fn read_page(ctx: &AppContext, req: MemoPage, after: i64) -> Result<Value, SkerryError> {
    SyncFeedStore::new(ctx.db.clone()).verify_session(&SyncSession {
        identity: req.identity.clone(),
        device_id: req.device_id,
    })?;
    ctx.db.with_connection(|conn| {
        SyncStore::verify_identity(conn, &req.identity)?;
        // Read one extra version to avoid an unnecessary empty final round trip.
        let mut query = conn.prepare(
            "SELECT seq,memo_id,revision,payload FROM sync_memo_versions v
             WHERE seq>?1 AND NOT EXISTS (
                 SELECT 1 FROM sync_memo_versions m
                 WHERE m.memo_id=v.memo_id AND m.revision>v.revision
             ) ORDER BY seq LIMIT 51",
        )?;
        let mut rows = query.query([after])?;
        let mut changes = Vec::new();
        let mut size = 0;
        let mut cursor = after;
        let mut more = false;
        while let Some(row) = rows.next()? {
            let raw: Option<String> = row.get(3)?;
            size += raw.as_ref().map_or(0, String::len);
            if changes.len() == 50 || (!changes.is_empty() && size > 800_000) {
                more = true;
                break;
            }
            cursor = row.get(0)?;
            changes.push(SyncEntityChange {
                kind: "memo".into(),
                entity_id: row.get(1)?,
                revision: row.get(2)?,
                deleted: raw.is_none(),
                payload: serde_json::from_str(raw.as_deref().unwrap_or("null"))
                    .map_err(|e| SkerryError::Internal(e.to_string()))?,
            });
        }
        Ok(json!({
            "identity": req.identity,
            "changes": changes,
            "next_cursor": cursor.to_string(),
            "has_more": more
        }))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PhotoQuery {
    dataset_id: String,
    generation: String,
    device_id: String,
    path: Option<String>,
    thumbnail: Option<bool>,
    sha256: Option<String>,
}
impl PhotoQuery {
    fn check(&self, ctx: &AppContext, headers: &HeaderMap) -> Result<(), SkerryError> {
        guard(headers)?;
        SyncFeedStore::new(ctx.db.clone()).verify_session(&SyncSession {
            identity: SyncIdentity {
                dataset_id: self.dataset_id.clone(),
                generation: self.generation.clone(),
            },
            device_id: self.device_id.clone(),
        })
    }
}
pub(super) async fn upload(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<PhotoQuery>,
    mut multipart: axum::extract::Multipart,
) -> Result<Json<Value>, SkerryError> {
    query.check(&ctx, &headers)?;
    validate_uuid(&id)?;
    let invalid = || failure("VALIDATION_FAILED", "每次必须上传一张原图");
    let field = multipart
        .next_field()
        .await
        .map_err(|_| invalid())?
        .ok_or_else(invalid)?;
    if field.name() != Some("file") {
        return Err(invalid());
    }
    let bytes = field.bytes().await.map_err(|_| invalid())?;
    if multipart
        .next_field()
        .await
        .map_err(|_| invalid())?
        .is_some()
    {
        return Err(invalid());
    }
    publish(&ctx, &id, query, &bytes).await
}

// Some ArkUI-X clients submit a multipart header without a boundary or body.
// Accept standard Base64 on a separate path, with identical authorization and limits.
pub(super) async fn encoded(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<PhotoQuery>,
    bytes: Bytes,
) -> Result<Json<Value>, SkerryError> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    query.check(&ctx, &headers)?;
    validate_uuid(&id)?;
    let decoded = STANDARD
        .decode(bytes)
        .map_err(|_| failure("VALIDATION_FAILED", "原图编码无效"))?;
    publish(&ctx, &id, query, &decoded).await
}

async fn publish(
    ctx: &AppContext,
    id: &str,
    query: PhotoQuery,
    bytes: &[u8],
) -> Result<Json<Value>, SkerryError> {
    if bytes.is_empty() || bytes.len() > 20 * 1024 * 1024 {
        return Err(failure("LIMIT_EXCEEDED", "每张图片需在 20 MB 以内"));
    }
    let digest = hex::encode(Sha256::digest(bytes));
    if query.sha256.as_ref() != Some(&digest) || query.path.is_some() || query.thumbnail.is_some() {
        return Err(failure("VALIDATION_FAILED", "原图校验失败"));
    }
    let path = ctx.memo_manager.images.upload_sync(id, bytes).await?;
    Ok(Json(json!({"path":path,"sha256":digest})))
}
pub(super) async fn download(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    Query(query): Query<PhotoQuery>,
) -> Result<impl axum::response::IntoResponse, SkerryError> {
    query.check(&ctx, &headers)?;
    let path = query
        .path
        .ok_or_else(|| failure("VALIDATION_FAILED", "缺少图片路径"))?;
    if !ctx
        .db
        .with_connection(|c| TimelineImages::referenced(c, &path))?
    {
        return Err(failure("ACCESS_DENIED", "图片未被小记引用"));
    }
    let images = &ctx.memo_manager.images;
    let (bytes, mime) = if query.thumbnail.unwrap_or(false) {
        images.offline_thumbnail(&path).await?
    } else {
        images.original(&path).await?
    };
    Ok((
        [
            ("content-type", mime),
            ("x-skerry-sha256", hex::encode(Sha256::digest(&bytes))),
            ("cache-control", "private, no-store".into()),
        ],
        bytes,
    ))
}
