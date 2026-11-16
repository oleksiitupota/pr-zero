//! The user's own review roles: what exists, and editing their files from the settings screen.

use serde::Serialize;

use super::Deps;
use crate::domain::roles::{self, RoleLayer, RoleParseError, RoleSource};
use crate::ports::role_catalog::RoleCatalogError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub layer: RoleLayer,
    /// The user's own file stands in for a role the app ships.
    pub replaces_built_in: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleList {
    pub roles: Vec<RoleInfo>,
    /// Role files that could not be read and are left out of reviews.
    pub skipped_files: Vec<String>,
}

/// The whole file of a role, header included, as the editor shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleDraft {
    pub id: String,
    pub text: String,
    /// The user has a file for this role already; otherwise saving makes one.
    pub own: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PersonalRoleError {
    #[error("unknown role")]
    UnknownRole,
    #[error("the role cannot be saved: {0}")]
    BadFile(#[from] RoleParseError),
    #[error("another role of yours already has the id `{0}`")]
    IdTaken(String),
    #[error("the role text is too long")]
    TooLarge,
    #[error(transparent)]
    Catalog(#[from] RoleCatalogError),
}

/// The roles every review can use, whatever the repository adds on top.
pub fn list_roles(deps: &Deps) -> Result<RoleList, PersonalRoleError> {
    let sources = deps.roles.role_sources()?;
    let (resolved, warnings) = roles::resolve(&sources);
    let roles = resolved
        .into_iter()
        .map(|role| RoleInfo {
            replaces_built_in: role.layer == RoleLayer::Personal
                && roles::source_of(&sources, RoleLayer::BuiltIn, &role.id).is_some(),
            id: role.id,
            title: role.title,
            description: role.description,
            layer: role.layer,
        })
        .collect();
    Ok(RoleList {
        roles,
        skipped_files: warnings.into_iter().map(|warning| warning.name).collect(),
    })
}

/// A starting point for a new role; nothing is stored until it is saved.
pub fn new_role(deps: &Deps) -> Result<RoleDraft, PersonalRoleError> {
    let (resolved, _) = roles::resolve(&deps.roles.role_sources()?);
    let id = roles::free_id(&resolved);
    Ok(RoleDraft {
        text: roles::starter(&id),
        id,
        own: false,
    })
}

/// The text to edit: the user's file, or the shipped role their version would start from.
pub fn read_role(deps: &Deps, id: &str) -> Result<RoleDraft, PersonalRoleError> {
    let sources = deps.roles.role_sources()?;
    let own = roles::source_of(&sources, RoleLayer::Personal, id);
    let source = own
        .or_else(|| roles::source_of(&sources, RoleLayer::BuiltIn, id))
        .ok_or(PersonalRoleError::UnknownRole)?;
    Ok(RoleDraft {
        id: id.to_owned(),
        text: source.text.clone(),
        own: own.is_some(),
    })
}

/// Saves the edited text as the user's file of the role; `id` is the role the editor was opened for.
pub fn save_role(deps: &Deps, id: &str, text: &str) -> Result<RoleList, PersonalRoleError> {
    if text.len() > deps.config.max_repo_file_bytes {
        return Err(PersonalRoleError::TooLarge);
    }
    let edited = roles::parse(RoleLayer::Personal, text)?;
    let sources = deps.roles.role_sources()?;
    let own_file = roles::source_of(&sources, RoleLayer::Personal, id).map(file_name);
    let new_file = format!("{}.md", edited.id);
    // Two files with one id would silently shadow each other; a new file never replaces another.
    let clashes = sources
        .iter()
        .filter(|source| source.layer == RoleLayer::Personal)
        .filter(|source| Some(file_name(source)) != own_file)
        .any(|other| {
            file_name(other) == new_file
                || roles::parse(RoleLayer::Personal, &other.text)
                    .is_ok_and(|role| role.id == edited.id)
        });
    let file = own_file.unwrap_or(&new_file);
    if clashes {
        return Err(PersonalRoleError::IdTaken(edited.id));
    }
    deps.roles.save_personal_role(file, text)?;
    list_roles(deps)
}

/// Removes the user's file of a role; a shipped role with the same id is used again.
pub fn delete_role(deps: &Deps, id: &str) -> Result<RoleList, PersonalRoleError> {
    let sources = deps.roles.role_sources()?;
    let own = roles::source_of(&sources, RoleLayer::Personal, id)
        .ok_or(PersonalRoleError::UnknownRole)?;
    deps.roles.remove_personal_role(file_name(own))?;
    list_roles(deps)
}

/// Source names are the layer, then the path of the file inside the roles folder.
fn file_name(source: &RoleSource) -> &str {
    let inside = source.name.split_once('/');
    inside.map_or(source.name.as_str(), |(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::harness;

    fn role<'a>(list: &'a RoleList, id: &str) -> &'a RoleInfo {
        let found = list.roles.iter().find(|role| role.id == id);
        found.unwrap_or_else(|| panic!("no role {id}"))
    }

    #[test]
    fn my_version_of_a_shipped_role_replaces_it_until_deleted() {
        let h = harness();
        let list = list_roles(&h.deps).expect("list");
        assert_eq!(list.roles.len(), 5);
        assert!(list
            .roles
            .iter()
            .all(|role| role.layer == RoleLayer::BuiltIn && !role.replaces_built_in));

        let draft = read_role(&h.deps, "security").expect("shipped text");
        assert!(!draft.own && draft.text.starts_with("---\nid: security"));
        assert!(
            h.roles.files.lock().expect("lock").is_empty(),
            "reading saves nothing"
        );

        let edited = draft.text.replace("title: Security", "title: My security");
        let list = save_role(&h.deps, "security", &edited).expect("saved");
        let mine = role(&list, "security");
        assert_eq!(
            (mine.title.as_str(), mine.layer, mine.replaces_built_in),
            ("My security", RoleLayer::Personal, true)
        );
        assert_eq!(list.roles.len(), 5);
        let again = read_role(&h.deps, "security").expect("my text");
        assert!(again.own && again.text == edited);

        let list = delete_role(&h.deps, "security").expect("deleted");
        assert_eq!(role(&list, "security").layer, RoleLayer::BuiltIn);
        assert_eq!(
            delete_role(&h.deps, "security"),
            Err(PersonalRoleError::UnknownRole),
            "a shipped role cannot be deleted"
        );
    }

    #[test]
    fn a_new_role_is_stored_on_save_and_may_choose_its_id() {
        let h = harness();
        let draft = new_role(&h.deps).expect("draft");
        assert_eq!((draft.id.as_str(), draft.own), ("my-focus", false));
        assert_eq!(list_roles(&h.deps).expect("list").roles.len(), 5);

        let text = draft.text.replace("id: my-focus", "id: a11y");
        let list = save_role(&h.deps, &draft.id, &text).expect("saved");
        assert_eq!(role(&list, "a11y").layer, RoleLayer::Personal);
        assert!(!role(&list, "a11y").replaces_built_in);
        let files = h.roles.files.lock().expect("lock").clone();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "a11y.md");

        // Renaming the id later keeps the one file.
        let renamed = text.replace("id: a11y", "id: access");
        let list = save_role(&h.deps, "a11y", &renamed).expect("saved");
        assert_eq!(list.roles.len(), 6);
        assert_eq!(h.roles.files.lock().expect("lock")[0].0, "a11y.md");
        assert_eq!(new_role(&h.deps).expect("draft").id, "my-focus");
    }

    #[test]
    fn refuses_text_that_would_not_work() {
        let h = harness();
        let draft = new_role(&h.deps).expect("draft");
        save_role(&h.deps, &draft.id, &draft.text).expect("saved");
        let second = new_role(&h.deps).expect("draft");
        assert_eq!(second.id, "my-focus-2");

        let clash = second.text.replace("id: my-focus-2", "id: my-focus");
        assert_eq!(
            save_role(&h.deps, &second.id, &clash),
            Err(PersonalRoleError::IdTaken("my-focus".into()))
        );
        assert_eq!(
            save_role(&h.deps, &second.id, "no header"),
            Err(PersonalRoleError::BadFile(
                RoleParseError::MissingFrontmatter
            ))
        );
        assert_eq!(
            save_role(&h.deps, &second.id, "---\nid: ../up\n---\nx"),
            Err(PersonalRoleError::BadFile(RoleParseError::BadId))
        );
        let long = format!("{}{}", second.text, "x".repeat(70_000));
        assert_eq!(
            save_role(&h.deps, &second.id, &long),
            Err(PersonalRoleError::TooLarge)
        );
        assert_eq!(
            read_role(&h.deps, "../nope"),
            Err(PersonalRoleError::UnknownRole)
        );
        assert_eq!(h.roles.files.lock().expect("lock").len(), 1);
    }
}
