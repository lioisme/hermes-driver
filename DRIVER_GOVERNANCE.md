# Hermes Driver governance

## 1. Scope and single implementation

This repository holds the public provider drivers of the Hermes Router family.
Each driver lives in `drivers/<name>/`, is named `hermes-driver-<name>`, and
ships a `Cargo.toml`, `build.rs`, `src`, `tests/contract.rs` and a five-language
`i18n.json`.

Shared traits, protocol adapters and support helpers come from the paired
`hermes-core` checkout only. This repository does not copy the infrastructure
and never depends on `hermes-router` or its application layer.

The router repository owns `openai`, `anthropic`, `gemini`, `deepseek` and the
generic `custom` endpoint. The remaining public vendor drivers live here
(owner-private integrations live in a separate private repository). The split
is enforced by both repositories' validation gates.

## 2. Boundary and authentication discipline

The dependency inventory has a single source: the root
`[workspace.dependencies]`. The guard `tools/boundary/edge_guard.rs` is included
by every driver's `build.rs` and `tools/boundary/check.mjs` checks that:

- member package names start with `hermes-driver-`;
- no `Cargo.toml` mentions `hermes-router`;
- every `hermes-core-*` dependency is declared in the root manifest and its path
  stays inside `../hermes-core/`;
- driver source does not build its own TLS/client or transport symbols unless
  the manifest declares `TransportProfile.custom_egress = true`, and a declared
  custom transport still may not combine an unmarked `static … OnceCell` with a
  listener (mark deliberate single-write port caches with
  `boundary:allow-global-oncecell`).

The host depends on `hermes-driver-bundle` only. The bundle's `extern crate`
lines force the inventory registrations into the binary; the host never carries
vendor branches.

Drivers must not depend on `axum`, `rusqlite` or application crates. HTTP, TLS,
clock and signing use the platform stack and the shared contracts. Credential
acquisition, error classification, icons and translations stay declarative.

## 3. Adding, moving and removing a driver

1. Decide the ownership and the upstream source in the host matrix first.
2. Keep the workspace dependency declarations and versions at the root.
3. Add or remove a driver in exactly three places: root `members`, root
   `[workspace.dependencies]`, and `drivers/bundle/{Cargo.toml,src/lib.rs}`.
   The host changes only its pinned revision.
4. Update the five-language `i18n.json`, contract tests and the driver catalog
   documentation in the same change.
5. Run `cargo fmt`, `clippy`, `test` and the boundary check before pushing.

Moving a driver between repositories preserves its source, tests, fixtures and
translations. Removing a driver means dropping it from the dependency set, the
bundle and the catalog; do not confuse removal with a move.

## 4. Release contract

The host records this repository's immutable commit in
`.github/hermes-driver-revision` and checks it out in CI and releases. Path
dependencies point at the sibling checkout, so the host build always uses the
pinned revision. Tags are not published from this repository; it is a CI-only
source repository and its drivers ship inside the host binary.

## 5. License

AGPL-3.0-only. Contributions are accepted under the same license.
