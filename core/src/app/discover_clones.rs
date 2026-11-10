//! Finds local clones below a folder and remembers where each repository lives.

use std::path::Path;

use super::runs::StateError;
use super::{settings, Deps};
use crate::domain::pr::remote_slug;
use crate::domain::settings::Settings;
use crate::ports::vcs::VcsError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DiscoverError {
    #[error(transparent)]
    State(#[from] StateError),
    #[error("no folder to look in is set")]
    NoFolder,
    #[error("looking for clones failed: {0}")]
    Failed(#[from] VcsError),
}

/// Looks in the given folder, or the remembered one; known repositories keep their path.
pub async fn discover_clones(deps: &Deps, root: Option<&str>) -> Result<Settings, DiscoverError> {
    let root = match root.map(str::trim).filter(|root| !root.is_empty()) {
        Some(root) => root.to_owned(),
        None => settings::load(deps)?
            .clones_root
            .ok_or(DiscoverError::NoFolder)?,
    };
    let found = deps.vcs.find_clones(Path::new(&root)).await?;
    Ok(settings::update(deps, |settings| {
        settings.clones_root = Some(root);
        for clone in found {
            if let Some(slug) = remote_slug(&clone.origin) {
                settings.clones.entry(slug).or_insert(clone.path);
            }
        }
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::harness;
    use crate::ports::vcs::FoundClone;
    use pollster::block_on;

    #[test]
    fn remembers_found_clones_without_replacing_known_ones() {
        let h = harness();
        assert_eq!(
            block_on(discover_clones(&h.deps, None)),
            Err(DiscoverError::NoFolder)
        );
        settings::update(&h.deps, |settings| {
            settings
                .clones
                .insert("acme/web".into(), "/mine/web".into());
        })
        .expect("seeded");
        let clone = |path: &str, origin: &str| FoundClone {
            path: path.into(),
            origin: origin.into(),
        };
        *h.vcs.clones.lock().expect("lock") = vec![
            clone("/code/web", "git@github.com:acme/web.git"),
            clone("/code/api", "https://github.com/acme/api"),
            clone("/code/other", "https://gitlab.com/acme/other.git"),
        ];

        let saved = block_on(discover_clones(&h.deps, Some(" /code "))).expect("found");
        assert_eq!(saved.clones_root.as_deref(), Some("/code"));
        assert_eq!(saved.clones["acme/web"], "/mine/web");
        assert_eq!(saved.clones["acme/api"], "/code/api");
        assert_eq!(saved.clones.len(), 2);

        // The remembered folder is used when none is given.
        block_on(discover_clones(&h.deps, None)).expect("again");
        assert_eq!(
            h.vcs.calls.lock().expect("lock").last().expect("call"),
            "find_clones /code"
        );
    }
}
