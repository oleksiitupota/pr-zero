//! Shell quoting, kept in one place and tested.

/// One POSIX shell word: single quotes, with embedded single quotes closed and reopened.
pub fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// One PowerShell literal string: single quotes, with embedded single quotes doubled.
// Built on every platform so its tests run everywhere.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh_quote_cases() {
        let cases = [
            ("plain", "'plain'"),
            ("with space", "'with space'"),
            ("it's", r"'it'\''s'"),
            (r#"say "hi""#, r#"'say "hi"'"#),
            ("$HOME; rm -rf /", "'$HOME; rm -rf /'"),
            ("`id` && $(id)", "'`id` && $(id)'"),
            ("шлях/до файлу", "'шлях/до файлу'"),
            ("", "''"),
        ];
        for (input, expected) in cases {
            assert_eq!(sh_quote(input), expected, "{input}");
        }
    }

    #[test]
    fn ps_quote_cases() {
        let cases = [
            ("plain", "'plain'"),
            (r"C:\Users\My Name\run", r"'C:\Users\My Name\run'"),
            ("it's", "'it''s'"),
            ("$env:PATH; calc", "'$env:PATH; calc'"),
            ("шлях", "'шлях'"),
        ];
        for (input, expected) in cases {
            assert_eq!(ps_quote(input), expected, "{input}");
        }
    }

    /// The real shell must read every quoted word back unchanged.
    #[cfg(unix)]
    #[test]
    fn sh_round_trips_through_a_real_shell() {
        for value in [
            "it's",
            r#"a "b" c"#,
            "$HOME; echo x",
            "`id`",
            "шлях до/файлу",
            "tab\there",
            "a\\b",
        ] {
            let output = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("printf %s {}", sh_quote(value)))
                .output()
                .expect("sh runs");
            assert_eq!(String::from_utf8_lossy(&output.stdout), value);
        }
    }
}
