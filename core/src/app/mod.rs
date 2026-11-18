//! Use cases: orchestrate ports and domain functions.

pub mod abandon_run;
pub mod check_drift;
pub mod discover_clones;
pub mod housekeeping;
pub mod ingest_review;
pub mod list_runs;
pub mod load_review;
pub mod lookup_pr;
pub mod open_in_editor;
pub mod personal_modes;
pub mod personal_roles;
pub mod post_review;
pub mod preview_prompt;
pub mod preview_review;
pub mod restart_run;
pub(crate) mod review_context;
pub mod review_options;
pub mod runs;
pub mod settings;
pub mod start_review;
pub mod sync_inbox;
pub mod trial_launch;
pub mod update_compose;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use crate::domain::compose::Drift;
use crate::domain::config::Config;
use crate::domain::inbox::{InboxSnapshot, PrDetails};
use crate::domain::pr::RunId;
use crate::domain::run::DataLayout;
use crate::ports::clock::Clock;
use crate::ports::editor::EditorLauncher;
use crate::ports::git_host::GitHost;
use crate::ports::notifier::Notifier;
use crate::ports::role_catalog::RoleCatalog;
use crate::ports::run_files::RunFiles;
use crate::ports::run_ids::RunIds;
use crate::ports::store::Store;
use crate::ports::terminal::TerminalLauncher;
use crate::ports::ticket_source::TicketSource;
use crate::ports::vcs::Vcs;

/// Everything a use case may touch; assembled once in the composition root.
pub struct Deps {
    pub git_host: Arc<dyn GitHost>,
    pub vcs: Arc<dyn Vcs>,
    pub terminal: Arc<dyn TerminalLauncher>,
    pub editor: Arc<dyn EditorLauncher>,
    pub run_files: Arc<dyn RunFiles>,
    pub roles: Arc<dyn RoleCatalog>,
    pub store: Arc<dyn Store>,
    pub clock: Arc<dyn Clock>,
    pub run_ids: Arc<dyn RunIds>,
    pub notifier: Arc<dyn Notifier>,
    pub tickets: Arc<dyn TicketSource>,
    pub layout: DataLayout,
    pub config: Config,
    /// Serializes read-modify-write cycles on stored documents.
    pub state_lock: Mutex<()>,
    /// What the last poll returned; review state itself is never stored on disk.
    pub inbox_cache: Mutex<Option<InboxSnapshot>>,
    /// Details by pull request id; reloaded only when a head changes.
    pub details_cache: Mutex<BTreeMap<String, PrDetails>>,
    /// How far each run's pull request has moved, as of the last check; the host stays the truth.
    pub drift_cache: Mutex<HashMap<RunId, Drift>>,
}
