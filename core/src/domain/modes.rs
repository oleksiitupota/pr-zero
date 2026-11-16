//! Which review mode to suggest for a pull request.

use super::config::Config;
use super::review::Mode;

/// What is known about the change before the review starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeFacts {
    /// Changed lines in core files only.
    pub core_lines: u32,
    pub large: bool,
    /// Changed files that look security-sensitive.
    pub security_matches: u32,
}

/// A deep review for large or security-heavy changes, a quick one for small harmless ones.
pub fn suggest(facts: ModeFacts, config: &Config) -> Mode {
    if facts.large || facts.security_matches >= config.deep_min_security_matches {
        Mode::Deep
    } else if facts.core_lines <= config.quick_max_core_lines && facts.security_matches == 0 {
        Mode::Quick
    } else {
        Mode::Standard
    }
}

/// The numbers a modes file can set, as the settings screen edits them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Thresholds {
    pub quick_max_core_lines: u32,
    pub deep_min_security_matches: u32,
    pub standard_extra_roles: u32,
    pub large_pr_lines: u32,
    pub large_pr_files: u32,
}

impl Thresholds {
    pub fn of(config: &Config) -> Self {
        Self {
            quick_max_core_lines: config.quick_max_core_lines,
            deep_min_security_matches: config.deep_min_security_matches,
            standard_extra_roles: u32::try_from(config.standard_extra_roles).unwrap_or(u32::MAX),
            large_pr_lines: config.large_pr_lines,
            large_pr_files: config.large_pr_files,
        }
    }

    fn keyed(&self) -> [(&'static str, u32); 5] {
        [
            ("quick_max_core_lines", self.quick_max_core_lines),
            ("deep_min_security_matches", self.deep_min_security_matches),
            ("standard_extra_roles", self.standard_extra_roles),
            ("large_pr_lines", self.large_pr_lines),
            ("large_pr_files", self.large_pr_files),
        ]
    }
}

/// The modes file that turns `base` into `wanted`. Only what differs is written, so a lower
/// layer keeps deciding the rest; none when nothing differs.
pub fn file_for(wanted: &Thresholds, base: &Thresholds) -> Option<String> {
    let lines: Vec<String> = wanted
        .keyed()
        .iter()
        .zip(base.keyed())
        .filter(|((_, value), (_, default))| value != default)
        .map(|((key, value), _)| format!("{key}: {value}\n"))
        .collect();
    (!lines.is_empty()).then(|| lines.concat())
}

/// Applies one modes file on top of the thresholds; returns the lines it could not use.
pub fn apply_file(config: &mut Config, text: &str) -> Vec<String> {
    let mut unused = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let parsed = line
            .split_once(':')
            .and_then(|(key, value)| Some((key.trim(), value.trim().parse::<u32>().ok()?)));
        let known = parsed.is_some_and(|(key, value)| set(config, key, value));
        if !known {
            unused.push(line.to_owned());
        }
    }
    unused
}

/// False for a key the modes file does not define.
fn set(config: &mut Config, key: &str, value: u32) -> bool {
    match key {
        "quick_max_core_lines" => config.quick_max_core_lines = value,
        "deep_min_security_matches" => config.deep_min_security_matches = value,
        "standard_extra_roles" => {
            config.standard_extra_roles = usize::try_from(value).unwrap_or(usize::MAX);
        }
        "large_pr_lines" => config.large_pr_lines = value,
        "large_pr_files" => config.large_pr_files = value,
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_file_states_the_defaults() {
        let mut config = Config {
            quick_max_core_lines: 0,
            deep_min_security_matches: 0,
            standard_extra_roles: 0,
            large_pr_lines: 0,
            large_pr_files: 0,
            ..Config::default()
        };
        let unused = apply_file(&mut config, include_str!("../../../assets/modes.yaml"));
        assert!(unused.is_empty(), "{unused:?}");
        assert_eq!(config, Config::default());
    }

    #[test]
    fn later_files_override_and_bad_lines_are_reported() {
        let mut config = Config::default();
        let repo = "quick_max_core_lines: 50   # small team\nlarge_pr_files: 30\n";
        assert!(apply_file(&mut config, repo).is_empty());
        let personal =
            "quick_max_core_lines: 80\nunknown_key: 1\nlarge_pr_lines: many\njust text\n";
        assert_eq!(
            apply_file(&mut config, personal),
            vec!["unknown_key: 1", "large_pr_lines: many", "just text"]
        );
        assert_eq!(
            (
                config.quick_max_core_lines,
                config.large_pr_files,
                config.large_pr_lines
            ),
            (80, 30, 400)
        );
    }

    #[test]
    fn a_written_file_holds_only_the_differences_and_reads_back() {
        let base = Thresholds::of(&Config::default());
        assert_eq!(file_for(&base, &base), None);
        let wanted = Thresholds {
            quick_max_core_lines: 80,
            standard_extra_roles: 3,
            ..base
        };
        let file = file_for(&wanted, &base).expect("differs");
        assert_eq!(file, "quick_max_core_lines: 80\nstandard_extra_roles: 3\n");
        let mut config = Config::default();
        assert!(apply_file(&mut config, &file).is_empty());
        assert_eq!(Thresholds::of(&config), wanted);
    }

    #[test]
    fn suggests_by_size_and_security() {
        let config = Config::default();
        let cases = [
            ((0, false, 0), Mode::Quick),
            ((200, false, 0), Mode::Quick),
            ((201, false, 0), Mode::Standard),
            ((50, false, 1), Mode::Standard),
            ((50, false, 2), Mode::Deep),
            ((50, true, 0), Mode::Deep),
            ((900, true, 3), Mode::Deep),
        ];
        for ((core_lines, large, security_matches), expected) in cases {
            let facts = ModeFacts {
                core_lines,
                large,
                security_matches,
            };
            assert_eq!(suggest(facts, &config), expected, "{facts:?}");
        }
    }
}
