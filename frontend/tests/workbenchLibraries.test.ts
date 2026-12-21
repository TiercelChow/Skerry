import assert from 'node:assert/strict'
import test from 'node:test'
import { LibraryBindings, composePrompt, promptContext, lastRecordedBases, recordedBases, startCompilation, startLint, matchesLibrary } from '../src/services/dsh/libraries.ts'

const book = { id: 'base-a', title: '索引原理' }
const other = { id: 'base-b', title: '另一本书' }

test('an explicit compile creates one new session and submits the whole book with the ingest skill', async () => {
  const actions: string[] = []
  const service = {
    state: { sending: false },
    newSession: () => { actions.push('new') },
    send: async (input: Parameters<typeof composePrompt>[0]) => { actions.push(composePrompt(input)) },
  }
  await startCompilation(service, book)
  assert.equal(actions.length, 2)
  assert.equal(actions[0], 'new')
  assert.match(actions[1], /全部来源/)
  assert.match(actions[1], /skerry-ingest/)
  assert.deepEqual(recordedBases(actions[1]), ['base-a'])
  service.state.sending = true
  await assert.rejects(startCompilation(service, other))
  assert.equal(actions.length, 2)
})

test('an explicit lint starts a new session with the skerry-lint skill', async () => {
  const actions: string[] = []
  const service = {
    state: { sending: false },
    newSession: () => { actions.push('new') },
    send: async (input: Parameters<typeof composePrompt>[0]) => { actions.push(composePrompt(input)) },
  }
  await startLint(service, book)
  assert.equal(actions.length, 2)
  assert.equal(actions[0], 'new')
  assert.match(actions[1], /skerry-lint/)
  assert.deepEqual(recordedBases(actions[1]), ['base-a'])
})

test('restore only explicit Skerry reference footers, including multiple books and legacy prompts', () => {
  assert.deepEqual(recordedBases(composePrompt({text:'比较',bases:[book,other]})),['base-a','base-b'])
  assert.deepEqual(recordedBases('提问\n\n参考知识库：\n- 索引原理（知识库 ID：base-a）\n\n请使用 skerry-research Skill 处理这个需求。'),['base-a'])
  assert.equal(recordedBases('用户在正文中提到知识库 ID：base-a'),undefined)
  assert.equal(recordedBases('提问\n\n参考知识库：\n- 书（知识库 ID：base-a）\n\n额外的内容'),undefined)
})

test('bindings persist only ids, are scoped and support explicit unbinding and filtering', () => {
  const store = new Map<string,string>()
  const storage = { getItem: (key:string) => store.get(key) ?? null, setItem: (key:string,value:string) => store.set(key,value) }
  const index = new LibraryBindings('/home', storage)
  index.set('one', ['a','b','a'])
  index.set('two', ['b'])
  const restored = new LibraryBindings('/home', storage)
  assert.deepEqual(restored.get('one'), ['a','b'])
  assert.equal(new LibraryBindings('/other',storage).get('one'), undefined)
  assert.equal(matchesLibrary(restored.get('one'), 'a'),true)
  assert.equal(matchesLibrary(restored.get('two'), 'a'),false)
  assert.equal(matchesLibrary(restored.get('two'), ''),true)
  restored.set('one', [])
  assert.equal(matchesLibrary(new LibraryBindings('/home', storage).get('one'), 'unbound'),true)
  assert.equal(matchesLibrary(undefined, 'unbound'), false)
  assert.deepEqual(restored.get('two'), ['b'])
})


test('legacy history follows the last explicit human selection even after plain follow-ups', () => {
  const prompt = composePrompt({ text: '比较', bases: [book, other], skill: 'skerry-research' })
  const event = (text: string, kind = 'user', surfaceOp = 'append') => ({
    type: 'event', event: { type: 'user/message', surfaceOp, data: { source: { kind }, content: [{ type: 'text', text }] } },
  })
  const first = composePrompt({ text: '摘要', bases: [other] })
  const context = promptContext(prompt)
  assert.equal(context?.question, '比较')
  assert.deepEqual(context?.books, [book, other])
  assert.match(context!.detail, /skerry-research/)
  const ignored = [event('继续'), event(first, 'time-context'), event(first, 'user', 'replace')]
  assert.equal(lastRecordedBases(ignored), undefined)
  assert.deepEqual(lastRecordedBases([event(first), event(prompt), ...ignored]), ['base-a', 'base-b'])
})
