//! Review roles: a markdown prompt with a small frontmatter header.

use super::config::Config;
use super::glob;
use super::review::Mode;
use super::smart_diff::FileClass;

pub const GENERAL: &str = "general";
pub const SECURITY: &str = "security";
pub const RULES_COMPLIANCE: &str = "rules-compliance";
/// A role kept as a folder: its prompt file, and the folder of files it refers to.
pub const ROLE_FILE: &str = "ROLE.md";
pub const ROLE_REFERENCES_DIR: &str = "references";

/// Where a role comes from; a later layer overrides an earlier one with the same id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum RoleLayer {
    BuiltIn,
    /// The repository's own roles, read from the base branch.
    Repo,
    Personal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub layer: RoleLayer,
    pub id: String,
    pub title: String,
    pub description: String,
    /// Globs over changed file paths, used to preselect the role.
    pub paths: Vec<String>,
    /// The prompt text, without the header.
    pub body: String,
    /// Files the role refers to; they travel with it into the run folder.
    pub references: Vec<RoleReference>,
}

/// A file that belongs to a role kept as a folder: a template, rules, an example.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleReference {
    pub name: String,
    pub text: String,
}

/// A reference becomes a file in the run folder, so its name must be a plain file name.
fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', '\0'])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RoleParseError {
    #[error("the role file has no frontmatter header")]
    MissingFrontmatter,
    #[error("the role id is missing or is not a safe file name")]
    BadId,
}

pub fn parse(layer: RoleLayer, text: &str) -> Result<Role, RoleParseError> {
    let rest = text
        .strip_prefix("---")
        .ok_or(RoleParseError::MissingFrontmatter)?;
    let (header, body) = rest
        .split_once("\n---")
        .ok_or(RoleParseError::MissingFrontmatter)?;
    let mut role = Role {
        layer,
        id: String::new(),
        title: String::new(),
        description: String::new(),
        paths: Vec::new(),
        body: body
            .split_once('\n')
            .map_or("", |(_, after)| after)
            .trim_start()
            .to_owned(),
        references: Vec::new(),
    };
    for line in header.lines() {
        if let Some(item) = line.trim_start().strip_prefix("- ") {
            role.paths.push(unquote(item));
        } else if let Some((key, value)) = line.split_once(':') {
            match key.trim() {
                "id" => role.id = unquote(value),
                "title" => role.title = unquote(value),
                "description" => role.description = unquote(value),
                _ => {}
            }
        }
    }
    if !is_safe_id(&role.id) {
        return Err(RoleParseError::BadId);
    }
    if role.title.is_empty() {
        role.title = role.id.clone();
    }
    Ok(role)
}

/// A role file as found, before parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleSource {
    pub layer: RoleLayer,
    pub name: String,
    pub text: String,
    /// The other files of a role kept as a folder.
    pub references: Vec<RoleReference>,
}

/// A role file that could not be used; the review goes on without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleWarning {
    pub name: String,
    pub error: RoleParseError,
}

/// Higher layers override lower ones with the same id; the result is ordered by id.
pub fn resolve(sources: &[RoleSource]) -> (Vec<Role>, Vec<RoleWarning>) {
    let mut ordered: Vec<&RoleSource> = sources.iter().collect();
    ordered.sort_by_key(|source| source.layer);
    let mut roles = std::collections::BTreeMap::new();
    let mut warnings = Vec::new();
    for source in ordered {
        match parse(source.layer, &source.text) {
            Ok(mut role) => {
                let named = source.references.iter();
                role.references = named
                    .filter(|reference| is_plain_file_name(&reference.name))
                    .cloned()
                    .collect();
                roles.insert(role.id.clone(), role);
            }
            Err(error) => warnings.push(RoleWarning {
                name: source.name.clone(),
                error,
            }),
        }
    }
    (roles.into_values().collect(), warnings)
}

/// The file a role with this id comes from in one layer.
pub fn source_of<'a>(
    sources: &'a [RoleSource],
    layer: RoleLayer,
    id: &str,
) -> Option<&'a RoleSource> {
    sources
        .iter()
        .filter(|source| source.layer == layer)
        .find(|source| parse(layer, &source.text).is_ok_and(|role| role.id == id))
}

const NEW_ROLE_ID: &str = "my-focus";

/// The id for a new role of one's own: the first one no role has yet.
pub fn free_id(taken: &[Role]) -> String {
    let used = |id: &str| taken.iter().any(|role| role.id == id);
    let mut number = 1_u32;
    loop {
        let id = match number {
            1 => NEW_ROLE_ID.to_owned(),
            _ => format!("{NEW_ROLE_ID}-{number}"),
        };
        if !used(&id) {
            return id;
        }
        number += 1;
    }
}

/// A starting point for a role of one's own; it keeps the conventions the shipped roles follow.
pub fn starter(id: &str) -> String {
    format!(
        "---
id: {id}
title: My focus area
description: What this pass looks for, in a few words
paths:
  - \"**/*example*/**\"
---
# Role
You are a senior engineer reviewing a pull request. Say here what this pass looks for and what it
leaves to the other passes. The `paths` above are globs over changed files: when one matches, this
focus area is ticked for you. Rename the file and the `id` together if you like.

# What to look for
- Replace this list with your own checks.

# Quality bar
- Only flag issues introduced or worsened by this diff, each with a concrete mechanism.
- If you find nothing significant, return an empty findings list.

# Severity — use exactly these three levels
- **CRITICAL** — blocks merge: a breach, data loss, wrong results, a crash or a broken contract.
- **WARNING** — a real problem worth fixing that does not block.
- **SUGGESTION** — a minor improvement.
"
    )
}

/// A changed file as role preselection sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangedPath<'a> {
    pub path: &'a str,
    pub class: FileClass,
}

/// How many reviewable changed files (not boilerplate) match the role's path globs.
pub fn match_count(role: &Role, files: &[ChangedPath<'_>]) -> u32 {
    let hits = files
        .iter()
        .filter(|file| file.class != FileClass::Boilerplate)
        .filter(|file| {
            role.paths
                .iter()
                .any(|pattern| glob::matches(pattern, file.path))
        })
        .count();
    u32::try_from(hits).unwrap_or(u32::MAX)
}

/// The roles ticked by default for a mode; the human can always change them.
pub fn autoselect(
    roles: &[Role],
    files: &[ChangedPath<'_>],
    mode: Mode,
    rules_present: bool,
    config: &Config,
) -> Vec<String> {
    let has = |id: &str| roles.iter().any(|role| role.id == id);
    let mut selected = Vec::new();
    if has(GENERAL) {
        selected.push(GENERAL.to_owned());
    }
    if mode == Mode::Quick {
        return selected;
    }
    let mut relevant: Vec<(u32, &str)> = roles
        .iter()
        .filter(|role| role.id != GENERAL && role.id != RULES_COMPLIANCE)
        .map(|role| (match_count(role, files), role.id.as_str()))
        .filter(|(count, _)| *count > 0)
        .collect();
    // Most matches first; the id keeps the order stable between equal counts.
    relevant.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let limit = if mode == Mode::Deep {
        relevant.len()
    } else {
        config.standard_extra_roles
    };
    selected.extend(
        relevant
            .into_iter()
            .take(limit)
            .map(|(_, id)| id.to_owned()),
    );
    // Team rules do not compete with other roles for a place.
    if rules_present && has(RULES_COMPLIANCE) {
        selected.push(RULES_COMPLIANCE.to_owned());
    }
    selected
}

/// The id becomes a file name in the run folder.
fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

fn unquote(raw: &str) -> String {
    let value = raw.trim();
    let inner = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        });
    inner.unwrap_or(value).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_in(text: &str) -> Result<Role, RoleParseError> {
        parse(RoleLayer::BuiltIn, text)
    }

    #[test]
    fn parses_header_and_body() {
        let text = "---\nid: security\ntitle: Security\ndescription: \"OWASP, authz: secrets\"\npaths:            # for autoselect\n  - \"**/*auth*/**\"\n  - '**/.env*'\n---\n\n# Role\nLook for injection.\n";
        let role = built_in(text).expect("role");
        assert_eq!(role.id, "security");
        assert_eq!(role.title, "Security");
        assert_eq!(role.description, "OWASP, authz: secrets");
        assert_eq!(role.paths, vec!["**/*auth*/**", "**/.env*"]);
        assert_eq!(role.body, "# Role\nLook for injection.\n");
    }

    #[test]
    fn title_defaults_to_id() {
        let role = built_in("---\nid: api-contract\n---\nbody").expect("role");
        assert_eq!(
            (role.title.as_str(), role.body.as_str()),
            ("api-contract", "body")
        );
    }

    #[test]
    fn rejects_bad_files() {
        let cases = [
            ("# just markdown", RoleParseError::MissingFrontmatter),
            ("---\nid: x\nno end", RoleParseError::MissingFrontmatter),
            ("---\ntitle: No id\n---\nbody", RoleParseError::BadId),
            ("---\nid: ../evil\n---\nbody", RoleParseError::BadId),
            ("---\nid: Has Space\n---\nbody", RoleParseError::BadId),
        ];
        for (text, error) in cases {
            assert_eq!(built_in(text), Err(error), "{text}");
        }
    }

    #[test]
    fn a_new_role_starts_from_a_valid_file_with_a_free_id() {
        let role = |id: &str| parse(RoleLayer::Personal, &starter(id)).expect("starter parses");
        assert_eq!(free_id(&[]), "my-focus");
        assert_eq!(
            free_id(&[role("my-focus"), role("my-focus-2")]),
            "my-focus-3"
        );
        let parsed = role("my-focus-3");
        assert_eq!(parsed.paths, vec!["**/*example*/**"]);
        assert!(parsed.body.starts_with("# Role") && parsed.body.contains("CRITICAL"));
    }

    #[test]
    fn finds_the_file_of_a_role_in_one_layer() {
        let sources = [
            source(RoleLayer::BuiltIn, "built-in/broken.md", "no header"),
            source(
                RoleLayer::BuiltIn,
                "built-in/a.md",
                "---\nid: a\n---\nshipped",
            ),
            source(
                RoleLayer::Personal,
                "personal/mine.md",
                "---\nid: a\n---\nmine",
            ),
        ];
        let name = |layer, id| source_of(&sources, layer, id).map(|found| found.name.as_str());
        assert_eq!(name(RoleLayer::BuiltIn, "a"), Some("built-in/a.md"));
        assert_eq!(name(RoleLayer::Personal, "a"), Some("personal/mine.md"));
        assert_eq!(name(RoleLayer::Repo, "a"), None);
        assert_eq!(name(RoleLayer::BuiltIn, "b"), None);
    }

    #[test]
    fn a_role_folder_brings_its_plainly_named_references() {
        let reference = |name: &str| RoleReference {
            name: name.into(),
            text: "text".into(),
        };
        let mut folder = source(
            RoleLayer::Personal,
            "personal/qa/ROLE.md",
            "---\nid: qa\n---\nx",
        );
        folder.references = vec![
            reference("rules.md"),
            reference("../escape.md"),
            reference(".hidden.md"),
            reference("a\\b.md"),
        ];
        let (roles, warnings) = resolve(&[folder]);
        assert!(warnings.is_empty());
        let names: Vec<&str> = roles[0]
            .references
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(names, vec!["rules.md"]);
    }

    fn source(layer: RoleLayer, name: &str, text: &str) -> RoleSource {
        RoleSource {
            references: Vec::new(),
            layer,
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn higher_layers_override_whatever_the_order_and_bad_files_are_skipped() {
        let sources = [
            source(
                RoleLayer::Personal,
                "personal/general.md",
                "---\nid: general\ntitle: Mine\n---\nmine",
            ),
            source(
                RoleLayer::BuiltIn,
                "built-in/general.md",
                "---\nid: general\ntitle: Built-in\n---\nbase",
            ),
            source(
                RoleLayer::Repo,
                "repo/general.md",
                "---\nid: general\ntitle: Team\n---\nteam",
            ),
            source(
                RoleLayer::Repo,
                "repo/security.md",
                "---\nid: security\ntitle: Team security\n---\nteam sec",
            ),
            source(
                RoleLayer::BuiltIn,
                "built-in/security.md",
                "---\nid: security\n---\nsec",
            ),
            source(RoleLayer::Personal, "personal/broken.md", "no header"),
        ];
        let (roles, warnings) = resolve(&sources);
        let view: Vec<_> = roles
            .iter()
            .map(|r| (r.id.as_str(), r.title.as_str(), r.layer))
            .collect();
        assert_eq!(
            view,
            vec![
                ("general", "Mine", RoleLayer::Personal),
                ("security", "Team security", RoleLayer::Repo)
            ]
        );
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].name, "personal/broken.md");
    }

    const BUILT_IN: [&str; 5] = [
        include_str!("../../../assets/roles/general.md"),
        include_str!("../../../assets/roles/security.md"),
        include_str!("../../../assets/roles/performance.md"),
        include_str!("../../../assets/roles/api-contract.md"),
        include_str!("../../../assets/roles/rules-compliance.md"),
    ];

    fn built_in_roles() -> Vec<Role> {
        BUILT_IN
            .iter()
            .map(|text| built_in(text).expect("built-in role parses"))
            .collect()
    }

    #[test]
    fn built_in_roles_parse() {
        let roles = built_in_roles();
        let ids: Vec<_> = roles.iter().map(|role| role.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "general",
                "security",
                "performance",
                "api-contract",
                "rules-compliance"
            ]
        );
        assert!(roles
            .iter()
            .all(|role| role.body.starts_with("# Role") && !role.description.is_empty()));
        assert!(roles[0].paths.is_empty() && roles[4].paths.is_empty());
    }

    fn changed<'a>(paths: &[&'a str]) -> Vec<ChangedPath<'a>> {
        paths
            .iter()
            .map(|path| ChangedPath {
                path,
                class: crate::domain::smart_diff::classify(path),
            })
            .collect()
    }

    #[test]
    fn counts_matches_on_reviewable_files_only() {
        let roles = built_in_roles();
        let files = changed(&[
            "src/auth/login.ts",
            "src/auth/session.ts",
            "dist/auth/bundle.js",
            "src/users/list.ts",
        ]);
        assert_eq!(
            match_count(&roles[1], &files),
            2,
            "generated files do not count"
        );
        assert_eq!(match_count(&roles[0], &files), 0, "no path globs");
    }

    #[test]
    fn preselects_roles_by_mode() {
        let roles = built_in_roles();
        let config = Config::default();
        // security: 2 files, api-contract: 3, performance: 1
        let files = changed(&[
            "src/auth/login.ts",
            "src/auth/token.ts",
            "src/api/users.ts",
            "src/routes/users.ts",
            "src/users/user.dto.ts",
            "src/db/users.ts",
            "README.md",
        ]);
        let pick = |mode, rules| autoselect(&roles, &files, mode, rules, &config);
        assert_eq!(pick(Mode::Quick, true), vec!["general"]);
        assert_eq!(
            pick(Mode::Standard, false),
            vec!["general", "api-contract", "security"]
        );
        assert_eq!(
            pick(Mode::Standard, true),
            vec!["general", "api-contract", "security", "rules-compliance"],
            "rules do not take a slot"
        );
        assert_eq!(
            pick(Mode::Deep, true),
            vec![
                "general",
                "api-contract",
                "security",
                "performance",
                "rules-compliance"
            ]
        );

        let plain = changed(&["README.md", "src/users/list.ts"]);
        assert_eq!(
            autoselect(&roles, &plain, Mode::Deep, false, &config),
            vec!["general"]
        );
        assert_eq!(
            autoselect(&roles, &plain, Mode::Standard, true, &config),
            vec!["general", "rules-compliance"]
        );
    }
}
