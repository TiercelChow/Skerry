use crate::{
    core::native_skills::{NativeSkillDetail, SaveNativeSkillRequest},
    error::SkerryError,
    AppContext,
};
use axum::{
    extract::{Multipart, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn list(State(ctx): State<Arc<AppContext>>) -> Result<Json<Value>, SkerryError> {
    Ok(Json(
        json!({"skills":ctx.native_skills.list()?,"root":ctx.native_skills.root()}),
    ))
}
pub async fn get(
    State(ctx): State<Arc<AppContext>>,
    Path(slug): Path<String>,
) -> Result<Json<NativeSkillDetail>, SkerryError> {
    Ok(Json(ctx.native_skills.detail(&slug)?))
}
pub async fn save(
    State(ctx): State<Arc<AppContext>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(request): Json<SaveNativeSkillRequest>,
) -> Result<Json<NativeSkillDetail>, SkerryError> {
    super::native_dsh::local_mutation(&headers)?;
    Ok(Json(ctx.native_skills.save(&slug, request)?))
}
pub async fn import(
    State(ctx): State<Arc<AppContext>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<NativeSkillDetail>, SkerryError> {
    super::native_dsh::local_mutation(&headers)?;
    let mut bytes = None;
    let mut slug = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| SkerryError::KnowledgeValidation(e.to_string()))?
    {
        match field.name() {
            Some("archive") | Some("file") => {
                if bytes.is_some() {
                    return Err(SkerryError::KnowledgeValidation(
                        "Only one archive is accepted".into(),
                    ));
                }
                bytes = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|e| SkerryError::KnowledgeValidation(e.to_string()))?,
                );
            }
            Some("slug") => {
                slug = Some(
                    field
                        .text()
                        .await
                        .map_err(|e| SkerryError::KnowledgeValidation(e.to_string()))?,
                )
            }
            _ => {
                return Err(SkerryError::KnowledgeValidation(
                    "Unknown import field".into(),
                ))
            }
        }
    }
    let bytes = bytes.ok_or_else(|| SkerryError::KnowledgeValidation("Missing archive".into()))?;
    Ok(Json(
        ctx.native_skills.import_archive(&bytes, slug.as_deref())?,
    ))
}
pub async fn export(
    State(ctx): State<Arc<AppContext>>,
    Path(slug): Path<String>,
) -> Result<Response, SkerryError> {
    let bytes = ctx.native_skills.export_archive(&slug)?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{slug}.zip\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollbackRequest {
    pub revision: String,
}
pub async fn rollback(
    State(ctx): State<Arc<AppContext>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(request): Json<RollbackRequest>,
) -> Result<Json<NativeSkillDetail>, SkerryError> {
    super::native_dsh::local_mutation(&headers)?;
    Ok(Json(ctx.native_skills.rollback(&slug, &request.revision)?))
}
