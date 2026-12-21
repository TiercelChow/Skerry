import type { WorkbenchAttachment, WorkbenchArtifact, WorkbenchCitation, WorkbenchMessage, WorkbenchTool } from './types.ts'

type RecordValue = Record<string, any>
type StepState = { row: WorkbenchMessage; turn: number; attempt?: string; blocks: Map<number, RecordValue>; settled: boolean }
const record = (value: unknown): RecordValue => value !== null && typeof value === 'object' && !Array.isArray(value) ? value : {}
const string = (value: unknown): string | undefined => typeof value === 'string' && value.trim() ? value : undefined
const integer = (value: unknown): number | undefined => Number.isSafeInteger(value) && Number(value) >= 0 ? Number(value) : undefined
const textOf = (content: unknown): string => typeof content === 'string' ? content : Array.isArray(content)
  ? content.filter(block => record(block).type === 'text').map(block => string(record(block).text) ?? '').join('\n\n') : ''
const basename = (path: string): string => path.split(/[\\/]/).pop() || path

// dsh can prefix a display block with provider metadata, split across deltas.
function visibleReasoning(block: RecordValue): string {
  if (block.type !== 'reasoning' || typeof block.text !== 'string') return ''
  const text = block.text.trimStart()
  if ('<signature>'.startsWith(text)) return ''
  if (!text.startsWith('<signature>')) return text
  const end = text.indexOf('</signature>')
  return end < 0 ? '' : text.slice(end + '</signature>'.length).trimStart()
}

/** Upload references are input metadata, never generated deliverables or URLs. */
function attachmentsOf(content: unknown): WorkbenchAttachment[] {
  if (!Array.isArray(content)) return []
  const attachments = new Map<string, WorkbenchAttachment>()
  for (const value of content) {
    const block = record(value)
    if (block.type !== 'file' && block.type !== 'image') continue
    const reference = record(block.attachment)
    const id = string(reference.attachmentId)
    if (!id) continue
    const item: WorkbenchAttachment = { id, kind: block.type, name: string(reference.name) || (block.type === 'image' ? '图片' : '文件') }
    const bytes = integer(reference.bytes)
    const mediaType = string(reference.mediaType)
    if (bytes !== undefined) item.bytes = bytes
    if (mediaType) item.mediaType = mediaType
    attachments.set(id, item)
  }
  return [...attachments.values()]
}
function parseJson(value: unknown): unknown {
  if (typeof value !== 'string') return value
  try { return JSON.parse(value) } catch { return value }
}
function describe(value: unknown): string {
  if (typeof value === 'string') return value
  const item = record(value)
  return string(item.message) || string(item.reason) || string(item.code) || ''
}
function message(id: string, role: WorkbenchMessage['role'], text = ''): WorkbenchMessage {
  return { id, role, text, tools: [], artifacts: [], citations: [] }
}
function mimeType(path: string): string {
  const extension = path.split('.').pop()?.toLowerCase()
  return ({ md: 'text/markdown', markdown: 'text/markdown', txt: 'text/plain', csv: 'text/csv', json: 'application/json',
    html: 'text/html', htm: 'text/html', pdf: 'application/pdf', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg',
    gif: 'image/gif', webp: 'image/webp', svg: 'image/svg+xml', mp4: 'video/mp4', mp3: 'audio/mpeg', wav: 'audio/wav',
    pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
    docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  } as Record<string, string>)[extension || ''] || 'application/octet-stream'
}

/** Only producer-recorded source coordinates qualify. Text markers and paths alone never become citations. */
function citationsFrom(value: unknown): WorkbenchCitation[] {
  const citations = new Map<string, WorkbenchCitation>()
  let visited = 0
  function visit(value: unknown, inherited: RecordValue = {}, depth = 0): void {
    if (++visited > 2000 || depth > 12) return
    if (Array.isArray(value)) { for (const item of value) visit(item, inherited, depth + 1); return }
    const item = record(value)
    if (!Object.keys(item).length) return
    const baseId = string(item.knowledge_base_id) || inherited.baseId
    const documentId = string(item.source_document_id) || string(item.document_id) || inherited.documentId
    const versionId = string(item.source_version_id) || string(item.version_id) || inherited.versionId
    const path = string(item.relative_path) || string(item.source_path) || inherited.path
    const lineStart = integer(item.read_line_start) ?? integer(item.line_start)
    const lineEnd = integer(item.read_line_end) ?? integer(item.line_end)
    // Source span listings/read responses use id + source_version_id. A generic
    // topic/page id or citation_index is never reinterpreted as a source marker.
    const spanId = string(item.source_span_id) || string(item.span_id)
      || (versionId && path && (item.source_version_id || inherited.documentId) ? string(item.id) : undefined)
    if (versionId && (spanId || (documentId && lineStart !== undefined))) {
      const coordinates = [baseId, documentId, spanId, versionId, path, lineStart, lineEnd].map(part => part ?? '').join(':')
      const id = `source:${coordinates}`
      const citation: WorkbenchCitation = { id, label: string(item.label) || string(item.heading) || (path ? basename(path) : spanId || documentId!), versionId }
      if (baseId) citation.baseId = baseId
      if (documentId) citation.documentId = documentId
      if (spanId) citation.spanId = spanId
      if (path) citation.path = path
      if (lineStart !== undefined) citation.lineStart = lineStart
      if (lineEnd !== undefined) citation.lineEnd = lineEnd
      const href = string(item.current_source_url) || string(item.reader_url) || string(item.href)
      if (href) citation.href = href
      const text = string(item.quote) || string(item.quote_text) || string(item.content) || string(item.text) || string(item.preview)
      if (text) citation.text = text
      const isPreview = item.preview_only === true || item.candidate_only === true
      if (isPreview) citation.previewOnly = true
      const existing = citations.get(id)
      // Prefer verified full reads over search previews when both hit the same span
      if (!existing || (existing.previewOnly && !isPreview)) citations.set(id, citation)
    }
    const context = { baseId, documentId, versionId, path }
    // Traverse known MCP envelopes only, never mine arbitrary prose for links.
    for (const key of ['span', 'items', 'sources', 'citations', 'results', 'structuredContent']) {
      if (item[key] !== undefined) visit(item[key], context, depth + 1)
    }
    if (Array.isArray(item.content)) {
      for (const block of item.content) {
        if (record(block).type === 'text') visit(parseJson(record(block).text), context, depth + 1)
      }
    }
  }
  visit(value)
  return [...citations.values()].sort((a, b) => Number(Boolean(a.previewOnly)) - Number(Boolean(b.previewOnly)))
}

/**
 * A presentation fold over the native event source. It owns no cursor, transport,
 * history or execution state: the native session controller settles transients.
 * Like upstream Chat, append-origin events remain visible across model-surface
 * replacements. A compaction checkpoint is context, not a new human prompt.
 */
export function projectSession(entries: readonly any[], sessionId: string): WorkbenchMessage[] {
  const rows: WorkbenchMessage[] = []
  const steps = new Map<string, StepState>()
  const tools = new Map<string, { value: WorkbenchTool; row: WorkbenchMessage }>()
  const compactions = new Map<string, { row: WorkbenchMessage; landed: boolean }>()
  const durableTools = new Set<string>()
  let currentTurn = 0
  function add(row: WorkbenchMessage): WorkbenchMessage { rows.push(row); return row }
  function step(data: RecordValue): StepState {
    const turn = integer(data.turn) ?? currentTurn
    const index = integer(data.step) ?? 0
    const key = `${turn}:${index}`
    let state = steps.get(key)
    if (!state) {
      state = { row: add(message(`${sessionId}:assistant:${key}`, 'assistant')), turn, blocks: new Map(), settled: false }
      state.row.turn = turn
      steps.set(key, state)
    }
    return state
  }
  function tool(state: StepState, id: string, name?: string, input?: unknown): WorkbenchTool {
    const previous = tools.get(id)
    if (previous) {
      if (name) previous.value.name = name
      if (input !== undefined) previous.value.input = input
      return previous.value
    }
    const value: WorkbenchTool = { id, name: name || '工具', status: 'running' }
    if (input !== undefined) value.input = input
    state.row.tools.push(value)
    tools.set(id, { value, row: state.row })
    return value
  }
  function renderBlocks(state: StepState): void {
    const blocks = [...state.blocks].sort(([a], [b]) => a - b).map(([, block]) => block)
    state.row.text = textOf(blocks)
    state.row.reasoning = blocks.map(visibleReasoning).filter(Boolean).join('\n\n') || undefined
    const attachments = attachmentsOf(blocks)
    state.row.attachments = attachments.length ? attachments : undefined
    const currentIds = new Set(blocks.filter(block => block.type === 'tool-call').map(block => block.id))
    state.row.tools = state.row.tools.filter(value => {
      if (durableTools.has(value.id) || currentIds.has(value.id)) return true
      tools.delete(value.id)
      return false
    })
    for (const block of blocks) {
      if (block.type === 'tool-call' && string(block.id)) tool(state, block.id, string(block.name), parseJson(block.arguments))
    }
  }
  function compact(id: string, seq: unknown, landed = false): WorkbenchMessage {
    let state = compactions.get(id)
    if (!state) { state = { row: message(`${sessionId}:compact:${seq ?? id}`, 'notice', '上下文已压缩'), landed: false }; compactions.set(id, state) }
    if (landed && !state.landed) { state.landed = true; add(state.row) }
    return state.row
  }
  for (let position = 0; position < entries.length; position++) {
    const entry = record(entries[position])
    if (entry.type !== 'event' && entry.type !== 'transient') continue
    const event = record(entry.event)
    const data = record(event.data)
    const seq = integer(event.seq)
    const key = seq ?? `transient:${position}`
    if (event.type === 'turn/start') { currentTurn = integer(data.turn) ?? currentTurn; continue }
    if (event.type === 'user/message' || event.type === 'developer/message') {
      const input = event.type === 'user/message' ? data : record(data.message)
      const source = record(input.source)
      if (event.surfaceOp !== 'append') {
        if (event.type === 'user/message' && source.kind === 'compact-checkpoint' && record(event.surfaceOp).op === 'replace') {
          compact(string(source.compactionId) || String(key), key, true)
        }
        continue
      }
      const human = event.type === 'user/message' && source.kind === 'user'
      const text = textOf(input.content)
      const producer = string(source.kind) || 'context'
      const summary = string(source.summary)
      const row = message(`${sessionId}:input:${string(input.id) || key}`, human ? 'user' : 'notice', human ? text : `${summary || `上下文 · ${producer}`}${text ? `\n\n${text}` : ''}`)
      const attachments = attachmentsOf(input.content)
      if (attachments.length) row.attachments = attachments
      add(row)
      continue
    }
    if (event.type === 'compaction/summary') {
      const row = compact(string(data.compactionId) || String(key), key)
      const text = textOf(data.summary)
      row.text = `上下文已压缩${text ? `\n\n${text}` : ''}`
      continue
    }
    if (event.type === 'llm/retry') {
      const state = steps.get(`${integer(data.turn) ?? currentTurn}:${integer(data.step) ?? 0}`)
      if (state && !state.settled) { state.blocks.clear(); renderBlocks(state); state.attempt = undefined }
      continue
    }
    if (event.type === 'assistant/live-chunk') {
      const chunk = record(data.chunk)
      if (!['block-start', 'text-delta', 'reasoning-delta', 'tool-call-delta', 'block-end'].includes(chunk.type)) continue
      const state = step(data)
      if (state.settled) continue
      const attempt = string(data.attemptId)
      if (attempt && state.attempt !== attempt) { state.blocks.clear(); state.row.text = ''; state.attempt = attempt }
      const index = integer(chunk.index)
      if (index === undefined) continue
      if (chunk.type === 'block-start') state.blocks.set(index, { type: chunk.blockType, text: '' })
      if (chunk.type === 'text-delta' || chunk.type === 'reasoning-delta') {
        const type = chunk.type === 'text-delta' ? 'text' : 'reasoning'
        const block = state.blocks.get(index)
        state.blocks.set(index, { type, text: (block?.type === type ? block.text : '') + (typeof chunk.text === 'string' ? chunk.text : '') })
      }
      if (chunk.type === 'tool-call-delta') {
        const block = state.blocks.get(index)
        state.blocks.set(index, { type: 'tool-call', id: string(chunk.id) || block?.id, name: string(chunk.name) || block?.name,
          arguments: (typeof block?.arguments === 'string' ? block.arguments : '') + (typeof chunk.argumentsDelta === 'string' ? chunk.argumentsDelta : '') })
      }
      if (chunk.type === 'block-end') state.blocks.set(index, record(chunk.block))
      state.row.streaming = true
      renderBlocks(state)
      continue
    }
    if (event.type === 'assistant/message') {
      if (event.surfaceOp !== 'append') continue
      const state = step(data)
      state.blocks.clear()
      const content = record(data.message).content
      if (Array.isArray(content)) content.forEach((block, index) => state.blocks.set(index, record(block)))
      state.settled = true
      state.row.streaming = false
      renderBlocks(state)
      continue
    }
    if (event.type === 'tool/call') {
      const id = string(data.callId)
      if (id) { durableTools.add(id); tool(step(data), id, string(data.name), parseJson(data.arguments)) }
      continue
    }
    if (event.type === 'tool/result') {
      // Replacement tool results belong to the new model surface, not Chat.
      if (event.surfaceOp !== 'append') continue
      const result = record(data.message)
      const id = string(result.toolCallId) || string(record(result.source).callId)
      if (!id) continue
      const state = step(data)
      durableTools.add(id)
      const value = tool(state, id)
      const output = parseJson(textOf(result.content))
      value.output = output
      value.status = result.isError === true || data.error ? 'failed' : 'completed'
      if (value.status === 'failed') value.error = describe(data.error) || describe(output) || '工具执行失败'
      const row = tools.get(id)!.row
      const sources = citationsFrom({ content: result.content })
      for (const citation of sources) if (!row.citations.some(item => item.id === citation.id)) row.citations.push(citation)
      continue
    }
    if (event.type === 'deliverables/presented') {
      if (!Number.isSafeInteger(data.turn) || data.turn < 1 || !string(data.callId) || !Array.isArray(data.files) || seq === undefined) continue
      const candidates = [...steps.values()].filter(item => item.turn === data.turn)
      const row = candidates[candidates.length - 1]?.row || step({ turn: data.turn }).row
      data.files.forEach((item: unknown, index: number) => {
        const file = record(item)
        const path = string(file.path)
        if (!path || (file.description !== undefined && typeof file.description !== 'string')) return
        const artifact: WorkbenchArtifact = { id: `${sessionId}:${seq}:${index}`, sessionId, eventSeq: seq, index, path,
          title: string(file.description) || basename(path), mimeType: mimeType(path) }
        if (!row.artifacts.some(item => item.id === artifact.id)) row.artifacts.push(artifact)
      })
      continue
    }
    if (event.type === 'turn/end') {
      const turn = integer(data.turn) ?? currentTurn
      const reason = record(data.reason)
      const states = [...steps.values()].filter(item => item.turn === turn)
      for (const state of states) state.row.streaming = false
      const stopped = ['aborted', 'interrupted', 'forked'].includes(reason.kind)
      for (const state of states) for (const value of state.row.tools) {
        if (value.status === 'running') value.status = stopped ? 'cancelled' : 'failed'
      }
      if (reason.kind !== 'completed') {
        const error = reason.kind === 'error' ? describe(reason.error) || '执行失败'
          : ({ aborted: '执行已停止', interrupted: '执行中断，可在原会话继续', forked: '会话分支已保留当前进度', blocked: '执行被阻止', 'max-tokens': '达到输出长度上限' } as Record<string, string>)[reason.kind]
        if (error) {
          const row = states[states.length - 1]?.row || add(message(`${sessionId}:turn:${turn}:end`, 'notice'))
          row.error = error
          if (!row.text && row.role === 'notice') row.text = error
        }
      }
    }
  }
  return rows.filter(row => row.role !== 'assistant' || row.text || row.reasoning || row.tools.length || row.artifacts.length || row.attachments?.length || row.error)
}
