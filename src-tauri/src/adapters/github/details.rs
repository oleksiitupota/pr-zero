//! Files and recent commits of several pull requests in one request.

use pr_zero_core::domain::inbox::{ChangedFile, PrDetails};
use pr_zero_core::domain::pr::{PrRef, Sha};
use pr_zero_core::ports::git_host::GitHostError;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// How many files and commits are read per pull request.
const FILES: u32 = 100;
const COMMITS: u32 = 50;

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
         commits(last: {COMMITS}) {{ totalCount nodes {{ commit {{ oid }} }} }}\n}}\n",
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
        let commits: Vec<Sha> = node
            .commits
            .nodes
            .into_iter()
            .map(|node| Sha::new(node.commit.oid))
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
