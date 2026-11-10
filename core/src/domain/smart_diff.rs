//! Deterministic file classification by path, and the "large PR" rule.

use super::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum FileClass {
    Core,
    Wiring,
    Boilerplate,
}

const LOCK_FILES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "Gemfile.lock",
    "Cargo.lock",
    "poetry.lock",
    "composer.lock",
    "go.sum",
    "npm-shrinkwrap.json",
];
const BOILERPLATE_DIRS: &[&str] = &[
    "dist",
    "build",
    "coverage",
    "__generated__",
    "__snapshots__",
    "vendor",
];
const BOILERPLATE_SUFFIXES: &[&str] = &[".snap", ".min.js", ".min.css", ".map"];
const WIRING_FILES: &[&str] = &[
    "package.json",
    "tsconfig.json",
    "jsconfig.json",
    "server.ts",
    "server.js",
    "app.ts",
    "app.js",
    "main.ts",
    "main.js",
    "routes.ts",
    "routes.js",
];
const WIRING_STEMS: &[&str] = &["config", "settings", "index"];
const SCRIPT_EXTENSIONS: &[&str] = &["ts", "js", "mjs", "cjs"];

/// Order matters: lock and generated files first, then wiring, everything else is core.
pub fn classify(path: &str) -> FileClass {
    let (dirs, base) = match path.rsplit_once('/') {
        Some((dirs, base)) => (dirs, base),
        None => ("", path),
    };
    if LOCK_FILES.contains(&base)
        || dirs.split('/').any(|dir| BOILERPLATE_DIRS.contains(&dir))
        || BOILERPLATE_SUFFIXES
            .iter()
            .any(|suffix| path.ends_with(suffix))
    {
        return FileClass::Boilerplate;
    }
    if WIRING_FILES.contains(&base) || path.ends_with(".env.example") || is_wiring_script(base) {
        return FileClass::Wiring;
    }
    FileClass::Core
}

/// "config.ts", "index.mjs", "vite.config.js" and the like.
fn is_wiring_script(base: &str) -> bool {
    let Some((stem, extension)) = base.rsplit_once('.') else {
        return false;
    };
    SCRIPT_EXTENSIONS.contains(&extension)
        && (WIRING_STEMS.contains(&stem) || stem.ends_with(".config"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileChange<'a> {
    pub path: &'a str,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SmartDiffSummary {
    pub core: u32,
    pub wiring: u32,
    pub boilerplate: u32,
    pub large: bool,
}

pub fn summarize(files: &[FileChange<'_>], config: &Config) -> SmartDiffSummary {
    let mut summary = SmartDiffSummary {
        core: 0,
        wiring: 0,
        boilerplate: 0,
        large: false,
    };
    let mut reviewable_lines = 0;
    for file in files {
        match classify(file.path) {
            FileClass::Core => summary.core += 1,
            FileClass::Wiring => summary.wiring += 1,
            FileClass::Boilerplate => {
                summary.boilerplate += 1;
                continue;
            }
        }
        reviewable_lines += file.additions + file.deletions;
    }
    summary.large = reviewable_lines > config.large_pr_lines
        || summary.core + summary.wiring > config.large_pr_files;
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_paths() {
        let cases = [
            ("pnpm-lock.yaml", FileClass::Boilerplate),
            ("apps/web/package-lock.json", FileClass::Boilerplate),
            ("dist/main.js", FileClass::Boilerplate),
            ("packages/a/build/out.css", FileClass::Boilerplate),
            ("src/__snapshots__/a.test.ts.snap", FileClass::Boilerplate),
            ("public/app.min.js", FileClass::Boilerplate),
            ("public/app.js.map", FileClass::Boilerplate),
            ("vendor/lib/x.go", FileClass::Boilerplate),
            ("package.json", FileClass::Wiring),
            ("apps/api/tsconfig.json", FileClass::Wiring),
            ("src/main.ts", FileClass::Wiring),
            ("src/config.ts", FileClass::Wiring),
            ("src/settings.cjs", FileClass::Wiring),
            ("vite.config.ts", FileClass::Wiring),
            ("src/users/index.ts", FileClass::Wiring),
            ("apps/api/.env.example", FileClass::Wiring),
            ("src/routes.ts", FileClass::Wiring),
            ("src/users/service.ts", FileClass::Core),
            ("src/builder/thing.ts", FileClass::Core),
            ("src/config.json", FileClass::Core),
            ("src/routes.mjs", FileClass::Core),
            ("docs/distribution.md", FileClass::Core),
            ("README.md", FileClass::Core),
        ];
        for (path, expected) in cases {
            assert_eq!(classify(path), expected, "{path}");
        }
    }

    fn change(path: &str, additions: u32) -> FileChange<'_> {
        FileChange {
            path,
            additions,
            deletions: 0,
        }
    }

    #[test]
    fn large_counts_only_core_and_wiring() {
        let config = Config::default();
        let lockfile_heavy = [change("pnpm-lock.yaml", 9000), change("src/a.ts", 400)];
        let summary = summarize(&lockfile_heavy, &config);
        assert_eq!(
            (summary.core, summary.boilerplate, summary.large),
            (1, 1, false)
        );

        let over_lines = [change("src/a.ts", 401)];
        assert!(summarize(&over_lines, &config).large);

        let paths: Vec<String> = (0..13).map(|i| format!("src/f{i}.ts")).collect();
        let many: Vec<FileChange<'_>> = paths.iter().map(|p| change(p, 1)).collect();
        assert!(summarize(&many, &config).large);
        assert!(!summarize(&many[..12], &config).large);
    }
}
