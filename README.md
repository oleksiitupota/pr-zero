# PR Zero

Tray app (macOS + Windows) that lists pull requests needing your attention and opens an interactive
Claude Code terminal session to review them. Scope, architecture and decisions: [`SPEC.md`](SPEC.md).

Status: v1 in progress — step 1 (app skeleton) done; see `SPEC.md §16`.

## Prerequisites

- Rust (stable, via `rustup`), Node 22, pnpm 9
- macOS: Xcode Command Line Tools. Windows: WebView2 (preinstalled on Windows 11) and MSVC build tools.

## Commands

| Command | What it does |
|---|---|
| `pnpm install` | install UI dependencies |
| `pnpm tauri dev` | run the app with hot reload |
| `pnpm tauri build` | release build and bundle |
| `pnpm check` | `svelte-check` (TypeScript + Svelte) |
| `cargo test --workspace` | Rust tests; also regenerates `ui/src/lib/bindings.ts` |
| `cargo clippy --workspace --all-targets -- -D warnings` | lints |
| `cargo fmt --all` | format |

`ui/src/lib/bindings.ts` is generated from the Rust IPC types (on debug startup and by `cargo test`); never edit it.

## Behaviour

- The app lives in the tray and, on macOS, in the Dock. Closing the window (Cmd+W) destroys it; the process
  keeps running until **Quit** (Cmd+Q or the tray menu). Clicking the Dock icon opens the window again.
- Starting the app a second time focuses the running one.
- `--background` starts without opening the window (used for launch at login).

## Layout

- `core/` — domain, ports and use cases; no IO.
- `src-tauri/` — Tauri shell, adapters, IPC.
- `ui/` — Svelte 5 UI; renders state and calls IPC commands only.

## Memory (measured)

macOS 27.2, Apple Silicon, release build, 2026-11-10. `footprint` (physical footprint), skeleton app without polling:

| State | Processes | Memory |
|---|---|---|
| Background, window never opened | `pr-zero` | 17–18 MB |
| Background, after the window was opened and closed | `pr-zero` (WebKit helpers exit) | 35–36 MB, stable over 5 open/close cycles |
| Window open | `pr-zero` 29 MB + WebKit WebContent 24 MB + GPU 15 MB + Networking 7 MB | ~75 MB |

Budget (`SPEC.md §5`): background < 40 MB; window open < 150 MB on macOS. Windows is not measured yet.
