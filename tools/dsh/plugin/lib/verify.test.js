import test from 'node:test'
import assert from 'node:assert/strict'
import { cleanEnv, extractIssues, plan, render } from './verify.js'

test('extracts clippy errors with locations', () => {
  const out = `error: clamp-like pattern without using clamp function\n  --> crates/fsim-core/src/x.rs:57:13\n   |\n57 |  let n = n.min(1).max(0);\nerror: could not compile \`fsim-core\` (lib) due to 1 previous error\n`
  assert.deepEqual(extractIssues(out), ['error: clamp-like pattern without using clamp function @ crates/fsim-core/src/x.rs:57:13'])
})

test('extracts failed tests and panics', () => {
  const out = `test a::b ... ok\ntest a::c ... FAILED\nthread 'a::c' (1) panicked at crates/x/tests/t.rs:9:5:\nassertion failed: left == right\n`
  const issues = extractIssues(out)
  assert.equal(issues[0], 'FAILED a::c')
  assert.match(issues[1], /panic @ crates\/x\/tests\/t.rs:9:5: assertion failed/)
})

test('caps the number of issues', () => {
  const out = Array.from({ length: 40 }, (_, i) => `test t${i} ... FAILED`).join('\n')
  assert.equal(extractIssues(out).length, 10)
})

test('plan is a fixed table and validates level', () => {
  assert.equal(plan('fast', 'fsim-core')[1].cmd.includes('fsim-core'), true)
  assert.throws(() => plan('rm -rf /'), /unknown level/)
})

test('child env has no proxy variables', () => {
  const env = cleanEnv({ HTTPS_PROXY: 'x', PATH: '/bin', http_proxy: 'y' })
  assert.equal(env.HTTPS_PROXY, undefined)
  assert.equal(env.http_proxy, undefined)
  assert.equal(env.PATH, '/bin')
})

test('render is compact', () => {
  const text = render({ ok: false, level: 'fast', steps: [{ name: 'fmt', ok: true, secs: 1 }, { name: 'clippy', ok: false, secs: 2, issues: ['error: x @ a.rs:1:1'] }] })
  assert.equal(text, 'FAIL fast\nok   fmt 1s\nFAIL clippy 2s\n  - error: x @ a.rs:1:1')
})
