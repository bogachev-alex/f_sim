@AGENTS.md

# Claude Code notes
- Talk to the user in English. Code comments and docs in this repo may stay Russian.
- Role split: Claude writes briefs (`tasks/<id>/brief.md`), reviews diffs and merges; the DeepSeek Harness agent implements. Run it with `just dsh-run <id>`.
- Milestones and acceptance criteria: `docs/09-milestones.md`. Requirement registry: `docs/requirements.md`.
- Gates: `just check` (everything), `just fast` (quick). Never push to `main` before `just check` is green.
- Known issues, deferred decisions and calibration gaps: `docs/known-issues.md` (keep it current; calibration belongs to M8).
