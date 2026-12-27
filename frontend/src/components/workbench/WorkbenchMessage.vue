<template>
  <article class="workbench-message" :class="`message-${message.role}`" :aria-label="message.role === 'user' ? '你的消息' : message.role === 'notice' ? '会话提示' : 'Skerry 的回复'">
    <WorkbenchProcess v-if="message.role === 'assistant'" :message="message" :steps="steps" :phase="phase" />
    <details v-if="message.role === 'notice' && !message.error" class="workbench-context-record" @toggle="toggleNotice">
      <summary><el-icon aria-hidden="true"><InfoFilled /></el-icon><span>{{ workbenchNoticeHeading(message.text) }}</span><el-icon class="detail-chevron" aria-hidden="true"><ArrowRight /></el-icon></summary>
      <pre v-if="noticeOpen" class="notice-original">{{ message.text }}</pre>
    </details>
    <div v-else-if="message.text || message.error" class="message-content">
      <WorkbenchMarkdown v-if="body && body !== message.error" :content="body" :streaming="message.streaming" :citations="message.citations" :artifacts="message.artifacts" @citation="emit('citation', $event)" @artifact="emit('artifact', $event)" />
      <details v-if="context" class="message-books">
        <summary><el-icon><Collection /></el-icon>{{ context.books.map(book => book.title).join('、') }}</summary>
        <pre class="notice-original">{{ context.detail }}</pre>
      </details>
      <p v-if="message.error" class="message-error" role="alert">{{ message.error }}</p>
    </div>
    <ul v-if="message.attachments?.length" class="message-attachments" aria-label="已发送附件">
      <li v-for="attachment in message.attachments" :key="attachment.id" data-glass="subcard"><el-icon aria-hidden="true"><Picture v-if="attachment.kind === 'image'" /><Document v-else /></el-icon><span class="attachment-name">{{ attachment.name }}</span><small v-if="formatAttachmentSize(attachment.bytes)">{{ formatAttachmentSize(attachment.bytes) }}</small></li>
    </ul>
    <div v-if="message.citations.length" class="message-citations" aria-label="本条回复的来源">
      <button v-for="citation in visibleCitations" :key="citation.id" type="button" :title="citation.path" @click="emit('citation', citation)"><el-icon><Collection /></el-icon><span>{{ citationCaption(citation) }}</span></button>
      <button v-if="message.citations.length > 3" type="button" :aria-expanded="allSources" @click="allSources = !allSources">{{ allSources ? '收起来源' : '另有 ' + (message.citations.length - 3) + ' 条来源' }}</button>
    </div>
    <div v-if="message.artifacts.length" class="message-artifacts" aria-label="已交付文件">
      <button v-for="artifact in message.artifacts" :key="artifact.id" type="button" class="workbench-file-card" data-glass="subcard" @click="emit('artifact', artifact)"><span class="file-icon"><el-icon><Document /></el-icon></span><span><strong>{{ artifact.title }}</strong><small>{{ fileTypeLabel(artifact.path, artifact.mimeType) }}</small></span><el-icon class="file-arrow"><TopRight /></el-icon></button>
    </div>
    <footer v-if="message.role === 'assistant' && message.text && !message.streaming && !phase" class="message-actions">
      <el-button text size="small" :disabled="copying" @click="copy"><el-icon><DocumentCopy /></el-icon>复制</el-button>
      <el-button text size="small" @click="emit('continue', '')"><el-icon><ChatDotRound /></el-icon>继续修改</el-button>
      <el-button text size="small" @click="emit('file-back', message)"><el-icon><Collection /></el-icon>沉淀为 Wiki 草稿</el-button>
      <el-button text size="small" @click="emit('save-memo', message)"><el-icon><EditPen /></el-icon>存为小记</el-button>
      <span v-if="copyStatus" role="status">{{ copyStatus }}</span>
    </footer>
  </article>
</template>
<script setup lang="ts">
import { computed, ref } from 'vue'
import { ArrowRight, ChatDotRound, Collection, Document, DocumentCopy, EditPen, InfoFilled, Picture, TopRight } from '@element-plus/icons-vue'
import type { WorkbenchArtifact, WorkbenchCitation, WorkbenchMessage } from '@/services/dsh/types'
import { promptContext } from '@/services/dsh/libraries'
import WorkbenchProcess from './WorkbenchProcess.vue'
import type { Activity } from './activity'
import WorkbenchMarkdown from './WorkbenchMarkdown.vue'
import { artifactPreviewKind, citationCaption, formatAttachmentSize, workbenchNoticeHeading } from './reading'
const props = defineProps<{ message: WorkbenchMessage; steps: WorkbenchMessage[]; phase?: Activity['phase'] }>()
const emit = defineEmits<{ citation: [value: WorkbenchCitation]; artifact: [value: WorkbenchArtifact]; continue: [draft: string]; 'file-back': [message: WorkbenchMessage]; 'save-memo': [message: WorkbenchMessage] }>()
const context = computed(() => props.message.role === 'user' ? promptContext(props.message.text) : undefined)
const body = computed(() => context.value?.question ?? props.message.text)
const noticeOpen = ref(false)
function toggleNotice(event: Event) { noticeOpen.value = (event.target as HTMLDetailsElement).open }
const copying = ref(false)
const copyStatus = ref('')
const allSources = ref(false)
const visibleCitations = computed(() => allSources.value ? props.message.citations : props.message.citations.slice(0, 3))
function fileTypeLabel(path: string, mime?: string) { return ({ markdown: '研究文档', html: 'HTML 文档', pdf: 'PDF 文档', image: '图像', presentation: '演示文稿', text: '文本文件', unsupported: '成果文件' })[artifactPreviewKind(path, mime)] }
async function copy() { copying.value = true; copyStatus.value = ''; try { await navigator.clipboard.writeText(props.message.text); copyStatus.value = '已复制' } catch { copyStatus.value = '复制未完成，请选择正文手动复制。' } finally { copying.value = false } }
</script>
<style scoped>
.workbench-message { min-width: 0; margin-bottom: 18px; }
.message-user { width:fit-content; max-width: 90%; margin-left: auto; margin-bottom:12px; }.message-user .message-content { padding: 9px 14px; border: 1px solid var(--border-subtle); border-radius: 16px 16px 5px 16px; background: var(--glass-field-fill); }.message-notice { padding: 2px 0; margin-bottom: 8px; color: var(--text-muted); }
.workbench-context-record > summary { display: flex; align-items: center; gap: 8px; min-height: 30px; font-size: 11px; color: var(--text-muted); cursor: pointer; list-style: none; }.workbench-context-record > summary::-webkit-details-marker { display: none; }.workbench-context-record > summary span { min-width: 0; overflow-wrap: anywhere; }.workbench-context-record[open] .detail-chevron { transform: rotate(90deg); }.notice-original { margin-top: 12px; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 420px; overflow: auto; font: 11px/1.8 var(--font-mono); color: var(--text-muted); }
.message-books { margin-top:4px; font-size:11px; color:var(--text-muted); overflow-wrap:anywhere; }
.message-books summary { cursor:pointer; }
.message-books .el-icon { margin-right:4px; vertical-align:middle; }
.message-error { color: var(--glass-danger-label); font-size: 12px; line-height: 1.7; overflow-wrap: anywhere; margin-top: 6px; }
.message-assistant .message-content { margin-top: 5px; }
.message-attachments { display: flex; flex-wrap: wrap; gap: 8px; list-style: none; padding: 0; margin: 12px 0 0; }.message-attachments li { display: inline-flex; align-items: center; gap: 8px; min-width: 0; max-width: 100%; padding: 9px 12px; border: 1px solid var(--border-subtle); border-radius: 10px; font-size: 12px; }.message-attachments .el-icon { flex: none; color: var(--text-muted); }.attachment-name { min-width: 0; overflow-wrap: anywhere; }.message-attachments small { flex: none; color: var(--text-muted); font-size: 10px; }
.message-citations { display: flex; flex-wrap: wrap; gap: 6px; max-height: 190px; overflow-y: auto; margin-top: 8px; }.message-citations button { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: 26px; padding: 4px 8px; color: var(--text-muted); background: var(--bg-glass-subtle); border: 1px solid var(--border-faint); border-radius: 8px; font: inherit; font-size: 11px; cursor: pointer; }.message-citations button span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.message-citations button:hover { color: var(--accent); border-color: var(--accent-border); }
.message-artifacts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; margin-top: 8px; }.workbench-file-card { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 10px; border: 1px solid var(--border-subtle); border-radius: 14px; text-align: left; cursor: pointer; color: var(--text-primary); background: var(--bg-glass-subtle); font: inherit; }.workbench-file-card > span:nth-child(2) { min-width: 0; }.workbench-file-card strong { display: block; font-size: 12px; font-weight: 600; overflow-wrap: anywhere; }.workbench-file-card small { display: block; margin-top: 4px; color: var(--text-muted); font-size: 11px; }.file-icon { width: 34px; height: 40px; display: grid; place-items: center; flex: none; border-radius: 8px; background: var(--accent-light); color: var(--accent); font-size: 18px; }.file-arrow { margin-left: auto; color: var(--text-faint); flex: none; }
.message-actions { display: flex; align-items: center; gap: 5px; margin-top: 5px; color: var(--text-muted); font-size: 11px; }.message-actions .el-button { margin: 0; }.message-actions .el-icon { margin-right: 5px; }
@media (max-width: 768px) { .message-user { max-width: 96%; }.message-user .message-content { padding: 8px 12px; }.message-artifacts { grid-template-columns: minmax(0, 1fr); }.message-citations button { min-height: 40px; } }
@media (prefers-reduced-motion: reduce) { .detail-chevron { transition: none; } }
</style>
