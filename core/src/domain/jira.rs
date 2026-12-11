//! The opt-in Jira ticket: the session may read the pull request's ticket through the user's own
//! MCP server, with its two read tools allowed and the server's write tools denied.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::config::Config;
use super::related::TicketKey;

const DEFAULT_SERVER_NAME: &str = "atlassian";
const DEFAULT_SERVER_URL: &str = "https://mcp.atlassian.com/v2/mcp";
const HTTPS: &str = "https://";
const READ_TOOL: &str = "getJiraIssue";
/// The issue tool only counts the comments; they explain what the description leaves out.
const COMMENTS_TOOL: &str = "listJiraIssueComments";
/// The longest host name DNS allows.
const MAX_HOST_CHARS: usize = 253;
const MAX_LABEL_CHARS: usize = 63;
/// Denied by name so an allow rule in the user's own settings cannot open them in a review.
pub const WRITE_TOOLS: [&str; 10] = [
    "addCommentToJiraIssue",
    "addWorklogToJiraIssue",
    "createConfluenceFooterComment",
    "createConfluenceInlineComment",
    "createConfluencePage",
    "createIssueLink",
    "createJiraIssue",
    "editJiraIssue",
    "transitionJiraIssue",
    "updateConfluencePage",
];

/// What the user typed; off by default, and the values are kept while it is off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JiraSettings {
    pub enabled: bool,
    /// The server's name in the user's own agent config; tool names are built from it.
    pub server_name: String,
    pub server_url: String,
    /// The Jira site host, such as `acme.atlassian.net`; the read tool takes it as the cloud id.
    pub site: String,
}

impl Default for JiraSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            server_name: DEFAULT_SERVER_NAME.to_owned(),
            server_url: DEFAULT_SERVER_URL.to_owned(),
            site: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum JiraSettingsError {
    #[error("the MCP server name may only have letters, digits, `_` and `-`")]
    BadServerName,
    #[error("the MCP server address must be an https address without a login in it")]
    BadServerUrl,
    #[error("the Jira site must be a host name, without scheme or path")]
    BadSite,
    #[error("the Jira site is needed to turn the ticket on")]
    NoSite,
}

/// Trims and checks typed values; the site is lower-cased, an empty site is allowed while off.
pub fn validate(typed: JiraSettings, config: &Config) -> Result<JiraSettings, JiraSettingsError> {
    let server_name = typed.server_name.trim().to_owned();
    let server_url = typed.server_url.trim().to_owned();
    let site = typed.site.trim().to_ascii_lowercase();
    if !is_server_name(&server_name, config) {
        return Err(JiraSettingsError::BadServerName);
    }
    if !is_https_url(&server_url, config) {
        return Err(JiraSettingsError::BadServerUrl);
    }
    if !site.is_empty() && !is_host(&site) {
        return Err(JiraSettingsError::BadSite);
    }
    if typed.enabled && site.is_empty() {
        return Err(JiraSettingsError::NoSite);
    }
    Ok(JiraSettings {
        enabled: typed.enabled,
        server_name,
        server_url,
        site,
    })
}

fn is_server_name(name: &str, config: &Config) -> bool {
    !name.is_empty()
        && name.len() <= config.max_mcp_server_name_chars
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// An https address to a host; no spaces, quotes or a login, since it is written to a file the agent reads.
fn is_https_url(url: &str, config: &Config) -> bool {
    let Some(rest) = url.strip_prefix(HTTPS) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => host,
        Some(_) => return false,
        None => authority,
    };
    url.len() <= config.max_mcp_server_url_chars
        && is_host(&host.to_ascii_lowercase())
        && url
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\\' | '<' | '>'))
}

/// A dotted DNS host name such as `acme.atlassian.net`.
fn is_host(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    host.len() <= MAX_HOST_CHARS
        && labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= MAX_LABEL_CHARS
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// What one run needs to let the session read its ticket; only made from checked values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketAccess {
    server_name: String,
    server_url: String,
    site: String,
    key: TicketKey,
}

impl TicketAccess {
    pub fn key(&self) -> &TicketKey {
        &self.key
    }

    pub fn site(&self) -> &str {
        &self.site
    }

    pub fn read_tool(&self) -> String {
        tool_name(&self.server_name, READ_TOOL)
    }

    pub fn comments_tool(&self) -> String {
        tool_name(&self.server_name, COMMENTS_TOOL)
    }

    pub fn denied_tools(&self) -> Vec<String> {
        let name = &self.server_name;
        WRITE_TOOLS
            .iter()
            .map(|tool| tool_name(name, tool))
            .collect()
    }
}

fn tool_name(server: &str, tool: &str) -> String {
    format!("mcp__{server}__{tool}")
}

/// None when it is off, there is no ticket, or stored values no longer pass the checks.
pub fn ticket_access(
    settings: &JiraSettings,
    key: Option<TicketKey>,
    config: &Config,
) -> Option<TicketAccess> {
    let key = key?;
    let checked = validate(settings.clone(), config).ok()?;
    checked.enabled.then_some(TicketAccess {
        server_name: checked.server_name,
        server_url: checked.server_url,
        site: checked.site,
        key,
    })
}

/// The MCP config the session is started with: exactly the one server, nothing else.
pub fn mcp_config(access: &TicketAccess) -> String {
    let value = json!({
        "mcpServers": {
            access.server_name.as_str(): { "type": "http", "url": access.server_url }
        }
    });
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::related::ticket_key;

    fn typed(enabled: bool, name: &str, url: &str, site: &str) -> JiraSettings {
        JiraSettings {
            enabled,
            server_name: name.into(),
            server_url: url.into(),
            site: site.into(),
        }
    }

    #[test]
    fn checks_what_the_user_typed() {
        use JiraSettingsError::*;
        let url = DEFAULT_SERVER_URL;
        let cases = [
            (
                typed(true, " atlassian ", url, " ACME.atlassian.net "),
                Ok(()),
            ),
            (typed(false, "atlassian", url, ""), Ok(())),
            (
                typed(
                    true,
                    "my_jira-2",
                    "https://mcp.example.com:8443/v2/mcp?x=1",
                    "a.b",
                ),
                Ok(()),
            ),
            (typed(true, "atlassian", url, ""), Err(NoSite)),
            (typed(false, "", url, ""), Err(BadServerName)),
            (typed(false, "at lassian", url, ""), Err(BadServerName)),
            (typed(false, "a.b", url, ""), Err(BadServerName)),
            (
                typed(false, "jira", "http://mcp.atlassian.com/v1/mcp", ""),
                Err(BadServerUrl),
            ),
            (
                typed(false, "jira", "https://user:pw@mcp.atlassian.com/", ""),
                Err(BadServerUrl),
            ),
            (typed(false, "jira", "https://", ""), Err(BadServerUrl)),
            (
                typed(false, "jira", "https://mcp.atlassian.com/a b", ""),
                Err(BadServerUrl),
            ),
            (
                typed(false, "jira", "https://mcp.atlassian.com:x/", ""),
                Err(BadServerUrl),
            ),
            (
                typed(true, "jira", url, "https://acme.atlassian.net"),
                Err(BadSite),
            ),
            (
                typed(true, "jira", url, "acme.atlassian.net/jira"),
                Err(BadSite),
            ),
            (typed(true, "jira", url, "localhost"), Err(BadSite)),
            (
                typed(true, "jira", url, "-acme.atlassian.net"),
                Err(BadSite),
            ),
            (typed(true, "jira", url, "acme..net"), Err(BadSite)),
        ];
        let config = Config::default();
        for (input, expected) in cases {
            assert_eq!(
                validate(input.clone(), &config).map(drop),
                expected,
                "{input:?}"
            );
        }
        let checked = validate(
            typed(true, " atlassian ", url, " ACME.atlassian.net "),
            &config,
        );
        assert_eq!(
            checked,
            Ok(typed(true, "atlassian", url, "acme.atlassian.net"))
        );
        let long = format!(
            "https://mcp.atlassian.com/{}",
            "a".repeat(config.max_mcp_server_url_chars)
        );
        assert_eq!(
            validate(typed(false, "jira", &long, ""), &config),
            Err(BadServerUrl)
        );
        let name = "a".repeat(config.max_mcp_server_name_chars + 1);
        assert_eq!(
            validate(typed(false, &name, url, ""), &config),
            Err(BadServerName)
        );
    }

    #[test]
    fn the_session_reads_the_ticket_only_when_on_with_a_key_and_good_values() {
        let config = Config::default();
        let on = typed(true, "atlassian", DEFAULT_SERVER_URL, "acme.atlassian.net");
        let key = || ticket_key("PROJ-45 Delete users", "");
        assert_eq!(
            ticket_access(&JiraSettings::default(), key(), &config),
            None,
            "off by default"
        );
        assert_eq!(ticket_access(&on, None, &config), None, "no ticket key");
        let stored_badly = typed(true, "a b", DEFAULT_SERVER_URL, "acme.atlassian.net");
        assert_eq!(ticket_access(&stored_badly, key(), &config), None);

        let access = ticket_access(&on, key(), &config).expect("on");
        assert_eq!(access.key().as_str(), "PROJ-45");
        assert_eq!(access.site(), "acme.atlassian.net");
        assert_eq!(access.read_tool(), "mcp__atlassian__getJiraIssue");
        let denied = access.denied_tools();
        assert_eq!(denied.len(), WRITE_TOOLS.len());
        assert!(denied.contains(&"mcp__atlassian__editJiraIssue".to_owned()));
        assert!(denied
            .iter()
            .all(|tool| tool.starts_with("mcp__atlassian__")));
        assert!(!denied.contains(&access.read_tool()));
        assert_eq!(
            access.comments_tool(),
            "mcp__atlassian__listJiraIssueComments"
        );
        assert!(!denied.contains(&access.comments_tool()));
    }

    #[test]
    fn the_mcp_config_names_exactly_the_one_server() {
        let config = Config::default();
        let on = typed(
            true,
            "my-jira",
            "https://mcp.example.com/v2/mcp",
            "acme.atlassian.net",
        );
        let access = ticket_access(&on, ticket_key("PROJ-45", ""), &config).expect("on");
        let value: serde_json::Value = serde_json::from_str(&mcp_config(&access)).expect("JSON");
        assert_eq!(
            value,
            json!({"mcpServers": {"my-jira": {"type": "http", "url": "https://mcp.example.com/v2/mcp"}}})
        );
    }
}
