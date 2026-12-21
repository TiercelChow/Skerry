import type { SendWorkbenchMessage, WorkbenchController } from './types.ts'

type Library = SendWorkbenchMessage['bases'][number]
type Launcher = Pick<WorkbenchController, 'newSession' | 'send'> & { state: { sending: boolean } }

// Only a button gesture calls this. A route, refresh or reconnect never submits work.
export async function startCompilation(workbench: Launcher, book: Library) {
  if (workbench.state.sending) throw new Error('上一条消息仍在提交，请稍候。')
  workbench.newSession()
  await workbench.send({
    bases: [book],
    skill: 'skerry-ingest',
    text: '请立即编译《' + book.title + '》的整个知识库。分页枚举全部来源和版本，按资料体量自动分档（≤5万字单代理逐源精读，>5万字启用子代理 Map-Reduce 抽取章节证据卡），跨章节综合互联主题并保存原文缓存。完成后运行脚本检查覆盖率并打包零错误的 Markdown 草稿与可导入 JSON，保留人工审核与发布。',
  })
}

export async function startLint(workbench: Launcher, book: Library) {
  if (workbench.state.sending) throw new Error('上一条消息仍在提交，请稍候。')
  workbench.newSession()
  await workbench.send({
    bases: [book],
    skill: 'skerry-lint',
    text: '请对《' + book.title + '》的已发布 Wiki 执行全面健康体检：拉取目录、来源版本与页面快照，运行结构体检脚本并完成六维语义审校，按风险分级输出跨页矛盾、陈旧论断、断链、孤立页、缺失概念与覆盖盲区报告。',
  })
}

export function composePrompt(input: SendWorkbenchMessage): string {
  const parts = [input.text.trim()]
  if (input.bases.length) parts.push('参考知识库：\n' + input.bases.map(b => '- ' + b.title.replace(/[\r\n]+/g, ' ') + '（知识库 ID：' + b.id + '）').join('\n'))
  if (input.skill) parts.push('请使用 ' + input.skill + ' Skill 处理这个需求。')
  return parts.join('\n\n')
}

// Separate Skerry's appended context from the user's actual question. The full
// prompt stays available in dsh and can be expanded in the transcript.
export function promptContext(text: string) {
  const prefix = '\n\n参考知识库：\n'
  const start = text.lastIndexOf(prefix)
  if (start < 0) return
  const footer = text.slice(start + prefix.length).replace(/\n\n请使用 [^\n]+ Skill 处理这个需求。$/, '')
  const books: Library[] = []
  for (const line of footer.split('\n')) {
    const match = /^- (.+)（知识库 ID：([^（）\s]+)）$/.exec(line)
    if (!match) return
    books.push({ title: match[1], id: match[2] })
  }
  return { question: text.slice(0, start), books, detail: text.slice(start + 2) }
}

export function recordedBases(text: string) {
  return promptContext(text)?.books.map(book => book.id)
}

// Old clients often lost the selection on a follow-up such as “继续”.
// Only a human's own appended prompt can establish a binding.
export function lastRecordedBases(records: readonly unknown[]) {
  for (let i = records.length - 1; i >= 0; --i) {
    const record = records[i] as { type?: string; event?: {
      type?: string; surfaceOp?: string
      data?: { source?: { kind?: string }; content?: unknown }
    } } | undefined
    const event = record?.event
    if (record?.type !== 'event' || event?.type !== 'user/message' ||
        event.surfaceOp !== 'append' || event.data?.source?.kind !== 'user') continue
    const content = event.data.content
    const text = typeof content === 'string' ? content : Array.isArray(content)
      ? content.filter(block => block?.type === 'text').map(block => block.text).join('\n\n') : ''
    const ids = recordedBases(text)
    if (ids) return ids
  }
}

export function matchesLibrary(ids: string[] | undefined, filter: string) {
  if (!filter) return true
  return filter === 'unbound' ? ids?.length === 0 : !!ids?.includes(filter)
}

// No message text, titles, credentials or dsh history are persisted by Skerry.
export class LibraryBindings {
  private readonly cache = new Map<string, string[]>()
  private readonly workspace: string
  private readonly storage: Pick<Storage, 'getItem' | 'setItem'>
  constructor(workspace: string, storage: Pick<Storage, 'getItem' | 'setItem'>) {
    this.workspace = workspace
    this.storage = storage
  }
  private key(id: string) { return 'skerry:workbench:bases:' + this.workspace + ':' + id }
  get(id: string) {
    if (!this.cache.has(id)) {
      try {
        const value = JSON.parse(this.storage.getItem(this.key(id)) ?? 'null')
        if (Array.isArray(value) && value.every(x => typeof x === 'string')) this.cache.set(id, value)
      } catch { /* Native history can still supply the binding. */ }
    }
    return this.cache.get(id)
  }
  set(id: string, ids: string[]) {
    const value = [...new Set(ids)]
    this.cache.set(id, value)
    try { this.storage.setItem(this.key(id), JSON.stringify(value)) } catch { /* Keep the in-memory selection. */ }
    return value
  }
}
