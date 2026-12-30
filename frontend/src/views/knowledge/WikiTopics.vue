<template>
  <div class="wiki-topics">
    <div class="topic-toolbar knowledge-toolbar"><el-select v-model="baseId" class="knowledge-select is-responsive" aria-label="选择书籍" placeholder="选择一本书" :disabled="working || editingMarkdown !== null || !!importText" @change="changeBook"><el-option v-for="book in books" :key="book.id" :label="book.book_name" :value="book.id" /></el-select><div class="topic-actions"><el-button type="primary" :disabled="!canCompile || compiling || working || syncing || editingMarkdown !== null || !!importText" @click="emit('compile', baseId)">编译知识库</el-button><el-button :disabled="!canCompile || compiling || working || syncing || editingMarkdown !== null || !!importText || !pages.length" @click="emit('lint', baseId)">知识体检</el-button><el-button v-if="pendingDrafts.length" type="success" plain :loading="working" :disabled="!writable || editingMarkdown !== null" @click="publishAllDrafts">批量发布草稿（{{ pendingDrafts.length }}）</el-button><el-button :disabled="!writable || working" @click="importVisible = !importVisible">导入草稿</el-button><el-button :disabled="!writable" :loading="syncing" @click="syncSources">同步来源索引</el-button></div></div>
    <p v-if="error" class="topic-alert" role="alert">{{ error }}</p>
    <p v-if="notice" class="topic-note" role="status">{{ notice }}</p>
    <p v-if="loading" role="status">正在读取知识库…</p>
    <form v-if="importVisible" class="topic-import knowledge-surface" data-glass="card" @submit.prevent="importDraft">
      <h2>导入待审核知识草稿（支持单页或批量变更包）</h2><p>在工作台生成 <code>import-bundle.json</code>（批量含关联与导览）或单页 JSON 后，由你显式导入。服务将核对来源版本、原文摘录或偏移范围与当前主题版本；导入只形成待审核草稿。</p><label for="draft-json">JSON 变更包</label><el-input id="draft-json" v-model="importText" type="textarea" :rows="10" aria-label="JSON 变更包" placeholder='单页：{"title":"主题","markdown":"… [S1]","sources":[{"document_id":"…","span_id":"…","version_id":"…","quote":"原文摘录"}]} 或批量：{"overview":"…","pages":[...]}' /><div class="topic-actions"><el-button :disabled="working" @click="draftFileInput?.click()">选择 JSON 草稿 / 变更包文件</el-button><small v-if="importSummary">{{ importSummary }}</small></div><input ref="draftFileInput" hidden type="file" accept=".json,application/json" aria-label="选择 JSON 草稿文件" :disabled="working" @change="readDraftFile" /><small>单页支持 1–24 项来源（可用 quote 原文摘录自动定位，无需手算偏移）及 links 主题关联；批量包最多 60 篇。</small><div class="topic-actions"><el-button native-type="submit" type="primary" :loading="working" :disabled="!writable || !importText.trim()">校验并创建审核草稿</el-button><el-button :disabled="working" @click="importVisible = false">关闭</el-button></div>
    </form>
    <div v-if="baseId" class="topic-layout">
      <aside class="topic-directory knowledge-surface" data-glass="structural">
        <button
          class="topic-text-link directory-home" type="button" :aria-current="!selected ? 'page' : undefined"
          :disabled="editingMarkdown !== null || working" @click="showOverview"
        >全书导览</button>
        <details class="directory-group" open>
          <summary>主题目录（{{ orderedPages.length }}）</summary>
          <p v-if="!orderedPages.length" class="topic-note">暂无主题。点击「编译知识库」生成草稿，再导入审核。</p>
          <button
            v-for="(page, idx) in orderedPages" :key="page.id" class="directory-row topic-directory-item" type="button"
            :aria-current="selected?.page.id === page.id ? 'page' : undefined"
            :disabled="reading || working || editingMarkdown !== null" @click="openPage(page.id)"
          >
            <span class="dir-item-title">
              <span class="dir-item-num">{{ idx + 1 }}.</span>
              <strong>{{ page.title }}</strong>
            </span>
            <small v-if="page.has_draft || page.needs_review || !page.has_publication" class="dir-item-badge" :class="{ 'is-warning': page.has_draft || page.needs_review }">
              {{ page.has_draft ? '待审核草稿' : !page.has_publication ? '无正文' : '' }}{{ page.needs_review ? (page.has_draft ? ' · 来源待复核' : '来源待复核') : '' }}
            </small>
          </button>
        </details>
        <details class="directory-group source-directory">
          <summary>已索引来源（{{ sources.length }}）</summary>
          <p v-for="source in sources" :key="source.id" class="directory-row">
            <strong>{{ source.title }}</strong>
            <code>{{ source.relative_path }}</code>
            <small>{{ source.span_count }} 段 · {{ source.current_version_id }}</small>
          </p>
        </details>
      </aside>
      <article v-if="selected" ref="readingPane" tabindex="-1" class="topic-content knowledge-surface" data-glass="card" aria-label="主题正文">
        <header class="topic-article-head">
          <h2>{{ selected.page.title }}</h2>
          <div class="topic-actions">
            <el-select :model-value="shown?.id" class="knowledge-select topic-version-select" aria-label="阅读版本" :disabled="working || editingMarkdown !== null" @change="showRevision">
              <el-option v-for="version in selected.revisions" :key="version.id" :value="version.id" :label="`${version.published_at ? '已发布' : '草稿'} · ${dateLabel(version.created_at)}`" />
            </el-select>
            <el-button v-if="shown && editingMarkdown === null" :disabled="!writable || working" @click="editingMarkdown = shown.markdown">编辑为草稿</el-button>
            <el-button v-if="selected.draft && shown?.id === selected.draft.id" type="primary" :loading="working" :disabled="!writable || editingMarkdown !== null" @click="publish">审核通过并发布</el-button>
          </div>
        </header>
        <p v-if="selected.page.needs_review" class="topic-alert" role="status">引用的原文已变化，请复核后发布修订。</p><p v-if="selected.page.last_error" class="topic-alert">历史记录：{{ selected.page.last_error }}</p>
        <form v-if="editingMarkdown !== null" class="topic-form" @submit.prevent="saveMarkdown"><label>Markdown 正文<el-input v-model="editingMarkdown" type="textarea" :rows="16" maxlength="12000" :disabled="working" /></label><div class="topic-actions"><el-button native-type="submit" type="primary" :loading="working" :disabled="!editingMarkdown.trim()">保存审核草稿</el-button><el-button :disabled="working" @click="editingMarkdown = null">取消编辑</el-button></div></form>
        <KnowledgeAnswerMarkdown v-else-if="shown" :content="shown.markdown" :evidence-count="shown.evidence_count" @citation="viewCitation" /><p v-else class="topic-note">此主题没有可阅读的版本。</p>
        <section v-if="shown?.links.length" class="topic-links"><h3>延伸阅读</h3><div v-for="link in shown.links" :key="link.page_id"><button type="button" class="topic-text-link" @click="openPage(link.page_id)">{{ link.title }}</button><p>{{ link.reason }}</p></div></section><section v-if="selected.backlinks.length" class="topic-links"><h3>关联到本页的主题</h3><button v-for="link in selected.backlinks" :key="link.page_id" type="button" class="topic-text-link" @click="openPage(link.page_id)">{{ link.title }}</button></section>
        <section v-if="selected.questions.length" class="topic-links"><h3>待验证问题</h3><div v-for="question in selected.questions" :key="question.id"><p>{{ question.question }}</p><small v-if="question.resolved_at">已解决</small><el-button v-else text :disabled="!writable || working" @click="resolveQuestion(question.id)">标为已解决</el-button></div></section>
      </article>
      <article v-else class="topic-content knowledge-surface" data-glass="card" aria-label="全书导览"><h2>全书导览</h2><p v-if="index?.overview" class="wiki-overview-lead">{{ index.overview }}</p><ol class="wiki-index"><li v-for="page in index?.pages" :key="page.page_id"><button class="topic-text-link" type="button" @click="openPage(page.page_id)">{{ page.title }}</button><small v-if="page.needs_review"> · 来源待复核</small><p class="wiki-index-summary">{{ cleanSummary(page.summary || page.scope) }}</p></li></ol><details v-if="index?.issues.length"><summary>结构检查（{{ index.issues.length }}）</summary><p v-for="(issue, position) in index.issues" :key="position"><button class="topic-text-link" type="button" @click="openPage(issue.page_id)">{{ pageTitle(issue.page_id) }}</button> · {{ issue.detail }}</p></details><WikiTopicReview :base-id="baseId" :revision-key="index?.publications[0]?.revision_id ?? ''" @open-page="openPage" /><details v-if="index?.publications.length || index?.builds.length"><summary>历史维护记录</summary><p v-for="release in index.publications" :key="release.revision_id">{{ dateLabel(release.published_at) }} · 发布 <button class="topic-text-link" type="button" @click="openPage(release.page_id)">{{ release.title }}</button></p><p v-for="build in index.builds" :key="build.attempt_id">{{ dateLabel(build.recorded_at) }} · 历史编译 {{ build.status }} · {{ build.written_pages }}/{{ build.planned_pages }} 篇</p></details></article>
    </div>
    <KnowledgeCitationPreview v-model="citationVisible" :entry="null" :run-id="shown?.run_id" :source-index="citationIndex" />
  </div>
</template>
<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate, useRoute, useRouter } from 'vue-router'
import { listBookKnowledgeBases, syncBookKnowledgeBase, type KnowledgeBaseSummary } from '@/api/knowledge'
import { editTopicMarkdown, getTopicPage, getTopicRevision, getTopicWikiIndex, importTopicDraft, importTopicDraftBatch, listTopicPages, listTopicSources, publishTopicDrafts, publishTopicPage, resolveTopicQuestion, topicErrorMessage, type TopicPage, type TopicPageSummary, type TopicRevision, type TopicSourceDocument, type TopicWikiIndex } from '@/api/wikiTopics'
import { parseTopicImportPayload } from '@/utils/topicDraftImport'
defineProps<{ compiling: boolean }>()
const emit = defineEmits<{ compile: [id: string]; lint: [id: string] }>()
import KnowledgeAnswerMarkdown from '@/components/knowledge/KnowledgeAnswerMarkdown.vue'
import KnowledgeCitationPreview from '@/components/knowledge/KnowledgeCitationPreview.vue'
import WikiTopicReview from '@/components/knowledge/WikiTopicReview.vue'
const draftFileInput = ref<HTMLInputElement | null>(null)
const route = useRoute(); const router = useRouter()
const books = ref<KnowledgeBaseSummary[]>([]); const baseId = ref(''); const pages = ref<TopicPageSummary[]>([]); const sources = ref<TopicSourceDocument[]>([]); const index = ref<TopicWikiIndex | null>(null); const selected = ref<TopicPage | null>(null); const shown = ref<TopicRevision | null>(null)
const loading = ref(false); const reading = ref(false); const working = ref(false); const syncing = ref(false); const error = ref(''); const notice = ref(''); const editingMarkdown = ref<string | null>(null); const importVisible = ref(false); const importText = ref(''); const citationVisible = ref(false); const citationIndex = ref(0); const readingPane = ref<HTMLElement | null>(null)
const writable = computed(() => books.value.find(book => book.id === baseId.value)?.lifecycle === 'active')
const pendingDrafts = computed(() => pages.value.filter(page => page.has_draft && page.draft_revision_id))
const orderedPages = computed(() => {
  const indexIds = index.value?.pages?.map(p => p.page_id) ?? []
  if (!indexIds.length) return pages.value
  const rank = new Map(indexIds.map((id, i) => [id, i]))
  return pages.value.slice().sort((a, b) => {
    const ra = rank.has(a.id) ? rank.get(a.id)! : 9999
    const rb = rank.has(b.id) ? rank.get(b.id)! : 9999
    return ra - rb || a.title.localeCompare(b.title, 'zh-CN')
  })
})
const importSummary = computed(() => {
  const raw = importText.value.trim()
  if (!raw) return ''
  try {
    const parsed = parseTopicImportPayload(raw)
    return parsed.kind === 'batch'
      ? `已识别批量变更包（${parsed.batch.pages.length} 篇主题${parsed.batch.overview ? ' + 全书导览' : ''}）`
      : `已识别单页草稿：《${parsed.draft.title}》`
  } catch { return '' }
})
let generation = 0; let pageGeneration = 0
const dateLabel = (value: string) => new Date(value).toLocaleString('zh-CN')
const pageTitle = (id: string) => pages.value.find(page => page.id === id)?.title || id
function cleanSummary(raw?: string | null): string {
  const text = (raw || '').trim()
  if (!text) return ''
  // If backend pre-truncated text mid-sentence without terminal punctuation, close it cleanly with an ellipsis.
  if (/[。！？.!?…」』)"]$/.test(text)) return text
  return `${text.replace(/[,，、:：;；\-\s]+$/, '')}…`
}
const canCompile = computed(() => writable.value && books.value.some(book => book.id === baseId.value && book.source_available))
async function refresh() { const book = baseId.value; const request = ++generation; try { const result = await Promise.all([listTopicPages(book), listTopicSources(book), getTopicWikiIndex(book)]); if (request !== generation) return; [pages.value, sources.value, index.value] = result } catch (failure) { if (request === generation) error.value = topicErrorMessage(failure) } }
function showOverview() {
  ++pageGeneration
  reading.value = false
  selected.value = null
  void router.replace({ path: `/knowledge/wiki/${baseId.value}` })
}
async function changeBook() { ++pageGeneration; reading.value = false; selected.value = null; shown.value = null; editingMarkdown.value = null; error.value = ''; loading.value = true; await router.replace({ path: `/knowledge/wiki/${baseId.value}` }); await refresh(); loading.value = false }
async function openPage(id: string) { if (editingMarkdown.value !== null || working.value) return; const request = ++pageGeneration; const book = baseId.value; reading.value = true; error.value = ''; try { const page = await getTopicPage(book, id); if (request !== pageGeneration || book !== baseId.value) return; selected.value = page; shown.value = page.draft || page.published; await router.replace({ path: `/knowledge/wiki/${book}`, query: { page: id } }); await nextTick(); if (request !== pageGeneration) return; if (readingPane.value) readingPane.value.scrollTop = 0; readingPane.value?.focus({ preventScroll: true }); readingPane.value?.scrollIntoView({ behavior: 'smooth', block: 'start' }) } catch (failure) { if (request === pageGeneration) error.value = topicErrorMessage(failure) } finally { if (request === pageGeneration) reading.value = false } }
async function showRevision(id: string) { if (!selected.value) return; const request = ++pageGeneration; const book = baseId.value; reading.value = true; try { const revision = await getTopicRevision(book, selected.value.page.id, id); if (request === pageGeneration && book === baseId.value) shown.value = revision } catch (failure) { if (request === pageGeneration) error.value = topicErrorMessage(failure) } finally { if (request === pageGeneration) reading.value = false } }
async function maintain(action: () => Promise<TopicPage>) { working.value = true; error.value = ''; try { selected.value = await action(); shown.value = selected.value.draft || selected.value.published; editingMarkdown.value = null; await refresh() } catch (failure) { error.value = topicErrorMessage(failure) } finally { working.value = false } }
async function saveMarkdown() { const page = selected.value; const revision = shown.value; const text = editingMarkdown.value; if (!writable.value || !page || !revision || text === null) return; await maintain(() => editTopicMarkdown(baseId.value, page.page.id, revision.id, text)) }
async function publish() { const page = selected.value; if (!writable.value || !page?.draft) return; await maintain(() => publishTopicPage(baseId.value, page.page.id, page.draft!.id)) }
async function resolveQuestion(id: string) { if (!writable.value || !selected.value) return; const page = selected.value.page.id; await maintain(() => resolveTopicQuestion(baseId.value, page, id)) }
async function syncSources() { if (!writable.value) return; syncing.value = true; error.value = ''; try { const response = await syncBookKnowledgeBase(baseId.value); if (response.status !== 'success') throw new Error(response.error?.message || '来源同步失败'); await refresh() } catch (failure) { error.value = topicErrorMessage(failure) } finally { syncing.value = false } }
async function importDraft() {
  if (!writable.value) return
  notice.value = ''
  try {
    const parsed = parseTopicImportPayload(importText.value)
    if (parsed.kind === 'batch') {
      working.value = true; error.value = ''
      try {
        const result = await importTopicDraftBatch(baseId.value, parsed.batch)
        if (result.pages[0]) { selected.value = result.pages[0]; shown.value = result.pages[0].draft || result.pages[0].published }
        await refresh()
        importVisible.value = false; importText.value = ''
        notice.value = `已成功导入 ${result.imported} 篇待审核草稿，请审阅后发布。`
      } finally { working.value = false }
    } else {
      await maintain(() => importTopicDraft(baseId.value, parsed.draft))
      if (!error.value) { importVisible.value = false; importText.value = ''; notice.value = '已导入待审核草稿。' }
    }
  } catch (failure) { error.value = topicErrorMessage(failure) }
}
async function publishAllDrafts() {
  const targets = pendingDrafts.value.map(page => ({ page_id: page.id, revision_id: page.draft_revision_id! }))
  if (!writable.value || !targets.length) return
  if (!window.confirm(`确认批量发布全部 ${targets.length} 篇待审核草稿？发布后将更新已发布 Wiki 与检索索引。`)) return
  working.value = true; error.value = ''; notice.value = ''
  try {
    const count = await publishTopicDrafts(baseId.value, targets)
    await refresh()
    if (selected.value) selected.value = await getTopicPage(baseId.value, selected.value.page.id)
    if (selected.value) shown.value = selected.value.draft || selected.value.published
    notice.value = `已发布 ${count} 篇主题页。`
  } catch (failure) { error.value = topicErrorMessage(failure) } finally { working.value = false }
}
async function readDraftFile(event: Event) { const input = event.target as HTMLInputElement; const file = input.files?.[0]; input.value = ''; if (!file) return; if (file.size > 4_000_000) { error.value = '草稿文件超过 4 MB'; return }; try { importText.value = await file.text() } catch { error.value = '无法读取草稿文件' } }
function viewCitation(index: number) { citationIndex.value = index; citationVisible.value = true }
function canClose() {
  return !working.value && ((editingMarkdown.value === null && !importText.value) || window.confirm('关闭会丢弃尚未保存的草稿，确定关闭吗？'))
}
onBeforeRouteLeave(canClose)
onBeforeRouteUpdate(to => to.query.panel === 'wiki' || canClose())
onMounted(async () => { loading.value = true; try { const response = await listBookKnowledgeBases(); if (response.status !== 'success' || !response.result) throw new Error(response.error?.message || '知识库读取失败'); books.value = response.result.items.flatMap(card => card.knowledge_base ? [card.knowledge_base] : []); const requestedBase = (typeof route.params.baseId === 'string' && route.params.baseId) ? route.params.baseId : (typeof route.query.base === 'string' ? route.query.base : ''); baseId.value = requestedBase ? books.value.find(book => book.id === requestedBase)?.id ?? '' : books.value[0]?.id ?? ''; if (!baseId.value) error.value = '没有可打开的知识库。'; if (baseId.value) { await refresh(); if (typeof route.query.page === 'string') await openPage(route.query.page) } } catch (failure) { error.value = topicErrorMessage(failure) } finally { loading.value = false } })
onBeforeUnmount(() => { ++generation; ++pageGeneration })
</script>
<style scoped>
.topic-toolbar,.topic-actions { display:flex; align-items:center; flex-wrap:wrap; gap:8px; }.topic-toolbar { justify-content:space-between; margin-bottom:16px; }.topic-actions .el-button { margin:0; }.topic-alert { color:var(--el-color-danger); overflow-wrap:anywhere; margin:12px 0; }.topic-note { font-size:13px; color:var(--text-muted); }.topic-layout { display:grid; grid-template-columns:250px minmax(0, 1fr); gap:18px; }.topic-directory,.topic-content,.topic-import { padding:20px; min-width:0; display:grid; grid-template-columns:minmax(0, 1fr); align-content:start; gap:15px; }.topic-import { margin-bottom:18px; }.topic-content h2,.topic-import h2 { font-size:18px; }
.topic-directory { gap:8px; grid-template-columns:minmax(0, 1fr); }
.directory-group summary { font-size:14px; font-weight:600; line-height:1.5; padding:7px 0; cursor:pointer; }
.directory-group summary::marker { color:var(--text-muted); }
.directory-group + .directory-group { border-top:1px solid var(--border-subtle); padding-top:8px; }
.directory-row {
  display:grid; grid-template-columns:minmax(0, 1fr); gap:4px; width:100%; margin:0; padding:8px 0;
  text-align:left; font:inherit; font-size:13px; line-height:1.5; color:inherit; overflow-wrap:anywhere;
}
.directory-row strong { font-weight:600; }
.directory-row small,.topic-import small { color:var(--text-muted); font-size:12px; }
.directory-row code { font-size:11px; }
.topic-directory-item { background:none; border:0; cursor:pointer; }
.topic-directory-item:hover:not(:disabled),.topic-directory-item[aria-current] strong { color:var(--accent); }
.topic-directory-item[aria-current] { box-shadow:inset 2px 0 var(--accent); padding-left:8px; }
.topic-directory-item:disabled { cursor:default; }
.dir-item-title { display:flex; align-items:baseline; gap:6px; min-width:0; }
.dir-item-num { flex:none; font-size:11.5px; color:var(--text-faint); font-variant-numeric:tabular-nums; }
.dir-item-badge { display:inline-block; margin-top:2px; padding:1px 7px; border-radius:999px; background:var(--surface-subtle); font-size:11px; }
.dir-item-badge.is-warning { background:color-mix(in srgb, var(--warning) 12%, transparent); color:var(--warning); }
.topic-article-head { align-items:center; padding-bottom:14px; border-bottom:1px solid var(--border-faint); }
.topic-version-select { width:220px; max-width:100%; }
.wiki-overview-lead { color:var(--text-secondary); line-height:1.75; }
.wiki-index-summary {
  margin-top:4px; color:var(--text-muted); font-size:13.5px; line-height:1.65;
  display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:3; overflow:hidden;
}
.topic-text-link { border:0; background:transparent; color:var(--accent); font:inherit; cursor:pointer; text-align:left; padding:5px 0; min-height:36px; }.topic-versions,.topic-form { display:grid; gap:12px; }.topic-form label { display:grid; gap:8px; }.topic-content header { display:flex; justify-content:space-between; gap:12px; flex-wrap:wrap; }.wiki-index { padding-left:22px; display:grid; gap:12px; }.topic-links { display:grid; gap:12px; }.topic-links h3 { font-size:15px; }
@media(min-width:901px) {
  .wiki-topics:not(:has(.topic-import)) { display:flex; flex-direction:column; height:100%; }
  .topic-layout { min-height:0; flex:1; }
  .topic-directory,.topic-content { min-height:0; overflow:auto; }
  .topic-content > * { width:100%; max-width:900px; margin-inline:auto; }
}
@media(min-width:1680px) {
  .topic-layout { grid-template-columns:288px minmax(0, 1fr); gap:22px; }
  .topic-content { padding:28px 36px; }
}
@media(max-width:900px) { .topic-layout { grid-template-columns:minmax(0, 1fr); }.topic-directory { max-height:360px; overflow:auto; } }
@media(max-width:768px) { .topic-content,.topic-directory,.topic-import { padding:14px; }.topic-toolbar .el-select { width:100%; }.topic-text-link,.directory-group summary { min-height:44px; } }
</style>
