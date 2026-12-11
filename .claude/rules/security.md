# Security Rules

Threat model and rationale: `SPEC.md §4`, `§11.5`, `§15`. Every diff touching agents, git, GitHub, the terminal,
or rendering of agent/PR text is checked against these.

## Agent sessions
- **Agent credentials**: never read, copy, store, or forward anything from `~/.claude`, `~/.claude.json`, `~/.codex`,
  or the OS keychain entries of agents. The user logs in through the agent's own flow.
- **No headless agents**: never spawn `claude -p`, `claude --bare`, `codex exec`, or `codex review`. The app only
  opens an interactive terminal the user sees, and never writes into it or reads its output.
- **Session cwd is the constant empty workspace folder.** The PR worktree and the run folder are passed only as
  `permissions.additionalDirectories` in the session settings file. Never use `--add-dir` for PR code (it loads
  skills, commands and subagents from that directory), and never place a worktree under the session cwd.
- **Sessions start with** `--setting-sources user --strict-mcp-config --permission-mode dontAsk
  --settings <run>/session-settings.json`. The allow list contains only the three output files (`review.json`, `progress.json`, `DONE`) and, for a
  step-by-step review, the agent's notes under `steps/` in the run folder (`SPEC.md §9.2a`); the deny list
  blocks `Bash`, `WebFetch` and `WebSearch` entirely; auto memory is off. Changing any of this needs a `SPEC.md`
  change first.
- **One MCP exception** (opt-in Jira ticket, 2026-11-18, `SPEC.md §11.2a`, `§11.5`): only when the user turned it on
  and the PR has a ticket key, `--mcp-config <run>/mcp.json` follows `--strict-mcp-config` (which stays); the file
  holds exactly the one server the user typed in settings; the allow list adds only `mcp__<name>__getJiraIssue` and (2026-11-26) `mcp__<name>__listJiraIssueComments`, and
  the deny list names every write tool of that server. Off or no key: args, settings and run folder are unchanged.
  The app never reads `~/.claude.json` or other Claude config to find the server.
- **Roles and rules come from the base branch** (read at the fetched base ref), never from the PR head or the worktree.
- **Untrusted text** (PR title, branch names, description, file contents) is always wrapped in `<untrusted>` in
  prompts; the injection guard is in every prompt.

## The app itself
- **The app never executes anything from the PR.** Git operations use the app's own refs (`refs/pr-zero/...`) and
  never touch the user's branches or working tree.
- **Launch commands are structured** (program + args); escaping happens only in the terminal adapter when it writes
  the launch script, with tests for spaces, quotes, `$`, `;`, and non-ASCII paths. Never build a command by string
  concatenation elsewhere.
- **GitHub token**: obtained from `gh auth token`, held in memory only, never written to disk or logs.
- **Logs** contain no tokens, diffs, finding texts, PR descriptions, or ticket texts.
- **No telemetry**: the app talks only to GitHub.

## Webview
- Agent output and PR text are untrusted in the UI too. Render them only through the safe markdown component:
  no raw HTML, no `{@html}` with unsanitized content.
- CSP: no inline scripts, no remote resources. Links open in the system browser and only for `https:` URLs.
