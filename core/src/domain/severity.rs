//! Severity levels as data: the app acts on their properties, never on their names.

use serde::{Deserialize, Serialize};

use super::config::Config;

/// What the agent writes in a finding: lowercase letters, digits and dashes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(transparent)]
pub struct SeverityId(String);

impl SeverityId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where an accepted finding of a level is published.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum PostedAs {
    /// An inline thread on the lines.
    Thread,
    /// A note in the body of the review.
    Summary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SeverityLevel {
    pub id: SeverityId,
    /// The user's own name; none shows a translated label for well-known ids, else the id.
    pub name: Option<String>,
    /// When to use the level; the agent reads it.
    pub description: String,
    /// An accepted finding of this level suggests asking for changes.
    pub blocks_merge: bool,
    pub posted_as: PostedAs,
    /// A skeptic tries to refute findings of this level.
    pub checked: bool,
}

/// Ordered from the most severe; a run keeps its own copy so later edits leave it alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(transparent)]
pub struct SeverityLevels(Vec<SeverityLevel>);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SeverityLevelsError {
    #[error("between {min} and {max} severity levels are needed")]
    Count { min: usize, max: usize },
    #[error("`{0}` is not a valid level id: use lowercase letters, digits and dashes")]
    BadId(String),
    #[error("the level id `{0}` is used twice")]
    DuplicateId(String),
    #[error("at least one level must not block merging")]
    AllBlocking,
}

/// The level a finding ends up with, and what the agent wrote when that had to be repaired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSeverity {
    pub id: SeverityId,
    pub written: Option<String>,
}

fn level(
    id: &str,
    description: &str,
    blocks_merge: bool,
    posted_as: PostedAs,
    checked: bool,
) -> SeverityLevel {
    SeverityLevel {
        id: SeverityId::new(id),
        name: None,
        description: description.to_owned(),
        blocks_merge,
        posted_as,
        checked,
    }
}

impl Default for SeverityLevels {
    fn default() -> Self {
        Self(vec![
            level(
                "critical",
                "A failure scenario traced end to end to data loss, a wrong amount of money, a leaked \
                 secret, a security hole or a crash in production.",
                true,
                PostedAs::Thread,
                true,
            ),
            level(
                "major",
                "A real defect with a concrete failure scenario that should be fixed before merging.",
                true,
                PostedAs::Thread,
                true,
            ),
            level(
                "minor",
                "A real but narrow problem: a missed edge case, a small risk, or a question whether \
                 the behaviour is intended.",
                false,
                PostedAs::Thread,
                true,
            ),
            level(
                "nit",
                "Style, naming, comments and small cleanups; safe to merge without them.",
                false,
                PostedAs::Summary,
                false,
            ),
        ])
    }
}

impl SeverityLevels {
    /// The three fixed levels runs had before levels became settings; old runs behave as before.
    pub fn legacy() -> Self {
        Self(vec![
            level(
                "critical",
                "A defect that, once merged, can cause a security breach, data loss, wrong results \
                 or a crash.",
                true,
                PostedAs::Thread,
                true,
            ),
            level(
                "warning",
                "A real problem worth fixing that does not block merging.",
                false,
                PostedAs::Thread,
                true,
            ),
            level(
                "suggestion",
                "A minor improvement; the change is safe to merge without it.",
                false,
                PostedAs::Summary,
                false,
            ),
        ])
    }

    /// Cleans up what the user typed and refuses a set the app cannot work with.
    pub fn new(levels: Vec<SeverityLevel>, config: &Config) -> Result<Self, SeverityLevelsError> {
        let (min, max) = (config.min_severity_levels, config.max_severity_levels);
        if !(min..=max).contains(&levels.len()) {
            return Err(SeverityLevelsError::Count { min, max });
        }
        let mut kept: Vec<SeverityLevel> = Vec::new();
        for level in levels {
            let id = level.id.as_str().trim().to_lowercase();
            let valid = !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !valid {
                return Err(SeverityLevelsError::BadId(id));
            }
            if kept.iter().any(|known| known.id.as_str() == id) {
                return Err(SeverityLevelsError::DuplicateId(id));
            }
            let name: String = level
                .name
                .unwrap_or_default()
                .trim()
                .chars()
                .take(config.max_severity_name_chars)
                .collect();
            let description = level.description.trim().chars();
            kept.push(SeverityLevel {
                id: SeverityId::new(id),
                name: Some(name).filter(|name| !name.is_empty()),
                description: description
                    .take(config.max_severity_description_chars)
                    .collect(),
                ..level
            });
        }
        if kept.iter().all(|level| level.blocks_merge) {
            return Err(SeverityLevelsError::AllBlocking);
        }
        Ok(Self(kept))
    }

    pub fn levels(&self) -> &[SeverityLevel] {
        &self.0
    }

    pub fn get(&self, id: &SeverityId) -> Option<&SeverityLevel> {
        self.0.iter().find(|level| &level.id == id)
    }

    /// Position from the most severe; an unknown id sorts after every level.
    pub fn rank(&self, id: &SeverityId) -> usize {
        self.0
            .iter()
            .position(|level| &level.id == id)
            .unwrap_or(self.0.len())
    }

    pub fn blocks_merge(&self, id: &SeverityId) -> bool {
        self.get(id).is_some_and(|level| level.blocks_merge)
    }

    /// An unknown id gets a thread, so nothing serious hides in the body.
    pub fn posted_as(&self, id: &SeverityId) -> PostedAs {
        self.get(id)
            .map_or(PostedAs::Thread, |level| level.posted_as)
    }

    pub fn blocking(&self) -> impl Iterator<Item = &SeverityLevel> {
        self.0.iter().filter(|level| level.blocks_merge)
    }

    pub fn checked(&self) -> impl Iterator<Item = &SeverityLevel> {
        self.0.iter().filter(|level| level.checked)
    }

    /// Where an unproven or unrecognised finding goes: the most severe level that does not block.
    pub fn fallback(&self) -> Option<&SeverityLevel> {
        self.0
            .iter()
            .find(|level| !level.blocks_merge)
            .or_else(|| self.0.last())
    }

    /// A question needs a thread to be answered in, and must not block on its own.
    pub fn question(&self) -> Option<&SeverityLevel> {
        self.0
            .iter()
            .find(|level| !level.blocks_merge && level.posted_as == PostedAs::Thread)
            .or_else(|| self.fallback())
    }

    /// Repairs, never rejects: the id in any case or spacing, the old fixed names, else the fallback.
    pub fn resolve(&self, written: Option<&str>) -> Option<ResolvedSeverity> {
        let raw = written.unwrap_or_default().trim();
        let key: String = raw
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase();
        let known = |level: Option<&SeverityLevel>| {
            level.map(|level| ResolvedSeverity {
                id: level.id.clone(),
                written: None,
            })
        };
        if let Some(found) = known(self.0.iter().find(|level| level.id.as_str() == key)) {
            return Some(found);
        }
        let legacy = match key.as_str() {
            "critical" => known(self.0.first()),
            "warning" => known(self.fallback()),
            "suggestion" => known(self.0.last()),
            _ => None,
        };
        legacy.or_else(|| {
            self.fallback().map(|level| ResolvedSeverity {
                id: level.id.clone(),
                written: Some(raw.to_owned()),
            })
        })
    }

    /// How a published comment names the level.
    pub fn label(&self, id: &SeverityId) -> String {
        if let Some(name) = self.get(id).and_then(|level| level.name.clone()) {
            return name;
        }
        let mut chars = id.as_str().chars();
        chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(chars).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(levels: &SeverityLevels) -> Vec<&str> {
        levels
            .levels()
            .iter()
            .map(|level| level.id.as_str())
            .collect()
    }

    fn custom(id: &str, blocks_merge: bool) -> SeverityLevel {
        SeverityLevel {
            name: Some(format!("  {id} name ")),
            description: format!(" {id} "),
            ..level(id, "", blocks_merge, PostedAs::Thread, false)
        }
    }

    #[test]
    fn the_built_in_sets_are_valid() {
        let config = Config::default();
        for (set, expected) in [
            (
                SeverityLevels::default(),
                vec!["critical", "major", "minor", "nit"],
            ),
            (
                SeverityLevels::legacy(),
                vec!["critical", "warning", "suggestion"],
            ),
        ] {
            assert_eq!(ids(&set), expected);
            let again = SeverityLevels::new(set.levels().to_vec(), &config).expect("valid");
            assert_eq!(again, set);
        }
    }

    #[test]
    fn validation_cleans_up_and_refuses_unusable_sets() {
        let config = Config::default();
        let too_many = (0..=config.max_severity_levels)
            .map(|n| custom(&format!("l{n}"), false))
            .collect();
        let count = SeverityLevelsError::Count { min: 2, max: 8 };
        type Case<'a> = (
            Vec<SeverityLevel>,
            Result<Vec<&'a str>, SeverityLevelsError>,
        );
        let cases: Vec<Case> = vec![
            (
                vec![custom(" Blocker ", true), custom("low-1", false)],
                Ok(vec!["blocker", "low-1"]),
            ),
            (vec![custom("only", false)], Err(count.clone())),
            (too_many, Err(count)),
            (
                vec![custom("a b", false), custom("c", false)],
                Err(SeverityLevelsError::BadId("a b".into())),
            ),
            (
                vec![custom("", false), custom("c", false)],
                Err(SeverityLevelsError::BadId(String::new())),
            ),
            (
                vec![custom("high", false), custom("HIGH", false)],
                Err(SeverityLevelsError::DuplicateId("high".into())),
            ),
            (
                vec![custom("a", true), custom("b", true)],
                Err(SeverityLevelsError::AllBlocking),
            ),
        ];
        for (levels, expected) in cases {
            let result = SeverityLevels::new(levels.clone(), &config);
            match (&result, expected) {
                (Ok(set), Ok(expected)) => assert_eq!(ids(set), expected),
                (Err(error), Err(expected)) => assert_eq!(error, &expected),
                (result, expected) => panic!("{levels:?}: {result:?} != {expected:?}"),
            }
        }
        let set =
            SeverityLevels::new(vec![custom("a", true), custom("b", false)], &config).expect("ok");
        let first = &set.levels()[0];
        assert_eq!(
            (first.name.as_deref(), first.description.as_str()),
            (Some("a name"), "a")
        );
        let unnamed = SeverityLevel {
            name: Some("  ".into()),
            ..custom("c", false)
        };
        let set = SeverityLevels::new(vec![custom("a", true), unnamed], &config).expect("ok");
        assert_eq!(set.levels()[1].name, None, "a blank name is no name");
    }

    #[test]
    fn repairs_what_the_agent_wrote() {
        let written = |raw: &str| Some(raw.to_owned());
        let cases = [
            // The current set: ids in any case or spacing, old names, anything else.
            (SeverityLevels::default(), Some("major"), "major", None),
            (SeverityLevels::default(), Some(" Major "), "major", None),
            (SeverityLevels::default(), Some("N I T"), "nit", None),
            (
                SeverityLevels::default(),
                Some("CRITICAL"),
                "critical",
                None,
            ),
            (SeverityLevels::default(), Some("WARNING"), "minor", None),
            (SeverityLevels::default(), Some("SUGGESTION"), "nit", None),
            (
                SeverityLevels::default(),
                Some(" BLOCKER "),
                "minor",
                written("BLOCKER"),
            ),
            (SeverityLevels::default(), None, "minor", written("")),
            // Old runs read their files unchanged.
            (SeverityLevels::legacy(), Some("CRITICAL"), "critical", None),
            (SeverityLevels::legacy(), Some("WARNING"), "warning", None),
            (
                SeverityLevels::legacy(),
                Some("suggestion"),
                "suggestion",
                None,
            ),
            (
                SeverityLevels::legacy(),
                Some("major"),
                "warning",
                written("major"),
            ),
        ];
        for (set, raw, id, mark) in cases {
            let resolved = set.resolve(raw).expect("a level");
            assert_eq!(
                (resolved.id.as_str(), resolved.written),
                (id, mark),
                "{raw:?}"
            );
        }
        assert_eq!(SeverityLevels(Vec::new()).resolve(Some("x")), None);
    }

    #[test]
    fn lookups_follow_the_properties() {
        let only_summary = SeverityLevels(vec![
            level("stop", "", true, PostedAs::Thread, true),
            level("note", "", false, PostedAs::Summary, false),
        ]);
        let hand_edited = SeverityLevels(vec![level("x", "", true, PostedAs::Thread, true)]);
        let cases = [
            (SeverityLevels::default(), "minor", "minor"),
            (SeverityLevels::legacy(), "warning", "warning"),
            (only_summary, "note", "note"),
            (hand_edited, "x", "x"),
        ];
        for (set, fallback, question) in cases {
            let id = |level: Option<&SeverityLevel>| level.map(|l| l.id.as_str().to_owned());
            assert_eq!(id(set.fallback()).as_deref(), Some(fallback));
            assert_eq!(id(set.question()).as_deref(), Some(question));
        }
        let set = SeverityLevels::default();
        let rank = |id: &str| set.rank(&SeverityId::new(id));
        assert_eq!((rank("critical"), rank("nit"), rank("unknown")), (0, 3, 4));
        assert!(set.blocks_merge(&SeverityId::new("major")));
        assert!(!set.blocks_merge(&SeverityId::new("minor")));
        assert_eq!(set.posted_as(&SeverityId::new("nit")), PostedAs::Summary);
        assert_eq!(set.posted_as(&SeverityId::new("gone")), PostedAs::Thread);
        assert_eq!(set.label(&SeverityId::new("nit")), "Nit");
        let named = SeverityLevels(vec![SeverityLevel {
            name: Some("Must fix".into()),
            ..level("p0", "", true, PostedAs::Thread, true)
        }]);
        assert_eq!(named.label(&SeverityId::new("p0")), "Must fix");
    }
}
