//! Files, recent commits and review threads of several pull requests in one request.

use pr_zero_core::domain::inbox::{ChangedFile, CommitLines, PrDetails, ThreadTail};
use pr_zero_core::domain::pr::{PrRef, Sha};
use pr_zero_core::ports::git_host::GitHostError;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// How many files, commits and threads are read per pull request.
const FILES: u32 = 100;
const COMMITS: u32 = 50;
const THREADS: u32 = 50;

/// One aliased field per pull request; names and numbers travel as variables, never as query text.
pub fn query(count: usize) -> String {
    let mut variables = Vec::new();
    let mut fields = Vec::new();
    for index in 0..count {
        variables.push(format!(
            "$o{index}: String!, $r{index}: String!, $n{index}: Int!"
        ));
        fields.push(format!(
            "  p{index}: repository(owner: $o{index}, name: $r{index}) {{ pullRequest(number: $n{index}) {{ ...Details }} }}"
        ));
    }
    format!(
        "query Details({}) {{\n{}\n}}\n\nfragment Details on PullRequest {{\n  headRefOid\n  changedFiles\n  \
         files(first: {FILES}) {{ nodes {{ path additions deletions }} }}\n  \
         commits(last: {COMMITS}) {{ totalCount nodes {{ commit {{ oid additions deletions parents {{ totalCount }} }} }} }}\n  \
         reviewThreads(last: {THREADS}) {{ nodes {{ isResolved \
         opening: comments(first: 1) {{ nodes {{ author {{ login }} body }} }} \
         latest: comments(last: 1) {{ nodes {{ author {{ login }} }} }} }} }}\n}}\n",
        variables.join(", "),
        fields.join("\n"),
    )
}

pub fn variables(prs: &[PrRef]) -> Value {
    let mut values = Map::new();
    for (index, pr) in prs.iter().enumerate() {
        values.insert(format!("o{index}"), json!(pr.owner));
        values.insert(format!("r{index}"), json!(pr.repo));
        values.insert(format!("n{index}"), json!(pr.number));
    }
    Value::Object(values)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: Option<Node>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    head_ref_oid: String,
    changed_files: u32,
    files: Option<Files>,
    commits: Commits,
    review_threads: Option<Threads>,
}

#[derive(Deserialize)]
struct Threads {
    nodes: Vec<ThreadNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadNode {
    is_resolved: bool,
    opening: Speakers,
    latest: Speakers,
}

#[derive(Deserialize)]
struct Speakers {
    nodes: Vec<Speaker>,
}

/// A comment whose author is gone has no login.
#[derive(Deserialize)]
struct Speaker {
    author: Option<Actor>,
    #[serde(default)]
    body: String,
}

#[derive(Deserialize)]
struct Actor {
    login: String,
}

impl Speakers {
    fn login(self) -> String {
        self.first().0
    }

    /// The author and the first line of the first comment; the rest of its text is dropped here.
    fn first(self) -> (String, String) {
        let Some(node) = self.nodes.into_iter().next() else {
            return (String::new(), String::new());
        };
        let line = node.body.lines().next().unwrap_or_default().to_owned();
        (
            node.author.map(|actor| actor.login).unwrap_or_default(),
            line,
        )
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Parents {
    total_count: u32,
}

#[derive(Deserialize)]
struct Files {
    nodes: Vec<FileNode>,
}

#[derive(Deserialize)]
struct FileNode {
    path: String,
    additions: u32,
    deletions: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commits {
    total_count: u32,
    nodes: Vec<CommitNode>,
}

#[derive(Deserialize)]
struct CommitNode {
    commit: Commit,
}

#[derive(Deserialize)]
struct Commit {
    oid: String,
    #[serde(default)]
    additions: u32,
    #[serde(default)]
    deletions: u32,
    parents: Option<Parents>,
}

/// Pull requests the host could not show (deleted, no access) are simply left out.
pub fn parse(body: &str, prs: &[PrRef]) -> Result<Vec<(PrRef, PrDetails)>, GitHostError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer from the git host".into()))?;
    let Some(data) = value.get("data").and_then(Value::as_object) else {
        let message = value["errors"][0]["message"]
            .as_str()
            .unwrap_or("no data")
            .to_owned();
        return Err(GitHostError::Failed(message));
    };
    let mut found = Vec::new();
    for (index, pr) in prs.iter().enumerate() {
        let node = data
            .get(&format!("p{index}"))
            .and_then(|field| serde_json::from_value::<Repository>(field.clone()).ok())
            .and_then(|repository| repository.pull_request);
        let Some(node) = node else {
            continue;
        };
        let files: Vec<ChangedFile> = node
            .files
            .map(|files| files.nodes)
            .unwrap_or_default()
            .into_iter()
            .map(|file| ChangedFile {
                path: file.path,
                additions: file.additions,
                deletions: file.deletions,
            })
            .collect();
        let loaded = u32::try_from(files.len()).unwrap_or(u32::MAX);
        let commit_lines: Vec<CommitLines> = node
            .commits
            .nodes
            .iter()
            .map(|node| CommitLines {
                additions: node.commit.additions,
                deletions: node.commit.deletions,
                merge: node
                    .commit
                    .parents
                    .as_ref()
                    .is_some_and(|parents| parents.total_count > 1),
            })
            .collect();
        let commits: Vec<Sha> = node
            .commits
            .nodes
            .into_iter()
            .map(|node| Sha::new(node.commit.oid))
            .collect();
        let threads: Vec<ThreadTail> = node
            .review_threads
            .map(|threads| threads.nodes)
            .unwrap_or_default()
            .into_iter()
            .map(|thread| {
                let (opened_by, opening_line) = thread.opening.first();
                ThreadTail {
                    resolved: thread.is_resolved,
                    opened_by,
                    last_by: thread.latest.login(),
                    opening_line,
                }
            })
            .collect();
        found.push((
            pr.clone(),
            PrDetails {
                head_sha: Sha::new(node.head_ref_oid),
                more_files: node.changed_files > loaded,
                all_commits: node.commits.total_count
                    <= u32::try_from(commits.len()).unwrap_or(u32::MAX),
                files,
                commits,
                commit_lines,
                threads,
                as_of: String::new(),
            },
        ));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(number: u32) -> PrRef {
        PrRef {
            owner: "acme".into(),
            repo: "web".into(),
            number,
        }
    }

    #[test]
    fn builds_an_aliased_query_with_variables_only() {
        let text = query(2);
        assert!(text.contains("$o0: String!, $r0: String!, $n0: Int!, $o1: String!"));
        assert!(text.contains(
            "p1: repository(owner: $o1, name: $r1) { pullRequest(number: $n1) { ...Details } }"
        ));
        let hostile = PrRef {
            owner: "a\") { viewer { login } } #".into(),
            repo: "web".into(),
            number: 7,
        };
        let values = variables(&[pr(1), hostile.clone()]);
        assert_eq!(values["n0"], 1);
        assert_eq!(
            values["o1"], hostile.owner,
            "names never become part of the query text"
        );
        assert!(!query(2).contains("viewer"));
        assert!(text.contains("commit { oid additions deletions parents { totalCount } }"));
        assert!(text
            .contains("reviewThreads(last: 50) { nodes { isResolved opening: comments(first: 1)"));
        assert!(text.contains("opening: comments(first: 1) { nodes { author { login } body } }"));
        assert!(text.contains("latest: comments(last: 1) { nodes { author { login } } }"));
    }

    #[test]
    fn reads_recorded_details() {
        let prs = [pr(1), pr(3), pr(999)];
        let found = parse(include_str!("fixtures/details_recorded.json"), &prs).expect("parsed");
        assert_eq!(
            found.len(),
            2,
            "the pull request the host does not know is left out"
        );
        let (first_pr, first) = &found[0];
        assert_eq!(first_pr.number, 1);
        assert_eq!(first.commits.len(), 7);
        assert!(first.all_commits);
        assert_eq!(
            first.commits.last(),
            Some(&first.head_sha),
            "newest commit last"
        );
        assert_eq!(first.files.len(), 65);
        assert!(!first.more_files);
        let (_, second) = &found[1];
        assert_eq!((second.commits.len(), second.files.len()), (4, 70));
        assert_eq!(first.commit_lines.len(), first.commits.len());
        let head = first.commit_lines.last().expect("a commit");
        assert_eq!((head.additions, head.deletions, head.merge), (42, 3, false));
        assert_eq!(first.threads.len(), 1);
        let thread = &first.threads[0];
        assert!(!thread.resolved && !thread.opened_by.is_empty());
        assert_eq!(thread.opened_by, thread.last_by, "nobody answered it");
        assert!(thread
            .opening_line
            .starts_with("Test comment for the re-review check"));
        assert_eq!(
            second.threads[0].opening_line, "**Suggestion: Test comment from PR Zero**",
            "only the first line is kept"
        );
    }

    #[test]
    fn reads_merges_answered_threads_and_missing_authors() {
        let body = r#"{"data":{"p0":{"pullRequest":{"headRefOid":"h2","changedFiles":0,"files":null,
            "commits":{"totalCount":2,"nodes":[
                {"commit":{"oid":"h1","additions":7,"deletions":1,"parents":{"totalCount":2}}},
                {"commit":{"oid":"h2"}}]},
            "reviewThreads":{"nodes":[
                {"isResolved":true,"opening":{"nodes":[{"author":{"login":"me"},"body":"**Major: x**\n\nlong text"}]},"latest":{"nodes":[{"author":{"login":"alice"}}]}},
                {"isResolved":false,"opening":{"nodes":[{"author":null}]},"latest":{"nodes":[]}}]}}}}}"#;
        let found = parse(body, &[pr(1)]).expect("parsed");
        let details = &found[0].1;
        assert!(details.commit_lines[0].merge);
        assert_eq!(
            details.commit_lines[1],
            CommitLines::default(),
            "sizes are optional"
        );
        let speakers: Vec<_> = details
            .threads
            .iter()
            .map(|thread| {
                (
                    thread.opened_by.as_str(),
                    thread.last_by.as_str(),
                    thread.resolved,
                )
            })
            .collect();
        assert_eq!(speakers, vec![("me", "alice", true), ("", "", false)]);
        let lines: Vec<_> = details
            .threads
            .iter()
            .map(|thread| thread.opening_line.as_str())
            .collect();
        assert_eq!(lines, vec!["**Major: x**", ""]);
    }

    #[test]
    fn reports_a_refused_request() {
        assert_eq!(
            parse(
                r#"{"data":null,"errors":[{"message":"API rate limit exceeded"}]}"#,
                &[pr(1)]
            ),
            Err(GitHostError::Failed("API rate limit exceeded".into()))
        );
        assert!(parse("<html>", &[pr(1)]).is_err());
        assert_eq!(
            parse(r#"{"data":{"p0":{"pullRequest":null}}}"#, &[pr(1)]),
            Ok(Vec::new())
        );
    }
}
