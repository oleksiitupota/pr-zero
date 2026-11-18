//! In-memory stand-ins for the ports, for use case tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::app::Deps;
use crate::domain::compose::OutgoingReview;
use crate::domain::config::Config;
use crate::domain::inbox::{InboxSnapshot, PrDetails, ReviewRecord};
use crate::domain::notify_diff::Notification;
use crate::domain::pr::{PrRef, PrState, PullRequest, RunId, Sha, Timestamp};
use crate::domain::related::{SiblingPr, TicketKey};
use crate::domain::rereview::PreviousThread;
use crate::domain::roles::{RoleLayer, RoleSource};
use crate::domain::run::{DataLayout, Launch};
use crate::domain::run_folder::RunFile;
use crate::domain::settings::EditorChoice;
use crate::ports::clock::Clock;
use crate::ports::editor::{EditorError, EditorLauncher};
use crate::ports::git_host::{GitHost, GitHostError, InboxScope, PostedReview};
use crate::ports::notifier::{Notifier, NotifierError};
use crate::ports::role_catalog::{RoleCatalog, RoleCatalogError};
use crate::ports::run_files::{AgentOutput, RunFiles, RunFilesError};
use crate::ports::run_ids::RunIds;
use crate::ports::store::{Store, StoreError};
use crate::ports::terminal::{TerminalError, TerminalLauncher};
use crate::ports::ticket_source::{TicketError, TicketSource};
use crate::ports::vcs::{FetchedPr, FoundClone, RepoFile, Vcs, VcsError};

pub const PATCH: &str = include_str!("../../tests/fixtures/pr-basic.patch");
pub const REVIEW: &str = include_str!("../../tests/fixtures/review-basic.json");
pub const FETCHED_HEAD: &str = "a7a304b0c1";
pub const MERGE_BASE: &str = "9c48aa6000";
pub const BASE_TIP: &str = "base-tip";
/// The commit of an earlier review; the fake clone has it unless told otherwise.
pub const REVIEWED: &str = "reviewed-sha";
pub const SINCE_PATCH: &str = include_str!("../../tests/fixtures/pr-since-review.patch");

pub fn sample_pr() -> PrRef {
    PrRef {
        owner: "acme".into(),
        repo: "web".into(),
        number: 42,
    }
}

pub fn sample_pull_request() -> PullRequest {
    PullRequest {
        pr: sample_pr(),
        title: "Add user delete".into(),
        description: "Adds delete.".into(),
        url: "https://github.com/acme/web/pull/42".into(),
        author: "alice".into(),
        head_sha: Sha::new("stale-head-from-api"),
        head_ref: "feature/delete-user".into(),
        base_ref: "main".into(),
        state: PrState::Open,
        is_draft: false,
        additions: 18,
        deletions: 6,
        changed_files: 7,
        viewer_is_author: false,
        has_pending_review: false,
    }
}

/// Names the step that should fail, to test every failure path of a use case.
#[derive(Default)]
pub struct FailAt(Mutex<Option<&'static str>>);

impl FailAt {
    pub fn set(&self, step: &'static str) {
        *self.0.lock().expect("lock") = Some(step);
    }

    pub fn clear(&self) {
        *self.0.lock().expect("lock") = None;
    }

    fn hits(&self, step: &str) -> bool {
        *self.0.lock().expect("lock") == Some(step)
    }
}

pub struct FakeGitHost {
    pub response: Mutex<Result<PullRequest, GitHostError>>,
    /// Reviews that exist on the host, with the commit they belong to.
    pub reviews: Mutex<Vec<(Sha, PostedReview)>>,
    /// Every review the host was asked to publish, accepted or not.
    pub post_attempts: Mutex<Vec<OutgoingReview>>,
    pub fail_at: FailAt,
    inbox: Mutex<InboxSnapshot>,
    /// My earlier reviews and review threads on the sample pull request.
    pub my_reviews: Mutex<Vec<ReviewRecord>>,
    pub threads: Mutex<Vec<PreviousThread>>,
    /// Details by pull request number, and the numbers each request asked for.
    pub details: Mutex<BTreeMap<u32, PrDetails>>,
    pub details_requests: Mutex<Vec<Vec<u32>>>,
    /// What a search finds, and each search as `owner key`.
    pub search_results: Mutex<Vec<SiblingPr>>,
    pub searches: Mutex<Vec<String>>,
    /// Diffs by pull request page; one that is missing fails.
    pub diffs: Mutex<BTreeMap<String, String>>,
}

impl FakeGitHost {
    pub fn set_inbox(&self, snapshot: InboxSnapshot) {
        *self.inbox.lock().expect("lock") = snapshot;
    }
}

#[derive(Default)]
pub struct FakeNotifier {
    pub sent: Mutex<Vec<Notification>>,
}

impl Notifier for FakeNotifier {
    fn notify(&self, notification: &Notification) -> Result<(), NotifierError> {
        self.sent.lock().expect("lock").push(notification.clone());
        Ok(())
    }
}

#[async_trait]
impl GitHost for FakeGitHost {
    async fn viewer(&self) -> Result<String, GitHostError> {
        Ok("me".to_owned())
    }

    async fn inbox(&self, _scope: &InboxScope) -> Result<InboxSnapshot, GitHostError> {
        if self.fail_at.hits("inbox") {
            return Err(GitHostError::Failed("offline".into()));
        }
        Ok(self.inbox.lock().expect("lock").clone())
    }

    async fn pr_details(&self, prs: &[PrRef]) -> Result<Vec<(PrRef, PrDetails)>, GitHostError> {
        self.details_requests
            .lock()
            .expect("lock")
            .push(prs.iter().map(|pr| pr.number).collect());
        if self.fail_at.hits("details") {
            return Err(GitHostError::Failed("details broke".into()));
        }
        let known = self.details.lock().expect("lock");
        Ok(prs
            .iter()
            .filter_map(|pr| {
                known
                    .get(&pr.number)
                    .map(|found| (pr.clone(), found.clone()))
            })
            .collect())
    }

    async fn pr(&self, _pr: &PrRef) -> Result<PullRequest, GitHostError> {
        self.response.lock().expect("lock").clone()
    }

    async fn my_reviews(&self, _pr: &PrRef) -> Result<Vec<ReviewRecord>, GitHostError> {
        Ok(self.my_reviews.lock().expect("lock").clone())
    }

    async fn my_review_threads(&self, _pr: &PrRef) -> Result<Vec<PreviousThread>, GitHostError> {
        Ok(self.threads.lock().expect("lock").clone())
    }

    async fn my_reviews_on(
        &self,
        _pr: &PrRef,
        commit: &Sha,
    ) -> Result<Vec<PostedReview>, GitHostError> {
        let reviews = self.reviews.lock().expect("lock");
        Ok(reviews
            .iter()
            .filter(|(sha, _)| sha == commit)
            .map(|(_, review)| review.clone())
            .collect())
    }

    async fn post_review(
        &self,
        _pr: &PrRef,
        review: &OutgoingReview,
    ) -> Result<PostedReview, GitHostError> {
        self.post_attempts
            .lock()
            .expect("lock")
            .push(review.clone());
        if self.fail_at.hits("inline") && !review.comments.is_empty() {
            return Err(GitHostError::Rejected("line could not be resolved".into()));
        }
        let mut reviews = self.reviews.lock().expect("lock");
        let posted = PostedReview {
            url: format!(
                "https://github.com/acme/web/pull/42#pullrequestreview-{}",
                reviews.len() + 1
            ),
            body: review.body.clone(),
        };
        reviews.push((review.commit.clone(), posted.clone()));
        // The host stored the review, but the answer never arrived.
        if self.fail_at.hits("answer") {
            return Err(GitHostError::Failed("timed out".into()));
        }
        Ok(posted)
    }

    async fn search_prs(
        &self,
        owner: &str,
        key: &TicketKey,
    ) -> Result<Vec<SiblingPr>, GitHostError> {
        let search = format!("{owner} {}", key.as_str());
        self.searches.lock().expect("lock").push(search);
        if self.fail_at.hits("search") {
            return Err(GitHostError::Failed("search broke".into()));
        }
        Ok(self.search_results.lock().expect("lock").clone())
    }

    async fn pr_diff(&self, pr: &PrRef) -> Result<String, GitHostError> {
        let page = format!("{}#{}", pr.slug(), pr.number);
        let diffs = self.diffs.lock().expect("lock");
        diffs.get(&page).cloned().ok_or(GitHostError::NotFound)
    }
}

#[derive(Default)]
pub struct FakeVcs {
    pub calls: Mutex<Vec<String>>,
    pub fail_at: FailAt,
    /// Folders that exist at the base commit.
    dirs: Mutex<BTreeMap<String, Vec<RepoFile>>>,
    /// Repositories a search of the disk finds.
    pub clones: Mutex<Vec<FoundClone>>,
    /// Single files that exist at the base commit.
    pub files: Mutex<BTreeMap<String, String>>,
    /// What the base branch changed since the merge base; none by default.
    pub base_patch: Mutex<String>,
}

impl FakeVcs {
    pub fn put_dir(&self, dir: &str, files: Vec<RepoFile>) {
        self.dirs
            .lock()
            .expect("lock")
            .insert(dir.to_owned(), files);
    }

    fn record(&self, step: &str, detail: String) -> Result<(), VcsError> {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("{step} {detail}"));
        if self.fail_at.hits(step) {
            return Err(VcsError::Failed(format!("{step} broke")));
        }
        Ok(())
    }
}

#[async_trait]
impl Vcs for FakeVcs {
    async fn find_clones(&self, root: &Path) -> Result<Vec<FoundClone>, VcsError> {
        self.record("find_clones", root.display().to_string())?;
        Ok(self.clones.lock().expect("lock").clone())
    }

    async fn fetch_pr(
        &self,
        clone: &Path,
        pr: &PrRef,
        base_ref: &str,
    ) -> Result<FetchedPr, VcsError> {
        self.record(
            "fetch",
            format!("{} #{} {base_ref}", clone.display(), pr.number),
        )?;
        Ok(FetchedPr {
            head: Sha::new(FETCHED_HEAD),
            base: Sha::new(BASE_TIP),
            merge_base: Sha::new(MERGE_BASE),
        })
    }

    async fn add_worktree(&self, _clone: &Path, at: &Sha, path: &Path) -> Result<(), VcsError> {
        self.record("worktree", format!("{} {}", at.as_str(), path.display()))
    }

    async fn has_commit(&self, _clone: &Path, sha: &Sha) -> Result<bool, VcsError> {
        self.record("has-commit", sha.as_str().to_owned())?;
        Ok(!self.fail_at.hits("commit-gone"))
    }

    async fn diff(&self, _clone: &Path, from: &Sha, to: &Sha) -> Result<String, VcsError> {
        self.record("diff", format!("{}..{}", from.as_str(), to.as_str()))?;
        // Up to the base tip it is the base branch's own changes, failing apart from the others.
        if to.as_str() == BASE_TIP {
            if self.fail_at.hits("base-diff") {
                return Err(VcsError::Failed("shallow clone".into()));
            }
            return Ok(self.base_patch.lock().expect("lock").clone());
        }
        // From the reviewed commit the diff is what changed since; otherwise the whole pull request.
        let text = if from.as_str() == REVIEWED {
            SINCE_PATCH
        } else {
            PATCH
        };
        Ok(text.to_owned())
    }

    async fn read_file_at(
        &self,
        _clone: &Path,
        at: &Sha,
        path: &str,
    ) -> Result<Option<String>, VcsError> {
        self.record("read-file", format!("{} {path}", at.as_str()))?;
        Ok(self.files.lock().expect("lock").get(path).cloned())
    }

    async fn read_dir_at(
        &self,
        _clone: &Path,
        at: &Sha,
        dir: &str,
    ) -> Result<Vec<RepoFile>, VcsError> {
        self.record("read-dir", format!("{} {dir}", at.as_str()))?;
        Ok(self
            .dirs
            .lock()
            .expect("lock")
            .get(dir)
            .cloned()
            .unwrap_or_default())
    }

    async fn list_dirs_at(
        &self,
        _clone: &Path,
        _at: &Sha,
        dir: &str,
    ) -> Result<Vec<String>, VcsError> {
        // A folder is known by the files recorded somewhere below it.
        let prefix = format!("{dir}/");
        let mut names: Vec<String> = Vec::new();
        for known in self.dirs.lock().expect("lock").keys() {
            let below = known
                .strip_prefix(&prefix)
                .and_then(|rest| rest.split('/').next());
            if let Some(name) = below.filter(|name| !names.iter().any(|n| n == name)) {
                names.push(name.to_owned());
            }
        }
        Ok(names)
    }

    async fn remove_worktree(&self, _clone: &Path, path: &Path) -> Result<(), VcsError> {
        self.record("remove-worktree", path.display().to_string())
    }
}

#[derive(Default)]
pub struct FakeTerminal {
    pub launches: Mutex<Vec<Launch>>,
    pub fail_at: FailAt,
}

impl TerminalLauncher for FakeTerminal {
    fn open(&self, launch: &Launch) -> Result<(), TerminalError> {
        if self.fail_at.hits("open") {
            return Err(TerminalError("open broke".into()));
        }
        self.launches.lock().expect("lock").push(launch.clone());
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeEditor {
    pub installed: Mutex<Vec<EditorChoice>>,
    /// Each start: the command and the folder it was given.
    pub opened: Mutex<Vec<(String, PathBuf)>>,
    /// The folders that are no longer on disk.
    pub missing: Mutex<Vec<PathBuf>>,
}

#[async_trait]
impl EditorLauncher for FakeEditor {
    async fn installed(&self) -> Vec<EditorChoice> {
        self.installed.lock().expect("lock").clone()
    }

    async fn open(&self, command: &str, folder: &Path) -> Result<(), EditorError> {
        if self
            .missing
            .lock()
            .expect("lock")
            .iter()
            .any(|gone| gone == folder)
        {
            return Err(EditorError::FolderMissing);
        }
        let opened = (command.to_owned(), folder.to_path_buf());
        self.opened.lock().expect("lock").push(opened);
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeRunFiles {
    pub written: Mutex<BTreeMap<String, Vec<RunFile>>>,
    pub output: Mutex<BTreeMap<String, AgentOutput>>,
    /// Runs whose session was asked to end.
    pub closed: Mutex<Vec<String>>,
    pub fail_at: FailAt,
}

impl FakeRunFiles {
    /// Plays the agent: leaves an output file and, optionally, the completion marker.
    pub fn agent_writes(&self, run: &RunId, review: Option<&str>, done: bool) {
        let output = AgentOutput {
            review: review.map(str::to_owned),
            done: done.then(|| run.as_str().to_owned()),
            previous: self.previous_of(run),
            progress: None,
        };
        self.output
            .lock()
            .expect("lock")
            .insert(run.as_str().to_owned(), output);
    }
}

impl FakeRunFiles {
    /// Plays the agent part-way through: only the progress file exists.
    pub fn agent_progress(&self, run: &RunId, progress: &str) {
        let output = AgentOutput {
            review: None,
            done: None,
            previous: self.previous_of(run),
            progress: Some(progress.to_owned()),
        };
        self.output
            .lock()
            .expect("lock")
            .insert(run.as_str().to_owned(), output);
    }

    /// The earlier comments that were written into the run folder, if any.
    fn previous_of(&self, run: &RunId) -> Option<String> {
        let written = self.written.lock().expect("lock");
        let files = written.get(run.as_str())?;
        files
            .iter()
            .find(|file| file.path == "previous.json")
            .map(|file| file.content.clone())
    }
}

impl RunFiles for FakeRunFiles {
    fn write(&self, run: &RunId, files: &[RunFile]) -> Result<(), RunFilesError> {
        if self.fail_at.hits("write") {
            return Err(RunFilesError("write broke".into()));
        }
        self.written
            .lock()
            .expect("lock")
            .insert(run.as_str().to_owned(), files.to_vec());
        Ok(())
    }

    fn read_output(&self, run: &RunId) -> Result<AgentOutput, RunFilesError> {
        let empty = AgentOutput {
            review: None,
            done: None,
            previous: self.previous_of(run),
            progress: None,
        };
        Ok(self
            .output
            .lock()
            .expect("lock")
            .get(run.as_str())
            .cloned()
            .unwrap_or(empty))
    }

    fn ask_to_close(&self, run: &RunId) -> Result<(), RunFilesError> {
        self.closed
            .lock()
            .expect("lock")
            .push(run.as_str().to_owned());
        Ok(())
    }

    fn remove(&self, run: &RunId) -> Result<(), RunFilesError> {
        self.written.lock().expect("lock").remove(run.as_str());
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeCatalog {
    /// Role files of the user's own: file name and text.
    pub files: Mutex<Vec<(String, String)>>,
    /// The user's own modes file.
    pub modes: Mutex<Option<String>>,
}

impl RoleCatalog for FakeCatalog {
    fn role_sources(&self) -> Result<Vec<RoleSource>, RoleCatalogError> {
        let built_in = [
            ("general", include_str!("../../../assets/roles/general.md")),
            (
                "security",
                include_str!("../../../assets/roles/security.md"),
            ),
            (
                "performance",
                include_str!("../../../assets/roles/performance.md"),
            ),
            (
                "api-contract",
                include_str!("../../../assets/roles/api-contract.md"),
            ),
            (
                "rules-compliance",
                include_str!("../../../assets/roles/rules-compliance.md"),
            ),
        ];
        let mut sources: Vec<RoleSource> = built_in
            .iter()
            .map(|(name, text)| RoleSource {
                layer: RoleLayer::BuiltIn,
                name: format!("built-in/{name}.md"),
                text: (*text).to_owned(),
                references: Vec::new(),
            })
            .collect();
        let files = self.files.lock().expect("lock");
        sources.extend(files.iter().map(|(name, text)| RoleSource {
            layer: RoleLayer::Personal,
            name: format!("personal/{name}"),
            text: text.clone(),
            references: Vec::new(),
        }));
        Ok(sources)
    }

    fn save_personal_role(&self, file_name: &str, text: &str) -> Result<(), RoleCatalogError> {
        let mut files = self.files.lock().expect("lock");
        files.retain(|(name, _)| name != file_name);
        files.push((file_name.to_owned(), text.to_owned()));
        Ok(())
    }

    fn remove_personal_role(&self, file_name: &str) -> Result<(), RoleCatalogError> {
        let mut files = self.files.lock().expect("lock");
        files.retain(|(name, _)| name != file_name);
        Ok(())
    }

    fn personal_roles_dir(&self) -> Result<PathBuf, RoleCatalogError> {
        Ok(PathBuf::from("/config/roles"))
    }

    fn built_in_modes(&self) -> String {
        include_str!("../../../assets/modes.yaml").into()
    }

    fn personal_modes(&self) -> Result<Option<String>, RoleCatalogError> {
        Ok(self.modes.lock().expect("lock").clone())
    }

    fn save_personal_modes(&self, text: Option<&str>) -> Result<(), RoleCatalogError> {
        *self.modes.lock().expect("lock") = text.map(str::to_owned);
        Ok(())
    }

    fn session_settings_template(&self) -> Result<String, RoleCatalogError> {
        Ok(include_str!("../../../assets/session-settings.template.json").into())
    }
}

#[derive(Default)]
pub struct FakeStore(pub Mutex<BTreeMap<String, String>>);

impl Store for FakeStore {
    fn load(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.0.lock().expect("lock").get(key).cloned())
    }

    fn save(&self, key: &str, json: &str) -> Result<(), StoreError> {
        self.0
            .lock()
            .expect("lock")
            .insert(key.to_owned(), json.to_owned());
        Ok(())
    }
}

/// A clock the test moves by hand.
pub struct ManualClock(pub Arc<AtomicI64>);

impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }
}

/// Ids "run00001", "run00002", ...
#[derive(Default)]
pub struct SeqRunIds(AtomicU32);

impl RunIds for SeqRunIds {
    fn next(&self) -> RunId {
        RunId::new(format!(
            "run{:05}",
            self.0.fetch_add(1, Ordering::SeqCst) + 1
        ))
    }
}

/// Tickets by key; a key that is missing reads as no ticket.
#[derive(Default)]
pub struct FakeTickets {
    pub tickets: Mutex<BTreeMap<String, String>>,
    /// Every key asked for, in order.
    pub asked: Mutex<Vec<String>>,
    pub fail: Mutex<Option<TicketError>>,
}

#[async_trait]
impl TicketSource for FakeTickets {
    async fn ticket(&self, key: &TicketKey) -> Result<Option<String>, TicketError> {
        self.asked
            .lock()
            .expect("lock")
            .push(key.as_str().to_owned());
        if let Some(error) = self.fail.lock().expect("lock").clone() {
            return Err(error);
        }
        Ok(self
            .tickets
            .lock()
            .expect("lock")
            .get(key.as_str())
            .cloned())
    }
}

/// The use case dependencies plus handles to the fakes behind them.
pub struct Harness {
    pub deps: Deps,
    pub git_host: Arc<FakeGitHost>,
    pub vcs: Arc<FakeVcs>,
    pub terminal: Arc<FakeTerminal>,
    pub editor: Arc<FakeEditor>,
    pub run_files: Arc<FakeRunFiles>,
    pub notifier: Arc<FakeNotifier>,
    pub roles: Arc<FakeCatalog>,
    pub tickets: Arc<FakeTickets>,
    /// The current time of the fake clock, in milliseconds.
    pub now: Arc<AtomicI64>,
}

pub fn harness() -> Harness {
    harness_at(1_800_000_000_000)
}

pub fn harness_at(start: i64) -> Harness {
    let now = Arc::new(AtomicI64::new(start));
    let git_host = Arc::new(FakeGitHost {
        response: Mutex::new(Ok(sample_pull_request())),
        reviews: Mutex::default(),
        post_attempts: Mutex::default(),
        fail_at: FailAt::default(),
        inbox: Mutex::default(),
        my_reviews: Mutex::default(),
        threads: Mutex::default(),
        details: Mutex::default(),
        details_requests: Mutex::default(),
        search_results: Mutex::default(),
        searches: Mutex::default(),
        diffs: Mutex::default(),
    });
    let notifier = Arc::new(FakeNotifier::default());
    let vcs = Arc::new(FakeVcs::default());
    let terminal = Arc::new(FakeTerminal::default());
    let editor = Arc::new(FakeEditor::default());
    let run_files = Arc::new(FakeRunFiles::default());
    let store = Arc::new(FakeStore::default());
    let roles = Arc::new(FakeCatalog::default());
    let tickets = Arc::new(FakeTickets::default());
    let deps = Deps {
        git_host: git_host.clone(),
        vcs: vcs.clone(),
        terminal: terminal.clone(),
        editor: editor.clone(),
        run_files: run_files.clone(),
        roles: roles.clone(),
        store,
        clock: Arc::new(ManualClock(now.clone())),
        run_ids: Arc::new(SeqRunIds::default()),
        notifier: notifier.clone(),
        tickets: tickets.clone(),
        layout: DataLayout::new("/data/.pr-zero"),
        config: Config::default(),
        state_lock: Mutex::new(()),
        inbox_cache: Mutex::new(None),
        details_cache: Mutex::default(),
        drift_cache: Mutex::default(),
    };
    Harness {
        roles,
        tickets,
        deps,
        git_host,
        vcs,
        terminal,
        editor,
        run_files,
        notifier,
        now,
    }
}
