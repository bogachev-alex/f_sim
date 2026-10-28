// fsim-dsh: guard + verify + handoff for the f_sim project. No imports from the harness:
// tools are plain objects accepted by ctx.tools.register.
import { installGuard } from './guard.js'
import { handoff } from './handoff.js'
import { render, verify } from './verify.js'

export const name = 'fsim-dsh'
export const inject = ['tools']

const text = (s) => [{ type: 'text', text: s }]

const verifyTool = (cwd) => ({
  name: 'verify',
  description: 'Run the project checks and get a compact result (only failures, with locations). level: fast (fmt+clippy+tests; pass crate for one crate), full (everything in just check), golden (native vs wasm hashes), budget (90-minute match time).',
  parameters: {
    type: 'object', additionalProperties: false, required: ['level'],
    properties: {
      level: { type: 'string', description: 'fast | full | golden | budget' },
      crate: { type: 'string', description: 'Optional crate name like fsim-core (fast only).' },
      keepGoing: { type: 'boolean', description: 'Continue after the first failing step.' },
    },
  },
  output: { schema: { type: 'string' }, render: (_args, value) => text(value) },
  timeoutMs: 45 * 60 * 1000,
  async execute(args) {
    if (!['fast', 'full', 'golden', 'budget'].includes(args.level)) throw new Error('level must be fast, full, golden or budget')
    return render(await verify(args, cwd))
  },
})

const handoffTool = (cwd) => ({
  name: 'handoff',
  description: 'Finish the task: validates the report, commits all changes on the current branch and writes tasks/<task>/handoff.json. Call exactly once at the end (status blocked writes the report without committing).',
  parameters: {
    type: 'object', additionalProperties: false, required: ['task', 'status', 'summary'],
    properties: {
      task: { type: 'string', description: 'Task id, the directory name under tasks/.' },
      status: { type: 'string', description: 'done | partial | blocked' },
      summary: { type: 'string', description: 'At most 600 chars: what changed and why it is correct.' },
      commit_message: { type: 'string', description: 'Conventional Commit subject, required unless blocked.' },
      reqs: { type: 'array', description: 'Requirements touched.', items: { type: 'object', additionalProperties: false, required: ['id', 'status'], properties: { id: { type: 'string' }, status: { type: 'string', description: 'ok | fail | missing' }, note: { type: 'string' } } } },
      ran: { type: 'array', description: 'Commands you ran.', items: { type: 'object', additionalProperties: false, required: ['cmd', 'ok'], properties: { cmd: { type: 'string' }, ok: { type: 'boolean' } } } },
      questions: { type: 'array', items: { type: 'string' } },
      deviations: { type: 'array', items: { type: 'string' } },
    },
  },
  output: { schema: { type: 'string' }, render: (_args, value) => text(value) },
  async execute(args) {
    const r = handoff(args, cwd)
    return `recorded ${r.status}${r.commit ? ` commit ${r.commit} on ${r.branch}` : ''}; ${r.files.length} files`
  },
})

export function apply(ctx) {
  const cwd = process.cwd()
  const allow = (process.env.FSIM_ALLOW ?? '').split(',').map((s) => s.trim()).filter(Boolean)
  installGuard(ctx, cwd, allow)
  ctx.tools.register(verifyTool(cwd))
  ctx.tools.register(handoffTool(cwd))
}
