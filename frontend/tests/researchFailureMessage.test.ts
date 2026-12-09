import assert from 'node:assert/strict'
import test from 'node:test'
import { researchTaskFailureMessage } from '../src/utils/knowledgeRuntimePolicy.ts'

test('research failure notifications show the error header without inserting the saved report into a toast', () => {
  const message = researchTaskFailureMessage({ result_summary: '> [!warning] 后续交付未完成\n> 原因：演示文件写入失败\n\n# 已保存的完整报告\n\n' + '报告正文和来源。'.repeat(10000) })
  assert.match(message, /演示文件写入失败/)
  assert.doesNotMatch(message, /报告正文|已保存的完整报告|\[!warning\]/)
  assert.ok(Array.from(message).length < 400)
})

test('long or empty research failures stay readable and point to the retained details', () => {
  const message = researchTaskFailureMessage({ result_summary: '起' + '故障🙂'.repeat(3000) })
  assert.ok(Array.from(message).length < 400)
  assert.match(message, /详情见研究阶段/)
  assert.doesNotMatch(message, /[\uD800-\uDBFF](?![\uDC00-\uDFFF])/u)
  assert.equal(researchTaskFailureMessage({ result_summary: '' }), '任务未完成，请查看研究阶段')
})
