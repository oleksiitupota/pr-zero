# Project Structure

Layout: `SPEC.md §7.3`. Where new code goes:

| Kind | Location |
|---|---|
| Pure decision logic, domain types | `core/src/domain/` |
| Port traits | `core/src/ports/` |
| Use cases | `core/src/app/` |
| Test fakes of ports | `core/src/fakes/` (`cfg(test)`) |
| Adapters (GitHub, git, terminal, run files, role catalog, store, notifier, watcher) | `src-tauri/src/adapters/` |
| IPC commands, events, DTOs | `src-tauri/src/ipc/` |
| Wiring | `src-tauri/src/bootstrap.rs` only |
| UI features | `ui/src/features/<feature>/` |
| Built-in roles, modes, session settings template | `assets/roles/*.md`, `assets/modes.yaml`, `assets/session-settings.template.json` |
| GraphQL queries | `src-tauri/src/adapters/github/queries/*.graphql` |

## Commands
Run from the repo root (full table in `README.md`): `cargo test --workspace`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all`, `pnpm tauri dev`, `pnpm check`.
UI tooling config (`package.json`, `vite.config.ts`, `tsconfig.json`) lives in the root; UI code in `ui/`.

## Prerequisites
- Rust toolchain via `rustup`, Node 22 + pnpm.
- Run formatters only on files you changed, never repo-wide during a scoped task.
