import test from 'node:test'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { commitMessage, handoff, validate } from './handoff.js'

const ok = { task: 't1', status: 'done', summary: 's', commit_message: 'feat: x', reqs: [{ id: 'REQ-M5-001', status: 'ok' }], ran: [{ cmd: 'verify fast', ok: true }] }

test('validate accepts a good record and rejects bad ones', () => {
  assert.equal(validate(ok).task, 't1')
  assert.throws(() => validate({ ...ok, task: '../x' }), /task/)
  assert.throws(() => validate({ ...ok, status: 'finished' }), /status/)
  assert.throws(() => validate({ ...ok, reqs: [{ id: 'REQ-1', status: 'fail' }] }), /done requires/)
  assert.throws(() => validate({ ...ok, ran: [] }), /passing command/)
  assert.throws(() => validate({ ...ok, summary: 'x'.repeat(601) }), /summary/)
  assert.doesNotThrow(() => validate({ task: 't', status: 'blocked', summary: 'need dep', questions: ['add serde?'] }))
})

test('commit message carries the requirement trailer', () => {
  assert.equal(commitMessage(validate(ok)), 'feat: x\n\nRefs: REQ-M5-001')
})

test('handoff commits and writes a record in a temp repo', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ho-'))
  const g = (...a) => execFileSync('git', a, { cwd: dir, encoding: 'utf8' })
  g('init', '-q', '-b', 'feat/x'); g('config', 'user.email', 'a@b.c'); g('config', 'user.name', 't')
  fs.writeFileSync(path.join(dir, 'a.txt'), '1'); g('add', '-A'); g('commit', '-q', '-m', 'init')
  fs.writeFileSync(path.join(dir, 'a.txt'), '2')
  const rec = handoff(ok, dir)
  assert.equal(rec.branch, 'feat/x')
  assert.deepEqual(rec.files.sort(), ['a.txt', 'tasks/t1/handoff.json'].sort().filter((f) => rec.files.includes(f)))
  assert.ok(fs.existsSync(path.join(dir, 'tasks/t1/handoff.json')))
  assert.match(g('log', '-1', '--format=%B'), /Refs: REQ-M5-001/)
  assert.equal(g('status', '--short').trim(), '')
})
