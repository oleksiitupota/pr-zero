//! One JSON file per key, written atomically.

use std::fs;
use std::path::PathBuf;

use pr_zero_core::ports::store::{Store, StoreError};

pub struct JsonStore {
    dir: PathBuf,
}

impl JsonStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, key: &str) -> Result<PathBuf, StoreError> {
        let plain = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !plain {
            return Err(StoreError(format!("bad key `{key}`")));
        }
        Ok(self.dir.join(format!("{key}.json")))
    }
}

impl Store for JsonStore {
    fn load(&self, key: &str) -> Result<Option<String>, StoreError> {
        match fs::read_to_string(self.path(key)?) {
            Ok(json) => Ok(Some(json)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(StoreError(error.to_string())),
        }
    }

    fn save(&self, key: &str, json: &str) -> Result<(), StoreError> {
        let path = self.path(key)?;
        let io = |error: std::io::Error| StoreError(error.to_string());
        fs::create_dir_all(&self.dir).map_err(io)?;
        // A rename replaces the file in one step, so readers never see a half-written document.
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, json).map_err(io)?;
        fs::rename(&temporary, &path).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_overwrites() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = JsonStore::new(dir.path().join("nested"));
        assert_eq!(store.load("runs"), Ok(None));
        store.save("runs", r#"{"a":1}"#).expect("save");
        store.save("runs", r#"{"a":2}"#).expect("overwrite");
        assert_eq!(store.load("runs"), Ok(Some(r#"{"a":2}"#.to_owned())));
        let left: Vec<_> = fs::read_dir(dir.path().join("nested"))
            .expect("dir")
            .flatten()
            .collect();
        assert_eq!(left.len(), 1, "no temporary file is left behind");
    }

    #[test]
    fn rejects_keys_that_are_not_plain_names() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = JsonStore::new(dir.path());
        for key in ["", "../evil", "a/b", "a.b"] {
            assert!(store.save(key, "{}").is_err(), "{key}");
            assert!(store.load(key).is_err(), "{key}");
        }
    }
}
