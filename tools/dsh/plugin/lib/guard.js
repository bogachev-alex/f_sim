// Path and command guard. Pure functions so they are unit-testable without the harness.
import fs from 'node:fs'
import path from 'node:path'

/** Files agents must not touch unless the task brief lists them in `allow`. */
export const PROTECTED = [
  'docs/**', 'SPEC.md', 'AGENTS.md', 'CLAUDE.md', '.github/**', '.agents/**',
  'viewer/src/generated/**', 'Cargo.lock', 'viewer/package-lock.json',
  'tools/dsh/**', 'scripts/dsh_run.sh', 'tasks/*/brief.md', 'tasks/*/review.md',
]
/** Directories whose existing files are read-only (new files are fine). */
export const READONLY_EXISTING = ['crates/*/tests/**', 'viewer/src/*.test.ts']

/** `**` crosses directories, `*` does not. */
export function globToRegExp(glob) {
  let re = ''
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i]
    if (c === '*') {
      if (glob[i + 1] === '*') { re += '.*'; i++ } else re += '[^/]*'
    } else re += c.replace(/[.+?^${}()|[\]\\]/g, '\\$&')
  }
  return new RegExp(`^${re}$`)
}

const matches = (rel, globs) => globs.some((g) => globToRegExp(g).test(rel))

/** Returns a denial reason or undefined. `allow` is a list of globs from the brief. */
export function checkWrite(root, file, allow, exists = fs.existsSync) {
  const abs = path.resolve(root, file)
  const rel = path.relative(root, abs).split(path.sep).join('/')
  if (rel.startsWith('..')) return `${rel}: outside the workspace.`
  if (matches(rel, allow)) return undefined
  if (matches(rel, PROTECTED)) return `${rel} is protected. Do not edit it; put the question in tasks/<id>/questions.md.`
  if (matches(rel, READONLY_EXISTING) && exists(abs)) {
    return `${rel} is an existing test and is read-only. Add a new test file instead.`
  }
  return undefined
}

const DENY_BASH = [
  [/\bgit\s+push\b/, 'git push is not allowed; commit on your branch and call handoff.'],
  [/\bgit\s+(reset\s+--hard|clean\s+-[a-z]*f|checkout\s+(main|master)\b|merge\b|rebase\b|branch\s+-D)/, 'Destructive or branch-switching git commands are not allowed.'],
  [/\b(npm|pnpm|yarn)\s+(i|install|add|remove|update|up)\b/, 'Dependency changes need approval: write the request to tasks/<id>/questions.md.'],
  [/\bcargo\s+(add|install|update|remove)\b/, 'Dependency changes need approval: write the request to tasks/<id>/questions.md.'],
  [/\b(curl|wget)\b[^|;]*\|\s*(sh|bash)\b/, 'Piping downloads into a shell is not allowed.'],
  [/\brm\s+-[a-z]*r[a-z]*f?\s+(?!target\b|\.\/target\b|node_modules\b)/, 'Recursive rm is only allowed on target/ or node_modules/.'],
  [/\bsudo\b/, 'sudo is not allowed.'],
]

/** Returns a denial reason or undefined for a bash command. */
export function checkBash(command) {
  for (const [re, reason] of DENY_BASH) if (re.test(command)) return reason
  return undefined
}

/** Wire the guard into the tool registry. `allow` comes from FSIM_ALLOW (comma separated). */
export function installGuard(ctx, root, allow) {
  ctx.tools.guard((exec) => {
    const args = exec.arguments ?? {}
    if ((exec.name === 'write' || exec.name === 'edit') && typeof args.file_path === 'string') {
      return checkWrite(root, args.file_path, allow)
    }
    if (exec.name === 'bash' && typeof args.command === 'string') return checkBash(args.command)
    return undefined
  })
}
