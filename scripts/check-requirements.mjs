// Checks that every REQ id cited in code, tests, briefs and handoffs exists in docs/requirements.md,
// and prints the latest status per requirement from tasks/*/handoff.json.
import fs from 'node:fs'
import path from 'node:path'

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..')
const registry = fs.readFileSync(path.join(root, 'docs/requirements.md'), 'utf8')
const known = new Set([...registry.matchAll(/^- (REQ-[A-Z0-9-]+)/gm)].map((m) => m[1]))

const cited = new Map()
const skip = new Set(['target', 'node_modules', '.git', 'dist', 'wasm', 'generated'])
function walk(dir) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (skip.has(e.name)) continue
    const p = path.join(dir, e.name)
    if (e.isDirectory()) walk(p)
    else if (/\.(rs|ts|md|json|mjs|js)$/.test(e.name) && !p.endsWith('docs/requirements.md')) {
      for (const m of fs.readFileSync(p, 'utf8').matchAll(/\bREQ-[A-Z0-9]+(?:-[A-Z0-9]+)+\b/g)) {
        if (!cited.has(m[0])) cited.set(m[0], p)
      }
    }
  }
}
walk(root)

let bad = 0
for (const [id, file] of cited) {
  if (!known.has(id)) { console.error(`unknown ${id} cited in ${path.relative(root, file)}`); bad++ }
}
const status = new Map()
const tasks = path.join(root, 'tasks')
if (fs.existsSync(tasks)) {
  for (const t of fs.readdirSync(tasks)) {
    const f = path.join(tasks, t, 'handoff.json')
    if (!fs.existsSync(f)) continue
    for (const r of JSON.parse(fs.readFileSync(f, 'utf8')).reqs ?? []) status.set(r.id, `${r.status} (${t})`)
  }
}
for (const id of known) console.log(`${id.padEnd(16)} ${status.get(id) ?? 'no evidence'}`)
process.exit(bad ? 1 : 0)
