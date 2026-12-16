#!/usr/bin/env node
/**
 * WO-156 D5:Hermes Driver 独立边界门禁（不依赖 Hermes Router 检出）。
 *
 * 判据（任一失败 = exit 1）：
 *   1. 全部 workspace 成员包名以 `hermes-driver-` 开头；
 *   2. 任何成员的依赖名不出现 `hermes-router`；
 *   3. 任何依赖的 path 不逃逸到 `hermes-router/`；
 *   4. 依赖 `hermes-core-*` 必须逐条登记在根 `[workspace.dependencies]`。
 *
 * 用法：node tools/boundary/check.mjs [root] [--metadata <json>]
 * 测试：node --test tools/boundary/check.test.mjs
 */
import { spawnSync } from 'node:child_process'
import { readFileSync, realpathSync, readdirSync, existsSync } from 'node:fs'
import path from 'node:path'

const root = realpathSync(process.argv[2] ?? '.')
const metadataAt = process.argv.indexOf('--metadata')
let metadata
if (metadataAt >= 0) {
  metadata = JSON.parse(readFileSync(process.argv[metadataAt + 1], 'utf8'))
} else {
  const out = spawnSync(
    'cargo',
    ['metadata', '--format-version', '1', '--no-deps', '--manifest-path', path.join(root, 'Cargo.toml')],
    { encoding: 'utf8' },
  )
  if (out.status !== 0) {
    console.error(out.stderr || 'cargo metadata failed')
    process.exit(1)
  }
  metadata = JSON.parse(out.stdout)
}

const failures = []
const members = new Set(metadata.workspace_members)
const packages = metadata.packages.filter(p => members.has(p.id))
if (!packages.length) failures.push('empty workspace')
const rootManifest = readFileSync(path.join(root, 'Cargo.toml'), 'utf8')
if (rootManifest.includes('hermes-router')) failures.push('root Cargo.toml references hermes-router')

for (const pkg of packages) {
  if (!pkg.name.startsWith('hermes-driver-')) {
    failures.push(`non-driver member: ${pkg.name}`)
  }
  for (const dep of pkg.dependencies ?? []) {
    const name = dep.name ?? ''
    if (name.startsWith('hermes-router')) failures.push(`${pkg.name} depends on ${name}`)
    const depPath = dep.path ?? ''
    if (depPath.includes('hermes-router')) failures.push(`${pkg.name} path escapes into hermes-router: ${depPath}`)
    if (name.startsWith('hermes-core-')) {
      const registered = new RegExp(`^\\s*${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*=`, 'm').test(rootManifest)
      if (!registered) failures.push(`${pkg.name} depends on unregistered ${name}`)
    }
  }
}

// WO-156 D8:证书校验关闭只许宿主装配层做(client 四档注入);
// 驱动源码禁自建 TLS 旁路/自建 client builder(声明 = 实现,C10 不破)。
const banned = ['danger_accept_invalid_certs', 'Client::builder']
function scanSources(dir) {
  if (!existsSync(dir)) return
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const child = path.join(dir, entry.name)
    if (entry.isDirectory()) scanSources(child)
    else if (entry.name.endsWith('.rs')) {
      const text = readFileSync(child, 'utf8')
      for (const token of banned) {
        if (text.includes(token)) failures.push(`driver source builds its own TLS/client: ${child} (${token})`)
      }
    }
  }
}
scanSources(path.join(root, 'drivers'))

if (failures.length) {
  console.error('FAIL Hermes Driver boundary:')
  for (const f of failures) console.error(`  - ${f}`)
  process.exit(1)
}
console.log(`PASS Hermes Driver boundary (${packages.length} members, zero Hermes Router references)`)
