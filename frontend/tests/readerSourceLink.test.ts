import assert from 'node:assert/strict'
import test from 'node:test'
import { resolveReaderSource } from '../src/utils/readerSourceLink.ts'
test('knowledge links open only a listed current source within the selected book', () => {
  assert.equal(resolveReaderSource('/books/a', 'chapter/one.md', ['/books/a/chapter/one.md']), '/books/a/chapter/one.md')
  assert.equal(resolveReaderSource('/books/a', '../b/private.md', ['/books/a/../b/private.md']), null)
  assert.equal(resolveReaderSource('/books/a', '/etc/passwd', ['/etc/passwd']), null)
  assert.equal(resolveReaderSource('/books/a', 'missing.md', ['/books/a/one.md']), null)
})
