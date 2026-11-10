//! Review roles: a markdown prompt with a small frontmatter header.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub id: String,
    pub title: String,
    pub description: String,
    /// Globs over changed file paths, used to preselect the role.
    pub paths: Vec<String>,
    /// The prompt text, without the header.
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RoleParseError {
    #[error("the role file has no frontmatter header")]
    MissingFrontmatter,
    #[error("the role id is missing or is not a safe file name")]
    BadId,
}

pub fn parse(text: &str) -> Result<Role, RoleParseError> {
    let rest = text
        .strip_prefix("---")
        .ok_or(RoleParseError::MissingFrontmatter)?;
    let (header, body) = rest
        .split_once("\n---")
        .ok_or(RoleParseError::MissingFrontmatter)?;
    let mut role = Role {
        id: String::new(),
        title: String::new(),
        description: String::new(),
        paths: Vec::new(),
        body: body
            .split_once('\n')
            .map_or("", |(_, after)| after)
            .trim_start()
            .to_owned(),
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

/// A role file that could not be used; the review goes on without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleWarning {
    pub name: String,
    pub error: RoleParseError,
}

/// Later sources override earlier ones with the same id; the result is ordered by id.
pub fn resolve<'a>(
    sources: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> (Vec<Role>, Vec<RoleWarning>) {
    let mut roles = std::collections::BTreeMap::new();
    let mut warnings = Vec::new();
    for (name, text) in sources {
        match parse(text) {
            Ok(role) => {
                roles.insert(role.id.clone(), role);
            }
            Err(error) => warnings.push(RoleWarning {
                name: name.to_owned(),
                error,
            }),
        }
    }
    (roles.into_values().collect(), warnings)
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

    #[test]
    fn parses_header_and_body() {
        let text = "---\nid: security\ntitle: Security\ndescription: \"OWASP, authz: secrets\"\npaths:            # for autoselect\n  - \"**/*auth*/**\"\n  - '**/.env*'\n---\n\n# Role\nLook for injection.\n";
        let role = parse(text).expect("role");
        assert_eq!(role.id, "security");
        assert_eq!(role.title, "Security");
        assert_eq!(role.description, "OWASP, authz: secrets");
        assert_eq!(role.paths, vec!["**/*auth*/**", "**/.env*"]);
        assert_eq!(role.body, "# Role\nLook for injection.\n");
    }

    #[test]
    fn title_defaults_to_id() {
        let role = parse("---\nid: api-contract\n---\nbody").expect("role");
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
            assert_eq!(parse(text), Err(error), "{text}");
        }
    }

    #[test]
    fn higher_layers_override_and_bad_files_are_skipped() {
        let sources = [
            (
                "built-in/general.md",
                "---\nid: general\ntitle: Built-in\n---\nbase",
            ),
            ("built-in/security.md", "---\nid: security\n---\nsec"),
            ("personal/broken.md", "no header"),
            (
                "personal/general.md",
                "---\nid: general\ntitle: Mine\n---\noverride",
            ),
        ];
        let (roles, warnings) = resolve(sources);
        let view: Vec<_> = roles
            .iter()
            .map(|r| (r.id.as_str(), r.title.as_str(), r.body.as_str()))
            .collect();
        assert_eq!(
            view,
            vec![
                ("general", "Mine", "override"),
                ("security", "security", "sec")
            ]
        );
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].name, "personal/broken.md");
    }

    #[test]
    fn built_in_general_role_parses() {
        let role = parse(include_str!("../../../assets/roles/general.md")).expect("built-in role");
        assert_eq!(role.id, "general");
        assert!(role.paths.is_empty());
        assert!(role.body.starts_with("# Role"));
    }
}
