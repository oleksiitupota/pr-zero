use pr_zero_core::domain::pr::PrRef;
use pr_zero_core::domain::review::Mode;
use serde::{Deserialize, Serialize};
use specta::Type;

use super::error::ErrorKind;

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
