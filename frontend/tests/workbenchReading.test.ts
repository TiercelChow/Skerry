import assert from 'node:assert/strict'
import test from 'node:test'
import {
  artifactPreviewKind, citationMarkerMap, citationCaption, formatAttachmentSize, formatToolValue, resolveRecordedLink, safeWorkbenchHref, workbenchNoticeHeading,
} from '../src/components/workbench/reading.ts'

const origin = 'http://127.0.0.1:9876'
test('workbench reading refuses external, credential-bearing and unrelated local URLs', () => {
  for (const url of ['https://example.com/source', '//example.com/a.png', 'javascript:alert(1)', 'data:text/html,hello', '/v1/dsh/mcp-config', '/dsh/?token=private', 'http://127.0.0.1:9876/dsh/api/file?token=private']) assert.equal(safeWorkbenchHref(url, origin), null, url)
  assert.equal(safeWorkbenchHref('/reader?book=b&source=a.md', origin), '/reader?book=b&source=a.md')
  assert.equal(safeWorkbenchHref(origin + '/dsh/api/present.open?sessionId=s&seq=8&index=0', origin), '/dsh/api/present.open?sessionId=s&seq=8&index=0')
})

test('inline citations use explicit recorded markers rather than the array position', () => {
  const citations = [{ id: 'source-a', label: '第一章' }, { id: 'S8', label: '机制' }, { id: 'source-c', label: '[S3]' }]
  const map = citationMarkerMap(citations)
  assert.equal(map.has('S1'), false)
  assert.equal(map.get('S8')?.id, 'S8')
  assert.equal(map.get('S3')?.id, 'source-c')
})

test('only exact recorded file and source targets become interactive', () => {
  const file = { id: 'file-a', sessionId: 'session-a', title: '报告.md', path: '/work/资料/报告.md' }
  const source = { id: 'source-a', label: '原文', href: '/reader?book=b&source=chapter.md' }
  assert.deepEqual(resolveRecordedLink(encodeURI(file.path), [source], [file]), { kind: 'artifact', value: file })
  assert.deepEqual(resolveRecordedLink(source.href, [source], [file]), { kind: 'citation', value: source })
  assert.equal(resolveRecordedLink('报告.md', [source], [file]), null)
  assert.equal(resolveRecordedLink('/other/资料/报告.md', [source], [file]), null)
})

test('actual file types select safe renderers without inventing PPT pages or executing SVG', () => {
  assert.equal(artifactPreviewKind('report.md', 'application/octet-stream'), 'markdown')
  assert.equal(artifactPreviewKind('report.html', 'text/html'), 'html')
  assert.equal(artifactPreviewKind('report.pdf', 'application/pdf'), 'pdf')
  assert.equal(artifactPreviewKind('deck.pptx', 'application/vnd.openxmlformats-officedocument.presentationml.presentation'), 'presentation')
  assert.equal(artifactPreviewKind('image.png', 'image/png'), 'image')
  assert.equal(artifactPreviewKind('image.svg', 'image/svg+xml'), 'unsupported')
  assert.equal(artifactPreviewKind('report.docx', ''), 'unsupported')
})

test('tool output previews preserve errors and explicitly identify truncation', () => {
  assert.deepEqual(formatToolValue(undefined), { text: '', truncated: false })
  assert.deepEqual(formatToolValue({ error: '执行失败' }), { text: '{\n  "error": "执行失败"\n}', truncated: false })
  const large = formatToolValue('a'.repeat(9) + '🪨tail', 10)
  assert.equal(large.text, 'a'.repeat(9))
  assert.equal(large.truncated, true)
})


test('ambiguous recorded source markers never select one version arbitrarily', () => {
  const map = citationMarkerMap([{ id: 'S1', label: '来源', versionId: 'v1' }, { id: 'S1', label: '来源', versionId: 'v2' }])
  assert.equal(map.has('S1'), false)
})

test('native context notices have short readable labels while their original body stays available', () => {
  assert.equal(workbenchNoticeHeading('<time_context>\nCurrent time: 2026-12-12\nTimezone: Asia/Shanghai\n</time_context>'), '上下文 · 时间信息')
  assert.equal(workbenchNoticeHeading('<environment_context>\nworking directory: /tmp/project\n</environment_context>'), '上下文 · 运行环境')
  assert.equal(workbenchNoticeHeading('Earlier context was compacted.\nOriginal summary'), '上下文压缩说明')
  assert.equal(workbenchNoticeHeading('上下文 · agent-instructions\n\nOriginal instructions'), '上下文 · 工作区指引')
  assert.equal(workbenchNoticeHeading('上下文 · runtime-context\n\nCurrent working directory: /tmp'), '上下文 · 运行环境')
  assert.equal(workbenchNoticeHeading('# Additional instructions\nLong body'), '上下文 · Additional instructions')
  assert.ok(workbenchNoticeHeading('x'.repeat(200)).length < 90)
})

test('recorded attachment sizes are readable without invented metadata', () => {
  assert.equal(formatAttachmentSize(undefined), '')
  assert.equal(formatAttachmentSize(Number.NaN), '')
  assert.equal(formatAttachmentSize(-1), '')
  assert.equal(formatAttachmentSize(0), '0 B')
  assert.equal(formatAttachmentSize(512), '512 B')
  assert.equal(formatAttachmentSize(1536), '1.5 KB')
  assert.equal(formatAttachmentSize(1024 * 1024), '1 MB')
})

test('source chips identify the recorded file and position without inventing missing coordinates', () => {
  const citation = { id: 'ref', label: 'S1', path: '资料/手册.md', lineStart: 18, lineEnd: 23 }
  assert.equal(citationCaption(citation), 'S1 · 手册.md · 18–23 行')
  assert.equal(citationCaption({ ...citation, label: '索引', lineEnd: 18 }), '索引 · 18 行')
  assert.equal(citationCaption({ id: 'b', label: '手册.md' }), '手册.md')
})
