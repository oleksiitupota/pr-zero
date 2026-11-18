//! Everything a review needs to know about a pull request, gathered from the local clone.

use std::path::Path;

use super::Deps;
use crate::domain::config::Config;
use crate::domain::diff_parser::{self, ParsedDiff};
use crate::domain::inbox::significant_review;
use crate::domain::modes;
use crate::domain::pr::{PrRef, PullRequest, Sha};
use crate::domain::related::{self, BaseChanges};
use crate::domain::rereview::{self, ChangedRange, PreviousThread};
use crate::domain::roles::{
    self, ChangedPath, Role, RoleLayer, RoleReference, RoleSource, RoleWarning, ROLE_FILE,
    ROLE_REFERENCES_DIR,
};
use crate::domain::run_folder::RuleFile;
use crate::domain::smart_diff::classify;
use crate::ports::vcs::FetchedPr;

const REPO_ROLES_DIR: &str = ".review/roles";
const REPO_MODES_FILE: &str = ".review/modes.yaml";
/// The project's notes for coding agents; read at the base branch like everything else here.
const PROJECT_NOTES: &str = "CLAUDE.md";
const PERSONAL_MODES_NAME: &str = "personal/modes.yaml";
/// Rule folders, with the name each gets inside the run folder.
const RULE_DIRS: [(&str, &str); 2] = [
    (".claude/rules", "claude-rules"),
    (".review/rules", "review-rules"),
];

pub(crate) struct ReviewContext {
    pub fetched: FetchedPr,
    pub diff: ParsedDiff,
    pub roles: Vec<Role>,
    pub role_warnings: Vec<RoleWarning>,
    pub rules: Vec<RuleFile>,
    /// The thresholds for this repository: bundled, then the base branch's, then the user's own.
    pub config: Config,
    /// Lines of modes files that were not understood, each with its file.
    pub mode_warnings: Vec<String>,
    /// The base branch's `CLAUDE.md`, when it has one.
    pub project_notes: Option<String>,
}

impl ReviewContext {
    pub fn changed_paths(&self) -> Vec<ChangedPath<'_>> {
        self.diff
            .files
            .iter()
            .map(|file| ChangedPath {
                path: &file.path,
                class: classify(&file.path),
            })
            .collect()
    }
}

/// Fetches the pull request and reads roles and rules at the base branch, never at the head.
pub(crate) async fn gather(
    deps: &Deps,
    pr: &PrRef,
    base_ref: &str,
    clone: &Path,
) -> Result<ReviewContext, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let fetched = deps
        .vcs
        .fetch_pr(clone, pr, base_ref)
        .await
        .map_err(|e| text(&e))?;
    let diff_text = deps
        .vcs
        .diff(clone, &fetched.merge_base, &fetched.head)
        .await
        .map_err(|e| text(&e))?;

    let mut sources = deps.roles.role_sources().map_err(|e| text(&e))?;
    let repo_roles = deps
        .vcs
        .read_dir_at(clone, &fetched.base, REPO_ROLES_DIR)
        .await
        .map_err(|e| text(&e))?;
    sources.extend(repo_roles.into_iter().map(|file| RoleSource {
        layer: RoleLayer::Repo,
        name: format!("{REPO_ROLES_DIR}/{}", file.name),
        text: file.text,
        references: Vec::new(),
    }));
    let role_folders = deps
        .vcs
        .list_dirs_at(clone, &fetched.base, REPO_ROLES_DIR)
        .await
        .map_err(|e| text(&e))?;
    for folder in role_folders {
        let role_file = format!("{REPO_ROLES_DIR}/{folder}/{ROLE_FILE}");
        let role_text = deps
            .vcs
            .read_file_at(clone, &fetched.base, &role_file)
            .await
            .map_err(|e| text(&e))?;
        // A folder without the role file is something else.
        let Some(role_text) = role_text else {
            continue;
        };
        let references_dir = format!("{REPO_ROLES_DIR}/{folder}/{ROLE_REFERENCES_DIR}");
        let references = deps
            .vcs
            .read_dir_at(clone, &fetched.base, &references_dir)
            .await
            .map_err(|e| text(&e))?;
        sources.push(RoleSource {
            layer: RoleLayer::Repo,
            name: role_file,
            text: role_text,
            references: references
                .into_iter()
                .map(|file| RoleReference {
                    name: file.name,
                    text: file.text,
                })
                .collect(),
        });
    }
    let (roles, role_warnings) = roles::resolve(&sources);

    let mut rules = Vec::new();
    for (dir, label) in RULE_DIRS {
        let files = deps
            .vcs
            .read_dir_at(clone, &fetched.base, dir)
            .await
            .map_err(|e| text(&e))?;
        rules.extend(files.into_iter().map(|file| RuleFile {
            path: format!("{label}/{}", file.name),
            text: file.text,
        }));
    }
    let mut config = deps.config.clone();
    let mut mode_warnings = Vec::new();
    let repo_modes = deps
        .vcs
        .read_file_at(clone, &fetched.base, REPO_MODES_FILE)
        .await
        .map_err(|e| text(&e))?;
    let personal_modes = deps.roles.personal_modes().map_err(|e| text(&e))?;
    let project_notes = deps
        .vcs
        .read_file_at(clone, &fetched.base, PROJECT_NOTES)
        .await
        .map_err(|e| text(&e))?;
    let layers = [
        ("built-in/modes.yaml", Some(deps.roles.built_in_modes())),
        (REPO_MODES_FILE, repo_modes),
        (PERSONAL_MODES_NAME, personal_modes),
    ];
    for (name, file) in layers {
        let unused = file.map_or_else(Vec::new, |file| modes::apply_file(&mut config, &file));
        mode_warnings.extend(unused.into_iter().map(|line| format!("{name}: {line}")));
    }
    Ok(ReviewContext {
        config,
        mode_warnings,
        project_notes,
        fetched,
        diff: diff_parser::parse(&diff_text),
        roles,
        role_warnings,
        rules,
    })
}

/// Context from outside the pull request, rendered for the run folder.
pub(crate) struct Outside {
    pub base_changes: Option<String>,
    pub siblings: Vec<String>,
    /// Only when the ticket was read; a failure leaves no trace in the run folder.
    pub ticket: Option<String>,
}

/// Read-only and best effort: whatever fails here is left out and never stops the review.
pub(crate) async fn gather_outside(
    deps: &Deps,
    pull_request: &PullRequest,
    clone: &Path,
    context: &ReviewContext,
) -> Outside {
    let fetched = &context.fetched;
    let base_diff = deps
        .vcs
        .diff(clone, &fetched.merge_base, &fetched.base)
        .await
        .ok()
        .map(|text| diff_parser::parse(&text));
    let base = base_diff
        .as_ref()
        .map_or(BaseChanges::Unknown, BaseChanges::Read);
    let base_changes =
        related::base_changes_file(&context.diff, base, deps.config.max_base_changes_chars);

    let mut siblings = Vec::new();
    let key = related::ticket_key(&pull_request.title, &pull_request.head_ref);
    let own = &pull_request.pr;
    let found = match &key {
        Some(key) => deps.git_host.search_prs(&own.owner, key).await.ok(),
        None => None,
    };
    if let (Some(key), Some(found)) = (&key, found) {
        let picked = related::pick_siblings(own, key, &found, deps.config.max_sibling_prs);
        for sibling in picked {
            let diff = deps.git_host.pr_diff(&sibling.pr).await.ok();
            siblings.push(related::sibling_file(
                &sibling,
                diff.as_deref(),
                &deps.config,
            ));
        }
    }
    let ticket = match &key {
        Some(key) => match deps.tickets.ticket(key).await {
            Ok(Some(text)) => related::ticket_file(key, &text, deps.config.max_ticket_chars),
            _ => None,
        },
        None => None,
    };
    Outside {
        base_changes,
        siblings,
        ticket,
    }
}

/// What a re-review builds on: my last review, my earlier comments, and what changed since.
pub(crate) struct ReReview {
    pub threads: Vec<PreviousThread>,
    /// None when the reviewed commit is gone from the repository (rewritten history).
    pub changed: Option<Vec<ChangedRange>>,
}

/// None when there is nothing to re-review: no review of mine that says something, or no change since.
pub(crate) async fn gather_re_review(
    deps: &Deps,
    pr: &PrRef,
    clone: &Path,
    context: &ReviewContext,
) -> Result<Option<ReReview>, String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let reviews = deps.git_host.my_reviews(pr).await.map_err(|e| text(&e))?;
    let Some(last) = significant_review(&reviews) else {
        return Ok(None);
    };
    let head = &context.fetched.head;
    if last.commit.as_ref() == Some(head) {
        return Ok(None);
    }
    let changed = match &last.commit {
        Some(reviewed) if reachable(deps, clone, reviewed).await? => {
            let since = deps
                .vcs
                .diff(clone, reviewed, head)
                .await
                .map_err(|e| text(&e))?;
            Some(rereview::changed_ranges(
                &context.diff,
                &diff_parser::parse(&since),
            ))
        }
        _ => None,
    };
    let threads = deps
        .git_host
        .my_review_threads(pr)
        .await
        .map_err(|e| text(&e))?;
    Ok(Some(ReReview { threads, changed }))
}

async fn reachable(deps: &Deps, clone: &Path, sha: &Sha) -> Result<bool, String> {
    deps.vcs
        .has_commit(clone, sha)
        .await
        .map_err(|error| error.to_string())
}
