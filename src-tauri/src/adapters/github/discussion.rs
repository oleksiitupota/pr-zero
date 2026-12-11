//! Reads the pull request's discussion: review threads with replies, comments and review texts.

use pr_zero_core::domain::discussion::{Discussion, DiscussionComment, DiscussionThread};
use pr_zero_core::ports::git_host::GitHostError;
use serde::Deserialize;

pub const DISCUSSION_QUERY: &str = include_str!("queries/discussion.graphql");
/// How the host names an account that no longer exists.
const GONE_AUTHOR: &str = "ghost";

#[derive(Deserialize)]
struct Response {
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: Option<PullRequestNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequestNode {
    review_threads: Nodes<ThreadNode>,
    comments: Nodes<CommentNode>,
    reviews: Nodes<CommentNode>,
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadNode {
    #[serde(default)]
    is_resolved: bool,
    #[serde(default)]
    is_outdated: bool,
    #[serde(default)]
    path: String,
    line: Option<u32>,
    /// An outdated thread has no current line; where it was is still worth saying.
    original_line: Option<u32>,
    comments: Nodes<CommentNode>,
}

#[derive(Deserialize)]
struct CommentNode {
    /// ISO 8601 in UTC, so text order is time order; absent inside threads, which come in order.
    #[serde(default, rename = "createdAt")]
    created_at: String,
    #[serde(default)]
    body: String,
    author: Option<Author>,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

impl CommentNode {
    fn into_comment(self) -> DiscussionComment {
        DiscussionComment {
            author: self
                .author
                .map_or_else(|| GONE_AUTHOR.to_owned(), |author| author.login),
            body: self.body,
        }
    }
}

pub fn parse(body: &str) -> Result<Discussion, GitHostError> {
    let response: Response = serde_json::from_str(body)
        .map_err(|_| GitHostError::Failed("unreadable answer from the git host".into()))?;
    let node = response
        .data
        .and_then(|data| data.repository)
        .and_then(|repository| repository.pull_request)
        .ok_or(GitHostError::NotFound)?;
    let threads = node
        .review_threads
        .nodes
        .into_iter()
        .map(|thread| DiscussionThread {
            path: thread.path,
            line: thread.line.or(thread.original_line),
            resolved: thread.is_resolved,
            outdated: thread.is_outdated,
            comments: thread
                .comments
                .nodes
                .into_iter()
                .map(CommentNode::into_comment)
                .collect(),
        })
        .collect();
    // Empty review texts are the containers of inline comments; they say nothing themselves.
    let mut said: Vec<CommentNode> = node
        .comments
        .nodes
        .into_iter()
        .chain(node.reviews.nodes)
        .filter(|comment| !comment.body.trim().is_empty())
        .collect();
    said.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    let conversation = said.into_iter().map(CommentNode::into_comment).collect();
    Ok(Discussion {
        threads,
        conversation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_threads_with_replies_comments_and_review_texts() {
        let discussion = parse(include_str!("fixtures/discussion.json")).expect("parsed");
        assert_eq!(discussion.threads.len(), 2);
        let open = &discussion.threads[0];
        assert_eq!(
            (open.path.as_str(), open.line, open.resolved, open.outdated),
            ("src/pay.ts", Some(12), false, false)
        );
        assert_eq!(open.comments.len(), 2);
        assert_eq!(open.comments[1].author, "author-dev");
        assert!(open.comments[1].body.contains("worker retries"));
        let outdated = &discussion.threads[1];
        assert_eq!(
            (outdated.line, outdated.resolved, outdated.outdated),
            (Some(7), true, true)
        );
        assert_eq!(outdated.comments[0].author, GONE_AUTHOR);
        let authors: Vec<&str> = discussion
            .conversation
            .iter()
            .map(|comment| comment.author.as_str())
            .collect();
        assert_eq!(
            authors,
            ["octocat", "author-dev"],
            "oldest first; the empty review text is left out"
        );
    }

    #[test]
    fn reads_a_recorded_discussion() {
        let discussion = parse(include_str!("fixtures/discussion_recorded.json")).expect("parsed");
        assert_eq!(discussion.threads.len(), 1);
        assert_eq!(discussion.threads[0].path, "INSIGHTS.md");
        assert_eq!(discussion.threads[0].line, Some(2));
        assert_eq!(discussion.threads[0].comments[0].author, "oleksiitupota");
        assert_eq!(discussion.conversation.len(), 1);
        assert!(discussion.conversation[0]
            .body
            .starts_with("PR Zero re-review test."));
    }

    #[test]
    fn a_missing_pull_request_is_not_found() {
        let body = r#"{"data":{"repository":{"pullRequest":null}}}"#;
        assert_eq!(parse(body), Err(GitHostError::NotFound));
    }
}
