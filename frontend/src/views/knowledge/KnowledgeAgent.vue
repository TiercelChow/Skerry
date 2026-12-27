<template>
  <section class="skerry-workbench" aria-label="Skerry 工作台">
    <header class="page-header knowledge-heading workbench-header">
      <div class="workbench-heading">
        <el-button data-icon-only text circle class="workbench-toggle-history" :aria-expanded="historyVisible" :aria-label="historyVisible ? '收起会话列表' : '展开会话列表'" :title="historyVisible ? '收起会话列表' : '展开会话列表'" @click="historyVisible = !historyVisible"><el-icon><Fold v-if="historyVisible" /><Expand v-else /></el-icon></el-button>
        <el-button data-icon-only text circle class="workbench-mobile-history" aria-label="打开会话列表" @click="historyOpen = true"><el-icon><ChatDotRound /></el-icon></el-button>
        <h1 class="page-title">工作台</h1>
        <span v-if="state.sessionId" class="workbench-title-separator" aria-hidden="true">/</span><span v-if="state.sessionId" class="workbench-session-title" :title="state.title">{{ state.title || '未命名会话' }}</span>
      </div>
      <div class="header-actions workbench-header-actions">
        <el-button :disabled="state.sending" aria-label="新会话" @click="newConversation"><el-icon><Plus /></el-icon><span class="workbench-header-label">新会话</span></el-button>
        <el-button aria-label="历史成果" title="历史成果" @click="showArchive"><el-icon><Clock /></el-icon><span class="workbench-header-label">历史成果</span></el-button>
        <el-button :class="{ 'is-selected': panelOpen }" aria-label="资料与成果" :aria-expanded="panelOpen" @click="panelOpen = !panelOpen"><el-icon><Files /></el-icon><span class="workbench-header-label">资料与成果</span></el-button>
      </div>
    </header>

    <div v-if="state.connection === 'reconnecting' || state.connection === 'error' || state.error || actionError" class="workbench-connection-banner" :role="state.error || actionError ? 'alert' : 'status'">
      <div><strong>{{ state.connection === 'reconnecting' ? '连接暂时中断' : state.connection === 'error' ? '无法连接工作台' : '操作未完成' }}</strong><p>{{ actionError || state.error || '已保留当前内容，执行状态将在重连后确认。' }}</p></div>
      <div class="workbench-actions"><el-button :loading="reconnecting" @click="reconnect">重新连接</el-button><RouterLink v-if="state.connection !== 'ready'" to="/knowledge/settings">连接设置</RouterLink></div>
    </div>
    <p v-if="state.notice" class="workbench-notice" role="status">{{ state.notice }}</p>

    <div class="workbench-body">
      <aside v-if="historyVisible" class="workbench-rail" aria-label="工作台会话">
        <WorkbenchHistory v-model:filter="historyFilter" :bases="libraryOptions" :state="state" :controller="workbench" :closable="false" @select="selectSession" />
      </aside>
      <div class="workbench-conversation" :class="{ 'is-empty': emptyConversation }">
        <div v-if="emptyConversation" class="workbench-welcome">
          <img src="/skerry-icon-64.png" class="workbench-welcome-icon" width="42" height="42" alt="" />
          <h2 v-if="state.sending" role="status">正在提交到工作台…</h2><h2 v-else>今天想探索什么？</h2>
        </div>
        <div v-show="!emptyConversation" ref="scrollRoot" class="workbench-message-scroll" @scroll="rememberScroll">
          <div v-if="!emptyConversation" class="workbench-transcript">
            <div v-if="state.hasOlder" class="workbench-history-load"><el-button text :loading="state.loadingHistory" @click="loadOlder">读取更早的消息</el-button></div>
            <div v-if="state.loadingHistory && !state.messages.length" class="workbench-loading" role="status"><el-icon class="is-loading"><Loading /></el-icon><span>正在读取会话…</span></div>
            <WorkbenchMessage v-for="entry in transcript" :key="entry.key"
              :message="entry.row" :steps="entry.steps" :phase="entry.phase"
              @citation="openCitation" @artifact="openArtifact" @continue="continueWith" @file-back="fileBackToWiki" @save-memo="saveAnswerToMemo" />
            <WorkbenchInteractions :items="currentInteractions" @approval="answerApproval" @questions="answerQuestions" />
          </div>
        </div>
        <WorkbenchComposer
          ref="composer"
          v-model="draft.text"
          v-model:selected-bases="sessionBases"
          v-model:skill="draft.skill"
          v-model:files="draft.files"
          :bases="bases"
          :state="state"
          :sources-error="sourcesError"
          @send="sendMessage"
          @stop="runAction(() => workbench.stop())"
          @choose-model="chooseModel"
          @remove-queued="removeQueued"
          @reload-bases="loadBases"
        />
        <div v-if="emptyConversation" class="workbench-intents">
          <button v-for="intent in intents" :key="intent.id" type="button" class="workbench-intent" :title="intent.description" :disabled="state.sending" @click="chooseIntent(intent)">
            <el-icon><component :is="intent.icon" /></el-icon>{{ intent.title }}
          </button>
        </div>
      </div>
      <WorkbenchInspector :open="panelOpen" :docked="inspectorDocked" v-model:tab="panelTab" :artifacts="state.artifacts" :citations="state.citations" :selected-artifact="selectedArtifact" :selected-citation="selectedCitation" @clear-citation="selectedCitation = null" @close="panelOpen = false" @artifact="openArtifact" @citation="openCitation" @continue="continueWith">
        <template #sources>
          <section class="workbench-reference-picker" aria-label="会话知识库">
            <h3>会话知识库</h3><p>选择会保留在当前会话中，修改后对后续消息生效。</p>
            <el-checkbox-group v-model="sessionBases" :disabled="state.sending" class="workbench-reference-options"><el-checkbox v-for="base in bases" :key="base.id" :value="base.id"><span>{{ base.title }}</span></el-checkbox></el-checkbox-group>
            <p v-if="sourcesError" class="workbench-inline-error" role="alert">{{ sourcesError }} <button type="button" @click="loadBases">重试</button></p>
            <p v-else-if="!bases.length" class="workbench-empty-note">{{ loadingBases ? '正在读取知识库…' : '还没有可用的知识库。可以先在书籍知识库中初始化资料。' }}<RouterLink v-if="!loadingBases" to="/knowledge">前往知识库</RouterLink></p>
          </section>
        </template>
      </WorkbenchInspector>
    </div>
    <KnowledgeDialog :open="archiveOpen" title="历史成果" @close="closeArchive">
      <KnowledgeTasks />
    </KnowledgeDialog>
    <MotionDrawer v-model="historyOpen" direction="left" aria-label="工作台会话">
      <WorkbenchHistory v-model:filter="historyFilter" :bases="libraryOptions" :state="state" :controller="workbench" @select="selectSession" @new-session="newConversation" @close="historyOpen = false" />
    </MotionDrawer>
  </section>
</template>

<script setup lang="ts">
import { computed, defineAsyncComponent, markRaw, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElCheckbox, ElCheckboxGroup } from 'element-plus'
import { ChatDotRound, Clock, Collection, Document, Expand, Files, Fold, Loading, Monitor, Plus, Search } from '@element-plus/icons-vue'
import { listBookKnowledgeBases } from '@/api/knowledge'
import { createMemo } from '@/api'
import { ElMessage } from 'element-plus'
import KnowledgeDialog from '@/components/knowledge/KnowledgeDialog.vue'
import { usePhoneViewport } from '@/composables/usePhoneViewport'
import MotionDrawer from '@/components/motion/MotionDrawer.vue'
import { conversationRows } from '@/components/workbench/transcript'
import { currentActivity } from '@/components/workbench/activity'
import WorkbenchComposer from '@/components/workbench/WorkbenchComposer.vue'
import WorkbenchHistory from '@/components/workbench/WorkbenchHistory.vue'
import WorkbenchInteractions from '@/components/workbench/WorkbenchInteractions.vue'
import WorkbenchMessage from '@/components/workbench/WorkbenchMessage.vue'
import WorkbenchInspector from '@/components/workbench/WorkbenchInspector.vue'
import { useWorkbench } from '@/services/dsh/workbench'
import { matchesLibrary } from '@/services/dsh/libraries'
import type { QuestionAnswer, WorkbenchArtifact, WorkbenchCitation } from '@/services/dsh/types'
import '@/components/workbench/workbench.css'

const props = defineProps<{ active: boolean }>()
const route = useRoute()
const router = useRouter()
const KnowledgeTasks = defineAsyncComponent(() => import('./KnowledgeTasks.vue'))
const archiveOpen = computed(() => props.active && route.query.panel === 'history')
function showArchive() {
  panelOpen.value = false
  void router.push({ path: '/knowledge/agent', query: { panel: 'history' } })
}
function closeArchive() { void router.replace('/knowledge/agent') }
const historyFilter = ref('')
const libraryOptions = ref<Array<{ id: string; title: string }>>([])
const workbench = useWorkbench()
const state = workbench.state
const bases = ref<Array<{ id: string; title: string }>>([])
const sourcesError = ref('')
const loadingBases = ref(false)
const reconnecting = ref(false)
const actionError = ref('')
const { width } = usePhoneViewport()
const inspectorDocked = computed(() => width.value > 1180)
const panelOpen = ref(false)
const panelTab = ref<'sources' | 'artifacts'>('sources')
const historyOpen = ref(false)
const historyVisible = ref(true)
const selectedCitation = ref<WorkbenchCitation | null>(null)
const selectedArtifact = ref<WorkbenchArtifact | null>(null)
const scrollRoot = ref<HTMLElement | null>(null)
const composer = ref<InstanceType<typeof WorkbenchComposer> | null>(null)
let basesRequest = 0
let autoFollow = true
let pendingRestore: number | undefined
const scrollPositions = new Map<string, number>()
interface Draft { text: string; bases: string[]; skill: string; files: File[] }
const drafts = reactive(new Map<string, Draft>())
const keyOf = (id: string | null) => id ?? 'unsent'
function draftFor(id: string | null): Draft {
  const key = keyOf(id)
  let value = drafts.get(key)
  if (!value) { drafts.set(key, { text: '', bases: [], skill: '', files: [] }); value = drafts.get(key)! }
  return value
}
const draft = computed(() => draftFor(state.sessionId))
const sessionBases = computed({
  get: () => state.sessionId
    ? state.sessions.find(session => session.id === state.sessionId)?.baseIds ?? []
    : draft.value.bases,
  set: (ids: string[]) => {
    if (state.sessionId) workbench.bindBases(ids)
    else draft.value.bases = ids
  },
})
let creatingDraft: Draft | null = null
// The native controller owns request scope, including its active child sessions.
const currentInteractions = computed(() => state.interactions)
const activity = computed(() => props.active ? currentActivity(state) : null)
const emptyConversation = computed(() => !state.messages.length && !state.loadingHistory && !state.running && !currentInteractions.value.length)
const transcript = computed(() => conversationRows(state.messages, activity.value))
const intents = [
  { id: 'question', title: '问资料', description: '先查主题目录，再核对原文细节', skill: 'skerry-knowledge', icon: markRaw(Search), text: '请优先结合选定知识库的主题目录与原文，直接回答我的问题并保留可定位的来源：' },
  { id: 'research', title: '做研究', description: '多视角并行取证、反证审校、成稿交付', skill: 'skerry-research', icon: markRaw(Collection), text: '请围绕选定资料深度研究这个问题，从多视角并行取证并核对反例与代价，在工作区交付可追溯的完整报告：' },
  { id: 'ingest', title: '整理知识', description: '分档编译互联主题，脚本校验打包', skill: 'skerry-ingest', icon: markRaw(Document), text: '请检查选定知识库的全部来源与版本，按体量分档编译跨章节互联主题，运行脚本核对覆盖率并打包供我审核的 Wiki 草稿。' },
  { id: 'presentation', title: '做演示', description: '金字塔故事板、多版式编译与视觉自检', skill: 'skerry-presentation', icon: markRaw(Monitor), text: '请基于选定资料制作一份原生可编辑的演示文稿：先拟定结论式标题故事板，按内容选用不同版式编译 PPTX，再运行几何与视觉接触表自检并修清排版问题：' },
]
async function runAction(action: () => Promise<void>) {
  actionError.value = ''
  try { await action() } catch (failure) { actionError.value = failure instanceof Error ? failure.message : '操作未完成，请重试。' }
}
async function loadBases() {
  const request = ++basesRequest
  loadingBases.value = true
  sourcesError.value = ''
  try {
    const response = await listBookKnowledgeBases()
    if (response.status !== 'success' || !response.result) throw new Error(response.error?.message || '无法读取知识库')
    if (request !== basesRequest) return
    const books = response.result.items.flatMap(card => card.knowledge_base ? [{
      id: card.knowledge_base.id, title: card.knowledge_base.book_name || card.book.name,
      active: card.knowledge_base.lifecycle === 'active',
    }] : [])
    libraryOptions.value = books
    bases.value = books.filter(book => book.active)
  } catch (failure) { if (request === basesRequest) sourcesError.value = (failure as Error).message }
  finally { if (request === basesRequest) loadingBases.value = false }
}
function chooseIntent(intent: typeof intents[number]) {
  draft.value.text = intent.text
  if (state.skills.some(skill => skill.name === intent.skill)) draft.value.skill = intent.skill
  void nextTick(() => composer.value?.focus())
}
async function sendMessage() {
  const submitted = draft.value
  const text = submitted.text
  const files = submitted.files
  const selected = sessionBases.value.map(id => bases.value.find(base => base.id === id))
  if (selected.some(base => !base)) { actionError.value = '所选参考资料已不可用，请重新选择。'; return }
  actionError.value = ''
  if (!state.sessionId) creatingDraft = submitted
  autoFollow = true
  try {
    await workbench.send({ text, bases: selected as Array<{ id: string; title: string }>, skill: submitted.skill || undefined, files: [...files], onAccepted: () => { if (submitted.text === text) submitted.text = ''; if (submitted.files === files) submitted.files = [] } })
    if (submitted.text === text) submitted.text = ''
    if (submitted.files === files) submitted.files = []
  } catch (failure) { actionError.value = failure instanceof Error ? failure.message : '消息未能提交，草稿已保留。' }
  finally { if (creatingDraft === submitted) creatingDraft = null }
}
async function selectSession(id: string) {
  await runAction(async () => { await workbench.selectSession(id); historyOpen.value = false })
}
function newConversation() {
  if (state.sending) return
  workbench.newSession()
  const filter = historyFilter.value
  if (filter === 'unbound') draft.value.bases = []
  else if (bases.value.some(book => book.id === filter)) draft.value.bases = [filter]
  panelOpen.value = false
  historyOpen.value = false
  actionError.value = ''
  void nextTick(() => composer.value?.focus())
}
async function reconnect() { reconnecting.value = true; try { await runAction(() => workbench.reconnect()) } finally { reconnecting.value = false } }
function chooseModel(id: string) { void runAction(() => workbench.chooseModel(id)) }
function removeQueued(id: string) { void runAction(() => workbench.removeQueued(id)) }
function answerApproval(id: string, optionId: string) { void runAction(() => workbench.answerApproval(id, optionId)) }
function answerQuestions(id: string, answers: QuestionAnswer[]) { void runAction(() => workbench.answerQuestions(id, answers)) }
function openCitation(citation: WorkbenchCitation) { selectedCitation.value = citation; panelTab.value = 'sources'; panelOpen.value = true }
function openArtifact(artifact: WorkbenchArtifact) { selectedArtifact.value = artifact; panelTab.value = 'artifacts'; panelOpen.value = true }
function continueWith(text: string) { if (!draft.value.text.trim() && text.trim()) draft.value.text = text; if (!inspectorDocked.value) panelOpen.value = false; void nextTick(() => composer.value?.focus()) }
function fileBackToWiki() {
  draft.value.text = '请将本轮已核实的结论与原文来源整理为可审核的 Wiki 草稿（新建或修订已有主题页），补充交叉关联并用脚本打包为可导入的 JSON，保留人工审核与发布。'
  if (state.skills.some(skill => skill.name === 'skerry-ingest')) draft.value.skill = 'skerry-ingest'
  if (!inspectorDocked.value) panelOpen.value = false
  void nextTick(() => composer.value?.focus())
}
async function saveAnswerToMemo(message: { text: string }) {
  const text = message.text.trim()
  if (!text) return
  const title = state.title ? `**${state.title}**\n\n` : ''
  try {
    await createMemo(`${title}${text.slice(0, 4000)}`, undefined, ['工作台沉淀'])
    ElMessage.success('已存为时光机小记')
    window.dispatchEvent(new CustomEvent('skerry-memo-created'))
  } catch {
    ElMessage.error('保存小记失败，请检查本地服务')
  }
}
function rememberScroll() { const root = scrollRoot.value; if (root) autoFollow = root.scrollHeight - root.scrollTop - root.clientHeight < 96 }
async function loadOlder() {
  const root = scrollRoot.value
  const sessionId = state.sessionId
  const height = root?.scrollHeight ?? 0
  const top = root?.scrollTop ?? 0
  autoFollow = false
  await runAction(() => workbench.loadOlder())
  await nextTick()
  if (root && state.sessionId === sessionId) root.scrollTop = top + root.scrollHeight - height
}
watch(() => state.sessionId, (next, previous) => {
  if (scrollRoot.value) scrollPositions.set(keyOf(previous), scrollRoot.value.scrollTop)
  if (previous === null && next && creatingDraft && !drafts.has(next)) { drafts.set(next, creatingDraft); drafts.set('unsent', { text: '', bases: [], skill: '', files: [] }) }
  if (next && state.sending && !matchesLibrary(sessionBases.value, historyFilter.value)) historyFilter.value = ''
  selectedCitation.value = null
  selectedArtifact.value = null
  if (next === null) panelOpen.value = false
  pendingRestore = scrollPositions.get(keyOf(next))
  autoFollow = pendingRestore === undefined
}, { flush: 'sync' })
watch(() => [state.messages.length, state.messages[state.messages.length - 1]?.text, state.messages[state.messages.length - 1]?.streaming, state.running, currentInteractions.value.length, activity.value?.phase], async () => {
  await nextTick()
  const root = scrollRoot.value
  if (!root || !props.active) return
  if (pendingRestore !== undefined && !state.loadingHistory) { root.scrollTop = pendingRestore; pendingRestore = undefined }
  else if (autoFollow) root.scrollTop = root.scrollHeight
})
// A reader deep link or Home quick-ask pre-fills a fresh draft, never auto-submitting.
watch(() => props.active && !archiveOpen.value && (route.query.base || route.query.prompt), () => {
  const id = typeof route.query.base === 'string' ? route.query.base : ''
  const promptText = typeof route.query.prompt === 'string' ? route.query.prompt : ''
  if ((!id && !promptText) || state.sending) return
  workbench.newSession()
  if (id) draft.value.bases = [id]
  if (promptText) draft.value.text = promptText
  void router.replace('/knowledge/agent')
  void nextTick(() => composer.value?.focus())
}, { immediate: true })
watch(() => props.active, active => {
  if (!active) { historyOpen.value = false; panelOpen.value = false; return }
  void runAction(() => workbench.connect())
  void loadBases()
}, { immediate: true })
function confirmLeaving(event: BeforeUnloadEvent) {
  const hasDraft = [...drafts.values()].some(draft => draft.text.trim() || draft.files.length)
  if (!state.sending && !state.interactions.length && !hasDraft) return
  event.preventDefault(); event.returnValue = ''
}
let scrollResize: ResizeObserver | undefined
onMounted(() => {
  window.addEventListener('beforeunload', confirmLeaving)
  scrollResize = new ResizeObserver(() => { const root = scrollRoot.value; if (root && props.active && autoFollow) root.scrollTop = root.scrollHeight })
  if (scrollRoot.value) scrollResize.observe(scrollRoot.value)
})
onBeforeUnmount(() => { ++basesRequest; scrollResize?.disconnect(); window.removeEventListener('beforeunload', confirmLeaving) })
</script>
