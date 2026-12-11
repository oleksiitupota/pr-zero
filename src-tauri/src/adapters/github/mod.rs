//! GitHub over HTTPS. The token comes from the GitHub CLI and lives only in memory.

mod details;
mod discussion;
mod graphql;
mod inbox;
mod related;
mod rest;

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use pr_zero_core::domain::compose::OutgoingReview;
use pr_zero_core::domain::discussion::Discussion;
use pr_zero_core::domain::inbox::{InboxSnapshot, PrDetails, ReviewRecord};
use pr_zero_core::domain::pr::{PrRef, PullRequest, Sha};
use pr_zero_core::domain::related::{SiblingPr, TicketKey};
use pr_zero_core::domain::rereview::PreviousThread;
use pr_zero_core::ports::git_host::{GitHost, GitHostError, InboxScope, PostedReview};
use reqwest::StatusCode;
use tokio::process::Command;
use tokio::sync::Mutex;

const GRAPHQL_URL: &str = "https://api.github.com/graphql";
const SSO_HEADER: &str = "x-github-sso";
const REST_URL: &str = "https://api.github.com";
const REST_ACCEPT: &str = "application/vnd.github+json";
const REST_VERSION: &str = "2022-11-28";
const USER_AGENT: &str = "pr-zero";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const TOKEN_TIMEOUT: Duration = Duration::from_secs(10);

pub struct GitHubHost {
    http: reqwest::Client,
    gh: PathBuf,
    path_env: Option<String>,
    token: Mutex<Option<String>>,
    /// The signed-in account, asked once.
    viewer: Mutex<Option<String>>,
}

impl GitHubHost {
    pub fn new(gh: PathBuf, path_env: Option<String>) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            gh,
            path_env,
            token: Mutex::new(None),
            viewer: Mutex::new(None),
        })
    }

    /// Asks the GitHub CLI for the active account's token; `refresh` drops the cached one first.
    async fn token(&self, refresh: bool) -> Result<String, GitHostError> {
        let mut cached = self.token.lock().await;
        if refresh {
            *cached = None;
        }
        if let Some(token) = cached.as_ref() {
            return Ok(token.clone());
        }
        let mut command = Command::new(&self.gh);
        command
            .args(["auth", "token"])
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        if let Some(path_env) = &self.path_env {
            command.env("PATH", path_env);
        }
        let output = tokio::time::timeout(TOKEN_TIMEOUT, command.output())
            .await
            .map_err(|_| GitHostError::Failed("the GitHub CLI did not answer".into()))?
            .map_err(|error| {
                GitHostError::Failed(format!("the GitHub CLI cannot be started: {error}"))
            })?;
        let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !output.status.success() || token.is_empty() {
            return Err(GitHostError::Unauthorized);
        }
        *cached = Some(token.clone());
        Ok(token)
    }

    async fn graphql(
        &self,
        query: &str,
        variables: serde_json::Value,
    ) -> Result<String, GitHostError> {
        Ok(self.request(query, variables).await?.0)
    }

    /// The answer, and how many organizations it left out for lack of single sign-on authorization.
    async fn request(
        &self,
        query: &str,
        variables: serde_json::Value,
    ) -> Result<(String, u32), GitHostError> {
        let payload = serde_json::json!({ "query": query, "variables": variables });
        let failed = |error: reqwest::Error| GitHostError::Failed(error.without_url().to_string());
        // A rejected token may simply be stale: ask the CLI again once.
        for refresh in [false, true] {
            let token = self.token(refresh).await?;
            let response = self
                .http
                .post(GRAPHQL_URL)
                .bearer_auth(token)
                .json(&payload)
                .send()
                .await
                .map_err(failed)?;
            match response.status() {
                StatusCode::UNAUTHORIZED if !refresh => continue,
                StatusCode::UNAUTHORIZED => return Err(GitHostError::Unauthorized),
                status if status.is_success() => {
                    let hidden = response
                        .headers()
                        .get(SSO_HEADER)
                        .and_then(|value| value.to_str().ok())
                        .map_or(0, inbox::sso_hidden_orgs);
                    return Ok((response.text().await.map_err(failed)?, hidden));
                }
                status => {
                    return Err(GitHostError::Failed(format!(
                        "the git host answered {status}"
                    )))
                }
            }
        }
        Err(GitHostError::Unauthorized)
    }
}

#[async_trait]
impl GitHost for GitHubHost {
    async fn viewer(&self) -> Result<String, GitHostError> {
        let mut cached = self.viewer.lock().await;
        if let Some(login) = cached.as_ref() {
            return Ok(login.clone());
        }
        let body = self
            .graphql(inbox::VIEWER_QUERY, serde_json::json!({}))
            .await?;
        let login = inbox::parse_viewer(&body)?;
        *cached = Some(login.clone());
        Ok(login)
    }

    async fn inbox(&self, scope: &InboxScope) -> Result<InboxSnapshot, GitHostError> {
        let login = self.viewer().await?;
        let (body, sso_hidden_orgs) = self
            .request(inbox::INBOX_QUERY, inbox::variables(&login, scope))
            .await?;
        Ok(InboxSnapshot {
            sso_hidden_orgs,
            ..inbox::parse_inbox(&body, &login)?
        })
    }

    async fn pr_details(&self, prs: &[PrRef]) -> Result<Vec<(PrRef, PrDetails)>, GitHostError> {
        if prs.is_empty() {
            return Ok(Vec::new());
        }
        let body = self
            .graphql(&details::query(prs.len()), details::variables(prs))
            .await?;
        details::parse(&body, prs)
    }

    async fn pr(&self, pr: &PrRef) -> Result<PullRequest, GitHostError> {
        let body = self
            .graphql(graphql::PULL_REQUEST_QUERY, variables(pr))
            .await?;
        graphql::parse_pull_request(&body, pr)
    }

    async fn my_reviews(&self, pr: &PrRef) -> Result<Vec<ReviewRecord>, GitHostError> {
        let body = self
            .graphql(graphql::MY_REVIEWS_QUERY, variables(pr))
            .await?;
        graphql::parse_review_records(&body)
    }

    async fn my_review_threads(&self, pr: &PrRef) -> Result<Vec<PreviousThread>, GitHostError> {
        let body = self
            .graphql(graphql::REVIEW_THREADS_QUERY, variables(pr))
            .await?;
        graphql::parse_review_threads(&body)
    }

    async fn my_reviews_on(
        &self,
        pr: &PrRef,
        commit: &Sha,
    ) -> Result<Vec<PostedReview>, GitHostError> {
        let body = self
            .graphql(graphql::MY_REVIEWS_QUERY, variables(pr))
            .await?;
        graphql::parse_my_reviews(&body, commit)
    }

    async fn post_review(
        &self,
        pr: &PrRef,
        review: &OutgoingReview,
    ) -> Result<PostedReview, GitHostError> {
        let url = format!(
            "{REST_URL}/repos/{}/{}/pulls/{}/reviews",
            pr.owner, pr.repo, pr.number
        );
        let payload = rest::review_payload(review);
        let failed = |error: reqwest::Error| GitHostError::Failed(error.without_url().to_string());
        let token = self.token(false).await?;
        let response = self
            .http
            .post(url)
            .bearer_auth(token)
            .header(reqwest::header::ACCEPT, REST_ACCEPT)
            .header("X-GitHub-Api-Version", REST_VERSION)
            .json(&payload)
            .send()
            .await
            .map_err(failed)?;
        let status = response.status();
        let body = response.text().await.map_err(failed)?;
        match status {
            status if status.is_success() => rest::parse_created(&body),
            StatusCode::UNPROCESSABLE_ENTITY => {
                Err(GitHostError::Rejected(rest::rejection_message(&body)))
            }
            StatusCode::UNAUTHORIZED => Err(GitHostError::Unauthorized),
            StatusCode::NOT_FOUND => Err(GitHostError::NotFound),
            status => Err(GitHostError::Failed(format!(
                "the git host answered {status}"
            ))),
        }
    }

    async fn search_prs(
        &self,
        owner: &str,
        key: &TicketKey,
    ) -> Result<Vec<SiblingPr>, GitHostError> {
        let result = match self
            .graphql(related::SEARCH_QUERY, related::variables(owner, key))
            .await
        {
            Ok(body) => related::parse_search(&body, owner),
            Err(error) => Err(error),
        };
        if let Err(error) = &result {
            tracing::warn!("same-ticket search failed: {}", error_kind(error));
        }
        result
    }

    async fn pr_diff(&self, pr: &PrRef) -> Result<String, GitHostError> {
        let result = self.get_diff(pr).await;
        if let Err(error) = &result {
            tracing::warn!("same-ticket diff not read: {}", error_kind(error));
        }
        result
    }

    async fn discussion(&self, pr: &PrRef) -> Result<Discussion, GitHostError> {
        let result = match self
            .graphql(discussion::DISCUSSION_QUERY, variables(pr))
            .await
        {
            Ok(body) => discussion::parse(&body),
            Err(error) => Err(error),
        };
        if let Err(error) = &result {
            tracing::warn!("pull request discussion not read: {}", error_kind(error));
        }
        result
    }
}

impl GitHubHost {
    /// A rejected token may be stale, so it is asked for again once, as for the other requests.
    async fn get_diff(&self, pr: &PrRef) -> Result<String, GitHostError> {
        let url = format!(
            "{REST_URL}/repos/{}/{}/pulls/{}",
            pr.owner, pr.repo, pr.number
        );
        let failed = |error: reqwest::Error| GitHostError::Failed(error.without_url().to_string());
        for refresh in [false, true] {
            let token = self.token(refresh).await?;
            let response = self
                .http
                .get(&url)
                .bearer_auth(token)
                .header(reqwest::header::ACCEPT, rest::DIFF_ACCEPT)
                .header("X-GitHub-Api-Version", REST_VERSION)
                .send()
                .await
                .map_err(failed)?;
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED && !refresh {
                continue;
            }
            let body = response.text().await.map_err(failed)?;
            return rest::diff_outcome(status, body);
        }
        Err(GitHostError::Unauthorized)
    }
}

/// Logs name the kind of failure only; the details may quote pull request text.
fn error_kind(error: &GitHostError) -> &'static str {
    match error {
        GitHostError::NotFound => "not found",
        GitHostError::Unauthorized => "not signed in",
        GitHostError::SsoRequired { .. } => "single sign-on required",
        GitHostError::Rejected(_) => "rejected",
        GitHostError::Failed(_) => "request failed",
    }
}

fn variables(pr: &PrRef) -> serde_json::Value {
    serde_json::json!({ "owner": pr.owner, "repo": pr.repo, "number": pr.number })
}
