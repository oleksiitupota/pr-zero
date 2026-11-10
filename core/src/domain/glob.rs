//! Path globs for role preselection: `*` and `?` inside a path part, `**` for any number of parts.

pub fn matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
    let path: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    match_parts(&pattern, &path)
}

fn match_parts(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        // A trailing double star means "anything inside", so it needs at least one more part.
        Some((&"**", [])) => !path.is_empty(),
        // In the middle it may swallow nothing, or one more part and stay in place.
        Some((&"**", rest)) => {
            match_parts(rest, path) || (!path.is_empty() && match_parts(pattern, &path[1..]))
        }
        Some((part, rest)) => match path.split_first() {
            Some((name, tail)) => {
                match_part(part.as_bytes(), name.as_bytes()) && match_parts(rest, tail)
            }
            None => false,
        },
    }
}

fn match_part(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => {
            match_part(rest, name) || (!name.is_empty() && match_part(pattern, &name[1..]))
        }
        Some((b'?', rest)) => !name.is_empty() && match_part(rest, &name[1..]),
        Some((byte, rest)) => name.first() == Some(byte) && match_part(rest, &name[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_paths() {
        let cases = [
            ("**/*auth*/**", "src/auth/login.ts", true),
            ("**/*auth*/**", "src/oauth2/client/token.ts", true),
            ("**/*auth*/**", "auth/x.ts", true),
            ("**/*auth*/**", "src/auth.ts", false),
            ("**/*auth*", "src/auth.ts", true),
            ("**/*auth*", "authorize.go", true),
            ("**/*guard*", "src/guards/role.guard.ts", true),
            ("**/*guard*", "src/guards/index.ts", false),
            ("**/s2s/**", "services/s2s/client.ts", true),
            ("**/s2s/**", "services/s2s", false),
            ("**/.env*", ".env.example", true),
            ("**/.env*", "apps/api/.env", true),
            ("**/.env*", "apps/api/env.ts", false),
            ("**/*.dto.*", "src/users/user.dto.ts", true),
            ("**/*.proto", "proto/v1/user.proto", true),
            ("src/*.ts", "src/a.ts", true),
            ("src/*.ts", "src/dir/a.ts", false),
            ("src/?.ts", "src/ab.ts", false),
            ("**", "anything/at/all", true),
            ("a/**/b", "a/b", true),
            ("a/**/b", "a/x/y/b", true),
            ("a/**/b", "a/x/y/c", false),
            ("**/Auth*", "src/auth.ts", false),
        ];
        for (pattern, path, expected) in cases {
            assert_eq!(matches(pattern, path), expected, "{pattern} vs {path}");
        }
    }
}
