import { reactive, watch } from 'vue'
import { dsh } from '@/api/dsh'
import { WorkbenchScope, newSessionId, normalizeWorkspacePath, sameWorkspacePath } from './scope'
import { followWorkspaces, getNativeContext, unwrap, type NativeContext } from './native'
import { installInteractions } from './interactions'
import { LibraryBindings, composePrompt, lastRecordedBases } from './libraries'
import { projectSession } from './project'
import type { WorkbenchController, WorkbenchState, WorkbenchSession } from './types'

const state = reactive<WorkbenchState>({ connection: 'idle', error: '', notice: '', sessions: [], sessionId: null, title: '新会话', messages: [], running: false, sending: false, stopping: false, loadingHistory: false, hasOlder: false, models: [], modelId: null, skills: [], workspacePath: '', interactions: [], queue: [], artifacts: [], citations: [] })
let ctx: NativeContext; let connecting: Promise<void> | undefined; let selected: any; let selection = 0
let unsubscribe: Array<() => void> = []; let interactions: ReturnType<typeof installInteractions>
const storageKey = 'skerry.workbench.session'
let scope: WorkbenchScope
let bindings: LibraryBindings
const attempted = new Set<string>()
let indexing = false
let workspaceStream: ReturnType<typeof followWorkspaces>
let workspaceReady = false
let restorePending = true
let allInteractions: WorkbenchState['interactions'] = []
const errorMessage = (error: unknown) => {
  const raw = error instanceof Error ? error.message : String(error)
  if (/(?:workspaceController|sessionController)\b.*is unavailable/i.test(raw)) {
    return `工作台核心服务未激活（workspaceController / sessionController 不可用）。常见原因：本机 Node.js 版本低于 24.9.0 或 dsh 插件初始化失败。请确认 Node.js >= 24.9.0 后前往「Wiki 配置」重启或重新连接工作台服务（${raw}）。`
  }
  return raw
}
const sessionRow = (row: any): WorkbenchSession => ({ id: row.id, baseIds: bindings.get(row.id), title: row.displayTitle || row.title || '未命名会话', updatedAt: row.updatedAt, running: row.running, cwd: row.cwd, parentId: row.parentId, child: row.origin === 'subagent' })
function syncInteractions() {
  state.interactions = allInteractions.filter(i => {
    let id = i.sessionId; const visited = new Set<string>()
    while (id && !visited.has(id)) { if (id === state.sessionId) return true; visited.add(id); id = state.sessions.find(s => s.id === id)?.parentId }
    return false
  })
}
function syncConnection() {
  const connected = ctx.connection.state.getSnapshot() === 'connected'
  if (connected && !workspaceReady && state.connection === 'error') return
  state.connection = connected && workspaceReady ? (ctx.sessions.list.getSnapshot().phase === 'ready' ? 'ready' : 'connecting') : (connected ? 'connecting' : 'reconnecting')
}
function syncList() {
  const list = ctx.sessions.list.getSnapshot()
  const rows = Object.values(list.byId) as any[]
  state.sessions = rows.filter(row => scope.includes(row.id, list.byId)).map(sessionRow)
    .sort((a, b) => b.updatedAt - a.updatedAt)
  if (state.sessionId && (!scope.owns(state.sessionId) || (list.phase === 'ready' && !list.byId[state.sessionId]))) {
    clearSelection()
    sessionStorage.removeItem(storageKey)
    state.notice = '当前会话已移出工作区或归档。'
  }
  syncInteractions(); syncConnection()
  if (state.sessionId) state.title = state.sessions.find(row => row.id === state.sessionId)?.title || state.title
  restoreLastSession()
  if (state.connection === 'ready') void indexLegacySessions()
}

function rememberBases(id: string, ids: string[]) {
  const row = state.sessions.find(item => item.id === id && !item.child)
  if (row && scope.owns(id)) row.baseIds = bindings.set(id, ids)
}

// Read only a short tail for older workbench sessions that predate the index.
// The events RPC does not open, retain or resume a session.
async function indexLegacySessions() {
  if (indexing) return
  indexing = true
  try {
    for (const row of state.sessions) {
      if (state.connection !== 'ready') break
      if (row.child || row.baseIds || attempted.has(row.id) || !canOpen(row.id)) continue
      attempted.add(row.id)
      try {
        const page = unwrap(await ctx.remote.session.events({
          address: { kind: 'session', sessionId: row.id }, maxMessages: 12,
        }))
        if (bindings.get(row.id) || !canOpen(row.id)) continue
        const ids = lastRecordedBases(page.records)
        if (ids || !page.hasMore) rememberBases(row.id, ids ?? [])
      } catch { /* The normal session open path can still recover the association. */ }
    }
  } finally { indexing = false }
}
function restoreLastSession() {
  if (restorePending && state.connection === 'ready') {
    restorePending = false
    const saved = sessionStorage.getItem(storageKey)
    if (saved && canOpen(saved)) void selectSession(saved).catch(error => { state.error = errorMessage(error) })
    else sessionStorage.removeItem(storageKey)
  }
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
  if (state.sessionId && !bindings.get(state.sessionId)) {
    const ids = lastRecordedBases(entries)
    if (ids || (entries.length && !state.loadingHistory && snapshot.hasMore === false)) {
      rememberBases(state.sessionId, ids ?? [])
    }
  }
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
function canOpen(id: string) {
  return workspaceReady && scope.owns(id) && state.sessions.some(row => row.id === id && !row.child)
}
async function startWorkspace() {
  workspaceReady = false
  state.connection = 'connecting'
  await workspaceStream?.dispose()
  workspaceStream = followWorkspaces(ctx, frame => {
    scope.accept(frame)
    workspaceReady = true
    syncList()
  }, () => {
    workspaceReady = false
    state.connection = 'reconnecting'
  }, failure => {
    workspaceReady = false
    state.connection = 'error'
    state.error = errorMessage(failure)
  })
}
async function connect() {
  if (ctx) return
  if (connecting) return connecting
  state.connection = 'connecting'; state.error = ''
  connecting = (async () => {
    const status = await dsh.status()
    if (!status.connected) throw new Error(status.message || '请先连接执行服务')
    if (!status.workspace_directory) throw new Error('无法准备 Skerry 工作区，请检查数据目录权限和服务端版本。')
    state.workspacePath = normalizeWorkspacePath(status.workspace_directory)
    scope = new WorkbenchScope(state.workspacePath)
    bindings = new LibraryBindings(state.workspacePath, localStorage)
    ctx = await getNativeContext()
    interactions = installInteractions(ctx, id => scope.includes(id, ctx.sessions.list.getSnapshot().byId),
      cards => { allInteractions = cards; syncInteractions() })
    ctx.sessions.list.subscribe(syncList)
    ctx.connection.state.subscribe(() => { syncConnection(); restoreLastSession() })
    await startWorkspace()
    // Neither catalog is required to send a prompt with dsh's default model.
    for (const refresh of [refreshModels, refreshSkills]) {
      void refresh().catch(error => { state.notice = errorMessage(error) })
    }
  })().catch(error => { state.error = errorMessage(error); state.connection = 'error'; throw error }).finally(() => { connecting = undefined })
  return connecting
}
async function selectSession(id: string, fromSend = false) {
  const before = selection
  if (state.sending && !fromSend) throw new Error('消息仍在提交，请稍候再切换会话')
  await connect()
  if (!fromSend && before !== selection) return
  if (!canOpen(id)) throw new Error('此会话不在 Skerry 工作台中。')
  clearSelection(); const version = selection; state.sessionId = id; state.loadingHistory = true; state.error = ''; syncInteractions()
  try {
    const reference = ctx.sessions.retain(id, { source: 'controllerOperation' }); selected = reference
    const { session, eventSource } = reference.binding
    unsubscribe.push(session.subscribe(syncSession), eventSource.subscribe(syncSession), session.projections.faceOf('inbox').subscribe(syncSession), session.projections.faceOf('userQuestions').subscribe(syncSession), session.projections.faceOf('modelSelection').subscribe(syncSession))
    syncList(); syncSession()
    await reference.ready
    if (version !== selection) return
    syncSession(); sessionStorage.setItem(storageKey, id)
    void refreshSkills().catch(error => { if (version === selection) state.notice = errorMessage(error) })
  }
  catch (error) { if (version === selection) { state.error = errorMessage(error); state.loadingHistory = false }; throw error }
}
function waitForWorkspace() {
  if (state.connection === 'ready' && workspaceReady) return
  if (state.connection === 'error') throw new Error(state.error || '工作区连接失败。')
  return new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => { stop(); reject(new Error('工作区连接超时，消息尚未提交。')) }, 15000)
    const stop = watch(() => state.connection, phase => {
      if (phase !== 'ready' && phase !== 'error') return
      clearTimeout(timer)
      stop()
      if (phase === 'ready') resolve()
      else reject(new Error(state.error || '工作区连接失败。'))
    })
  })
}
function waitForMembership(id: string) {
  return new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => { stop(); reject(new Error('未能确认新会话所属的工作区，已保留草稿。')) }, 10000)
    const stop = watch(() => state.sessions, () => {
      if (canOpen(id)) { clearTimeout(timer); stop(); resolve() }
    })
  })
}
const controller: WorkbenchController = {
  state, connect, selectSession,
  bindBases(ids) {
    if (state.sessionId && !state.sending) rememberBases(state.sessionId, ids)
  },
  async reconnect() {
    if (!ctx) return connect()
    const login = await dsh.login()
    if (!login.connected) { state.connection = 'error'; state.error = login.message || '登录检查未通过'; throw new Error(state.error) }
    state.error = ''
    state.connection = 'reconnecting'
    ctx.connection.reconnect()
    await startWorkspace()
    await ctx.sessions.refresh()
    syncList()
  },
  newSession() { if (state.sending) return; restorePending = false; clearSelection(); sessionStorage.removeItem(storageKey) },
  async send(input) {
    if (state.sending) throw new Error('上一条消息仍在确认中，请稍候')
    if (!input.text.trim() && !input.files?.length) throw new Error('请输入内容或选择附件')
    state.sending = true; state.error = ''
    try {
      await connect()
      await waitForWorkspace()
      if (!state.sessionId) {
        const path = state.workspacePath
        let workspaceId = scope.workspaceId
        if (!workspaceId) {
          const workspace = unwrap<any>(await ctx.remote.workspace.create({ path })).workspace
          if (!sameWorkspacePath(workspace.path, path) || !workspace.workspaceId) throw new Error('工作区路径不一致，已中止发送。')
          workspaceId = workspace.workspaceId
        }
        const requested = newSessionId()
        const id = await ctx.sessions.create({ workspaceId, sessionId: requested })
        if (id !== requested) throw new Error('执行服务返回了其他会话，已中止发送。')
        // The creation reply and the workspace update travel on different transports.
        if (!canOpen(id)) await waitForMembership(id)
        rememberBases(id, input.bases.map(base => base.id))
        await selectSession(id, true)
        if (state.modelId) await controller.chooseModel(state.modelId)
      }
      if (!selected || !state.sessionId || !canOpen(state.sessionId)) throw new Error('此会话已不在 Skerry 工作台中。')
      const session = selected.binding.session
      const text = composePrompt(input); const content: any[] = text ? [{ type: 'text', text }] : []
      const attachments: any[] = []
      for (const file of input.files || []) { const value = unwrap<any>(await (file.type.startsWith('image/') ? ctx.fileUpload.uploadImage(state.sessionId, file, file.type, file.name) : ctx.fileUpload.upload(state.sessionId, file, file.name))); content.push({ type: 'file', receiptId: value.receiptId }); attachments.push(file.type.startsWith('image/') ? { type: 'image', value: value.image } : { type: 'file', value: value.file }) }
      if (selected?.binding.session !== session || !state.sessionId || !canOpen(state.sessionId)) throw new Error('工作区已变化，已保留草稿。')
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
  async renameSession(id, title) { if (!canOpen(id)) throw new Error('此会话不在 Skerry 工作台中。'); unwrap(await ctx.remote.session.rename({ sessionId: id, title })); await ctx.sessions.refresh(); syncList() },
  async answerApproval(id, option) { if (!state.interactions.some(card => card.id === id)) throw new Error('授权请求不在当前会话中'); await interactions.approval(id, option) },
  async answerQuestions(id, answers) { if (!state.interactions.some(card => card.id === id)) throw new Error('提问不在当前会话中'); await interactions.questions(id, answers) },
  async removeQueued(id) { if (selected) unwrap(await selected.binding.session.updateQueue(id, { kind: 'remove' })) },
  async searchSessions(query) {
    const text = query.trim().toLocaleLowerCase()
    const hits = new Set<string>()
    let titleOnly = false
    if (text) {
      try {
        const result = unwrap<any>(await ctx.sessions.search(query.trim(), AbortSignal.timeout(8000)))
        for (const item of result.items) hits.add(item.sessionId)
      } catch {
        // The web profile may have session-query disabled (openAt: never).
        titleOnly = true
      }
    }
    const sessions = state.sessions.filter(row => !row.child && (hits.has(row.id) || row.title.toLocaleLowerCase().includes(text)))
    return { sessions, titleOnly }
  },
}
export function useWorkbench(): WorkbenchController { return controller }
