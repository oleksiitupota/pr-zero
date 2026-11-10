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

#[cfg(test)]
mod tests {
    use super::*;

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
