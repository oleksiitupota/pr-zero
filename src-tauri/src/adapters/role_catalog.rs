//! Roles and the session settings template: bundled with the app, plus the user's own files.

use std::path::PathBuf;

use pr_zero_core::domain::roles::{
    RoleLayer, RoleReference, RoleSource, ROLE_FILE, ROLE_REFERENCES_DIR,
};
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
/// Reference files read for one role folder; more are left out.
const MAX_REFERENCES: usize = 20;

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
                references: Vec::new(),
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
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.extension().is_some_and(|extension| extension == "md") && path.is_file() {
                // An unreadable file is skipped like a malformed one; the review goes on without it.
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                personal.push(RoleSource {
                    layer: RoleLayer::Personal,
                    name: format!("personal/{name}"),
                    text,
                    references: Vec::new(),
                });
            } else if path.join(ROLE_FILE).is_file() {
                // A role kept as a folder, with the files it refers to next to it.
                let text = std::fs::read_to_string(path.join(ROLE_FILE)).unwrap_or_default();
                personal.push(RoleSource {
                    layer: RoleLayer::Personal,
                    name: format!("personal/{name}/{ROLE_FILE}"),
                    text,
                    references: references_in(&path.join(ROLE_REFERENCES_DIR)),
                });
            }
        }
        personal.sort_by(|a, b| a.name.cmp(&b.name));
        sources.extend(personal);
        Ok(sources)
    }

    fn save_personal_role(&self, file_name: &str, text: &str) -> Result<(), RoleCatalogError> {
        let path = self.personal_roles_dir()?.join(plain_name(file_name)?);
        std::fs::write(path, text).map_err(|error| RoleCatalogError(error.to_string()))
    }

    fn remove_personal_role(&self, file_name: &str) -> Result<(), RoleCatalogError> {
        let path = self.personal_roles_dir()?.join(plain_name(file_name)?);
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(RoleCatalogError(error.to_string()))
            }
            _ => Ok(()),
        }
    }

    fn personal_roles_dir(&self) -> Result<PathBuf, RoleCatalogError> {
        let folder = self.config_dir.join(PERSONAL_ROLES_DIR);
        std::fs::create_dir_all(&folder).map_err(|error| RoleCatalogError(error.to_string()))?;
        Ok(folder)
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

    fn save_personal_modes(&self, text: Option<&str>) -> Result<(), RoleCatalogError> {
        let path = self.config_dir.join(PERSONAL_MODES_FILE);
        let done = match text {
            Some(text) => {
                std::fs::create_dir_all(&self.config_dir).and_then(|()| std::fs::write(path, text))
            }
            None => match std::fs::remove_file(path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        done.map_err(|error| RoleCatalogError(error.to_string()))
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

/// The markdown files of a role folder's references; a missing folder has none.
fn references_in(folder: &std::path::Path) -> Vec<RoleReference> {
    let mut references = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if references.len() < MAX_REFERENCES
            && path.extension().is_some_and(|extension| extension == "md")
            && path.is_file()
        {
            references.push(RoleReference {
                name: entry.file_name().to_string_lossy().into_owned(),
                text: std::fs::read_to_string(&path).unwrap_or_default(),
            });
        }
    }
    references.sort_by(|a, b| a.name.cmp(&b.name));
    references
}

/// Only a role file in the folder, or the role file of a role folder, may be written or removed.
fn plain_name(file_name: &str) -> Result<&str, RoleCatalogError> {
    use std::path::Component;
    let path = std::path::Path::new(file_name);
    let parts: Vec<Component<'_>> = path.components().collect();
    let plain = matches!(parts.len(), 1 | 2)
        && parts
            .iter()
            .all(|part| matches!(part, Component::Normal(_)))
        && (parts.len() == 1 || path.file_name().is_some_and(|name| name == ROLE_FILE))
        && path.extension().is_some_and(|extension| extension == "md");
    match plain {
        true => Ok(file_name),
        false => Err(RoleCatalogError(format!("unsafe file name `{file_name}`"))),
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
        catalog
            .save_personal_modes(Some("large_pr_files: 5\n"))
            .expect("saved");
        assert_eq!(
            catalog.personal_modes(),
            Ok(Some("large_pr_files: 5\n".to_owned()))
        );
        catalog.save_personal_modes(None).expect("removed");
        catalog.save_personal_modes(None).expect("already gone");
        assert_eq!(catalog.personal_modes(), Ok(None));
    }

    #[test]
    fn saves_replaces_and_removes_a_personal_role() {
        let dir = tempfile::tempdir().expect("tempdir");
        let catalog = FileCatalog::new(dir.path());
        let path = dir.path().join("roles").join("a11y.md");
        catalog
            .save_personal_role("a11y.md", "first")
            .expect("saved");
        catalog
            .save_personal_role("a11y.md", "second")
            .expect("replaced");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "second");
        assert_eq!(catalog.role_sources().expect("sources").len(), 6);

        for unsafe_name in ["../a11y.md", "sub/a11y.md", "a11y.txt", ""] {
            assert!(
                catalog.save_personal_role(unsafe_name, "x").is_err(),
                "{unsafe_name}"
            );
            assert!(
                catalog.remove_personal_role(unsafe_name).is_err(),
                "{unsafe_name}"
            );
        }

        catalog.remove_personal_role("a11y.md").expect("removed");
        catalog
            .remove_personal_role("a11y.md")
            .expect("already gone");
        assert!(!path.exists());
    }

    #[test]
    fn reads_a_role_folder_with_its_references_and_saves_its_role_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let folder = dir.path().join("roles").join("verify");
        std::fs::create_dir_all(folder.join("references")).expect("mkdir");
        std::fs::write(folder.join("ROLE.md"), "---\nid: verify\n---\nsteps").expect("write");
        std::fs::write(folder.join("references/rules.md"), "RULES").expect("write");
        std::fs::write(folder.join("references/notes.txt"), "ignored").expect("write");
        std::fs::create_dir_all(dir.path().join("roles/not-a-role")).expect("mkdir");

        let catalog = FileCatalog::new(dir.path());
        let sources = catalog.role_sources().expect("sources");
        assert_eq!(sources.len(), 6);
        let verify = sources.last().expect("the folder role");
        assert_eq!(verify.name, "personal/verify/ROLE.md");
        let names: Vec<&str> = verify.references.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["rules.md"]);

        catalog
            .save_personal_role("verify/ROLE.md", "---\nid: verify\n---\nedited")
            .expect("saved in place");
        let text = std::fs::read_to_string(folder.join("ROLE.md")).expect("read");
        assert!(text.ends_with("edited"));
        assert!(catalog
            .save_personal_role("verify/references/rules.md", "x")
            .is_err());
        assert!(catalog.save_personal_role("verify/other.md", "x").is_err());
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
