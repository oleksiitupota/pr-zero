//! Everything a review needs to know about a pull request, gathered from the local clone.

use std::path::Path;

use super::Deps;
use crate::domain::diff_parser::{self, ParsedDiff};
use crate::domain::pr::PrRef;
use crate::domain::roles::{self, ChangedPath, Role, RoleLayer, RoleSource, RoleWarning};
use crate::domain::run_folder::RuleFile;
use crate::domain::smart_diff::classify;
use crate::ports::vcs::FetchedPr;

const REPO_ROLES_DIR: &str = ".review/roles";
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
    }));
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
    Ok(ReviewContext {
        fetched,
        diff: diff_parser::parse(&diff_text),
        roles,
        role_warnings,
        rules,
    })
}
