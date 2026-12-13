import assert from 'node:assert/strict'
import test from 'node:test'
import { projectSession } from '../src/services/dsh/project.ts'

const text = (text: string) => ({ type: 'text', text })
const event = (seq: number, type: string, data: any, surfaceOp?: any) => ({ type: 'event', event: { seq, type, time: seq, data, ...(surfaceOp === undefined ? {} : { surfaceOp }) } })
const user = (seq: number, body: string, source: any = { kind: 'user' }, surfaceOp: any = 'append') => event(seq, 'user/message', { id: `user-${seq}`, role: 'user', content: [text(body)], source }, surfaceOp)
const assistant = (seq: number, body: any[], extra: any = {}, surfaceOp: any = 'append') => event(seq, 'assistant/message', { turn: 1, step: 1, message: { id: `assistant-${seq}`, role: 'assistant', content: body, source: { kind: 'model' } }, ...extra }, surfaceOp)
const live = (chunk: any, attemptId = 'attempt-a', extra: any = {}) => ({ type: 'transient', event: { type: 'assistant/live-chunk', data: { turn: 1, step: 1, attemptId, chunk, ...extra } } })
const result = (seq: number, id: string, value: unknown, extra: any = {}) => event(seq, 'tool/result', { turn: 1, step: 1,
  message: { id: `result-${seq}`, role: 'tool', source: { kind: 'tool', callId: id }, toolCallId: id,
    content: [text(typeof value === 'string' ? value : JSON.stringify(value))], ...extra },
}, 'append')

test('human input and injected context retain their real producer roles', () => {
  const rows = projectSession([
    user(0, '请比较这两个方案'),
    user(1, 'Current time: 2026-12-12', { kind: 'time-context' }),
    user(2, 'skill instructions', { kind: 'skill-invocation', form: 'notice', summary: '已加载研究技能' }),
    event(3, 'developer/message', { message: { id: 'catalog', content: [text('catalog')], source: { kind: 'tools-catalog' } } }, 'append'),
    event(4, 'system/message', { message: { content: [text('system prompt')] } }, 'append'),
  ], 'session-a')
  assert.deepEqual(rows.map(row => row.role), ['user', 'notice', 'notice', 'notice'])
  assert.equal(rows[0].text, '请比较这两个方案')
  assert.match(rows[1].text, /time-context/)
  assert.match(rows[2].text, /已加载研究技能/)
  assert.equal(JSON.stringify(rows).includes('system prompt'), false)
})

test('block-end replaces a live block and final settlement replaces streamed text', () => {
  const prefix = [
    live({ type: 'block-start', index: 0, blockType: 'text' }),
    live({ type: 'text-delta', index: 0, text: 'Hello' }),
    live({ type: 'text-delta', index: 0, text: ' world' }),
    live({ type: 'block-end', index: 0, block: text('Hello world') }),
  ]
  assert.equal(projectSession(prefix, 's')[0].text, 'Hello world')
  assert.equal(projectSession(prefix, 's')[0].streaming, true)
  const rows = projectSession([...prefix, assistant(5, [text('Final answer')])], 's')
  assert.equal(rows.length, 1)
  assert.equal(rows[0].text, 'Final answer')
  assert.equal(rows[0].streaming, false)
  assert.equal(rows[0].id, projectSession(prefix, 's')[0].id)
})

test('different attempts reset provisional blocks instead of concatenating retries', () => {
  const rows = projectSession([
    live({ type: 'text-delta', index: 0, text: 'Discard this' }),
    live({ type: 'text-delta', index: 0, text: 'Retry answer' }, 'attempt-b'),
    live({ type: 'reasoning-delta', index: 1, text: 'private reasoning' }, 'attempt-b'),
    live({ type: 'block-end', index: 1, block: { type: 'reasoning', text: 'private reasoning' } }, 'attempt-b'),
  ], 's')
  assert.equal(rows[0].text, 'Retry answer')
})

test('interleaved tool calls resolve by actual call ID and preserve structured failure', () => {
  const rows = projectSession([
    live({ type: 'tool-call-delta', index: 0, id: 'call-a', name: 'knowledge_search', argumentsDelta: '{"query":' }),
    live({ type: 'tool-call-delta', index: 0, id: 'call-a', argumentsDelta: '"cache"}' }),
    live({ type: 'block-end', index: 0, block: { type: 'tool-call', id: 'call-a', name: 'knowledge_search', arguments: '{"query":"cache"}' } }),
    event(1, 'tool/call', { turn: 1, step: 1, callId: 'call-a', name: 'knowledge_search', arguments: '{"query":"cache"}' }),
    event(2, 'tool/call', { turn: 1, step: 1, callId: 'call-b', name: 'read_file', arguments: '{"path":"report.md"}' }),
    result(3, 'call-b', 'file missing', { isError: true }),
    result(4, 'call-a', { items: ['found'] }),
    event(5, 'turn/end', { turn: 1, reason: { kind: 'completed' } }),
  ], 's')
  assert.equal(rows.length, 1)
  assert.equal(rows[0].tools.length, 2)
  assert.deepEqual(rows[0].tools.map(tool => [tool.id, tool.status]), [['call-a', 'completed'], ['call-b', 'failed']])
  assert.deepEqual(rows[0].tools[0].input, { query: 'cache' })
  assert.equal(rows[0].tools[1].error, 'file missing')
  assert.deepEqual(rows[0].tools[0].output, { items: ['found'] })
})

test('failed and interrupted turns retain partial output and close pending tools', () => {
  const prefix = [live({ type: 'text-delta', index: 0, text: '已经完成的部分' }), event(2, 'tool/call', { turn: 1, step: 1, callId: 'pending', name: 'research', arguments: '{}' })]
  const failure = projectSession([...prefix, event(3, 'turn/end', { turn: 1, reason: { kind: 'error', error: { message: '服务暂不可用', code: 'PROVIDER' } } })], 's')
  assert.equal(failure[0].text, '已经完成的部分')
  assert.equal(failure[0].error, '服务暂不可用')
  assert.equal(failure[0].tools[0].status, 'failed')
  assert.equal(failure[0].streaming, false)
  const interrupted = projectSession([...prefix, event(3, 'turn/end', { turn: 1, reason: { kind: 'interrupted' } })], 's')
  assert.equal(interrupted[0].tools[0].status, 'cancelled')
  assert.match(interrupted[0].error!, /原会话继续/)
  const empty = projectSession([event(3, 'turn/end', { turn: 2, reason: { kind: 'aborted', reason: { kind: 'user' } } })], 's')
  assert.equal(empty[0].role, 'notice')
  assert.match(empty[0].text, /停止/)
})

test('presented files preserve seq and original array index rather than inventing file endpoints', () => {
  const rows = projectSession([
    assistant(1, [text('已生成报告')]),
    event(18, 'deliverables/presented', { turn: 1, callId: 'present-1', files: [
      { path: '/tmp/report.md', description: '研究报告' }, { path: '' }, { path: '/tmp/deck.PPTX' }, { path: '/tmp/bad.pdf', description: 3 }, { path: '/tmp/unknown.bin' },
    ] }),
  ], 'session-a')
  assert.deepEqual(rows[0].artifacts.map(file => [file.eventSeq, file.index]), [[18, 0], [18, 2], [18, 4]])
  assert.equal(rows[0].artifacts[0].id, 'session-a:18:0')
  assert.equal(rows[0].artifacts[0].title, '研究报告')
  assert.equal(rows[0].artifacts[0].mimeType, 'text/markdown')
  assert.equal(rows[0].artifacts[1].mimeType, 'application/vnd.openxmlformats-officedocument.presentationml.presentation')
  assert.equal(rows[0].artifacts[2].mimeType, 'application/octet-stream')
  assert.equal(rows[0].artifacts[0].url, undefined)
  assert.equal(rows[0].artifacts[0].downloadUrl, undefined)
})

test('source reads expose exact source versions, coordinates and recorded reader links', () => {
  const rows = projectSession([result(2, 'read-1', { knowledge_base_id: 'base-a', span: {
    id: 'span-9', source_document_id: 'doc-a', source_version_id: 'version-3', source_path: 'book/cache.md', heading: '缓存策略',
    line_start: 10, line_end: 80, read_line_start: 25, read_line_end: 30,
    content: '实际读取的原文', current_source_url: '/reader?book=book-a&source=book%2Fcache.md&view=read',
  } })], 's')
  const citation = rows[0].citations[0]
  assert.equal(rows[0].tools[0].status, 'completed')
  assert.equal(citation.baseId, 'base-a')
  assert.equal(citation.documentId, 'doc-a')
  assert.equal(citation.spanId, 'span-9')
  assert.equal(citation.versionId, 'version-3')
  assert.equal(citation.lineStart, 25)
  assert.equal(citation.lineEnd, 30)
  assert.equal(citation.href, '/reader?book=book-a&source=book%2Fcache.md&view=read')
  assert.equal(citation.text, '实际读取的原文')
})

test('MCP structured citation envelopes are read without guessing S markers from citation_index', () => {
  const rows = projectSession([result(2, 'page-1', { content: [{ type: 'text', text: JSON.stringify({
    knowledge_base_id: 'base-a', content_md: '正文引用 [S1]', sources: { items: [
      { citation_index: 1, document_id: 'doc-a', span_id: 'span-2', version_id: 'version-3', relative_path: 'chapter.md', line_start: 4, line_end: 6 },
      { citation_index: 2, relative_path: 'no-version.md', line_start: 9 },
    ] },
  }) }] }), assistant(3, [text('结论 [S1]，另见 arbitrary.md')])], 's')
  const citations = rows.flatMap(row => row.citations)
  assert.equal(citations.length, 1)
  assert.equal(citations[0].path, 'chapter.md')
  assert.notEqual(citations[0].id, 'S1')
  assert.notEqual(citations[0].label, 'S1')
  assert.equal(citations[0].href, undefined)
  const plain = projectSession([result(1, 'plain', '[S1] path: chapter.md'), assistant(2, [text('参考 [S1]')])], 's')
  assert.deepEqual(plain.flatMap(row => row.citations), [])
})

test('source-section listings inherit source coordinates without turning page IDs into citations', () => {
  const rows = projectSession([result(1, 'list', { knowledge_base_id: 'base-a', source_document_id: 'doc-a', source_version_id: 'version-a', relative_path: 'chapter.md', items: [
    { id: 'section-a', heading: '第一节', line_start: 3, source_version_id: 'version-a' },
  ] }), result(2, 'topic', { knowledge_base_id: 'base-a', id: 'topic-1', revision: 'revision-1', content_md: 'topic prose' })], 's')
  assert.equal(rows[0].citations.length, 1)
  assert.equal(rows[0].citations[0].spanId, 'section-a')
  assert.equal(rows[0].citations[0].documentId, 'doc-a')
})

test('compaction replacement preserves display history and adds one context notice', () => {
  const rows = projectSession([
    user(0, '最初的问题'), assistant(1, [text('最初的回答')]),
    event(2, 'compaction/summary', { compactionId: 'compact-1', summary: [text('压缩后的上下文摘要')], shadowedSeqs: [0, 1] }),
    user(3, 'model checkpoint content', { kind: 'compact-checkpoint', compactionId: 'compact-1' }, { op: 'replace', from: 0, to: 1 }),
    assistant(4, [text('model-only replacement')], { turn: 1, step: 2 }, { op: 'replace', from: 0, to: 1 }),
    user(5, '继续'), assistant(6, [text('接下来的回答')], { turn: 2, step: 1 }),
  ], 's')
  assert.deepEqual(rows.map(row => row.role), ['user', 'assistant', 'notice', 'user', 'assistant'])
  assert.equal(rows[0].text, '最初的问题')
  assert.equal(rows[1].text, '最初的回答')
  assert.equal(rows[2].text, '上下文已压缩\n\n压缩后的上下文摘要')
  assert.equal(JSON.stringify(rows).includes('model-only replacement'), false)
  assert.equal(JSON.stringify(rows).includes('model checkpoint content'), false)
})

test('malformed or unknown records do not turn non-surface events into user dialogue', () => {
  assert.deepEqual(projectSession([null, {}, { type: 'event' }, event(1, 'unknown', {}), event(2, 'user/message', { content: [text('not a surface message')] }),
    event(3, 'deliverables/presented', { turn: 1, callId: '', files: [{ path: '/tmp/a.md' }] }),
  ], 's'), [])
})


test('provisional tool previews disappear on retry while executed calls remain recorded', () => {
  const rows = projectSession([
    live({ type: 'tool-call-delta', index: 0, id: 'never-executed', name: 'search', argumentsDelta: '{}' }),
    live({ type: 'text-delta', index: 0, text: 'Retry response' }, 'attempt-b'),
  ], 's')
  assert.equal(rows[0].text, 'Retry response')
  assert.equal(rows[0].tools.length, 0)
  const durable = projectSession([
    event(1, 'tool/call', { turn: 1, step: 1, callId: 'executed', name: 'search', arguments: '{}' }),
    event(2, 'llm/retry', { turn: 1, step: 1 }),
    live({ type: 'text-delta', index: 0, text: 'Retry response' }, 'attempt-b'),
  ], 's')
  assert.equal(durable[0].tools[0].id, 'executed')
})

test('an unsuccessful compaction summary does not claim the context was replaced', () => {
  const rows = projectSession([event(1, 'compaction/summary', { compactionId: 'failed-compact', summary: [text('draft only')] })], 's')
  assert.deepEqual(rows, [])
})


test('attachment-only user input retains real file and image metadata without creating deliverables', () => {
  const rows = projectSession([event(0, 'user/message', {
    id: 'upload-only', role: 'user', source: { kind: 'user' }, content: [
      { type: 'file', attachment: { attachmentId: 'file-sha256', name: '调研资料.pdf', bytes: 1024 } },
      { type: 'image', attachment: { attachmentId: 'image-sha256', name: '流程图.png', bytes: 2048, mediaType: 'image/png', width: 600, height: 400 } },
    ],
  }, 'append')], 's')
  assert.equal(rows.length, 1)
  assert.equal(rows[0].role, 'user')
  assert.equal(rows[0].text, '')
  assert.deepEqual(rows[0].attachments, [
    { id: 'file-sha256', kind: 'file', name: '调研资料.pdf', bytes: 1024 },
    { id: 'image-sha256', kind: 'image', name: '流程图.png', bytes: 2048, mediaType: 'image/png' },
  ])
  assert.deepEqual(rows[0].artifacts, [])
  assert.equal(JSON.stringify(rows[0].attachments).includes('url'), false)
})

test('mixed input preserves text; missing image names have a display fallback, not a guessed path', () => {
  const rows = projectSession([event(0, 'user/message', {
    id: 'mixed', role: 'user', source: { kind: 'user' }, content: [text('请解释这张图'),
      { type: 'image', attachment: { attachmentId: 'image-a', mediaType: 'image/webp', bytes: 0 } },
      { type: 'file', attachment: { attachmentId: 'file-a', name: 'notes.txt', bytes: -8 } },
      { type: 'file', attachment: { name: 'invalid-without-reference.txt', bytes: 8 } },
    ],
  }, 'append')], 's')
  assert.equal(rows[0].text, '请解释这张图')
  assert.deepEqual(rows[0].attachments, [
    { id: 'image-a', kind: 'image', name: '图片', bytes: 0, mediaType: 'image/webp' },
    { id: 'file-a', kind: 'file', name: 'notes.txt' },
  ])
})

test('assistant attachment blocks remain visible as attachments after settlement', () => {
  const rows = projectSession([assistant(0, [{ type: 'image', attachment: { attachmentId: 'assistant-image', name: 'answer.png', mediaType: 'image/png', bytes: 72 } }])], 's')
  assert.equal(rows.length, 1)
  assert.equal(rows[0].attachments?.[0].id, 'assistant-image')
  assert.deepEqual(rows[0].artifacts, [])
})

test('displayable reasoning streams independently of answers, excluding partial signatures and discarded attempts', () => {
  const delta = (text: string) => live({ type: 'reasoning-delta', index: 0, text })
  const prefix = [delta('<sign'), delta('ature>opaque')]
  assert.equal(projectSession(prefix, 's').length, 0)
  const visible = [...prefix, delta('</signature>\n先读'), delta('资料')]
  const [row] = projectSession(visible, 's')
  assert.equal(row.reasoning, '先读资料')
  assert.equal(row.text, '')
  assert.equal(row.streaming, true)
  assert.equal(projectSession([...visible, event(2, 'llm/retry', { turn: 1, step: 1 })], 's').length, 0)
  const done = projectSession([...visible, assistant(4, [
    { type: 'reasoning', text: '<signature>secret</signature>\r\n核对来源' },
    { type: 'reasoning', text: '检查版本' }, text('答复'),
  ])], 's')[0]
  assert.equal(done.reasoning, '核对来源\n\n检查版本')
  assert.equal(done.text, '答复')
  assert.equal(done.turn, 1)
  assert.equal(projectSession([...visible, assistant(5, [text('答复')])], 's')[0].reasoning, undefined)
})
