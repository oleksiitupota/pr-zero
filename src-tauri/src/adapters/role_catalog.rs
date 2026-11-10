//! Roles and the session settings template: bundled with the app, plus the user's own files.

use std::path::PathBuf;

use pr_zero_core::domain::roles::{RoleLayer, RoleSource};
use pr_zero_core::ports::role_catalog::{RoleCatalog, RoleCatalogError};

const BUILT_IN_ROLES: &[(&str, &str)] = &[
    (
        "general.md",
        include_str!("../../../assets/roles/general.md"),
    ),
    (
        "security.md",
        include_str!("../../../assets/roles/security.md"),
    ),
    (
        "performance.md",
        include_str!("../../../assets/roles/performance.md"),
    ),
    (
        "api-contract.md",
        include_str!("../../../assets/roles/api-contract.md"),
    ),
    (
        "rules-compliance.md",
        include_str!("../../../assets/roles/rules-compliance.md"),
    ),
];
const SESSION_SETTINGS_TEMPLATE: &str =
    include_str!("../../../assets/session-settings.template.json");
const BUILT_IN_MODES: &str = include_str!("../../../assets/modes.yaml");
const PERSONAL_MODES_FILE: &str = "modes.yaml";
const PERSONAL_ROLES_DIR: &str = "roles";
const PERSONAL_TEMPLATE_FILE: &str = "session-settings.template.json";

pub struct FileCatalog {
    /// The app's config folder; personal overrides live in it.
    config_dir: PathBuf,
}

impl FileCatalog {
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
        }
    }
}

impl RoleCatalog for FileCatalog {
    fn role_sources(&self) -> Result<Vec<RoleSource>, RoleCatalogError> {
        let mut sources: Vec<RoleSource> = BUILT_IN_ROLES
            .iter()
            .map(|(name, text)| RoleSource {
                layer: RoleLayer::BuiltIn,
                name: format!("built-in/{name}"),
                text: (*text).to_owned(),
            })
            .collect();
        let folder = self.config_dir.join(PERSONAL_ROLES_DIR);
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(sources),
            Err(error) => return Err(RoleCatalogError(error.to_string())),
        };
        let mut personal = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|extension| extension == "md") && path.is_file() {
                // An unreadable file is skipped like a malformed one; the review goes on without it.
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                personal.push(RoleSource {
                    layer: RoleLayer::Personal,
                    name: format!("personal/{}", entry.file_name().to_string_lossy()),
                    text,
                });
            }
        }
        personal.sort_by(|a, b| a.name.cmp(&b.name));
        sources.extend(personal);
        Ok(sources)
    }

    fn built_in_modes(&self) -> String {
        BUILT_IN_MODES.to_owned()
    }

    fn personal_modes(&self) -> Result<Option<String>, RoleCatalogError> {
        match std::fs::read_to_string(self.config_dir.join(PERSONAL_MODES_FILE)) {
            Ok(personal) => Ok(Some(personal)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(RoleCatalogError(error.to_string())),
        }
    }

    fn session_settings_template(&self) -> Result<String, RoleCatalogError> {
        match std::fs::read_to_string(self.config_dir.join(PERSONAL_TEMPLATE_FILE)) {
            Ok(personal) => Ok(personal),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(SESSION_SETTINGS_TEMPLATE.to_owned())
            }
            Err(error) => Err(RoleCatalogError(error.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pr_zero_core::domain::roles::resolve;

    #[test]
    fn built_in_roles_alone_when_nothing_is_personal() {
        let dir = tempfile::tempdir().expect("tempdir");
        let catalog = FileCatalog::new(dir.path());
        let sources = catalog.role_sources().expect("sources");
        assert_eq!(sources.len(), 5);
        let (roles, warnings) = resolve(&sources);
        assert_eq!((roles.len(), warnings.len()), (5, 0));
        assert_eq!(
            catalog.session_settings_template().expect("template"),
            SESSION_SETTINGS_TEMPLATE
        );
        assert_eq!(catalog.personal_modes(), Ok(None));
        std::fs::write(dir.path().join("modes.yaml"), "large_pr_files: 3\n").expect("write");
        assert_eq!(
            catalog.personal_modes(),
            Ok(Some("large_pr_files: 3\n".to_owned()))
        );
    }

    #[test]
    fn personal_files_override_and_add() {
        let dir = tempfile::tempdir().expect("tempdir");
        let roles_dir = dir.path().join("roles");
        std::fs::create_dir_all(&roles_dir).expect("mkdir");
        std::fs::write(
            roles_dir.join("general.md"),
            "---\nid: general\ntitle: Mine\n---\nmy rules",
        )
        .expect("write");
        std::fs::write(
            roles_dir.join("a11y.md"),
            "---\nid: a11y\n---\naccessibility",
        )
        .expect("write");
        std::fs::write(roles_dir.join("notes.txt"), "ignored").expect("write");
        std::fs::write(
            dir.path().join("session-settings.template.json"),
            "{\"mine\":true}",
        )
        .expect("write");

        let catalog = FileCatalog::new(dir.path());
        let (roles, _) = resolve(&catalog.role_sources().expect("sources"));
        let general = roles
            .iter()
            .find(|role| role.id == "general")
            .expect("general");
        assert_eq!(
            (general.title.as_str(), general.layer),
            ("Mine", RoleLayer::Personal)
        );
        assert!(roles.iter().any(|role| role.id == "a11y"));
        assert_eq!(roles.len(), 6);
        assert_eq!(
            catalog.session_settings_template().expect("template"),
            "{\"mine\":true}"
        );
    }
}
