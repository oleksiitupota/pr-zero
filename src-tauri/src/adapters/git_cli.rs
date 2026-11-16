//! Git through the command line. Uses refs of its own and never touches the user's branches.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use pr_zero_core::domain::config::Config;
use pr_zero_core::domain::pr::{is_safe_branch_name, PrRef, Sha};
use pr_zero_core::ports::vcs::{FetchedPr, FoundClone, RepoFile, Vcs, VcsError};
use tokio::process::Command;

use super::quoting::sh_quote;

const GITHUB_BASE: &str = "https://github.com/";
const LOCK_RETRY_DELAY: Duration = Duration::from_millis(400);

pub struct GitCli {
    git: PathBuf,
    /// Answers git's credential requests for the host, so no remote, key or prompt is involved.
    gh: PathBuf,
    path_env: Option<String>,
    remote_base: String,
    timeout: Duration,
    lock_retries: u32,
    max_repo_files: usize,
    max_repo_file_bytes: usize,
    clone_search_depth: u32,
    clone_search_max_dirs: usize,
}

impl GitCli {
    pub fn new(git: PathBuf, gh: PathBuf, path_env: Option<String>, config: &Config) -> Self {
        Self {
            git,
            gh,
            path_env,
            remote_base: GITHUB_BASE.to_owned(),
            timeout: Duration::from_secs(config.git_timeout_secs),
            lock_retries: config.git_lock_retries,
            max_repo_files: config.max_repo_files,
            max_repo_file_bytes: config.max_repo_file_bytes,
            clone_search_depth: config.clone_search_depth,
            clone_search_max_dirs: config.clone_search_max_dirs,
        }
    }

    /// Runs git in the clone and returns its trimmed standard output.
    async fn run(&self, clone: &Path, args: &[OsString]) -> Result<String, VcsError> {
        let mut attempt = 0;
        loop {
            match self.run_once(clone, args).await {
                Err(VcsError::Failed(message))
                    if message.contains("index.lock") && attempt < self.lock_retries =>
                {
                    attempt += 1;
                    tokio::time::sleep(LOCK_RETRY_DELAY * attempt).await;
                }
                other => return other,
            }
        }
    }

    async fn run_once(&self, clone: &Path, args: &[OsString]) -> Result<String, VcsError> {
        let mut command = Command::new(&self.git);
        command
            .arg("-C")
            .arg(clone)
            // The first empty value drops helpers from the user's config; then ours is the only one.
            .args(["-c", "credential.helper="])
            .arg("-c")
            .arg(format!(
                "credential.helper=!{} auth git-credential",
                sh_quote(&self.gh.to_string_lossy())
            ))
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        if let Some(path_env) = &self.path_env {
            command.env("PATH", path_env);
        }
        let output = tokio::time::timeout(self.timeout, command.output())
            .await
            .map_err(|_| VcsError::Timeout)?
            .map_err(|error| VcsError::Failed(error.to_string()))?;
        if !output.status.success() {
            return Err(VcsError::Failed(
                String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned())
    }

    async fn rev_parse(&self, clone: &Path, rev: &str) -> Result<Sha, VcsError> {
        let commit = format!("{rev}^{{commit}}");
        self.run(clone, &args(["rev-parse", "--verify", "--quiet", &commit]))
            .await
            .map(Sha::new)
    }
}

/// Folders with a git directory below the root, level by level; repositories are not entered.
fn repositories_below(root: &Path, depth: u32, max_dirs: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = vec![root.to_path_buf()];
    let mut visited = 0;
    for remaining in (0..=depth).rev() {
        let mut next = Vec::new();
        for dir in level {
            visited += 1;
            if visited > max_dirs {
                return found;
            }
            if dir.join(".git").exists() {
                found.push(dir);
            } else if remaining > 0 {
                next.extend(plain_subfolders(&dir));
            }
        }
        level = next;
    }
    found
}

/// Child folders worth looking into: no hidden ones, no dependency trees, no links.
fn plain_subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && name != "node_modules"
        })
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders
}

fn args<const N: usize>(items: [&str; N]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

#[async_trait]
impl Vcs for GitCli {
    async fn find_clones(&self, root: &Path) -> Result<Vec<FoundClone>, VcsError> {
        let (start, depth, max_dirs) = (
            root.to_path_buf(),
            self.clone_search_depth,
            self.clone_search_max_dirs,
        );
        let folders =
            tokio::task::spawn_blocking(move || repositories_below(&start, depth, max_dirs))
                .await
                .map_err(|error| VcsError::Failed(error.to_string()))?;
        let mut found = Vec::new();
        for folder in folders {
            // A repository without an origin is simply not a clone of anything.
            let origin = self
                .run_once(&folder, &args(["config", "--get", "remote.origin.url"]))
                .await;
            if let Ok(origin) = origin {
                found.push(FoundClone {
                    path: folder.to_string_lossy().into_owned(),
                    origin,
                });
            }
        }
        Ok(found)
    }

    async fn fetch_pr(
        &self,
        clone: &Path,
        pr: &PrRef,
        base_ref: &str,
    ) -> Result<FetchedPr, VcsError> {
        if !is_safe_branch_name(base_ref) {
            return Err(VcsError::UnsafeRef);
        }
        let number = pr.number;
        let url = format!("{}{}/{}.git", self.remote_base, pr.owner, pr.repo);
        let head_ref = format!("refs/pr-zero/{number}/head");
        let base_local = format!("refs/pr-zero/{number}/base");
        // The plus sign lets a force-push replace what was fetched before.
        let head_spec = format!("+refs/pull/{number}/head:{head_ref}");
        let base_spec = format!("+refs/heads/{base_ref}:{base_local}");
        let fetch = args([
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            &url,
            &head_spec,
            &base_spec,
        ]);
        self.run(clone, &fetch).await?;

        let head = self.rev_parse(clone, &head_ref).await?;
        let base = self.rev_parse(clone, &base_local).await?;
        let merge_base_args = args(["merge-base", base.as_str(), head.as_str()]);
        let merge_base = match self.run(clone, &merge_base_args).await {
            Ok(sha) => sha,
            // A shallow clone may lack the common ancestor: get the missing history once.
            Err(_) => {
                let unshallow = args([
                    "fetch",
                    "--no-tags",
                    "--unshallow",
                    &url,
                    &head_spec,
                    &base_spec,
                ]);
                self.run(clone, &unshallow).await?;
                self.run(clone, &merge_base_args).await?
            }
        };
        Ok(FetchedPr {
            head,
            base,
            merge_base: Sha::new(merge_base),
        })
    }

    async fn has_commit(&self, clone: &Path, sha: &Sha) -> Result<bool, VcsError> {
        // Anything but a plain object id could be read as an option or a revision expression.
        if sha.as_str().is_empty() || !sha.as_str().bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Ok(false);
        }
        let commit = format!("{}^{{commit}}", sha.as_str());
        match self.run(clone, &args(["cat-file", "-e", &commit])).await {
            Ok(_) => Ok(true),
            Err(VcsError::Failed(_)) => Ok(false),
            Err(other) => Err(other),
        }
    }

    async fn add_worktree(&self, clone: &Path, at: &Sha, path: &Path) -> Result<(), VcsError> {
        let mut command = args(["-c", "core.longpaths=true", "worktree", "add", "--detach"]);
        command.push(path.into());
        command.push(at.as_str().into());
        self.run(clone, &command).await.map(drop)
    }

    async fn diff(&self, clone: &Path, from: &Sha, to: &Sha) -> Result<String, VcsError> {
        // Fixed flags: the result must not depend on the user's git configuration.
        let command = args([
            "-c",
            "core.quotepath=false",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-M",
            "-U3",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            from.as_str(),
            to.as_str(),
        ]);
        let mut text = self.run(clone, &command).await?;
        if !text.is_empty() {
            text.push('\n');
        }
        Ok(text)
    }

    async fn read_file_at(
        &self,
        clone: &Path,
        at: &Sha,
        path: &str,
    ) -> Result<Option<String>, VcsError> {
        let listing = self
            .run(clone, &args(["ls-tree", "-z", at.as_str(), "--", path]))
            .await?;
        let entry = listing.split('\0').next().unwrap_or_default();
        let mut fields = entry.split('\t').next().unwrap_or_default().split(' ');
        // A regular file only: a link could point anywhere.
        let (Some("100644" | "100755"), Some("blob"), Some(object)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Ok(None);
        };
        let size = self.run(clone, &args(["cat-file", "-s", object])).await?;
        if size
            .parse::<usize>()
            .map_or(true, |bytes| bytes > self.max_repo_file_bytes)
        {
            return Ok(None);
        }
        self.run(clone, &args(["cat-file", "blob", object]))
            .await
            .map(Some)
    }

    async fn read_dir_at(
        &self,
        clone: &Path,
        at: &Sha,
        dir: &str,
    ) -> Result<Vec<RepoFile>, VcsError> {
        let folder = format!("{}/", dir.trim_end_matches('/'));
        // NUL-separated entries: "<mode> <type> <object>\t<path>", with paths never quoted.
        let listing = self
            .run(clone, &args(["ls-tree", "-z", at.as_str(), "--", &folder]))
            .await?;
        let mut files = Vec::new();
        for entry in listing.split('\0').filter(|entry| !entry.is_empty()) {
            let Some((meta, path)) = entry.split_once('\t') else {
                continue;
            };
            let mut fields = meta.split(' ');
            let (Some(mode), Some("blob"), Some(object)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let name = path.rsplit('/').next().unwrap_or(path);
            // Regular markdown files only: no symlinks, nothing nested.
            if mode == "120000" || !name.ends_with(".md") {
                continue;
            }
            let size = self.run(clone, &args(["cat-file", "-s", object])).await?;
            if size
                .parse::<usize>()
                .map_or(true, |bytes| bytes > self.max_repo_file_bytes)
            {
                continue;
            }
            let text = self.run(clone, &args(["cat-file", "blob", object])).await?;
            files.push(RepoFile {
                name: name.to_owned(),
                text,
            });
            if files.len() >= self.max_repo_files {
                break;
            }
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(files)
    }

    async fn list_dirs_at(
        &self,
        clone: &Path,
        at: &Sha,
        dir: &str,
    ) -> Result<Vec<String>, VcsError> {
        let folder = format!("{}/", dir.trim_end_matches('/'));
        let listing = self
            .run(clone, &args(["ls-tree", "-z", at.as_str(), "--", &folder]))
            .await?;
        let mut names = Vec::new();
        for entry in listing.split('\0').filter(|entry| !entry.is_empty()) {
            let Some((meta, path)) = entry.split_once('\t') else {
                continue;
            };
            if meta.split(' ').nth(1) != Some("tree") {
                continue;
            }
            names.push(path.rsplit('/').next().unwrap_or(path).to_owned());
            if names.len() >= self.max_repo_files {
                break;
            }
        }
        names.sort();
        Ok(names)
    }

    async fn remove_worktree(&self, clone: &Path, path: &Path) -> Result<(), VcsError> {
        let mut command = args(["worktree", "remove", "--force"]);
        command.push(path.into());
        self.run(clone, &command).await?;
        self.run(clone, &args(["worktree", "prune"]))
            .await
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as StdCommand;

    /// A bare "remote" with a PR ref, and the user's clone of it.
    struct Fixture {
        _dir: tempfile::TempDir,
        remote: PathBuf,
        author: PathBuf,
        clone: PathBuf,
        git: GitCli,
        pr: PrRef,
    }

    fn sh(dir: &Path, args: &[&str]) -> String {
        let output = StdCommand::new("git")
            .current_dir(dir)
            .args([
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn commit(dir: &Path, file: &str, content: &str, message: &str) -> String {
        std::fs::write(dir.join(file), content).expect("write");
        sh(dir, &["add", "-A"]);
        sh(dir, &["commit", "-q", "-m", message]);
        sh(dir, &["rev-parse", "HEAD"])
    }

    fn publish_pr(author: &Path) {
        sh(
            author,
            &["push", "-q", "--force", "origin", "HEAD:refs/pull/7/head"],
        );
    }

    fn fixture(clone_args: &[&str]) -> Fixture {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().canonicalize().expect("canonical");
        let remote = root.join("acme").join("web.git");
        std::fs::create_dir_all(&remote).expect("mkdir");
        sh(&remote, &["init", "-q", "--bare", "-b", "main"]);

        let author = root.join("author");
        sh(&root, &["clone", "-q", &remote.to_string_lossy(), "author"]);
        sh(&author, &["checkout", "-q", "-b", "main"]);
        commit(&author, "a.txt", "one\n", "base 1");
        commit(&author, "b.txt", "two\n", "base 2");
        sh(&author, &["push", "-q", "origin", "main"]);
        sh(&author, &["checkout", "-q", "-b", "feature"]);
        commit(&author, "a.txt", "one\nchanged\n", "feature 1");
        publish_pr(&author);

        let remote_url = format!("file://{}", remote.display());
        let mut clone_command = vec!["clone", "-q"];
        clone_command.extend_from_slice(clone_args);
        clone_command.extend_from_slice(&[&remote_url, "clone"]);
        sh(&root, &clone_command);
        let clone = root.join("clone");

        let mut git = GitCli::new(
            PathBuf::from("git"),
            PathBuf::from("gh"),
            None,
            &Config::default(),
        );
        git.remote_base = format!("file://{}/", root.display());
        Fixture {
            _dir: dir,
            remote,
            author,
            clone,
            git,
            pr: PrRef {
                owner: "acme".into(),
                repo: "web".into(),
                number: 7,
            },
        }
    }

    async fn fetch(f: &Fixture) -> FetchedPr {
        f.git
            .fetch_pr(&f.clone, &f.pr, "main")
            .await
            .expect("fetch")
    }

    #[tokio::test]
    async fn fetches_into_its_own_refs_and_leaves_the_clone_alone() {
        let f = fixture(&[]);
        let branches_before = sh(&f.clone, &["branch", "-a"]);
        let head_before = sh(&f.clone, &["rev-parse", "HEAD"]);

        let fetched = fetch(&f).await;
        assert_eq!(
            fetched.head.as_str(),
            sh(&f.author, &["rev-parse", "feature"])
        );
        assert_eq!(
            fetched.merge_base.as_str(),
            sh(&f.author, &["rev-parse", "main"])
        );

        assert_eq!(sh(&f.clone, &["branch", "-a"]), branches_before);
        assert_eq!(sh(&f.clone, &["rev-parse", "HEAD"]), head_before);
        assert_eq!(sh(&f.clone, &["status", "--porcelain"]), "");
        let refs = sh(
            &f.clone,
            &["for-each-ref", "--format=%(refname)", "refs/pr-zero"],
        );
        assert_eq!(refs, "refs/pr-zero/7/base\nrefs/pr-zero/7/head");
    }

    #[tokio::test]
    async fn repeated_fetch_follows_new_commits_and_force_pushes() {
        let f = fixture(&[]);
        let first = fetch(&f).await;
        assert_eq!(fetch(&f).await, first, "fetching twice is harmless");

        let pushed = commit(&f.author, "c.txt", "three\n", "feature 2");
        publish_pr(&f.author);
        assert_eq!(fetch(&f).await.head.as_str(), pushed);

        sh(&f.author, &["reset", "-q", "--hard", "main"]);
        let rewritten = commit(&f.author, "a.txt", "rewritten\n", "feature rewritten");
        publish_pr(&f.author);
        let after_force = fetch(&f).await;
        assert_eq!(after_force.head.as_str(), rewritten);
        assert_ne!(after_force.head, first.head);
    }

    #[tokio::test]
    async fn merge_of_base_into_the_branch_moves_the_merge_base() {
        let f = fixture(&[]);
        let before = fetch(&f).await;

        sh(&f.author, &["checkout", "-q", "main"]);
        let new_base = commit(&f.author, "d.txt", "base moved\n", "base 3");
        sh(&f.author, &["push", "-q", "origin", "main"]);
        sh(&f.author, &["checkout", "-q", "feature"]);
        sh(&f.author, &["merge", "-q", "--no-edit", "main"]);
        publish_pr(&f.author);

        let after = fetch(&f).await;
        assert_ne!(after.merge_base, before.merge_base);
        assert_eq!(after.merge_base.as_str(), new_base);
        let diff = f
            .git
            .diff(&f.clone, &after.merge_base, &after.head)
            .await
            .expect("diff");
        assert!(
            diff.contains("a.txt") && !diff.contains("d.txt"),
            "base changes are not part of the PR diff"
        );
    }

    #[tokio::test]
    async fn shallow_clone_gets_the_history_it_needs() {
        let f = fixture(&["--depth", "1"]);
        assert_eq!(
            sh(&f.clone, &["rev-parse", "--is-shallow-repository"]),
            "true"
        );
        // Branch off an older base commit: the common ancestor is then outside the shallow history.
        sh(&f.author, &["checkout", "-q", "-B", "feature", "main~1"]);
        commit(&f.author, "e.txt", "more\n", "feature from an old base");
        publish_pr(&f.author);
        let fetched = fetch(&f).await;
        assert_eq!(
            fetched.merge_base.as_str(),
            sh(&f.author, &["rev-parse", "main~1"])
        );
        assert_eq!(
            sh(&f.clone, &["rev-parse", "--is-shallow-repository"]),
            "false"
        );
    }

    #[tokio::test]
    async fn reads_team_files_at_the_base_commit_not_the_head() {
        let f = fixture(&[]);
        // The base branch gets role and rule files; the pull request then tampers with them.
        sh(&f.author, &["checkout", "-q", "main"]);
        std::fs::create_dir_all(f.author.join(".review/roles/nested")).expect("mkdir");
        std::fs::write(f.author.join(".review/roles/security.md"), "BASE ROLE\n").expect("write");
        std::fs::write(f.author.join(".review/roles/notes.txt"), "not markdown").expect("write");
        std::fs::write(f.author.join(".review/modes.yaml"), "large_pr_files: 3\n").expect("write");
        std::fs::write(f.author.join(".review/roles/nested/deep.md"), "nested").expect("write");
        std::fs::write(
            f.author.join(".review/roles/huge.md"),
            "x".repeat(70 * 1024),
        )
        .expect("write");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", f.author.join(".review/roles/link.md"))
            .expect("symlink");
        commit(
            &f.author,
            ".review/roles/назва з пробілом.md",
            "UNICODE\n",
            "team files",
        );
        sh(&f.author, &["push", "-q", "origin", "main"]);

        sh(&f.author, &["checkout", "-q", "feature"]);
        sh(&f.author, &["merge", "-q", "--no-edit", "main"]);
        commit(
            &f.author,
            ".review/roles/security.md",
            "WEAKENED BY THE PR\n",
            "tamper",
        );
        std::fs::write(f.author.join(".review/roles/added-by-pr.md"), "new").expect("write");
        std::fs::write(f.author.join(".review/modes.yaml"), "large_pr_files: 999\n")
            .expect("write");
        commit(&f.author, "z.txt", "z\n", "more");
        publish_pr(&f.author);

        let fetched = fetch(&f).await;
        let at_base = f
            .git
            .read_dir_at(&f.clone, &fetched.base, ".review/roles")
            .await
            .expect("read");
        let view: Vec<_> = at_base
            .iter()
            .map(|file| (file.name.as_str(), file.text.as_str()))
            .collect();
        assert_eq!(
            view,
            vec![
                ("security.md", "BASE ROLE"),
                ("назва з пробілом.md", "UNICODE")
            ]
        );

        let at_head = f
            .git
            .read_dir_at(&f.clone, &fetched.head, ".review/roles")
            .await
            .expect("read");
        assert!(
            at_head.iter().any(|file| file.text == "WEAKENED BY THE PR"),
            "the head does differ"
        );
        let missing = f
            .git
            .read_dir_at(&f.clone, &fetched.base, ".claude/rules")
            .await
            .expect("read");
        assert!(missing.is_empty());

        let folders = |dir: &'static str| f.git.list_dirs_at(&f.clone, &fetched.base, dir);
        assert_eq!(
            folders(".review/roles").await,
            Ok(vec!["nested".to_owned()])
        );
        assert_eq!(folders(".review/absent").await, Ok(Vec::new()));

        let file = |path: &'static str| f.git.read_file_at(&f.clone, &fetched.base, path);
        assert_eq!(
            file(".review/modes.yaml").await,
            Ok(Some("large_pr_files: 3".to_owned())),
            "the base version, not the pull request's"
        );
        assert_eq!(file(".review/missing.yaml").await, Ok(None));
        assert_eq!(file(".review/roles/huge.md").await, Ok(None), "too large");
        #[cfg(unix)]
        assert_eq!(file(".review/roles/link.md").await, Ok(None), "a link");
        assert_eq!(file(".review/roles").await, Ok(None), "a folder");
    }

    #[tokio::test]
    async fn knows_whether_a_reviewed_commit_is_still_there() {
        let f = fixture(&[]);
        let fetched = fetch(&f).await;
        assert_eq!(f.git.has_commit(&f.clone, &fetched.head).await, Ok(true));

        // A force-push drops the reviewed commit from the pull request; it was fetched, so it stays reachable.
        sh(&f.author, &["reset", "-q", "--hard", "main"]);
        commit(&f.author, "a.txt", "rewritten\n", "rewritten");
        publish_pr(&f.author);
        fetch(&f).await;
        assert_eq!(f.git.has_commit(&f.clone, &fetched.head).await, Ok(true));

        let never_fetched = Sha::new("0123456789abcdef0123456789abcdef01234567");
        assert_eq!(
            f.git.has_commit(&f.clone, &never_fetched).await,
            Ok(false),
            "unreachable reviewed commit"
        );
        for odd in ["", "--help", "HEAD", "main~1"] {
            assert_eq!(
                f.git.has_commit(&f.clone, &Sha::new(odd)).await,
                Ok(false),
                "{odd}"
            );
        }
    }

    #[tokio::test]
    async fn worktree_is_detached_and_removable() {
        let f = fixture(&[]);
        let fetched = fetch(&f).await;
        let worktree = f
            .remote
            .parent()
            .expect("parent")
            .join("wt dir")
            .join("run 1");

        f.git
            .add_worktree(&f.clone, &fetched.head, &worktree)
            .await
            .expect("add");
        assert_eq!(
            std::fs::read_to_string(worktree.join("a.txt")).expect("file"),
            "one\nchanged\n"
        );
        assert_eq!(sh(&worktree, &["rev-parse", "HEAD"]), fetched.head.as_str());
        assert_eq!(sh(&worktree, &["branch", "--show-current"]), "", "detached");

        f.git
            .remove_worktree(&f.clone, &worktree)
            .await
            .expect("remove");
        assert!(!worktree.exists());
        assert!(!sh(&f.clone, &["worktree", "list"]).contains("run 1"));
    }

    #[tokio::test]
    async fn diff_uses_fixed_flags_whatever_the_user_configured() {
        let f = fixture(&[]);
        sh(&f.clone, &["config", "diff.noprefix", "true"]);
        sh(&f.clone, &["config", "color.ui", "always"]);
        sh(&f.clone, &["config", "core.quotepath", "true"]);
        std::fs::write(f.author.join("файл з пробілом.txt"), "вміст\n").expect("write");
        commit(&f.author, "a.txt", "one\nchanged again\n", "feature 2");
        publish_pr(&f.author);

        let fetched = fetch(&f).await;
        let diff = f
            .git
            .diff(&f.clone, &fetched.merge_base, &fetched.head)
            .await
            .expect("diff");
        assert!(diff.starts_with("diff --git a/a.txt b/a.txt\n"), "{diff}");
        assert!(diff.contains("+++ b/файл з пробілом.txt"), "{diff}");
        assert!(!diff.contains('\u{1b}'), "no colour codes");
        assert!(diff.ends_with('\n'));
        let parsed = pr_zero_core::domain::diff_parser::parse(&diff);
        let paths: Vec<_> = parsed.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, vec!["a.txt", "файл з пробілом.txt"]);
    }

    #[tokio::test]
    async fn refuses_unsafe_branch_names_and_reports_git_errors() {
        let f = fixture(&[]);
        for base in ["--upload-pack=touch /tmp/x", "a b", "main..x"] {
            assert_eq!(
                f.git.fetch_pr(&f.clone, &f.pr, base).await,
                Err(VcsError::UnsafeRef),
                "{base}"
            );
        }
        let missing = PrRef {
            number: 999,
            ..f.pr.clone()
        };
        assert!(matches!(
            f.git.fetch_pr(&f.clone, &missing, "main").await,
            Err(VcsError::Failed(_))
        ));
        let not_a_repo = f.remote.parent().expect("parent");
        assert!(matches!(
            f.git.fetch_pr(not_a_repo, &f.pr, "main").await,
            Err(VcsError::Failed(_))
        ));
    }

    #[tokio::test]
    async fn finds_clones_below_a_folder_without_entering_them() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().canonicalize().expect("canonical");
        let repo = |path: &str, origin: Option<&str>| {
            let folder = root.join(path);
            std::fs::create_dir_all(&folder).expect("mkdir");
            sh(&folder, &["init", "-q"]);
            if let Some(origin) = origin {
                sh(&folder, &["remote", "add", "origin", origin]);
            }
        };
        repo("web", Some("git@github.com:acme/web.git"));
        repo("work/api", Some("https://github.com/acme/api.git"));
        repo(
            "web/vendor/inner",
            Some("https://github.com/acme/inner.git"),
        );
        repo("a/b/too-deep", Some("https://github.com/acme/deep.git"));
        repo(".hidden/secret", Some("https://github.com/acme/secret.git"));
        repo("local-only", None);

        let git = GitCli::new(
            PathBuf::from("git"),
            PathBuf::from("gh"),
            None,
            &Config::default(),
        );
        let found = git.find_clones(&root).await.expect("searched");
        let seen: Vec<(String, &str)> = found
            .iter()
            .map(|clone| {
                let path = Path::new(&clone.path);
                let relative = path.strip_prefix(&root).expect("below root");
                (
                    relative.to_string_lossy().into_owned(),
                    clone.origin.as_str(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            vec![
                ("web".to_owned(), "git@github.com:acme/web.git"),
                ("work/api".to_owned(), "https://github.com/acme/api.git"),
            ]
        );
    }
}
