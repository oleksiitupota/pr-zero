use pr_zero_core::domain::pr::PrRef;
use pr_zero_core::domain::review::Mode;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StartReviewRequest {
    pub pr: PrRef,
    pub mode: Mode,
    pub role_ids: Vec<String>,
    /// A local clone path entered in the dialog; omitted when one is already remembered.
    pub clone_path: Option<String>,
}
