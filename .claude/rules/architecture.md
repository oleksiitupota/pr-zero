# Architecture Rules

Full design: `SPEC.md §7`. These are the rules to check every diff against.

## Crate boundaries
- Exactly two crates: `core` and `src-tauri`. Don't add a crate without changing `SPEC.md §7.3` first.
- `core` has **no IO**: no `tokio::fs`, `std::fs`, `std::process`, network, Tauri, or OS crates. Allowed deps:
  `serde`, `schemars`, `specta`, `thiserror`, `async-trait` (add others only if they are pure).
- Inside `core`: `domain` imports nothing from `ports` or `app`; `ports` imports only `domain`; `app` imports `domain` + `ports`.
- Adapters live only in `src-tauri/src/adapters/`; they are wired only in `src-tauri/src/bootstrap.rs` (composition root).

## Functional core
- Business decisions (inbox classification, Smart Diff, role layering and autoselect, mode suggestion, prompt and
  session-settings rendering, review validation/repair, grounding, line clamping, dedupe, verdict suggestion,
  re-review delta, notification diff, run state transitions) are **pure functions in `core::domain`**:
  input → output, no clock, no randomness, no IO. Pass `now` / ids in as arguments.
- Use cases in `core::app` orchestrate: call ports, call domain functions, persist. No decision logic hidden in adapters.

## Abstractions (KISS / YAGNI)
- Introduce a trait only when there are ≥ 2 implementations **or** a test needs a fake. Static data is a struct,
  not a trait (e.g. `AgentSpec`).
- No DI framework, plugin system, database, or event-bus crate. Events: `tokio::sync::broadcast` + Tauri events.
- No "future" fields in schemas, settings, or DTOs. Extending a persisted shape = bump `schemaVersion` + migration.
- No variant flags branching in many places: a variant decision (agent, OS, terminal) lives in one adapter or one
  domain function.

## Single source of truth (DRY)
- Types shared with the UI or the agent are defined once in Rust: `schemars` generates the JSON Schema,
  `tauri-specta` generates `ui/src/lib/bindings.ts`. Never hand-write a duplicate TS type or schema.
- Tunables (thresholds, timeouts, limits) live in `core/src/domain/config.rs`, overridable via the layers in
  `SPEC.md §9.2`. No magic numbers at call sites.
- Deduplicating findings happens only in `core::domain::dedupe` (exact duplicates only, no fuzzy merging) — never
  ask the agent to do it.
- Review state that lives on GitHub (`reviewedSha`, my previous review threads) is read from GitHub every time;
  never persist a copy.
- Agent output is repaired, not rejected, wherever a mechanical fix exists (`SPEC.md §11.4`).

## Run lifecycle
- All run status changes go through `run_state::transition(state, event) -> Result<State>`; a forbidden transition
  is an error, never silently ignored. At most one active run per PR.

## UI
- Svelte renders state and calls IPC commands. No business logic in TS (no verdict, grounding, autoselect, filtering
  rules). If the UI needs a derived value, add it to the DTO.
- Background work never depends on the webview; the main window is destroyed on close.
