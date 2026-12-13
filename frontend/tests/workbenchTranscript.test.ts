import assert from 'node:assert/strict'
import test from 'node:test'
import type { WorkbenchMessage } from '../src/services/dsh/types.ts'
import { conversationRows, activityPreview } from '../src/components/workbench/transcript.ts'

const user: WorkbenchMessage = { id: 's:input:1', role: 'user', text: '查资料', tools: [], citations: [], artifacts: [] }
const context: WorkbenchMessage = { ...user, role: 'notice', id: 's:input:ctx', text: '上下文 · time-context' }
const first: WorkbenchMessage = {
  ...user, id: 's:assistant:1:1', role: 'assistant', turn: 1, text: '我先查一下。', reasoning: '整理问题',
  tools: [{ id: 'a', name: 'knowledge_search', status: 'completed' }],
  citations: [{ id: 'c', label: 'S1', versionId: 'v' }],
}
const last: WorkbenchMessage = {
  ...first, id: 's:assistant:1:2', reasoning: '核对位置\n\n**验证引用**', text: '结果 [S1]', tools: [],
  artifacts: [{ id: 'f', sessionId: 's', title: '报告', path: 'report.md' }],
}

test('one stable process row follows the user from waiting to final output and keeps sources and files outside', () => {
  const pending = conversationRows([user], { phase: 'thinking' })
  const live = conversationRows([user, context, first], { phase: 'thinking' })
  const settled = conversationRows([user, context, first, last], null)
  assert.equal(settled.length, 2)
  assert.equal(pending[1].key, live[1].key)
  assert.equal(live[1].key, settled[1].key)
  assert.equal(live[1].phase, 'thinking')
  assert.equal(settled[1].phase, undefined)
  assert.equal(settled[1].row.text, last.text)
  assert.deepEqual(settled[1].row.citations, first.citations)
  assert.deepEqual(settled[1].row.artifacts, last.artifacts)
  assert.deepEqual(settled[1].steps.map(s => s.id), [context.id, first.id, last.id])
  assert.equal(settled[1].row.tools.length, 1)
  assert.equal(first.text, '我先查一下。')
})

test('different turns, errors and user prompts cannot share process state or citations', () => {
  const next = { ...last, turn: 2, id: 's:assistant:2:1', citations: [], error: '中断' }
  const rows = conversationRows([first, next, user], { phase: 'thinking' })
  assert.equal(rows.length, 4)
  assert.equal(rows[1].row.error, '中断')
  assert.equal(rows[1].row.citations.length, 0)
  assert.deepEqual(rows.map(r => r.phase), [undefined, undefined, undefined, 'thinking'])
  assert.equal(conversationRows([user], null).length, 1)
  assert.equal(conversationRows([user, context, first, { ...user, id: 'next' }, next], null).length, 4)
})

test('preview follows the latest reasoning line or running tool, never exposing raw arguments', () => {
  assert.equal(activityPreview([first, last], 'thinking'), '验证引用')
  assert.equal(activityPreview([first], 'thinking'), '')
  assert.equal(activityPreview([{ ...first, tools: [{ id: 'b', status: 'running', name: 'knowledge_search', input: { token: 'secret' } }] }], 'tool'), '检索知识库')
  assert.equal(activityPreview([first, last], 'reply'), '')
})

test('trailing context does not erase the live preview or duplicate interim commentary in the answer', () => {
  const running: WorkbenchMessage = { ...first, tools: [{ id: 't', name: 'knowledge_read_source', status: 'running' }] }
  const [entry] = conversationRows([running, context], { phase: 'tool', messageId: running.id })
  assert.equal(entry.row.text, '')
  assert.equal(entry.steps[0].text, first.text)
  assert.equal(activityPreview(entry.steps, entry.phase), '阅读原文')
  assert.equal(activityPreview([last, context], 'thinking'), '验证引用')
  assert.equal(conversationRows([first], null)[0].row.text, first.text)
  assert.equal(conversationRows([last], { phase: 'thinking' })[0].row.text, last.text)
})
