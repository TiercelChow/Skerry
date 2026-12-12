import assert from 'node:assert/strict'
import test from 'node:test'
import { currentActivity } from '../src/components/workbench/activity.ts'
import type { WorkbenchMessage, WorkbenchTool } from '../src/services/dsh/types.ts'

const user: WorkbenchMessage = { id: 'u', role: 'user', text: '查看资料', tools: [], citations: [], artifacts: [] }
const reply: WorkbenchMessage = { ...user, id: 'r', role: 'assistant', streaming: true, text: '答案' }
const tool: WorkbenchTool = { id: 'lookup', name: 'knowledge_search', status: 'running' }
const active: Parameters<typeof currentActivity>[0] = {
  connection: 'ready', running: true, stopping: false, interactions: [], messages: [user], loadingHistory: false,
}

test('one current activity follows native tool and text events, including tool-only streaming blocks', () => {
  assert.deepEqual(currentActivity(active), { phase: 'thinking' })
  const lookup = { ...reply, text: '', tools: [tool] }
  assert.deepEqual(currentActivity({ ...active, messages: [user, lookup] }), { phase: 'tool', messageId: 'r' })
  const done: WorkbenchMessage = { ...lookup, streaming: false, tools: [{ ...tool, status: 'completed' }] }
  assert.deepEqual(currentActivity({ ...active, messages: [user, done] }), { phase: 'thinking' })
  assert.deepEqual(currentActivity({ ...active, messages: [user, done, reply] }), { phase: 'reply', messageId: 'r' })
  assert.deepEqual(currentActivity({ ...active, messages: [lookup, user] }), { phase: 'thinking' })
})

test('stop, human input, history, disconnect and failure suppress obsolete thinking and typing cues', () => {
  const state = { ...active, messages: [user, reply] }
  assert.deepEqual(currentActivity({ ...state, stopping: true }), { phase: 'stopping' })
  assert.equal(currentActivity({ ...state, running: false }), null)
  assert.equal(currentActivity({ ...state, interactions: [{ id: 'a', kind: 'approval', title: '', description: '', options: [] }] }), null)
  assert.equal(currentActivity({ ...state, loadingHistory: true, messages: [] }), null)
  assert.equal(currentActivity({ ...state, connection: 'reconnecting' }), null)
  assert.equal(currentActivity({ ...state, messages: [user, { ...reply, error: '失败' }] }), null)
})
