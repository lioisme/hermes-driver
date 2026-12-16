// WO-156 D5 负控：RD 边界门禁必须能抓住「依赖 Hermes Router」与「未登记 RC 依赖」。
// 用法：node --test tools/boundary/check.test.mjs
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const script = path.join(here, 'check.mjs')

function fixture(rootManifest, packages, driverSources = {}) {
  const dir = mkdtempSync(path.join(tmpdir(), 'rd-boundary-'))
  writeFileSync(path.join(dir, 'Cargo.toml'), rootManifest)
  for (const [rel, body] of Object.entries(driverSources)) {
    const file = path.join(dir, rel)
    mkdirSync(path.dirname(file), { recursive: true })
    writeFileSync(file, body)
  }
  const meta = path.join(dir, 'metadata.json')
  writeFileSync(
    meta,
    JSON.stringify({
      workspace_members: packages.map(p => p.id),
      packages,
    }),
  )
  const out = spawnSync(process.execPath, [script, dir, '--metadata', meta], { encoding: 'utf8' })
  return { code: out.status, text: `${out.stdout}${out.stderr}` }
}

const rootOk = `[workspace]
members = ["drivers/x"]
[workspace.dependencies]
hermes-core-primitives = { path = "../hermes-core/rust/foundation/primitives" }
`
const good = [{
  id: 'p1',
  name: 'hermes-driver-x',
  dependencies: [{ name: 'hermes-core-primitives', path: '../hermes-core/rust/foundation/primitives' }],
}]

test('passes for a driver that only depends on registered Hermes Core crates', () => {
  const r = fixture(rootOk, good)
  assert.equal(r.code, 0, r.text)
})

test('fails when a driver depends on Hermes Router', () => {
  const bad = [{ ...good[0], dependencies: [{ name: 'hermes-router-gateway', path: '../hermes-router/rust/interface/api' }] }]
  const r = fixture(rootOk.replace('hermes-core-primitives', 'hermes-core-primitives'), bad)
  assert.notEqual(r.code, 0, r.text)
  assert.match(r.text, /hermes-router/)
})

test('fails when a Hermes Core dependency is not registered in the root manifest', () => {
  const bad = [{ ...good[0], dependencies: [{ name: 'hermes-core-drivers', path: '../hermes-core/rust/drivers/core' }] }]
  const r = fixture(rootOk, bad)
  assert.notEqual(r.code, 0, r.text)
  assert.match(r.text, /unregistered hermes-core-drivers/)
})

test('fails when a driver builds its own TLS client bypass', () => {
  const r = fixture(rootOk, good, {
    'drivers/x/src/lib.rs': 'let c = reqwest::Client::builder().danger_accept_invalid_certs(true);',
  })
  assert.notEqual(r.code, 0, r.text)
  assert.match(r.text, /builds its own TLS\/client/)
})
