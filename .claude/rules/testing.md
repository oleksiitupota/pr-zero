# Testing Rules

Strategy: `SPEC.md §7.9`.

- Every new or changed domain function gets unit tests in the same file (`#[cfg(test)] mod tests`). Prefer table tests.
- Use cases are tested with the fakes in `core/src/fakes/` — no network, no real git, no real clock.
- Prompt rendering, grounding, and line clamping have **golden tests** on real patch files in `core/tests/fixtures/`.
  Changing a golden file requires stating why in the commit.
- GitHub adapter tests run on recorded JSON fixtures (including error and SAML responses), never the live API.
- Git adapter tests use a temporary repository and cover: force-push, repeated fetch, unreachable `reviewedSha`,
  merge of base into the branch, shallow clone.
- Terminal adapters: escaping tests per platform.
- A bug fix starts with a failing test that reproduces it.
- "Done" means `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`, and `pnpm check` all pass; say which
  ones you ran and their result.
