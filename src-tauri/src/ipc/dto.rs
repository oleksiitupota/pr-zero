use pr_zero_core::app::start_review::StartReviewInput;
use pr_zero_core::domain::pr::{PrRef, Timestamp};
use pr_zero_core::domain::review::Mode;
use pr_zero_core::domain::run::Effort;
use serde::{Deserialize, Serialize};
use specta::Type;

use super::error::{AppError, ErrorKind};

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
    /// The model for this run; omitted for the agent's own default.
    pub model: Option<String>,
    /// Omitted for the agent's own default.
    #[serde(default)]
    pub effort: Effort,
    /// The user's preset the dialog started from, when one was chosen.
    #[serde(default)]
    pub preset: Option<String>,
}

impl From<StartReviewRequest> for StartReviewInput {
    fn from(request: StartReviewRequest) -> Self {
        Self {
            pr: request.pr,
            mode: request.mode,
            role_ids: request.role_ids,
            clone_path: request.clone_path,
            model: request.model,
            effort: request.effort,
            preset: request.preset,
        }
    }
}

/// How the background polling is doing; the window shows it next to the lists.
#[derive(Debug, Clone, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InboxStatus {
    /// When the host last answered a poll.
    pub synced_at: Option<Timestamp>,
    /// Why the latest poll failed; none when it worked.
    pub problem: Option<AppError>,
}

/// One command line tool the app relies on.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

/// What the setup screen shows: tools, the signed-in account, launch at login.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentReport {
    pub git: ToolStatus,
    pub gh: ToolStatus,
    pub claude: ToolStatus,
    /// The GitHub account the app acts as.
    pub account: Option<String>,
    /// Why the account could not be read, when it could not.
    pub account_problem: Option<ErrorKind>,
    pub autostart: bool,
    /// Everything a review needs is in place.
    pub ready: bool,
}
