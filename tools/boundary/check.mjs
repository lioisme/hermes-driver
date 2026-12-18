#!/usr/bin/env node
/**
 * WO-156 D5:Hermes Driver 独立边界门禁（不依赖 Hermes Router 检出）。
 *
 * 判据（任一失败 = exit 1）：
 *   1. 全部 workspace 成员包名以 `hermes-driver-` 开头；
 *   2. 任何成员的依赖名不出现 `hermes-router`；
 *   3. 任何依赖的 path 不逃逸到 `hermes-router/`；
 *   4. 依赖 `hermes-core-*` 必须逐条登记在根 `[workspace.dependencies]`。
 *   5. 驱动生产源码禁自建 TLS/client（`Client::builder` / `danger_accept_invalid_certs`），
 *      除非 manifest 的 `TransportProfile.custom_egress: true` 显式声明；
 *      自建传输符号（`SslConnector::builder` / `tokio_boring` / `TcpListener::bind`）
 *      只在声明后放行。
 *   6. 已声明的自建传输仍禁全局可变单例：`static … OnceCell` 与
 *      `TcpListener::bind` 同文件出现 = 报错（确属单写只读的本地监听端口可加
 *      `boundary:allow-global-oncecell` 注释显式豁免）。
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

// WO-156 D8 + T3:证书校验关闭只许宿主装配层做(client 四档注入);
// 自建传输必须先在 manifest 里声明 `custom_egress: true`(声明 = 实现,C10 不破)。
const bannedAlways = ['danger_accept_invalid_certs', 'Client::builder']
const bannedCustom = ['SslConnector::builder', 'tokio_boring', 'TcpListener::bind']
const GLOBAL_MARKER = 'boundary:allow-global-oncecell'
const stripComments = text => text.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|\n)\s*\/\/[^\n]*/g, '$1')
const matchingBrace = (text, open) => {
  let depth = 0
  let quote = ''
  let escaped = false
  for (let i = open; i < text.length; i += 1) {
    const ch = text[i]
    if (quote) {
      if (escaped) escaped = false
      else if (ch === '\\') escaped = true
      else if (ch === quote) quote = ''
      continue
    }
    if (ch === '"') {
      quote = ch
      continue
    }
    if (ch === '{') depth += 1
    else if (ch === '}') {
      depth -= 1
      if (depth === 0) return i
    }
  }
  return -1
}
// 测试模块不是出站实现:整块剔除,但保留其后的生产代码(防「测试块在前」漏检)。
const productionCode = text => {
  let out = text
  const marker = /#\[cfg\(test\)\][\s\S]{0,120}?\bmod\s+[A-Za-z_]\w*\s*\{/
  for (;;) {
    const match = marker.exec(out)
    if (!match) return out
    const open = out.indexOf('{', match.index + match[0].length - 1)
    const close = matchingBrace(out, open)
    if (close < 0) return out.slice(0, match.index)
    out = out.slice(0, match.index) + out.slice(close + 1)
  }
}
const rsFiles = dir => {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) return rsFiles(full)
    return entry.name.endsWith('.rs') ? [full] : []
  })
}
const driversDir = path.join(root, 'drivers')
for (const entry of existsSync(driversDir) ? readdirSync(driversDir, { withFileTypes: true }) : []) {
  if (!entry.isDirectory()) continue
  const files = rsFiles(path.join(driversDir, entry.name, 'src'))
  const declared = files.some(file =>
    /custom_egress\s*:\s*true/.test(stripComments(productionCode(readFileSync(file, 'utf8')))),
  )
  for (const file of files) {
    const text = readFileSync(file, 'utf8')
    const code = productionCode(text)
    for (const token of bannedAlways) {
      if (code.includes(token)) failures.push(`driver source builds its own TLS/client: ${file} (${token})`)
    }
    if (!declared) {
      for (const token of bannedCustom) {
        if (code.includes(token)) {
          failures.push(`driver source builds a custom transport without TransportProfile.custom_egress: ${file} (${token})`)
        }
      }
    } else if (
      /static\s+[A-Za-z_]\w*\s*:\s*[^=;]*OnceCell/.test(code) &&
      code.includes('TcpListener::bind') &&
      !text.includes(GLOBAL_MARKER)
    ) {
      failures.push(`driver source mixes a global OnceCell with a listener: ${file} (declare intent with ${GLOBAL_MARKER})`)
    }
  }
}

if (failures.length) {
  console.error('FAIL Hermes Driver boundary:')
  for (const f of failures) console.error(`  - ${f}`)
  process.exit(1)
}
console.log(`PASS Hermes Driver boundary (${packages.length} members, zero Hermes Router references)`)
