import { reactive } from 'vue'
import { dsh } from '@/api/dsh'
import { getNativeContext, unwrap, type NativeContext } from './native'
import { installInteractions } from './interactions'
import { projectSession } from './project'
import type { WorkbenchController, WorkbenchState, WorkbenchSession, SendWorkbenchMessage } from './types'

const state = reactive<WorkbenchState>({ connection: 'idle', error: '', notice: '', sessions: [], sessionId: null, title: '新会话', messages: [], running: false, sending: false, stopping: false, loadingHistory: false, hasOlder: false, models: [], modelId: null, skills: [], workspaces: [], workspaceId: null, interactions: [], queue: [], artifacts: [], citations: [] })
let ctx: NativeContext; let connecting: Promise<void> | undefined; let selected: any; let selection = 0
let unsubscribe: Array<() => void> = []; let interactions: ReturnType<typeof installInteractions>
let allInteractions: WorkbenchState['interactions'] = []
const errorMessage = (error: unknown) => error instanceof Error ? error.message : String(error)
const sessionRow = (row: any): WorkbenchSession => ({ id: row.id, title: row.displayTitle || row.title || '未命名会话', updatedAt: row.updatedAt, running: row.running, cwd: row.cwd, parentId: row.parentId, child: row.origin === 'subagent' })
function syncInteractions() {
  state.interactions = allInteractions.filter(i => {
    let id = i.sessionId; const visited = new Set<string>()
    while (id && !visited.has(id)) { if (id === state.sessionId) return true; visited.add(id); id = state.sessions.find(s => s.id === id)?.parentId }
    return false
  })
}
function syncConnection() {
  const connected = ctx.connection.state.getSnapshot() === 'connected'
  state.connection = connected ? (ctx.sessions.list.getSnapshot().phase === 'ready' ? 'ready' : 'connecting') : 'reconnecting'
}
function syncList() {
  const list = ctx.sessions.list.getSnapshot()
  const ids = [...list.ids, ...Object.keys(list.byId).filter(id => !list.ids.includes(id))]
  state.sessions = ids.map((id: string) => sessionRow(list.byId[id]))
  syncInteractions(); syncConnection()
  if (state.sessionId) state.title = state.sessions.find(row => row.id === state.sessionId)?.title || state.title
}
function clearSelection() {
  selection++; unsubscribe.forEach(stop => stop()); unsubscribe = []; selected?.release(); selected = undefined
  state.sessionId = null; state.messages = []; state.artifacts = []; state.citations = []; state.running = false; state.stopping = false; state.queue = []; state.title = '新会话'; state.hasOlder = false; state.loadingHistory = false; syncInteractions()
}
function syncSession() {
  if (!selected) return
  const { session, eventSource } = selected.binding
  const snapshot = session.getSnapshot()
  state.running = snapshot.running; state.loadingHistory = snapshot.openState === 'loading' || snapshot.loadingOlder; state.hasOlder = snapshot.hasMore
  if (!state.running) state.stopping = false
  state.error = snapshot.openError?.message || snapshot.promptError?.error?.message || snapshot.lastAgentError || ''
  const entries = eventSource.getSnapshot().entries
  state.messages = projectSession(entries, state.sessionId!)
  const committed = new Set(entries.filter((e: any) => e.event.type === 'user/message' && e.event.surfaceOp === 'append' && e.event.data.source?.kind === 'user').map((e: any) => e.event.data.source.rpcId))
  const pending = snapshot.pendingSubmissions || []
  for (const item of pending.filter((p: any) => p.placement === 'transcript')) {
    if (!committed.has(item.requestId)) state.messages.push({ id: `pending:${item.requestId}`, role: 'user', text: item.text, attachments: (item.attachments || []).map((a: any, index: number) => ({ id: a.value.attachmentId || `${item.requestId}:${index}`, kind: a.type, name: a.value.name || (a.type === 'image' ? '图片' : '附件'), bytes: a.value.bytes, mediaType: a.value.mediaType })), tools: [], artifacts: [], citations: [] })
  }
  const inbox = session.projections.faceOf('inbox').getSnapshot()
  const queued = [...(inbox?.['next-turn'] || []), ...(inbox?.['next-step'] || [])]
  state.queue = queued.map((q: any) => ({ id: q.id, text: (q.content || []).filter((b: any) => b.type === 'text').map((b: any) => b.text).join('\n') }))
  const queuedRequests = new Set(queued.filter((q: any) => q.source?.kind === 'user').map((q: any) => q.source.rpcId))
  for (const item of pending.filter((p: any) => p.placement === 'queued')) if (!queuedRequests.has(item.requestId)) state.queue.push({ id: item.requestId, text: item.text })
  state.artifacts = state.messages.flatMap(m => m.artifacts); state.citations = state.messages.flatMap(m => m.citations)
  const model = session.projections.faceOf('modelSelection').getSnapshot(); const route = model?.next || model?.lastUsed
  if (route) state.modelId = `${route.provider}/${route.model}`
  interactions.reconcile(state.sessionId!, session.projections.faceOf('userQuestions').getSnapshot())
}
async function refreshModels() {
  const catalog = unwrap<any>(await ctx.remote.session.modelCatalog())
  state.models = catalog.groups.flatMap((g: any) => g.models.map((m: any) => ({ id: `${g.id}/${m.id}`, label: `${m.name || m.id} · ${g.name}`, providerId: g.id, modelId: m.id, available: catalog.routableProviders.includes(g.id) })))
  if (!state.modelId && catalog.default) state.modelId = `${catalog.default.provider}/${catalog.default.model}`
  if (catalog.failures?.length) state.notice = '部分模型目录暂时不可用，可在连接设置中检查。'
}
async function refreshSkills() {
  const id = state.sessionId
  if (id) { const value = unwrap<any>(await ctx.remote.skills.list({ sessionId: id })); if (state.sessionId === id) state.skills = value.skills }
  else { const value = await dsh.skills(); if (!state.sessionId) state.skills = value.skills.map(s => ({ name: s.slug, description: s.description, path: s.path })) }
}
async function refreshWorkspaces() {
  const stream = ctx.remote.workspace.follow()
  try { const first = await stream[Symbol.asyncIterator]().next(); if (!first.done) state.workspaces = (first.value.value?.items || []).map((w: any) => ({ id: w.workspaceId, name: w.title || w.path, path: w.path })) }
  finally { stream.dispose() }
}
async function connect() {
  if (ctx) return
  if (connecting) return connecting
  state.connection = 'connecting'; state.error = ''
  connecting = (async () => {
    const status = await dsh.status()
    if (!status.connected) throw new Error(status.message || '请先连接执行服务')
    ctx = await getNativeContext()
    interactions = installInteractions(ctx, cards => { allInteractions = cards; syncInteractions() })
    ctx.sessions.list.subscribe(syncList); syncList()
    ctx.connection.state.subscribe(syncConnection); syncConnection()
    // The native catalog may still be applying its first control baseline.
    // Restoring a known ID only retains native history; it never creates a session.
    const saved = sessionStorage.getItem('skerry.workbench.session')
    if (saved) await controller.selectSession(saved)
    const results = await Promise.allSettled([refreshModels(), refreshSkills(), refreshWorkspaces()])
    for (const result of results) if (result.status === 'rejected') state.notice = errorMessage(result.reason)
  })().catch(error => { state.error = errorMessage(error); state.connection = 'error'; throw error }).finally(() => { connecting = undefined })
  return connecting
}
async function selectSession(id: string, fromSend = false) {
  if (state.sending && !fromSend) throw new Error('消息仍在提交，请稍候再切换会话')
  await connect()
  clearSelection(); const version = selection; state.sessionId = id; state.loadingHistory = true; state.error = ''; syncInteractions()
  try {
    const address = ctx.sessions.subagentAddress(id) || id
    const reference = ctx.sessions.retain(address, { source: 'controllerOperation' }); selected = reference
    const { session, eventSource } = reference.binding
    unsubscribe.push(session.subscribe(syncSession), eventSource.subscribe(syncSession), session.projections.faceOf('inbox').subscribe(syncSession), session.projections.faceOf('userQuestions').subscribe(syncSession), session.projections.faceOf('modelSelection').subscribe(syncSession))
    syncList(); syncSession()
    await reference.ready
    if (version !== selection) return
    syncSession(); sessionStorage.setItem('skerry.workbench.session', id); await refreshSkills()
  }
  catch (error) { if (version === selection) { state.error = errorMessage(error); state.loadingHistory = false }; throw error }
}
export function composePrompt(input: SendWorkbenchMessage): string {
  const parts = [input.text.trim()]
  if (input.bases.length) parts.push('参考知识库：\n' + input.bases.map(b => `- ${b.title}（知识库 ID：${b.id}）`).join('\n'))
  if (input.skill) parts.push(`请使用 ${input.skill} Skill 处理这个需求。`)
  return parts.join('\n\n')
}
const controller: WorkbenchController = {
  state, connect, selectSession,
  async reconnect() {
    if (!ctx) return connect()
    const login = await dsh.login()
    if (!login.connected) { state.connection = 'error'; state.error = login.message || '登录检查未通过'; throw new Error(state.error) }
    state.connection = 'reconnecting'; ctx.connection.reconnect(); await ctx.sessions.refresh(); syncList()
  },
  newSession() { if (state.sending) return; clearSelection(); sessionStorage.removeItem('skerry.workbench.session') },
  async send(input) {
    if (state.sending) throw new Error('上一条消息仍在确认中，请稍候')
    if (!input.text.trim() && !input.files?.length) throw new Error('请输入内容或选择附件')
    state.sending = true; state.error = ''
    try {
      await connect()
      if (!state.sessionId) { const id = await ctx.sessions.create(state.workspaceId ? { workspaceId: state.workspaceId } : {}); await selectSession(id, true); if (state.modelId) await controller.chooseModel(state.modelId) }
      const session = selected.binding.session
      const text = composePrompt(input); const content: any[] = text ? [{ type: 'text', text }] : []
      const attachments: any[] = []
      for (const file of input.files || []) { const value = unwrap<any>(await (file.type.startsWith('image/') ? ctx.fileUpload.uploadImage(state.sessionId, file, file.type, file.name) : ctx.fileUpload.upload(state.sessionId, file, file.name))); content.push({ type: 'file', receiptId: value.receiptId }); attachments.push(file.type.startsWith('image/') ? { type: 'image', value: value.image } : { type: 'file', value: value.file }) }
      let accepted = false
      const submission = session.beginSubmission({ mode: 'queue', text, attachments, onAccept: () => { accepted = true; input.onAccepted?.() } })
      try { unwrap(await session.prompt(content, 'queue', undefined, submission.requestId)) } catch (error) { submission.abandon(); if (!accepted) throw error }
      syncSession()
    } catch (error) { state.error = errorMessage(error); throw error }
    finally { state.sending = false }
  },
  async stop() { if (!selected || !state.running || state.stopping) return; state.stopping = true; try { unwrap(await selected.binding.session.cancel()) } catch (error) { state.stopping = false; state.error = errorMessage(error); throw error } },
  async loadOlder() { if (selected) { await selected.binding.session.loadOlder(); syncSession() } },
  async chooseModel(id) { const model = state.models.find(m => m.id === id); if (!model?.available) throw new Error('该模型当前不可用'); if (state.sessionId) unwrap(await ctx.remote.session.selectModel({ sessionId: state.sessionId, provider: model.providerId, model: model.modelId })); state.modelId = id },
  async chooseWorkspace(id) { if (state.sessionId) throw new Error('已有会话沿用原工作目录，请在新会话中选择工作区'); state.workspaceId = id || null },
  async renameSession(id, title) { unwrap(await ctx.remote.session.rename({ sessionId: id, title })); await ctx.sessions.refresh(); syncList() },
  async answerApproval(id, option) { await interactions.approval(id, option) },
  async answerQuestions(id, answers) { await interactions.questions(id, answers) },
  async removeQueued(id) { if (selected) unwrap(await selected.binding.session.updateQueue(id, { kind: 'remove' })) },
  async searchSessions(query) { if (!query.trim()) return state.sessions; const result = unwrap<any>(await ctx.sessions.search(query, new AbortController().signal)); return result.items.map((item: any) => state.sessions.find(s => s.id === item.sessionId) || { id: item.sessionId, title: item.title || item.sessionId, updatedAt: item.time || 0, running: false }) },
}
export function useWorkbench(): WorkbenchController { return controller }
