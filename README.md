# Hermes Driver

Public provider drivers for the **Hermes Router** family. This repository holds
the vendor integrations that do not live in the router core itself, wired
through a single bundle crate so the host stays free of vendor branches.

## What lives here

| Owner | Drivers |
|---|---|
| `hermes-router` | `openai`, `anthropic`, `gemini`, `deepseek`, and the generic `custom` endpoint |
| `hermes-driver` (this repo) | `agentrouter`, `agnes`, `amd`, `bai`, `bilibili` (Index-Translate), `cloudflare` (Workers AI), `flovia`, `minimaxi`, `modelscope`, `moonshot`, `moss`, `nvidia` (NIM), `ollama`, `opencode`, `openrouter`, `sensenova`, `xiaomi`, `zai` |

The `driver` crate name is `hermes-driver-<name>`; every crate registers its
manifest through `inventory`. `drivers/bundle` is the only wiring point: the
host depends on `hermes-driver-bundle`, and the bundle's `extern crate` lines
force every driver into the binary.

## Layout

```
drivers/<name>/          one crate per provider (Cargo.toml, build.rs, src, tests, i18n.json)
drivers/bundle/          single wiring point consumed by the host
tools/boundary/          independent boundary guard (no dependency on the host)
.github/                 CI, pinned sibling revision, core checkout action
```

## Build

The build needs a sibling checkout of `hermes-core` at the revision recorded in
`.github/hermes-core-revision`:

```bash
git clone https://github.com/lioisme/hermes-core ../hermes-core
git -C ../hermes-core checkout --detach "$(tr -d '\r\n' < .github/hermes-core-revision)"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -j 2 -- -D warnings
cargo test --workspace -j 2
node tools/boundary/check.mjs .
node --test tools/boundary/check.test.mjs
```

## Governance

See `DRIVER_GOVERNANCE.md` for the boundary rules, the add/remove procedure and
the release contract with the host.

## License

AGPL-3.0-only. See `LICENSE`.
