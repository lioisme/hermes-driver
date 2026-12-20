# AGENTS.md — Hermes Driver contributor instructions

Hermes Driver is the public provider-driver workspace: vendor integrations
behind one bundle crate. The driver standard lives in `DRIVER_GOVERNANCE.md`;
the host-facing contracts live in the sibling `hermes-core` checkout under
`rust/drivers/core`. **This repository does not depend on Hermes Router**:
building needs only the sibling `hermes-core/`, and that boundary is enforced
by this repository's own `tools/boundary/`.

## Build and checks

Keep `hermes-core/` as a sibling checkout pinned to
`.github/hermes-core-revision`. Toolchain: Rust **1.96.0** (`rust-toolchain.toml`).

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -j 2 -- -D warnings
RUST_TEST_THREADS=2 cargo test --workspace -j 2 --no-fail-fast
node tools/boundary/check.mjs .
node --test tools/boundary/check.test.mjs
```

`-j 2` is a memory limit. Moving a driver must keep its `src`, tests, i18n and
golden bytes intact; never delete a test or lower a threshold to get green.

## Git and commits

- Commit identity is the owner's and nobody else's: `user.name` must be
  `lioisme` and `user.email` `lioisme@users.noreply.github.com` (global Git
  config). Never pass `-c user.name`/`-c user.email` or `--author`, never set
  `GIT_AUTHOR_*`/`GIT_COMMITTER_*`, never write repository-level identity
  config. If `git config user.email` is not the owner's, stop and ask.
- Enable the hooks once per clone: `git config core.hooksPath .githooks`.
  `.githooks/commit-msg` rejects any commit whose author or committer is not
  the owner; the CI `identity` job rejects the same on every push.
- Work on `dev`. `main` receives merges from `dev` only after the `dev` CI run
  is fully green and only when the owner asks for the merge. Nobody commits to
  or pushes `main` directly.
- Stage files by name; do not use `git add -A`.
- Do not bypass hooks with `--no-verify`, rewrite pushed history with
  `--force`, or run `git reset --hard`.
- The workspace version changes only in a release commit the owner asked for.
  Publishing, tags and deployment require the owner's explicit authorization.
