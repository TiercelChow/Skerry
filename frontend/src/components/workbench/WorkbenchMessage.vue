<template>
  <article class="workbench-message" :class="`message-${message.role}`" :aria-label="message.role === 'user' ? '你的消息' : message.role === 'notice' ? '会话提示' : 'Skerry 的回复'">
    <header v-if="message.role !== 'notice'" class="message-heading">
      <img v-if="message.role === 'assistant'" src="/skerry-icon-64.png" alt="" width="22" height="22" />
      <span>{{ message.role === 'user' ? '你' : 'Skerry' }}</span>
      <span v-if="message.streaming" class="streaming-label" role="status">正在回复</span>
    </header>
    <details v-if="message.tools.length" class="workbench-tool-group">
      <summary><el-icon aria-hidden="true"><Loading v-if="runningTools" class="is-loading" /><Warning v-else-if="failedTools" /><Check v-else /></el-icon><span>{{ toolSummary }}</span><el-icon class="detail-chevron" aria-hidden="true"><ArrowRight /></el-icon></summary>
      <ol class="tool-records">
        <li v-for="tool in message.tools" :key="tool.id" :class="`tool-${tool.status}`">
          <details class="tool-record">
            <summary><el-icon aria-hidden="true"><Loading v-if="tool.status === 'running'" class="is-loading" /><Warning v-else-if="tool.status === 'failed'" /><CircleClose v-else-if="tool.status === 'cancelled'" /><Check v-else /></el-icon><span class="tool-name">{{ tool.name }}</span><span class="tool-status">{{ statusLabels[tool.status] }}</span></summary>
            <div class="tool-record-content"><template v-for="part in toolParts(tool)" :key="part.label"><h4>{{ part.label }}</h4><pre>{{ part.text }}</pre><p v-if="part.truncated" class="tool-truncation">内容较长，此处只显示前 48,000 个字符。</p></template><p v-if="tool.error" class="tool-error" role="alert">{{ tool.error }}</p></div>
          </details>
        </li>
      </ol>
    </details>
    <details v-if="message.role === 'notice' && !message.error" class="workbench-context-record" @toggle="toggleNotice">
      <summary><el-icon aria-hidden="true"><InfoFilled /></el-icon><span>{{ workbenchNoticeHeading(message.text) }}</span><el-icon class="detail-chevron" aria-hidden="true"><ArrowRight /></el-icon></summary>
      <pre v-if="noticeOpen" class="notice-original">{{ message.text }}</pre>
    </details>
    <div v-else class="message-content" :data-glass="message.role === 'user' ? 'flat' : undefined">
      <WorkbenchMarkdown v-if="message.text" :content="message.text" :streaming="message.streaming" :citations="message.citations" :artifacts="message.artifacts" @citation="emit('citation', $event)" @artifact="emit('artifact', $event)" />
      <p v-else-if="message.streaming" class="message-waiting" role="status">正在处理你的需求…</p>
      <p v-if="message.error" class="message-error" role="alert">{{ message.error }}</p>
    </div>
    <ul v-if="message.attachments?.length" class="message-attachments" aria-label="已发送附件">
      <li v-for="attachment in message.attachments" :key="attachment.id" data-glass="subcard"><el-icon aria-hidden="true"><Picture v-if="attachment.kind === 'image'" /><Document v-else /></el-icon><span class="attachment-name">{{ attachment.name }}</span><small v-if="formatAttachmentSize(attachment.bytes)">{{ formatAttachmentSize(attachment.bytes) }}</small></li>
    </ul>
    <div v-if="message.citations.length" class="message-citations" aria-label="本条回复的来源">
      <button v-for="citation in message.citations" :key="citation.id" type="button" @click="emit('citation', citation)"><el-icon><Collection /></el-icon><span>{{ citation.label }}</span></button>
    </div>
    <div v-if="message.artifacts.length" class="message-artifacts" aria-label="已交付文件">
      <button v-for="artifact in message.artifacts" :key="artifact.id" type="button" class="workbench-file-card" data-glass="subcard" @click="emit('artifact', artifact)"><span class="file-icon"><el-icon><Document /></el-icon></span><span><strong>{{ artifact.title }}</strong><small>{{ fileTypeLabel(artifact.path, artifact.mimeType) }}</small></span><el-icon class="file-arrow"><TopRight /></el-icon></button>
    </div>
    <footer v-if="message.role === 'assistant' && message.text && !message.streaming" class="message-actions">
      <el-button text size="small" :disabled="copying" @click="copy"><el-icon><DocumentCopy /></el-icon>复制</el-button>
      <el-button text size="small" @click="emit('continue', '')"><el-icon><ChatDotRound /></el-icon>继续修改</el-button>
      <span v-if="copyStatus" role="status">{{ copyStatus }}</span>
    </footer>
  </article>
</template>
<script setup lang="ts">
import { computed, ref } from 'vue'
import { ArrowRight, ChatDotRound, Check, CircleClose, Collection, Document, DocumentCopy, InfoFilled, Loading, Picture, TopRight, Warning } from '@element-plus/icons-vue'
import type { WorkbenchArtifact, WorkbenchCitation, WorkbenchMessage, WorkbenchTool } from '@/services/dsh/types'
import WorkbenchMarkdown from './WorkbenchMarkdown.vue'
import { artifactPreviewKind, formatAttachmentSize, formatToolValue, workbenchNoticeHeading } from './reading'
const props = defineProps<{ message: WorkbenchMessage }>()
const emit = defineEmits<{ citation: [value: WorkbenchCitation]; artifact: [value: WorkbenchArtifact]; continue: [draft: string] }>()
const noticeOpen = ref(false)
function toggleNotice(event: Event) { noticeOpen.value = (event.target as HTMLDetailsElement).open }
const copying = ref(false)
const copyStatus = ref('')
const statusLabels = { running: '执行中', completed: '已完成', failed: '失败', cancelled: '已停止' }
const runningTools = computed(() => props.message.tools.filter(tool => tool.status === 'running').length)
const failedTools = computed(() => props.message.tools.filter(tool => tool.status === 'failed').length)
const toolSummary = computed(() => runningTools.value ? `${runningTools.value} 项操作正在执行` : failedTools.value ? `${props.message.tools.length} 项操作，${failedTools.value} 项失败` : `${props.message.tools.length} 项操作记录`)
function toolParts(tool: WorkbenchTool) { return [{ label: '输入', value: tool.input }, { label: '输出', value: tool.output }].map(part => ({ label: part.label, ...formatToolValue(part.value) })).filter(part => part.text) }
function fileTypeLabel(path: string, mime?: string) { return ({ markdown: '研究文档', html: 'HTML 文档', pdf: 'PDF 文档', image: '图像', presentation: '演示文稿', text: '文本文件', unsupported: '成果文件' })[artifactPreviewKind(path, mime)] }
async function copy() { copying.value = true; copyStatus.value = ''; try { await navigator.clipboard.writeText(props.message.text); copyStatus.value = '已复制' } catch { copyStatus.value = '复制未完成，请选择正文手动复制。' } finally { copying.value = false } }
</script>
<style scoped>
.workbench-message { min-width: 0; margin-bottom: 30px; }.message-heading { display: flex; align-items: center; gap: 8px; margin-bottom: 14px; font-size: 12px; font-weight: 600; }.message-heading img { border-radius: 6px; }.streaming-label { margin-left: 4px; font-size: 11px; font-weight: 400; color: var(--text-faint); }
.message-user { max-width: 90%; margin-left: auto; }.message-user .message-heading { color: var(--text-muted); font-size: 11px; font-weight: 400; }.message-user .message-content { padding: 14px 18px; border: 1px solid var(--border-subtle); border-radius: 16px 16px 5px 16px; background: var(--bg-glass-subtle); }.message-notice { padding: 2px 0; margin-bottom: 8px; color: var(--text-muted); }
.workbench-context-record > summary { display: flex; align-items: center; gap: 8px; min-height: 30px; font-size: 11px; color: var(--text-muted); cursor: pointer; list-style: none; }.workbench-context-record > summary::-webkit-details-marker { display: none; }.workbench-context-record > summary span { min-width: 0; overflow-wrap: anywhere; }.workbench-context-record[open] .detail-chevron { transform: rotate(90deg); }.notice-original { margin-top: 12px; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 420px; overflow: auto; font: 11px/1.8 var(--font-mono); color: var(--text-muted); }
.workbench-tool-group { margin: 0 0 20px; padding-left: 14px; border-left: 2px solid var(--border-faint); color: var(--text-muted); }.workbench-tool-group > summary,.tool-record > summary { display: flex; align-items: center; gap: 8px; list-style: none; min-height: 32px; font-size: 12px; cursor: pointer; }.workbench-tool-group summary::-webkit-details-marker { display: none; }.detail-chevron { font-size: 12px; transition: transform var(--motion-fast) var(--ease-standard); }.workbench-tool-group[open] > summary .detail-chevron { transform: rotate(90deg); }
.tool-records { list-style: none; padding: 8px 0 0; margin: 0; display: grid; gap: 6px; }.tool-record > summary { font-size: 11px; gap: 7px; }.tool-name { overflow-wrap: anywhere; min-width: 0; }.tool-status { margin-left: auto; flex: none; font-size: 10px; }.tool-failed { color: var(--glass-danger-label); }.tool-record-content { padding: 8px 0 12px 21px; }.tool-record-content h4 { font-size: 11px; font-weight: 500; color: var(--text-muted); margin: 8px 0 5px; }.tool-record-content pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 320px; overflow: auto; font: 11px/1.7 var(--font-mono); color: var(--text-muted); padding: 12px; border-radius: 10px; background: var(--bg-glass-subtle); border: 1px solid var(--border-faint); }.tool-truncation,.tool-error,.message-error { color: var(--glass-danger-label); font-size: 12px; line-height: 1.7; overflow-wrap: anywhere; }.tool-truncation { color: var(--text-muted); }.message-error { margin-top: 12px; }.message-waiting { color: var(--text-muted); font-size: 13px; }
.message-attachments { display: flex; flex-wrap: wrap; gap: 8px; list-style: none; padding: 0; margin: 12px 0 0; }.message-attachments li { display: inline-flex; align-items: center; gap: 8px; min-width: 0; max-width: 100%; padding: 9px 12px; border: 1px solid var(--border-subtle); border-radius: 10px; font-size: 12px; }.message-attachments .el-icon { flex: none; color: var(--text-muted); }.attachment-name { min-width: 0; overflow-wrap: anywhere; }.message-attachments small { flex: none; color: var(--text-muted); font-size: 10px; }
.message-citations { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 18px; }.message-citations button { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: 30px; padding: 5px 8px; color: var(--text-muted); background: var(--bg-glass-subtle); border: 1px solid var(--border-faint); border-radius: 8px; font: inherit; font-size: 11px; cursor: pointer; }.message-citations button span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.message-citations button:hover { color: var(--accent); border-color: var(--accent-border); }
.message-artifacts { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; margin-top: 18px; }.workbench-file-card { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 14px; border: 1px solid var(--border-subtle); border-radius: 14px; text-align: left; cursor: pointer; color: var(--text-primary); background: var(--bg-glass-subtle); font: inherit; }.workbench-file-card > span:nth-child(2) { min-width: 0; }.workbench-file-card strong { display: block; font-size: 12px; font-weight: 600; overflow-wrap: anywhere; }.workbench-file-card small { display: block; margin-top: 4px; color: var(--text-muted); font-size: 11px; }.file-icon { width: 34px; height: 40px; display: grid; place-items: center; flex: none; border-radius: 8px; background: var(--accent-light); color: var(--accent); font-size: 18px; }.file-arrow { margin-left: auto; color: var(--text-faint); flex: none; }
.message-actions { display: flex; align-items: center; gap: 10px; margin-top: 12px; color: var(--text-muted); font-size: 11px; }.message-actions .el-button { margin: 0; }.message-actions .el-icon { margin-right: 5px; }
@media (max-width: 768px) { .message-user { max-width: 96%; }.message-user .message-content { padding: 12px 14px; }.message-artifacts { grid-template-columns: minmax(0, 1fr); }.message-citations button { min-height: 40px; }.workbench-tool-group > summary,.tool-record > summary { min-height: 40px; } }
@media (prefers-reduced-motion: reduce) { .detail-chevron { transition: none; } }
</style>
