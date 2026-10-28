// Handoff: validated record of a finished (or blocked) task, plus the commit.
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { cleanEnv } from './verify.js'

const TASK_ID = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/
const REQ_ID = /^REQ-[A-Z0-9-]+$/
const STATUSES = ['done', 'partial', 'blocked']
const REQ_STATUSES = ['ok', 'fail', 'missing']
const MAX_SUMMARY = 600

/** Validate and normalise handoff arguments. Throws with a short message. */
export function validate(a) {
  if (!TASK_ID.test(a.task ?? '')) throw new Error('task must match ' + TASK_ID)
  if (!STATUSES.includes(a.status)) throw new Error(`status must be one of ${STATUSES}`)
  if (typeof a.summary !== 'string' || a.summary.length === 0 || a.summary.length > MAX_SUMMARY) {
    throw new Error(`summary is required and at most ${MAX_SUMMARY} chars`)
  }
  const reqs = a.reqs ?? []
  for (const r of reqs) {
    if (!REQ_ID.test(r.id ?? '')) throw new Error(`bad requirement id ${r.id}`)
    if (!REQ_STATUSES.includes(r.status)) throw new Error(`bad requirement status for ${r.id}`)
  }
  if (a.status === 'done' && reqs.some((r) => r.status !== 'ok')) {
    throw new Error('status done requires every listed requirement to be ok; use partial or blocked')
  }
  if (a.status === 'done' && !(a.ran ?? []).some((c) => c.ok)) throw new Error('status done requires at least one passing command in ran')
  if (a.status !== 'blocked' && typeof a.commit_message !== 'string') throw new Error('commit_message is required unless blocked')
  return { ...a, reqs, ran: a.ran ?? [], questions: a.questions ?? [], deviations: a.deviations ?? [] }
}

export function commitMessage(a) {
  const refs = a.reqs.length ? `\n\nRefs: ${a.reqs.map((r) => r.id).join(', ')}` : ''
  return `${a.commit_message}${refs}`
}

const git = (cwd, args) => execFileSync('git', args, { cwd, env: cleanEnv(), encoding: 'utf8' }).trim()

/** Write tasks/<task>/handoff.json and commit everything on the current branch. */
export function handoff(args, cwd) {
  const a = validate(args)
  const dir = path.join(cwd, 'tasks', a.task)
  fs.mkdirSync(dir, { recursive: true })
  let commit = null
  if (a.status !== 'blocked') {
    git(cwd, ['add', '-A', '--', '.', ':(exclude)target', ':(exclude).dsh-run', ':(exclude)node_modules'])
    if (git(cwd, ['diff', '--cached', '--name-only'])) {
      git(cwd, ['commit', '-q', '-m', commitMessage(a)])
    }
    commit = git(cwd, ['rev-parse', '--short', 'HEAD'])
  }
  const files = commit ? git(cwd, ['diff', '--name-only', 'HEAD~1', 'HEAD']).split('\n').filter(Boolean) : []
  const record = { task: a.task, status: a.status, summary: a.summary, commit, branch: git(cwd, ['rev-parse', '--abbrev-ref', 'HEAD']),
    files, reqs: a.reqs, ran: a.ran, questions: a.questions, deviations: a.deviations }
  fs.writeFileSync(path.join(dir, 'handoff.json'), `${JSON.stringify(record, null, 2)}\n`)
  if (commit) {
    git(cwd, ['add', path.join('tasks', a.task, 'handoff.json')])
    git(cwd, ['commit', '-q', '--amend', '--no-edit'])
    record.commit = git(cwd, ['rev-parse', '--short', 'HEAD'])
  }
  return record
}
