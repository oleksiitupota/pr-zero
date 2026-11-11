//! Shows exactly what publishing would send, without sending anything.

use super::post_review::{outgoing_for, PostReviewError};
use super::Deps;
use crate::domain::compose::{Drift, OutgoingReview};
use crate::domain::pr::RunId;

/// The same checks as publishing, so a preview that works means the click will too.
pub async fn preview_review(
    deps: &Deps,
    run_id: &RunId,
    seen: Drift,
) -> Result<OutgoingReview, PostReviewError> {
    outgoing_for(deps, run_id, seen).await
}
