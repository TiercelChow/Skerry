<template>
  <component
    :is="docked ? 'aside' : MotionDrawer" v-if="!docked || open"
    v-bind="docked ? { class: 'inspector-dock' } : { modelValue: open, direction: 'right' }"
    aria-label="资料与成果" @update:model-value="!$event && emit('close')"
  >
    <div class="workbench-inspector" @keydown.esc.stop="emit('close')">
      <header class="inspector-heading">
        <h2>资料与成果</h2>
        <UiAction :icon="Close" label="关闭资料与成果面板" @click="emit('close')" />
      </header>
      <nav ref="tabsRef" class="inspector-tabs" aria-label="资料与成果分区">
        <span class="inspector-tab-indicator sliding-indicator" aria-hidden="true" :style="tabIndicatorStyle"></span>
        <button type="button" :class="{ active: tab === 'sources' }" :aria-pressed="tab === 'sources'" @click="emit('update:tab', 'sources')">资料与引用<span v-if="sources.length">{{ sources.length }}</span></button>
        <button type="button" :class="{ active: tab === 'artifacts' }" :aria-pressed="tab === 'artifacts'" @click="emit('update:tab', 'artifacts')">成果文件<span v-if="artifacts.length">{{ artifacts.length }}</span></button>
      </nav>
      <div ref="inspectorBody" class="inspector-body">
        <template v-if="tab === 'sources'">
          <template v-if="selectedCitation">
            <button type="button" class="back-to-sources" @click="emit('clearCitation')">
              <el-icon aria-hidden="true"><ArrowLeft /></el-icon>全部资料与引用
            </button>
            <header class="citation-heading"><el-icon><Collection /></el-icon><h3>{{ selectedCitation.label }}</h3></header>
            <p v-if="selectedCitation.path" class="source-path">{{ selectedCitation.path }}</p>
            <dl class="citation-coordinates"><template v-if="selectedCitation.versionId"><dt>引用版本</dt><dd>{{ selectedCitation.versionId }}</dd></template><template v-if="selectedCitation.lineStart !== undefined"><dt>原文位置</dt><dd>第 {{ selectedCitation.lineStart }}<template v-if="selectedCitation.lineEnd && selectedCitation.lineEnd !== selectedCitation.lineStart">–{{ selectedCitation.lineEnd }}</template> 行</dd></template></dl>
            <div v-if="selectedCitation.text" class="citation-excerpt"><span>引用片段</span><WorkbenchMarkdown :content="selectedCitation.text" /></div>
            <p v-else class="inspector-note">此引用未附带正文片段。</p>
            <a v-if="citationHref" class="inspector-link" :href="citationHref" target="_blank" rel="noopener noreferrer"><el-icon><TopRight /></el-icon>打开当前原文</a>
            <p v-if="citationHref && selectedCitation.versionId" class="inspector-note">这里保留引用时的版本。原文入口打开当前文件，内容可能已更新。</p>
          </template>
          <slot v-else name="sources" />
          <section v-if="otherSources.length || !selectedCitation" class="citation-list" aria-label="当前会话引用">
            <h3>{{ selectedCitation ? '其他来源' : '当前会话引用' }}</h3>
            <button v-for="citation in otherSources" :key="citation.id" type="button" @click="emit('citation', citation)">
              <span>{{ citationCaption(citation) }}</span>
              <small>{{ citation.path || (citation.versionId ? '版本 ' + citation.versionId : '来源记录') }}</small>
            </button>
            <p v-if="!sources.length" class="inspector-empty">实际使用的来源会随会话显示在这里。</p>
          </section>
        </template>
        <template v-else>
          <div v-if="artifacts.length" class="artifact-list" aria-label="当前会话成果"><button v-for="artifact in artifacts" :key="artifact.id" type="button" :class="{ selected: selectedArtifact?.id === artifact.id }" @click="emit('artifact', artifact)"><el-icon><Document /></el-icon><span>{{ artifact.title }}</span></button></div>
          <section v-if="selectedArtifact" class="artifact-preview" aria-label="成果预览">
            <header class="artifact-heading"><h3>{{ selectedArtifact.title }}</h3><p>{{ selectedArtifact.path }}</p></header>
            <div v-if="loading" class="preview-status" role="status"><el-icon class="is-loading"><Loading /></el-icon><span>正在读取文件…</span></div>
            <div v-else-if="error" class="preview-failure" role="alert"><p>{{ error }}</p><el-button size="small" @click="loadFile">重新读取</el-button></div>
            <template v-else-if="blob">
              <slot name="artifact-preview" :artifact="selectedArtifact" :blob="blob" :kind="kind">
                <div v-if="officeLoading" class="preview-status" role="status"><el-icon class="is-loading"><Loading /></el-icon><span>正在生成文件预览…</span></div>
                <div v-else-if="officeError" class="preview-failure" role="alert"><p>{{ officeError }}</p><el-button size="small" @click="loadOffice()">重新生成预览</el-button></div>
                <WorkbenchPdfPreview v-else-if="officePdf" :blob="officePdf" />
                <WorkbenchMarkdown v-else-if="kind === 'markdown' || kind === 'html'" :content="text" />
                <pre v-else-if="kind === 'text'" class="text-file">{{ text }}</pre>
                <img v-else-if="kind === 'image' && objectUrl" class="image-file" :src="objectUrl" :alt="selectedArtifact.title" @error="error = '图像无法显示，可重新读取或打开原文件。'" />
                <WorkbenchPdfPreview v-else-if="kind === 'pdf'" :blob="blob" />
                <div v-else class="unsupported-preview"><el-icon><Document /></el-icon><p>{{ kind === 'presentation' ? '演示文件已读取，可用本机应用打开查看。' : '此文件可下载或在本机应用中打开。' }}</p></div>
              </slot>
              <p v-if="kind === 'html'" class="inspector-note">静态阅读视图，保留正文与表格。</p>
              <p v-if="version" class="file-version">原文件读取版本 {{ version }}</p>
            </template>
            <footer class="artifact-actions"><el-button :loading="opening" @click="openFile"><el-icon><TopRight /></el-icon>本机打开</el-button><el-button :loading="downloading" @click="download"><el-icon><Download /></el-icon>下载</el-button><el-button type="primary" @click="continueFile">继续修改</el-button></footer>
            <p v-if="actionStatus" class="action-status" role="status">{{ actionStatus }}</p>
          </section>
          <div v-else class="inspector-empty"><el-icon><Document /></el-icon><p>{{ artifacts.length ? '选择一个成果文件查看。' : '实际交付的报告、演示和其他文件会显示在这里。' }}</p></div>
        </template>
      </div>
    </div>
  </component>
</template>
<script setup lang="ts">
import { computed, defineAsyncComponent, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { ArrowLeft, Close, Collection, Document, Download, Loading, TopRight } from '@element-plus/icons-vue'
import type { WorkbenchArtifact, WorkbenchCitation } from '@/services/dsh/types'
import { openWorkbenchArtifact, readWorkbenchArtifact, renderWorkbenchOffice } from '@/services/dsh/files'
import MotionDrawer from '@/components/motion/MotionDrawer.vue'
import UiAction from '@/components/motion/UiAction'
import WorkbenchMarkdown from './WorkbenchMarkdown.vue'
import { artifactPreviewKind, citationCaption, safeWorkbenchHref, type ArtifactPreviewKind } from './reading'
import { useSlidingIndicator } from '@/composables/useSlidingIndicator'

const WorkbenchPdfPreview = defineAsyncComponent(() => import('./WorkbenchPdfPreview.vue'))
const props = defineProps<{ open: boolean; docked: boolean; tab: 'sources' | 'artifacts'; artifacts: WorkbenchArtifact[]; citations: WorkbenchCitation[]; selectedArtifact?: WorkbenchArtifact | null; selectedCitation?: WorkbenchCitation | null }>()
const emit = defineEmits<{ close: []; clearCitation: []; 'update:tab': [tab: 'sources' | 'artifacts']; artifact: [value: WorkbenchArtifact]; citation: [value: WorkbenchCitation]; continue: [draft: string] }>()
const loading = ref(false)
const error = ref('')
const opening = ref(false)
const downloading = ref(false)
const actionStatus = ref('')
const blob = shallowRef<Blob | null>(null)
const officePdf = shallowRef<Blob | null>(null)
const officeLoading = ref(false)
const officeError = ref('')
const objectUrl = ref('')
const text = ref('')
const version = ref('')
const kind = ref<ArtifactPreviewKind>('unsupported')
const inspectorBody = ref<HTMLElement | null>(null)
const tabsRef = ref<HTMLElement | null>(null)
const { style: tabIndicatorStyle } = useSlidingIndicator(tabsRef, () => props.tab)
const sources = computed(() => [...new Map(props.citations.map(c => [c.id, c])).values()])
const otherSources = computed(() => sources.value.filter(c => c.id !== props.selectedCitation?.id))
watch([() => props.tab, () => props.selectedCitation?.id], () => {
  if (inspectorBody.value) inspectorBody.value.scrollTop = 0
}, { flush: 'post' })
const citationHref = computed(() => safeWorkbenchHref(props.selectedCitation?.href, window.location.origin))
let request = 0
let cancellation: AbortController | undefined
let actionRequest = 0
const downloads = new Set<string>()

function clearPreview() {
  if (objectUrl.value) URL.revokeObjectURL(objectUrl.value)
  objectUrl.value = ''; blob.value = null; officePdf.value = null; officeLoading.value = false; officeError.value = ''; text.value = ''; version.value = ''; error.value = ''; loading.value = false
}
async function loadFile() {
  const target = props.selectedArtifact
  const current = ++request
  cancellation?.abort(); cancellation = new AbortController()
  clearPreview()
  if (!target || !props.open || props.tab !== 'artifacts') return
  loading.value = true
  try {
    const file = await readWorkbenchArtifact(target, cancellation.signal)
    if (current !== request || cancellation.signal.aborted) return
    const previewKind = artifactPreviewKind(target.path, file.mimeType || target.mimeType)
    kind.value = previewKind; version.value = file.version || ''
    if (['markdown', 'html', 'text'].includes(previewKind)) {
      if (file.blob.size > 2 * 1024 * 1024) throw new Error('此文本超过阅读区大小限制，请下载或用本机应用打开完整文件。')
      const content = await file.blob.text()
      if (current !== request || cancellation.signal.aborted) return
      text.value = content
    }
    blob.value = file.blob
    if (previewKind === 'image') objectUrl.value = URL.createObjectURL(file.blob)
    loading.value = false
    if (needsOfficePreview(target)) await loadOffice(current)
  } catch (failure) {
    if (current === request && !cancellation.signal.aborted) error.value = failure instanceof Error ? failure.message : '文件读取失败，请重试。'
  } finally { if (current === request) loading.value = false }
}
function needsOfficePreview(target: WorkbenchArtifact) { return /\.(?:pptx?|docx?|xlsx?|od[ptsw])$/i.test(target.path) }
async function loadOffice(current = request) {
  const target = props.selectedArtifact
  if (!target || !needsOfficePreview(target)) return
  officeLoading.value = true; officeError.value = ''; officePdf.value = null
  try {
    const preview = await renderWorkbenchOffice(target, cancellation?.signal, version.value || undefined)
    if (current === request && !cancellation?.signal.aborted) officePdf.value = preview.blob
  } catch (failure) {
    if (current === request && !cancellation?.signal.aborted) officeError.value = failure instanceof Error ? failure.message : '文件预览未完成，可重新生成预览或打开原文件。'
  } finally { if (current === request) officeLoading.value = false }
}
async function openFile() {
  const target = props.selectedArtifact
  if (!target || opening.value) return
  const current = actionRequest
  opening.value = true; actionStatus.value = ''
  try { await openWorkbenchArtifact(target); if (current === actionRequest) actionStatus.value = '文件已交给本机应用打开。' }
  catch (failure) { if (current === actionRequest) actionStatus.value = failure instanceof Error ? failure.message : '本机打开未完成。' }
  finally { if (current === actionRequest) opening.value = false }
}
async function download() {
  const target = props.selectedArtifact
  if (!target || downloading.value) return
  const current = actionRequest
  downloading.value = true; actionStatus.value = ''
  try {
    const content = blob.value || (await readWorkbenchArtifact(target)).blob
    if (current !== actionRequest) return
    const url = URL.createObjectURL(content); downloads.add(url)
    const link = document.createElement('a')
    link.href = url; link.download = target.title || target.path.split(/[\\/]/).pop() || 'file'; link.rel = 'noopener'; link.click()
    setTimeout(() => { URL.revokeObjectURL(url); downloads.delete(url) }, 60_000)
    actionStatus.value = '已交给浏览器下载。'
  } catch (failure) { if (current === actionRequest) actionStatus.value = failure instanceof Error ? failure.message : '下载未完成。' }
  finally { if (current === actionRequest) downloading.value = false }
}
function continueFile() { if (props.selectedArtifact) emit('continue', `请继续修改「${props.selectedArtifact.title}」：`) }
watch(() => [props.open, props.tab, props.selectedArtifact?.id], () => {
  actionRequest += 1; actionStatus.value = ''; opening.value = false; downloading.value = false
  void loadFile()
}, { immediate: true })
onBeforeUnmount(() => { request += 1; actionRequest += 1; cancellation?.abort(); clearPreview(); for (const url of downloads) URL.revokeObjectURL(url); downloads.clear() })
</script>
<style scoped>
.inspector-dock { flex:0 0 370px; min-width:0; border-left:1px solid var(--border-faint); background:var(--surface-card); }
:global(.motion-drawer__panel.is-right:has(> .workbench-inspector)) { width:min(92vw, 420px); }
.workbench-inspector { min-width:0; height:100%; display:flex; flex-direction:column; }
.inspector-heading { flex:none; display:flex; align-items:center; justify-content:space-between; gap:12px; padding:14px 14px 4px 18px; }
.inspector-heading h2 { font-size:16px; font-weight:650; }
.inspector-dock .inspector-heading h2 { font-size:14px; }
.inspector-tabs { position:relative; flex: none; display: flex; gap: 20px; padding: 0 18px; border-bottom: 1px solid var(--border-faint); }.inspector-tab-indicator { bottom: -1px; left: 0; height: 2px; border-radius: 2px; background: var(--accent); }.inspector-tabs button { position: relative; display: inline-flex; align-items: center; gap: 6px; min-height: 40px; padding: 8px 0; border: 0; background: none; color: var(--text-muted); font: inherit; font-size: 13px; cursor: pointer; }.inspector-tabs button.active { color: var(--text-primary); font-weight: 620; }.inspector-tabs span { color: var(--text-faint); font-size: 10px; }
.inspector-body { flex: 1; min-height: 0; overflow: auto; padding: 12px 18px max(14px, var(--safe-bottom)); overscroll-behavior: contain; }.inspector-body h3 { font-size: 13px; font-weight: 600; }.citation-heading { display: flex; align-items: flex-start; gap: 8px; }.citation-heading .el-icon { margin-top: 2px; color: var(--text-muted); flex: none; }.citation-heading h3 { overflow-wrap: anywhere; line-height: 1.6; }
.source-path,.artifact-heading p { font: 11px/1.7 var(--font-mono); color: var(--text-muted); overflow-wrap: anywhere; margin-top: 8px; }.citation-coordinates { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 6px 12px; margin-top: 14px; font-size: 11px; color: var(--text-muted); }.citation-coordinates dt { color: var(--text-faint); }.citation-coordinates dd { margin: 0; overflow-wrap: anywhere; }
.citation-excerpt { margin-top: 14px; padding-left: 12px; border-left: 2px solid var(--accent-border); }.citation-excerpt > span { display: block; margin-bottom: 10px; font-size: 11px; color: var(--text-muted); }.citation-excerpt :deep(.workbench-markdown) { font-size: 13px; }
.inspector-note { color: var(--text-muted); font-size: 11px; line-height: 1.8; margin-top: 14px; }.inspector-link { display: inline-flex; align-items: center; gap: 6px; min-height: 40px; margin-top: 12px; color: var(--accent); font-size: 12px; text-decoration: none; }
.back-to-sources { display: inline-flex; align-items: center; gap: 4px; min-height: 32px; margin-bottom: 8px; padding: 0; color: var(--accent); background: none; border: 0; font: inherit; font-size: 12px; cursor: pointer; }
.citation-list { margin-top: 16px; }.citation-list h3 { margin-bottom: 10px; }.citation-list button { display: grid; gap: 5px; width: 100%; padding: 12px 10px; border: 1px solid transparent; border-radius: 10px; color: var(--text-primary); background: none; text-align: left; font: inherit; font-size: 12px; cursor: pointer; }.citation-list button small { color: var(--text-muted); font-size: 11px; overflow-wrap: anywhere; }.citation-list button:hover { background: var(--bg-hover); }.citation-list button span { overflow-wrap: anywhere; }
.artifact-list { display: grid; gap: 6px; margin-bottom: 22px; }.artifact-list button { display: flex; align-items: center; gap: 9px; min-width: 0; min-height: 40px; padding: 8px 10px; border: 1px solid transparent; border-radius: 10px; background: none; text-align: left; color: var(--text-muted); font: inherit; font-size: 12px; cursor: pointer; }.artifact-list button.selected { color: var(--text-primary); background: var(--bg-glass-strong); border-color: var(--border-subtle); }.artifact-list button span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.artifact-list .el-icon { flex: none; }
.artifact-heading { margin-bottom: 20px; }.artifact-heading h3 { overflow-wrap: anywhere; line-height: 1.6; }.preview-status { display: flex; align-items: center; gap: 8px; min-height: 100px; font-size: 12px; color: var(--text-muted); }.preview-failure p { font-size: 12px; line-height: 1.8; color: var(--glass-danger-label); overflow-wrap: anywhere; margin-bottom: 12px; }.text-file { white-space: pre-wrap; overflow-wrap: anywhere; font: 12px/1.8 var(--font-mono); color: var(--text-secondary); padding: 14px; border-radius: 10px; background: var(--bg-glass-subtle); border: 1px solid var(--border-faint); }.image-file { display: block; max-width: 100%; height: auto; border-radius: 10px; }.unsupported-preview,.inspector-empty { font-size: 12px; color: var(--text-muted); line-height: 1.8; padding-block: 22px; }.unsupported-preview > .el-icon,.inspector-empty > .el-icon { font-size: 26px; margin-bottom: 12px; }.file-version { font: 10px/1.7 var(--font-mono); color: var(--text-faint); overflow-wrap: anywhere; margin-top: 12px; }
.artifact-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 22px; }.artifact-actions .el-button { margin: 0; font-size: 12px; }.artifact-actions .el-icon { margin-right: 5px; }.action-status { color: var(--text-muted); font-size: 12px; line-height: 1.7; overflow-wrap: anywhere; margin-top: 12px; }
.citation-list .inspector-empty { padding-block:0; }
@media (max-width:768px) {
  .artifact-list button,.citation-list button { min-height:44px; }
}
</style>
