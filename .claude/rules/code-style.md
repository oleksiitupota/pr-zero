# Code Style

## Rust
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` must pass. No `#[allow(...)]` without a one-line reason.
- No `unwrap()` / `expect()` / `panic!` outside tests (startup wiring in `main.rs` may `expect` with a clear message).
- Errors: one `thiserror` enum per module; convert to `AppError { kind, message, retryable }` only at the IPC boundary.
  No `anyhow` in `core`.
- Public functions in `core::domain` take and return owned/borrowed domain types — no `serde_json::Value`, no raw
  strings for ids or shas (use newtypes: `Sha`, `PrId`, `RunId`).
- No `unsafe`, with one exception (`SPEC.md §17`, 2026-11-10): declaring the notification delegate class in
  `src-tauri/src/adapters/notifier_macos.rs`. Each `unsafe` there carries a `SAFETY:` line.
- Async only where IO happens (ports/adapters/use cases); domain functions are sync.

## TypeScript / Svelte
- Svelte 5 runes; `strict` TypeScript; `svelte-check` passes with zero warnings.
- Never use `any`; prefer `unknown` + narrowing. Never edit `ui/src/lib/bindings.ts` (generated).
- No anonymous inline object types in production code; declare a named type (generated types first).
- No UI libraries or heavy deps (no Monaco, no component kits) — `SPEC.md §5` RAM budget. Adding any runtime
  dependency needs a one-line justification in the PR/commit.
- All user-visible strings go through `ui/src/lib/i18n/`.

## Comments
- Keep comments short; **no comment longer than 3 lines** (including doc comments). Prefer one.
- Comment the *why*, not the *what*.
- Comments must not name types or functions — describe the role; identifiers go stale in comments.

## Naming
- Rust: `snake_case` functions/modules, `PascalCase` types, `SCREAMING_SNAKE_CASE` consts.
- Files mirror their main type or use case (`start_review.rs`, `grounding.rs`).

## Removal is a grep task
- When deleting a type, field, setting, or role: grep the whole repo (including specs, prompts in `assets/`, and
  `SPEC.md`), not just for compile errors.
