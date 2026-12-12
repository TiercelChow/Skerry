import test from 'node:test'
import assert from 'node:assert/strict'
import { WorkbenchScope, newSessionId } from '../src/services/dsh/scope.ts'

const path = '/store/workspaces/Skerry'
const workspace = (ids: string[]) => ({ path, workspaceId: 'owned', sessionIds: ids })
test('workbench requires native workspace membership and a Skerry creation ID', () => {
  const scope = new WorkbenchScope(path)
  const id = newSessionId()
  const foreign = newSessionId()
  const native = crypto.randomUUID()
  assert.notEqual(id, foreign)
  assert.equal(scope.owns(id), false)
  scope.accept({ type: 'baseline', value: { items: [
    { ...workspace([foreign]), path: '/other/Skerry', workspaceId: 'other' },
    workspace([id, native, 'skerry-custom']),
  ], archivedSessionIds: [] } })
  assert.equal(scope.owns(id), true)
  for (const session of [foreign, native, 'skerry-custom']) assert.equal(scope.owns(session), false)
  scope.accept({ type: 'archived', archivedSessionIds: [id] })
  assert.equal(scope.owns(id), false)
  scope.accept({ type: 'archived', archivedSessionIds: [] })
  assert.equal(scope.owns(id), true)
  scope.accept({ type: 'remove', workspaceId: 'owned' })
  assert.equal(scope.owns(id), false)
  scope.accept({ type: 'upsert', workspace: workspace([id]) })
  assert.equal(scope.owns(id), true)
  scope.accept({ type: 'replace', value: { items: [], archivedSessionIds: [] } })
  assert.equal(scope.owns(id), false)
})
test('native children inherit only their own root, cyclic or unrelated parents are excluded', () => {
  const scope = new WorkbenchScope(path)
  const id = newSessionId()
  scope.accept({ type: 'upsert', workspace: workspace([id]) })
  const child = (parentId: string) => ({ parentId, origin: 'subagent' })
  const catalog = { a: child(id), b: child('a'), other: child(newSessionId()), loop: child('loop'), fork: { parentId: id } }
  assert.equal(scope.includes('b', catalog), true)
  assert.equal(scope.owns('b'), false)
  for (const key of ['other', 'loop', 'fork']) assert.equal(scope.includes(key, catalog), false)
  scope.accept({ type: 'archived', archivedSessionIds: [id] })
  assert.equal(scope.includes('b', catalog), false)
})
