import assert from 'node:assert/strict'
import test from 'node:test'
import { parseTopicDraftImport, parseTopicImportPayload } from '../src/utils/topicDraftImport.ts'
const draft = { title: '主题', markdown: '证据 [S1]', sources: [{ document_id: 'doc', span_id: 'span', version_id: 'version', length: 100 }] }
test('draft import preserves versioned citations for deterministic review', () => { assert.deepEqual(parseTopicDraftImport(JSON.stringify(draft)), draft) })
test('draft import rejects unversioned citations and stale-update requests before submit', () => {
  assert.throws(() => parseTopicDraftImport(JSON.stringify({ ...draft, sources: [{ document_id: 'doc', length: 100 }] })), /version_id/)
  assert.throws(() => parseTopicDraftImport(JSON.stringify({ ...draft, page_id: 'existing' })), /expected_revision_id/)
})
test('draft import enforces source resource limits', () => {
  assert.throws(() => parseTopicDraftImport(JSON.stringify({ ...draft, sources: [{ ...draft.sources[0], length: 20001 }] })), /20000/)
  assert.throws(() => parseTopicDraftImport('[]'), /JSON 对象/)
})
test('batch import payload supports overview, quote anchors, and structured links', () => {
  const bundle = {
    overview: '全书导览',
    pages: [
      {
        title: '主题A',
        markdown: '机制说明 [S1]',
        sources: [{ document_id: 'd1', span_id: 's1', version_id: 'v1', quote: '原文关键句' }],
        links: [{ target_title: '主题B', reason: '关联概念' }],
      },
    ],
  }
  const parsed = parseTopicImportPayload(JSON.stringify(bundle))
  assert.equal(parsed.kind, 'batch')
  if (parsed.kind === 'batch') {
    assert.equal(parsed.batch.overview, '全书导览')
    assert.equal(parsed.batch.pages.length, 1)
    assert.equal(parsed.batch.pages[0].links?.[0].target_title, '主题B')
  }
})
