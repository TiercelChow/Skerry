use std::sync::Arc;

use axum::{
    extract::{Path, State},
    Json,
};

use crate::error::SkerryError;
use crate::models::wiki_review::TopicReviewStatus;
use crate::AppContext;

pub(super) async fn read(
    State(ctx): State<Arc<AppContext>>,
    Path(base_id): Path<String>,
) -> Result<Json<TopicReviewStatus>, SkerryError> {
    Ok(Json(ctx.book_wiki_service.topic_review_status(&base_id)?))
}
