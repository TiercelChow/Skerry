import assert from 'node:assert/strict'
import test from 'node:test'
import { completeQuestionAnswers, isComposerSubmitKey, questionAnswerKey } from '../src/components/workbench/inputPolicy.ts'
import type { QuestionItem } from '../src/services/dsh/types.ts'

const enter = { key: 'Enter', shiftKey: false, isComposing: false, keyCode: 13 }
const question: QuestionItem = { id: 'audience', title: '受众', multiple: false, options: [{ id: 'team', label: '研发团队' }, { id: 'reader', label: '入门读者' }], allowText: true }

test('composer sends only an intentional Enter after IME composition', () => {
  assert.equal(isComposerSubmitKey(enter), true)
  assert.equal(isComposerSubmitKey({ ...enter, isComposing: true }), false)
  assert.equal(isComposerSubmitKey({ ...enter, keyCode: 229 }), false)
  assert.equal(isComposerSubmitKey({ ...enter, shiftKey: true }), false)
  assert.equal(isComposerSubmitKey({ ...enter, key: 'Escape' }), false)
})

test('multi-question response waits for every native question', () => {
  const second: QuestionItem = { ...question, id: 'format', title: '格式', allowText: true, options: [] }
  assert.equal(completeQuestionAnswers([question, second], { audience: ['team'] }, {}), null)
  assert.deepEqual(completeQuestionAnswers([question, second], { audience: ['team'] }, { format: '  报告和演示  ' }), [
    { questionId: 'audience', selections: ['team'], text: '' },
    { questionId: 'format', selections: [], text: '报告和演示' },
  ])
})

test('native option IDs are validated without allowing invented or multiple single choices', () => {
  assert.equal(completeQuestionAnswers([question], { audience: ['unknown'] }, {}), null)
  assert.equal(completeQuestionAnswers([question], { audience: ['team', 'reader'] }, {}), null)
  assert.deepEqual(completeQuestionAnswers([{ ...question, multiple: true }], { audience: ['reader', 'reader', 'team'] }, {}), [{ questionId: 'audience', selections: ['reader', 'team'], text: '' }])
})

test('text-only answers require content and honor the native free-text capability', () => {
  assert.equal(completeQuestionAnswers([question], {}, { audience: '   ' }), null)
  assert.equal(completeQuestionAnswers([{ ...question, allowText: false }], {}, { audience: 'not permitted' }), null)
  assert.deepEqual(completeQuestionAnswers([question], {}, { audience: '  面向维护人员  ' }), [{ questionId: 'audience', selections: [], text: '面向维护人员' }])
})

test('reused native question IDs do not share answers across requests or Sessions', () => {
  assert.notEqual(questionAnswerKey('call-a', 'q1'), questionAnswerKey('call-b', 'q1'))
  assert.notEqual(questionAnswerKey('a,b', 'c'), questionAnswerKey('a', 'b,c'))
})

test('opaque native IDs do not inherit dictionary values', () => {
  const opaque = { ...question, id: 'constructor', allowText: false }
  assert.equal(completeQuestionAnswers([opaque], {}, {}), null)
  assert.deepEqual(completeQuestionAnswers([opaque], Object.fromEntries([['constructor', ['team']]]), {}), [{ questionId: 'constructor', selections: ['team'], text: '' }])
})
