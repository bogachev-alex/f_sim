// Compact verification runner: fixed commands only, output reduced to the few lines that matter.
import { spawn } from 'node:child_process'

const MAX_ISSUES = 10
const MAX_LINE = 180
const STEP_TIMEOUT_MS = 20 * 60 * 1000

/** Fixed command table. Nothing from the model reaches a shell except a validated crate name. */
export function plan(level, crate) {
  const pkg = crate ? ['-p', crate] : ['--workspace']
  const fast = [
    { name: 'fmt', cmd: ['cargo', 'fmt', '--all', '--', '--check'] },
    { name: 'clippy', cmd: ['cargo', 'clippy', '-q', ...pkg, '--all-targets', '--', '-D', 'warnings'] },
    { name: 'test', cmd: ['cargo', 'test', '-q', ...pkg] },
  ]
  if (level === 'fast') return fast
  if (level === 'full') return [
    { name: 'fmt', cmd: ['just', 'fmt-check'] },
    { name: 'clippy', cmd: ['just', 'clippy'] },
    { name: 'test', cmd: ['just', 'test'] },
    { name: 'gen-types', cmd: ['just', 'gen-types'] },
    { name: 'wasm-determinism', cmd: ['just', 'wasm-determinism'] },
    { name: 'viewer', cmd: ['just', 'viewer-check'] },
    { name: 'plugin', cmd: ['npm', '--prefix', 'tools/dsh/plugin', 'test', '--silent'] },
  ]
  if (level === 'golden') return [{ name: 'wasm-determinism', cmd: ['just', 'wasm-determinism'] }]
  if (level === 'budget') return [{ name: 'match-time', cmd: ['cargo', 'run', '-q', '--release', '-p', 'fsim-cli', '--', 'match', '--minutes', '90'], timed: true }]
  throw new Error(`unknown level ${level}`)
}

const clip = (s) => (s.length > MAX_LINE ? `${s.slice(0, MAX_LINE)}…` : s)

/** Reduce raw tool output to at most MAX_ISSUES short lines. Exported for tests. */
export function extractIssues(output) {
  const lines = output.replace(/\x1b\[[0-9;]*m/g, '').split('\n')
  const issues = []
  for (let i = 0; i < lines.length && issues.length < MAX_ISSUES; i++) {
    const l = lines[i]
    if (/^(error|warning)(\[[A-Za-z0-9]+\])?:/.test(l) && !/^error: (could not compile|aborting|test failed|recipe)/.test(l)) {
      const loc = lines.slice(i + 1, i + 4).find((x) => /-->\s/.test(x))
      issues.push(clip(loc ? `${l.trim()} @ ${loc.replace(/.*-->\s*/, '')}` : l.trim()))
    } else if (/^test .* \.\.\. FAILED$/.test(l)) {
      issues.push(clip(l.replace(/ \.\.\. FAILED$/, '').replace(/^test /, 'FAILED ')))
    } else if (/panicked at /.test(l)) {
      const msg = (lines[i + 1] ?? '').trim()
      issues.push(clip(`${l.replace(/^.*panicked at /, 'panic @ ').trim()} ${msg}`.trim()))
    } else if (/^Diff in /.test(l)) {
      issues.push(clip(l.replace(/ at line \d+:?$/, '')))
    } else if (/(error TS\d+|НЕСОВПАДЕНИЕ|MISMATCH)/.test(l)) {
      issues.push(clip(l.trim()))
    }
  }
  return [...new Set(issues)]
}

const sum = (output, re) => [...output.matchAll(re)].reduce((a, m) => a + Number(m[1]), 0)

function run(step, cwd, env) {
  return new Promise((resolve) => {
    const t0 = Date.now()
    const child = spawn(step.cmd[0], step.cmd.slice(1), { cwd, env, stdio: ['ignore', 'pipe', 'pipe'] })
    let out = ''
    const keep = (d) => { out = (out + d).slice(-400_000) }
    child.stdout.on('data', keep)
    child.stderr.on('data', keep)
    const timer = setTimeout(() => child.kill('SIGKILL'), STEP_TIMEOUT_MS)
    child.on('close', (code) => {
      clearTimeout(timer)
      const secs = Math.round((Date.now() - t0) / 100) / 10
      const r = { name: step.name, ok: code === 0, secs }
      if (code !== 0) r.issues = extractIssues(out).length ? extractIssues(out) : [clip(out.trim().split('\n').slice(-3).join(' | '))]
      const passed = sum(out, /(\d+) passed;/g)
      if (code === 0 && passed > 0) r.passed = passed
      resolve(r)
    })
    child.on('error', (e) => { clearTimeout(timer); resolve({ name: step.name, ok: false, secs: 0, issues: [e.message] }) })
  })
}

/** Environment for child processes: no proxy variables (they break the local toolchain), no colors. */
export function cleanEnv(base = process.env) {
  const env = { ...base, CARGO_TERM_COLOR: 'never', NO_COLOR: '1' }
  for (const k of ['HTTPS_PROXY', 'HTTP_PROXY', 'https_proxy', 'http_proxy', 'ALL_PROXY', 'all_proxy']) delete env[k]
  return env
}

export async function verify({ level, crate, keepGoing }, cwd) {
  if (crate !== undefined && !/^fsim-[a-z]+$/.test(crate)) throw new Error('crate must match ^fsim-[a-z]+$')
  const steps = []
  for (const step of plan(level, crate)) {
    const r = await run(step, cwd, cleanEnv())
    steps.push(r)
    if (!r.ok && !keepGoing) break
  }
  return { ok: steps.every((s) => s.ok), level, steps }
}

/** One-line-per-step text for the model. */
export function render(result) {
  const head = `${result.ok ? 'PASS' : 'FAIL'} ${result.level}`
  const rows = result.steps.map((s) => {
    const base = `${s.ok ? 'ok  ' : 'FAIL'} ${s.name} ${s.secs}s${s.passed ? ` (${s.passed} tests)` : ''}`
    return s.issues ? `${base}\n${s.issues.map((i) => `  - ${i}`).join('\n')}` : base
  })
  return [head, ...rows].join('\n')
}
