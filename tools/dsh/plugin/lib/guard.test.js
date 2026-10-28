import test from 'node:test'
import assert from 'node:assert/strict'
import { checkBash, checkWrite, globToRegExp } from './guard.js'

const root = '/repo'
const none = []
const exists = (p) => p.endsWith('determinism.rs')

test('glob star vs double star', () => {
  assert.ok(globToRegExp('docs/**').test('docs/a/b.md'))
  assert.ok(!globToRegExp('tasks/*/brief.md').test('tasks/a/b/brief.md'))
  assert.ok(globToRegExp('crates/*/tests/**').test('crates/fsim-core/tests/x.rs'))
})

test('protected paths are denied unless allowed', () => {
  assert.match(checkWrite(root, 'docs/01-data-model.md', none), /protected/)
  assert.equal(checkWrite(root, 'docs/01-data-model.md', ['docs/**']), undefined)
  assert.match(checkWrite(root, 'viewer/src/generated/Catalog.ts', none), /protected/)
  assert.match(checkWrite(root, '../etc/passwd', none), /outside/)
})

test('existing tests are read-only, new tests are fine', () => {
  const f = 'crates/fsim-core/tests/determinism.rs'
  assert.match(checkWrite(root, f, none, exists), /read-only/)
  assert.equal(checkWrite(root, 'crates/fsim-core/tests/new_thing.rs', none, exists), undefined)
  assert.equal(checkWrite(root, f, [f], exists), undefined)
})

test('ordinary source files are allowed', () => {
  assert.equal(checkWrite(root, 'crates/fsim-core/src/decision/mod.rs', none), undefined)
  assert.equal(checkWrite(root, 'config/decision.json', none), undefined)
})

test('bash denials', () => {
  assert.match(checkBash('git push origin main'), /push/)
  assert.match(checkBash('npm install left-pad'), /Dependency/)
  assert.match(checkBash('cargo add serde'), /Dependency/)
  assert.match(checkBash('rm -rf crates'), /rm/)
  assert.equal(checkBash('rm -rf target'), undefined)
  assert.equal(checkBash('cargo test -p fsim-core'), undefined)
  assert.equal(checkBash('git commit -m "x"'), undefined)
})
