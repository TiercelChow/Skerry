import type { WorkbenchMessage } from '../../services/dsh/types.ts'
import type { Activity } from './activity.ts'

export interface ConversationRow {
  key: string
  row: WorkbenchMessage
  steps: WorkbenchMessage[]
  phase?: Activity['phase']
}

function uniqueById<T extends { id: string }>(items: T[]) {
  return [...new Map(items.map(item => [item.id, item])).values()]
}

// Group only the presentation. Keep every original step for inspection, and
// use the latest substantive text as the answer even if a tool ends the turn.
export function conversationRows(messages: WorkbenchMessage[], activity: Activity | null): ConversationRow[] {
  const result: ConversationRow[] = []
  let steps: WorkbenchMessage[] = []
  let turn: number | undefined
  let anchor: string | undefined
  function flush(phase?: Activity['phase']) {
    if (!steps.length && !phase) return
    const key = 'process:' + (anchor ?? steps[0]?.id ?? 'waiting')
    const latest = lastAssistant(steps)
    const answer = phase && (phase === 'tool' || phase === 'thinking')
      ? (latest?.text && !latest.tools.length ? latest : undefined)
      : steps.slice().reverse().find(step => step.role === 'assistant' && step.text)
    const row: WorkbenchMessage = {
      id: answer?.id ?? key, role: 'assistant', text: answer?.text ?? '',
      streaming: answer?.streaming, error: steps.find(step => step.error)?.error,
      tools: steps.flatMap(step => step.tools),
      citations: uniqueById(steps.flatMap(step => step.citations)),
      artifacts: uniqueById(steps.flatMap(step => step.artifacts)),
      attachments: steps.flatMap(step => step.attachments ?? []),
    }
    result.push({ key, row, steps, phase })
    steps = []
    anchor = undefined
    turn = undefined
  }
  for (const message of messages) {
    if (message.role === 'user' || (message.role === 'notice' && (message.error || message.attachments?.length))) {
      flush()
      result.push({ key: message.id, row: message, steps: [] })
      anchor = message.id
      continue
    }
    if (message.turn !== undefined && turn !== undefined && turn !== message.turn) flush()
    turn = message.turn ?? turn
    steps.push(message)
  }
  flush(activity?.phase)
  return result
}

function lastAssistant(steps: WorkbenchMessage[]) {
  for (let i = steps.length - 1; i >= 0; i--) {
    if (steps[i].role === 'assistant') return steps[i]
  }
}

const toolLabels: Record<string, string> = {
  knowledge_list_bases: '查看知识库', knowledge_get_context: '读取知识库概览', knowledge_list_sources: '查看资料列表',
  knowledge_search: '检索知识库', knowledge_read_source: '阅读原文', knowledge_get_page: '查看知识页',
  read: '读取文件', read_file: '读取文件', grep: '搜索内容', glob: '查找文件', write: '写入文件',
  edit: '编辑文件', web_search: '搜索网页', web_fetch: '读取网页', subagent: '调用子代理',
}

export function activityPreview(steps: WorkbenchMessage[], phase?: Activity['phase']): string {
  const last = lastAssistant(steps)
  if (!last) return ''
  if (phase === 'tool') {
    const running = last.tools.filter(tool => tool.status === 'running')
    if (!running.length) return ''
    const name = running[running.length - 1].name
    const label = toolLabels[name.split('__').pop() ?? name] || name
    return running.length > 1 ? label + ' 等 ' + running.length + ' 项操作' : label
  }
  if (phase !== 'thinking' || last.tools.length || !last.reasoning) return ''
  const line = last.reasoning.trimEnd().split(/\r?\n/).pop() ?? ''
  return line.replace(/^#+\s*/, '').replace(/\*\*|`/g, '').trim()
}
