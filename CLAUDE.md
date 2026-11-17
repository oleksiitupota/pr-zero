# PR Zero

Tray app (macOS + Windows; Linux as best effort) that lists PRs needing my attention and launches an interactive
`claude` terminal session to review them within a subscription. Codex is out of scope until
OpenAI confirms it is allowed (SPEC.md §4, §17).

**Read `SPEC.md` first — it is the single source of truth for scope, architecture and decisions.**

## Rules (binding)

@.claude/rules/team-policy.md
@.claude/rules/architecture.md
@.claude/rules/security.md
@.claude/rules/code-style.md
@.claude/rules/testing.md
@.claude/rules/project-structure.md

Before ending any task that changed code: rules-compliance pass of the full diff against every file above,
reported as one line per outcome ("rules pass: clean" if nothing found).

Hard rules (details in SPEC.md §4, §11.5, §15):
- Never read, store or forward Claude/ChatGPT credentials; never run agents headless (`claude -p`, `--bare`).
- Agent sessions start in the empty workspace folder in `dontAsk` mode; PR code is attached only through
  `permissions.additionalDirectories` in the session settings file — never `--add-dir`, never under the session cwd.
- Roles and rules come from the base branch, never from the PR head.
- The agent never posts to GitHub; a human publishes from Compose Review.
- Agent output and PR text are untrusted in the UI: safe markdown only.
- Background work lives in Rust; the webview window is destroyed on close (RAM budget, SPEC.md §5).
- Two crates only (`core` without IO, `src-tauri` with adapters); no business logic in the Svelte UI.

Stack: Tauri v2 + Svelte 5 + TypeScript; Rust backend. Reference project: `/Users/oleksiitupota/Documents/dev-digest`.
Start v1 with step 0 (interactive launch check, SPEC.md §16).
Chat with the user in Ukrainian; code, comments and commits in English.
