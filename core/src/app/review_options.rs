//! What the start dialog offers for a pull request: roles, the suggested mode, preselected roles.

use std::path::Path;

use serde::Serialize;

use super::review_context::{gather, gather_re_review};
use super::runs::StateError;
use super::{settings, Deps};
use crate::domain::modes::{suggest, ModeFacts};
use crate::domain::pr::PrRef;
use crate::domain::review::Mode;
use crate::domain::roles::{self, Role, RoleLayer, GENERAL, RULES_COMPLIANCE, SECURITY};
use crate::domain::run::Effort;
use crate::domain::smart_diff::{self, FileChange, FileClass, SmartDiffSummary};
use crate::ports::git_host::GitHostError;

/// Modes the dialog offers; a re-review is started from a reviewed pull request instead.
const OFFERED_MODES: [Mode; 3] = [Mode::Quick, Mode::Standard, Mode::Deep];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleOption {
    pub id: String,
    pub title: String,
    pub description: String,
    pub layer: RoleLayer,
    /// Changed files that match the role's path globs.
    pub matches: u32,
    /// False when the role has nothing to work with (the rules role without rule files).
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModePreset {
    pub mode: Mode,
    /// Roles ticked by default when this mode is chosen.
    pub role_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewOptions {
    pub roles: Vec<RoleOption>,
    pub presets: Vec<ModePreset>,
    pub suggested_mode: Mode,
    pub smart_diff: SmartDiffSummary,
    /// The base branch has rule files, so the rules role can be used.
    pub rules_present: bool,
    /// Role files that could not be read and were left out.
    pub skipped_role_files: Vec<String>,
    /// Present when I reviewed this pull request before and it changed since.
    pub re_review: Option<ReReviewOffer>,
    /// The model the start dialog preselects; none is the agent's own default.
    pub default_model: Option<String>,
    pub default_effort: Effort,
    /// The user's own presets, with the roles this pull request can actually use.
    pub own_presets: Vec<OwnPreset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OwnPreset {
    pub name: String,
    /// The mode recorded for the run; the output schema knows the built-in ones only.
    pub mode: Mode,
    pub role_ids: Vec<String>,
    pub model: Option<String>,
    pub effort: Effort,
    /// The roles are steps done in order.
    pub sequential: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReReviewOffer {
    /// False when the reviewed commit is gone: the whole diff is reviewed again.
    pub changes_known: bool,
    pub changed_ranges: u32,
    pub previous_comments: u32,
}

/// The mode whose role preselection applies.
fn preset_mode(mode: Mode) -> Mode {
    match mode {
        Mode::ReReview => Mode::Standard,
        other => other,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReviewOptionsError {
    #[error("no local clone is known for this repository")]
    NoClone,
    #[error(transparent)]
    GitHost(#[from] GitHostError),
    #[error("reading the pull request from the local clone failed: {0}")]
    Failed(String),
    #[error(transparent)]
    State(#[from] StateError),
}

pub async fn review_options(
    deps: &Deps,
    pr: &PrRef,
    clone_path: Option<&str>,
) -> Result<ReviewOptions, ReviewOptionsError> {
    if let Some(path) = clone_path.map(str::trim).filter(|path| !path.is_empty()) {
        settings::set_clone(deps, pr, path)?;
    }
    let settings = settings::load(deps)?;
    let clone = settings
        .clones
        .get(&pr.slug())
        .ok_or(ReviewOptionsError::NoClone)?;
    let pull_request = deps.git_host.pr(pr).await?;
    let context = gather(deps, pr, &pull_request.base_ref, Path::new(clone))
        .await
        .map_err(ReviewOptionsError::Failed)?;

    let paths = context.changed_paths();
    let changes: Vec<FileChange<'_>> = context
        .diff
        .files
        .iter()
        .map(|file| FileChange {
            path: &file.path,
            additions: file.additions,
            deletions: file.deletions,
        })
        .collect();
    let smart_diff = smart_diff::summarize(&changes, &context.config);
    let core_lines = changes
        .iter()
        .filter(|file| smart_diff::classify(file.path) == FileClass::Core)
        .map(|file| file.additions + file.deletions)
        .sum();
    let security_matches = context
        .roles
        .iter()
        .find(|role| role.id == SECURITY)
        .map_or(0, |role| roles::match_count(role, &paths));
    let facts = ModeFacts {
        core_lines,
        large: smart_diff.large,
        security_matches,
    };
    let rules_present = !context.rules.is_empty();

    // The general role first, then the most relevant ones, the rules role last.
    let mut listed: Vec<&Role> = context.roles.iter().collect();
    listed.sort_by_key(|role| {
        let group = match role.id.as_str() {
            GENERAL => 0,
            RULES_COMPLIANCE => 2,
            _ => 1,
        };
        (
            group,
            std::cmp::Reverse(roles::match_count(role, &paths)),
            role.id.clone(),
        )
    });

    let count = |items: usize| u32::try_from(items).unwrap_or(u32::MAX);
    // A preset may name a role this repository does not have, or the rules role without rules.
    let usable = |id: &String| {
        context.roles.iter().any(|role| role.id == *id) && (rules_present || id != RULES_COMPLIANCE)
    };
    let re_review = gather_re_review(deps, pr, Path::new(clone), &context)
        .await
        .map_err(ReviewOptionsError::Failed)?
        .map(|data| ReReviewOffer {
            changes_known: data.changed.is_some(),
            changed_ranges: count(data.changed.map_or(0, |ranges| ranges.len())),
            previous_comments: count(data.threads.len()),
        });
    // A re-review uses the roles of a standard review.
    let mut modes = OFFERED_MODES.to_vec();
    if re_review.is_some() {
        modes.push(Mode::ReReview);
    }

    Ok(ReviewOptions {
        roles: listed
            .into_iter()
            .map(|role| RoleOption {
                id: role.id.clone(),
                title: role.title.clone(),
                description: role.description.clone(),
                layer: role.layer,
                matches: roles::match_count(role, &paths),
                available: rules_present || role.id != RULES_COMPLIANCE,
            })
            .collect(),
        presets: modes
            .iter()
            .map(|mode| ModePreset {
                mode: *mode,
                role_ids: roles::autoselect(
                    &context.roles,
                    &paths,
                    preset_mode(*mode),
                    rules_present,
                    &context.config,
                ),
            })
            .collect(),
        suggested_mode: match re_review {
            Some(_) => Mode::ReReview,
            None => suggest(facts, &context.config),
        },
        re_review,
        smart_diff,
        rules_present,
        default_model: settings.model.clone(),
        default_effort: settings.effort,
        own_presets: settings
            .presets
            .iter()
            .map(|preset| OwnPreset {
                name: preset.name.clone(),
                mode: Mode::Standard,
                role_ids: preset
                    .role_ids
                    .iter()
                    .filter(|id| usable(id))
                    .cloned()
                    .collect(),
                model: preset.model.clone(),
                effort: preset.effort,
                sequential: preset.sequential,
            })
            .collect(),
        skipped_role_files: context
            .role_warnings
            .into_iter()
            .map(|warning| warning.name)
            .chain(context.mode_warnings)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{harness, sample_pr};
    use crate::ports::vcs::RepoFile;
    use pollster::block_on;

    fn file(name: &str, text: &str) -> RepoFile {
        RepoFile {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn needs_a_clone_and_remembers_it() {
        let h = harness();
        assert_eq!(
            block_on(review_options(&h.deps, &sample_pr(), None)),
            Err(ReviewOptionsError::NoClone)
        );
        block_on(review_options(&h.deps, &sample_pr(), Some(" /code/web "))).expect("options");
        block_on(review_options(&h.deps, &sample_pr(), None)).expect("the clone is remembered");
        assert!(h
            .vcs
            .calls
            .lock()
            .expect("lock")
            .iter()
            .all(|call| !call.starts_with("worktree")));
    }

    #[test]
    fn offers_built_in_roles_and_suggests_a_mode() {
        let h = harness();
        let options =
            block_on(review_options(&h.deps, &sample_pr(), Some("/code/web"))).expect("options");

        let ids: Vec<_> = options.roles.iter().map(|role| role.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "general",
                "api-contract",
                "performance",
                "security",
                "rules-compliance"
            ]
        );
        assert!(options
            .roles
            .iter()
            .all(|role| role.layer == RoleLayer::BuiltIn));
        // The fixture touches "src/users/routes handler.ts": one match for the contract role.
        let matches: Vec<_> = options.roles.iter().map(|role| role.matches).collect();
        assert_eq!(matches, vec![0, 1, 0, 0, 0]);

        assert_eq!(
            options.suggested_mode,
            Mode::Quick,
            "a small change with no security files"
        );
        assert!(!options.rules_present);
        assert_eq!(options.default_model, None, "nothing chosen in settings");
        assert!(options.own_presets.is_empty());
        let unavailable: Vec<_> = options
            .roles
            .iter()
            .filter(|r| !r.available)
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(unavailable, vec!["rules-compliance"]);
        assert_eq!(
            (
                options.smart_diff.core,
                options.smart_diff.wiring,
                options.smart_diff.boilerplate
            ),
            (5, 1, 1)
        );
        let presets: Vec<_> = options
            .presets
            .iter()
            .map(|p| (p.mode, p.role_ids.join(",")))
            .collect();
        assert_eq!(
            presets,
            vec![
                (Mode::Quick, "general".to_owned()),
                (Mode::Standard, "general,api-contract".to_owned()),
                (Mode::Deep, "general,api-contract".to_owned()),
            ]
        );
    }

    #[test]
    fn the_repository_s_modes_file_changes_the_suggestion() {
        let h = harness();
        h.vcs.files.lock().expect("lock").insert(
            ".review/modes.yaml".into(),
            "quick_max_core_lines: 0\nbogus: 1\n".into(),
        );
        let options =
            block_on(review_options(&h.deps, &sample_pr(), Some("/code/web"))).expect("options");
        assert_eq!(
            options.suggested_mode,
            Mode::Standard,
            "no change is small enough for a quick review now"
        );
        assert_eq!(
            options.skipped_role_files,
            vec![".review/modes.yaml: bogus: 1"]
        );
    }

    #[test]
    fn reads_team_roles_and_rules_from_the_base_branch() {
        let h = harness();
        h.vcs.put_dir(
            ".review/roles",
            vec![
                file("security.md", "---\nid: security\ntitle: Team security\npaths:\n  - \"**/users/**\"\n---\nteam"),
                file("broken.md", "no header"),
            ],
        );
        h.vcs
            .put_dir(".claude/rules", vec![file("style.md", "# Style")]);
        let options =
            block_on(review_options(&h.deps, &sample_pr(), Some("/code/web"))).expect("options");

        let security = options
            .roles
            .iter()
            .find(|role| role.id == "security")
            .expect("security role");
        assert_eq!(
            (security.title.as_str(), security.layer),
            ("Team security", RoleLayer::Repo)
        );
        assert_eq!(security.matches, 3, "the team's own globs are used");
        assert_eq!(options.skipped_role_files, vec![".review/roles/broken.md"]);
        assert!(options.rules_present);
        assert_eq!(
            options.suggested_mode,
            Mode::Deep,
            "three security-sensitive files"
        );
        let standard = &options.presets[1];
        assert_eq!(
            standard.role_ids,
            vec!["general", "security", "api-contract", "rules-compliance"]
        );

        let calls = h.vcs.calls.lock().expect("lock");
        assert!(
            calls
                .iter()
                .filter(|call| call.starts_with("read-dir"))
                .all(|call| call.contains("base-tip")),
            "roles and rules come from the base commit: {calls:?}"
        );
    }

    #[test]
    fn offers_a_re_review_after_my_earlier_review() {
        use crate::domain::inbox::tests::review;
        use crate::domain::inbox::ReviewState;
        use crate::domain::rereview::PreviousThread;
        use crate::fakes::REVIEWED;
        let h = harness();
        let first =
            block_on(review_options(&h.deps, &sample_pr(), Some("/code/web"))).expect("options");
        assert_eq!(first.re_review, None, "never reviewed");
        assert_eq!(first.presets.len(), 3);

        *h.git_host.my_reviews.lock().expect("lock") = vec![review(
            "r1",
            ReviewState::ChangesRequested,
            true,
            Some(REVIEWED),
        )];
        *h.git_host.threads.lock().expect("lock") = vec![PreviousThread {
            id: "t1".into(),
            path: "src/users/service.ts".into(),
            line: Some(13),
            body: "Use a parameter.".into(),
            resolved: false,
            outdated: false,
        }];
        let options = block_on(review_options(&h.deps, &sample_pr(), None)).expect("options");
        assert_eq!(
            options.re_review,
            Some(ReReviewOffer {
                changes_known: true,
                changed_ranges: 1,
                previous_comments: 1
            })
        );
        assert_eq!(options.suggested_mode, Mode::ReReview);
        let re_review = options.presets.last().expect("preset");
        assert_eq!(
            (re_review.mode, &re_review.role_ids),
            (Mode::ReReview, &options.presets[1].role_ids)
        );

        h.vcs.fail_at.set("commit-gone");
        let rewritten = block_on(review_options(&h.deps, &sample_pr(), None)).expect("options");
        let offer = rewritten.re_review.expect("still offered");
        assert_eq!((offer.changes_known, offer.changed_ranges), (false, 0));

        // My review already covers the current head: nothing to re-review.
        h.vcs.fail_at.clear();
        *h.git_host.my_reviews.lock().expect("lock") = vec![review(
            "r1",
            ReviewState::Approved,
            false,
            Some(crate::fakes::FETCHED_HEAD),
        )];
        let current = block_on(review_options(&h.deps, &sample_pr(), None)).expect("options");
        assert_eq!(current.re_review, None);
    }
}
