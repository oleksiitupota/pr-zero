//! The one error shape that crosses the IPC boundary.

use pr_zero_core::app::check_drift::CheckDriftError;
use pr_zero_core::app::discover_clones::DiscoverError;
use pr_zero_core::app::ingest_review::IngestError;
use pr_zero_core::app::load_review::LoadReviewError;
use pr_zero_core::app::lookup_pr::LookupError;
use pr_zero_core::app::open_in_editor::OpenInEditorError;
use pr_zero_core::app::personal_roles::PersonalRoleError;
use pr_zero_core::app::post_review::PostReviewError;
use pr_zero_core::app::review_options::ReviewOptionsError;
use pr_zero_core::app::runs::StateError;
use pr_zero_core::app::settings::UpdateSettingsError;
use pr_zero_core::app::start_review::StartReviewError;
use pr_zero_core::app::sync_inbox::InboxError;
use pr_zero_core::app::update_compose::UpdateComposeError;
use pr_zero_core::domain::compose::ComposeError;
use pr_zero_core::domain::pr::RunId;
use pr_zero_core::ports::git_host::GitHostError;
use pr_zero_core::ports::role_catalog::RoleCatalogError;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    InvalidUrl,
    NotFound,
    Unauthorized,
    SsoRequired,
    HostFailed,
    NoClone,
    /// No editor is chosen and none of the well-known ones is installed.
    NoEditor,
    /// The checkout of a run was already cleaned up.
    CodeGone,
    ActiveRunExists,
    PrepareFailed,
    /// The host refused the review itself.
    Rejected,
    PendingReviewExists,
    /// The pull request moved between the last look and the click on "post".
    PrChanged,
    /// The agent rewrote its output after the human's decisions.
    OutputChanged,
    VerdictNotAllowed,
    EmptySummary,
    /// What was typed is not a repository or an owner.
    BadRepository,
    /// The severity levels cannot be saved; the message says why.
    BadSeverityLevels,
    /// The Jira values cannot be saved; the message says which one.
    BadJiraSettings,
    InvalidInput,
    Internal,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub kind: ErrorKind,
    /// Technical detail in English; the UI shows its own text for the kind.
    pub message: String,
    pub retryable: bool,
    /// The run the error is about, when there is one.
    pub run_id: Option<RunId>,
    /// The organization to authorize single sign-on for, when the host named one.
    pub organization: Option<String>,
}

impl AppError {
    fn new(kind: ErrorKind, message: impl ToString) -> Self {
        Self {
            kind,
            message: message.to_string(),
            retryable: matches!(kind, ErrorKind::HostFailed | ErrorKind::PrepareFailed),
            run_id: None,
            organization: None,
        }
    }

    pub fn internal(message: impl ToString) -> Self {
        Self::new(ErrorKind::Internal, message)
    }

    pub fn invalid_input(message: impl ToString) -> Self {
        Self::new(ErrorKind::InvalidInput, message)
    }
}

impl From<GitHostError> for AppError {
    fn from(error: GitHostError) -> Self {
        let kind = match error {
            GitHostError::NotFound => ErrorKind::NotFound,
            GitHostError::Unauthorized => ErrorKind::Unauthorized,
            GitHostError::SsoRequired { .. } => ErrorKind::SsoRequired,
            GitHostError::Rejected(_) => ErrorKind::Rejected,
            GitHostError::Failed(_) => ErrorKind::HostFailed,
        };
        let organization = match &error {
            GitHostError::SsoRequired { organization } => organization.clone(),
            _ => None,
        };
        Self {
            organization,
            ..Self::new(kind, error)
        }
    }
}

impl From<StateError> for AppError {
    fn from(error: StateError) -> Self {
        let kind = match error {
            StateError::UnknownRun | StateError::NotReady | StateError::Transition(_) => {
                ErrorKind::InvalidInput
            }
            StateError::Store(_) | StateError::Corrupt(_) => ErrorKind::Internal,
        };
        Self::new(kind, error)
    }
}

impl From<UpdateSettingsError> for AppError {
    fn from(error: UpdateSettingsError) -> Self {
        match error {
            UpdateSettingsError::State(state) => state.into(),
            UpdateSettingsError::SeverityLevels(levels) => {
                Self::new(ErrorKind::BadSeverityLevels, levels)
            }
            UpdateSettingsError::Jira(jira) => Self::new(ErrorKind::BadJiraSettings, jira),
        }
    }
}

impl From<LookupError> for AppError {
    fn from(error: LookupError) -> Self {
        match error {
            LookupError::Url(url) => Self::new(ErrorKind::InvalidUrl, url),
            LookupError::GitHost(host) => host.into(),
            LookupError::State(state) => state.into(),
        }
    }
}

impl From<StartReviewError> for AppError {
    fn from(error: StartReviewError) -> Self {
        let message = error.to_string();
        match error {
            StartReviewError::ActiveRunExists(run) => Self {
                run_id: Some(run),
                ..Self::new(ErrorKind::ActiveRunExists, message)
            },
            StartReviewError::PrepareFailed { run, .. } => Self {
                run_id: Some(run),
                ..Self::new(ErrorKind::PrepareFailed, message)
            },
            StartReviewError::NoClone => Self::new(ErrorKind::NoClone, message),
            StartReviewError::NoRoles | StartReviewError::BadModel(_) => {
                Self::new(ErrorKind::InvalidInput, message)
            }
            StartReviewError::GitHost(host) => host.into(),
            StartReviewError::State(state) => state.into(),
            StartReviewError::NoAgent | StartReviewError::PreviewFailed(_) => {
                Self::internal(message)
            }
        }
    }
}

impl From<OpenInEditorError> for AppError {
    fn from(error: OpenInEditorError) -> Self {
        match error {
            OpenInEditorError::State(state) => state.into(),
            OpenInEditorError::NoEditor => Self::new(ErrorKind::NoEditor, error),
            OpenInEditorError::CodeGone => Self::new(ErrorKind::CodeGone, error),
            OpenInEditorError::NoClone => Self::new(ErrorKind::NoClone, error),
            OpenInEditorError::Failed(_) => Self::internal(error),
        }
    }
}

impl From<LoadReviewError> for AppError {
    fn from(error: LoadReviewError) -> Self {
        match error {
            LoadReviewError::State(state) => state.into(),
            LoadReviewError::Failed(_) => Self::internal(error),
        }
    }
}

impl From<RoleCatalogError> for AppError {
    fn from(error: RoleCatalogError) -> Self {
        Self::internal(error)
    }
}

impl From<PersonalRoleError> for AppError {
    fn from(error: PersonalRoleError) -> Self {
        match error {
            PersonalRoleError::UnknownRole
            | PersonalRoleError::BadFile(_)
            | PersonalRoleError::IdTaken(_)
            | PersonalRoleError::TooLarge => Self::new(ErrorKind::InvalidInput, error),
            PersonalRoleError::Catalog(_) => Self::internal(error),
        }
    }
}

impl From<IngestError> for AppError {
    fn from(error: IngestError) -> Self {
        match error {
            IngestError::State(state) => state.into(),
            IngestError::RunFiles(_) => Self::internal(error),
        }
    }
}

impl From<PostReviewError> for AppError {
    fn from(error: PostReviewError) -> Self {
        let message = error.to_string();
        match error {
            PostReviewError::State(state) => state.into(),
            PostReviewError::Load(load) => load.into(),
            PostReviewError::GitHost(host) => host.into(),
            PostReviewError::PendingReviewExists => {
                Self::new(ErrorKind::PendingReviewExists, message)
            }
            PostReviewError::PrChanged => Self::new(ErrorKind::PrChanged, message),
            PostReviewError::Compose(compose) => compose.into(),
        }
    }
}

impl From<ComposeError> for AppError {
    fn from(error: ComposeError) -> Self {
        let kind = match error {
            ComposeError::VerdictNotAllowed => ErrorKind::VerdictNotAllowed,
            ComposeError::EmptySummary => ErrorKind::EmptySummary,
            ComposeError::OutputChanged => ErrorKind::OutputChanged,
        };
        Self::new(kind, error)
    }
}

impl From<UpdateComposeError> for AppError {
    fn from(error: UpdateComposeError) -> Self {
        let message = error.to_string();
        match error {
            UpdateComposeError::State(state) => state.into(),
            UpdateComposeError::Compose(compose) => compose.into(),
            UpdateComposeError::Failed(_) => Self::new(ErrorKind::Internal, message),
        }
    }
}

impl From<DiscoverError> for AppError {
    fn from(error: DiscoverError) -> Self {
        let message = error.to_string();
        match error {
            DiscoverError::State(state) => state.into(),
            DiscoverError::NoFolder => Self::invalid_input(message),
            DiscoverError::Failed(_) => Self::new(ErrorKind::PrepareFailed, message),
        }
    }
}

impl From<CheckDriftError> for AppError {
    fn from(error: CheckDriftError) -> Self {
        match error {
            CheckDriftError::State(state) => state.into(),
            CheckDriftError::GitHost(host) => host.into(),
        }
    }
}

impl From<ReviewOptionsError> for AppError {
    fn from(error: ReviewOptionsError) -> Self {
        let message = error.to_string();
        match error {
            ReviewOptionsError::NoClone => Self::new(ErrorKind::NoClone, message),
            ReviewOptionsError::GitHost(host) => host.into(),
            ReviewOptionsError::State(state) => state.into(),
            ReviewOptionsError::Failed(_) => Self::new(ErrorKind::PrepareFailed, message),
        }
    }
}

impl From<InboxError> for AppError {
    fn from(error: InboxError) -> Self {
        let message = error.to_string();
        match error {
            InboxError::GitHost(host) => host.into(),
            InboxError::State(state) => state.into(),
            InboxError::UnknownPullRequest => Self::invalid_input(message),
            InboxError::BadRepository => Self::new(ErrorKind::BadRepository, message),
        }
    }
}
