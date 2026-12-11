# PR Zero

Tray app (macOS, Windows; Linux as best effort) that lists pull requests needing your attention and opens an interactive
Claude Code terminal session to review them. Scope, architecture and decisions: [`SPEC.md`](SPEC.md).

Status: v1 in progress. Done: step 0, step 1 (app skeleton), and the review-by-URL slice end to end: paste a PR
link → fetch → run folder → agent in a terminal → validated findings → accept/dismiss/edit → publish to GitHub.
Five built-in roles, Quick / Standard / Deep modes with a suggestion, team roles and rules from the base branch.
The inbox: four lists polled in the background, my-review status per row, hide until updated, a count in the
tray and on the Dock icon, notifications for new events.
Re-review: looks at what changed since your last review and judges your earlier comments.
Settings screen; stuck runs time out after 2 hours, finished ones are removed after 7 days.
Setup check: finds `git`, `gh` and `claude`, shows the GitHub account, opens a test terminal, launch at login.
Not yet: Windows and Linux verification. See `SPEC.md §16`.

## Prerequisites

- Rust (stable, via `rustup`), Node 22, pnpm 9
- macOS: Xcode Command Line Tools. Windows: WebView2 (preinstalled on Windows 11) and MSVC build tools.
- Linux (Debian/Ubuntu names): `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev
  libssl-dev build-essential`; at run time `procps` (for `pkill`) and a terminal emulator.

## Commands

| Command | What it does |
|---|---|
| `pnpm install` | install UI dependencies |
| `pnpm tauri dev` | run the app with hot reload |
| `pnpm tauri build` | release build and bundle |
| `pnpm check` | `svelte-check` (TypeScript + Svelte) |
| `pnpm test` | UI unit tests (Vitest) |
| `cargo test --workspace` | Rust tests; also regenerates `ui/src/lib/bindings.ts` |
| `cargo clippy --workspace --all-targets -- -D warnings` | lints |
| `cargo fmt --all` | format |

CI (`.github/workflows/ci.yml`) runs all of the above and a release build on macOS, Windows and Linux.

`ui/src/lib/bindings.ts` is generated from the Rust IPC types (on debug startup and by `cargo test`); never edit it.

## Behaviour

- The app lives in the tray and, on macOS, in the Dock. Closing the window (Cmd+W) destroys it; the process
  keeps running until **Quit** (Cmd+Q or the tray menu). Clicking the Dock icon opens the window again.
- Starting the app a second time focuses the running one.
- `--background` starts without opening the window (used for launch at login).
- The tray menu lists up to five pull requests that wait for you, then **Open**, **Refresh**, **Settings**, **Quit**.
- The count is text next to the icon on macOS (and a Dock badge); on Windows it is painted onto the tray icon
  (1–9, 9+) and the tooltip breaks it down.

## Linux

Supported as best effort: it is built and tested in CI, but not yet tried on a real desktop.

- The review opens in your terminal emulator: the one named in the `TERMINAL` environment variable, else
  `x-terminal-emulator`, else the first installed of gnome-terminal, ptyxis, konsole, xfce4-terminal, kitty,
  alacritty, wezterm, foot, xterm. Each review gets its own window.
- On GNOME the tray icon shows only with the AppIndicator extension. The tray works through its menu.

## Installing a build

Ready builds are on the repository's **Releases** page: `.dmg` for macOS, `.exe`/`.msi` for Windows,
`.deb`/`.rpm`/`.AppImage` for Linux. To make one, push a tag (`git tag v0.1.0 && git push origin v0.1.0`);
`.github/workflows/release.yml` builds all three systems into a draft release, which you then publish.

> **Windows and Linux builds have not been tested on a real machine — expect bugs.** Only macOS is used daily.
> Please open an issue with what broke.

The builds are not signed with a paid certificate, so both systems warn on first start.

- **macOS**: the bundle is ad-hoc signed. If it was downloaded (not built locally), macOS blocks it as coming
  from an unidentified developer: open **System Settings → Privacy & Security** and choose **Open Anyway**,
  or remove the download mark once with `xattr -dr com.apple.quarantine "/Applications/PR Zero.app"`.
- **Windows**: SmartScreen shows "Windows protected your PC": choose **More info → Run anyway**.
  (Not verified yet: the app has not been built on Windows.)

## Where things live on disk

- `~/.pr-zero/` — the agent's empty session folder (`workspace/`), run folders (`runs/<id>/`) and PR checkouts (`wt/<id>/`).
- PR checkouts are git worktrees of your clone: they show up in `git worktree list`. PR Zero fetches into its own
  refs (`refs/pr-zero/...`) and never touches your branches or working tree.
- Settings and the list of runs: the app config folder (`~/Library/Application Support/dev.przero.app/` on macOS).
- Logs: `~/Library/Logs/dev.przero.app/` on macOS, one file per day, a week is kept. They hold errors only —
  no tokens, diffs, finding texts or pull request descriptions.

## Roles and rules

- Built-in roles: `assets/roles/*.md`. Your own: `<app config folder>/roles/*.md` (same id overrides a built-in).
- A repository's own roles: `.review/roles/*.md`; its rules: `.claude/rules/*.md` and `.review/rules/*.md`.
  Both are read from the **base branch**, so a pull request cannot weaken its own review.
- Mode thresholds: `assets/modes.yaml` documents the keys. Override them per repository in
  `.review/modes.yaml` (base branch again) or for yourself in `<app config folder>/modes.yaml`.
- All of your own files can be edited in Settings: **Your own reviews** (change a built-in role, add one,
  go back to the original), **When to suggest which review** (the thresholds) and **My instructions**
  (text added to every review). **Preview** in the start dialog shows what Claude will be given.
- **Your own review presets** (Settings): a named set of roles, model, effort and extra instructions,
  offered in the start dialog next to Quick / Standard / Deep.
- A role can be a folder: `roles/<name>/ROLE.md` plus `references/*.md` (yours, or `.review/roles/` of the
  repository). A preset can run its roles as steps, one after another; each step leaves notes in `steps/`
  of the run folder for the next ones.
- The app speaks 13 languages (Settings → Language of the app); findings have their own language setting.
  **Language I read findings in** adds a translation shown only in the app; the pull request gets the
  findings in the language they are written in.
- **Effort** (Claude default / low / medium / high / extra high) is chosen next to the model, per review
  or as a default in Settings.
- The terminal of a review closes by itself once the review is ready, given up or timed out.

## Settings worth knowing

- **Folder with your clones**: repositories up to two levels below it with a GitHub origin are remembered, so
  the app stops asking for a clone path.
- **Only these owners or repositories**: limits what is polled (`owner` or `owner/repo`, one per line).
- **Tool locations**: set a path when `git`, `gh` or `claude` is not on the PATH of your login shell.
- **Code editor**: where **Open in editor** on a review opens the pull request's code (the app's own checkout,
  not your clone). Nothing chosen means the first editor found. Answer "no" if the editor asks whether to
  trust the folder: it is someone else's code.

## macOS notifications

Allow notifications for PR Zero once (System Settings → Notifications → PR Zero). The count on the Dock icon
depends on the same permission. The app bundle is ad-hoc signed; without a signature macOS refuses its
notifications.

## macOS folder access

If your clone lives under Documents, Desktop or Downloads, macOS asks once whether PR Zero may access that
folder (the first review of such a repository waits on this dialog). With the current ad-hoc signature the
question comes back after every rebuild of the app.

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
