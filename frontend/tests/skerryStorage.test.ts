import assert from 'node:assert/strict'
import test from 'node:test'
import { loadSkerryReaderProgress, READER_PROGRESS_KEY } from '../src/utils/skerryStorage.ts'

const retired = 'obsidian-brain:reader-progress'
const state = (file: string, time: number) => ({ lastFile: file, byFile: { [file]: { kind: 'md', position: 0.6, updatedAt: time } }, lastReadAt: time })
function storage(initial: Record<string, string>) {
  const data = new Map(Object.entries(initial))
  const reads: string[] = []
  return { data, reads, getItem(key: string) { reads.push(key); return data.get(key) ?? null }, setItem(key: string, value: string) { data.set(key, value) }, removeItem(key: string) { data.delete(key) } }
}
test('cutover merges per-file progress, deletes retired keys and never reads them again', () => {
  const store = storage({ [retired]: JSON.stringify({ book: state('/book/a.md', 1) }), [READER_PROGRESS_KEY]: JSON.stringify({ book: state('/book/b.md', 2) }) })
  const result = loadSkerryReaderProgress(store)
  assert.equal(result.book.lastFile, '/book/b.md')
  assert.deepEqual(Object.keys(result.book.byFile).sort(), ['/book/a.md', '/book/b.md'])
  assert.equal(store.data.has(retired), false)
  assert.deepEqual(JSON.parse(store.data.get(READER_PROGRESS_KEY)!), result)
  store.reads.length = 0
  assert.deepEqual(loadSkerryReaderProgress(store), result)
  assert.equal(store.reads.includes(retired), false)
})
test('a failed cache write retains recoverable progress until migration succeeds', () => {
  const old = { book: state('/book/a.md', 1) }
  const store = storage({ [retired]: JSON.stringify(old) })
  store.setItem = () => { throw new Error('quota exceeded') }
  assert.deepEqual(loadSkerryReaderProgress(store), old)
  assert.equal(store.data.has(retired), true)
})
