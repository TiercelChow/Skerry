<template>
  <div class="process">
    <div class="process-heading">
      <img src="/skerry-icon-64.png" alt="" width="22" height="22" />
      <button type="button" class="process-toggle" :disabled="!expandable"
        :aria-expanded="expandable ? expanded : undefined" @click="expanded = !expanded">
        <WorkbenchActivity v-if="phase" :phase="phase" :label="activeLabels[phase]" />
        <span v-else class="process-label" :class="{ failed: failures }">{{ summary }}</span>
        <span v-if="preview && !expanded" class="preview"><span><bdi>{{ preview }}</bdi></span></span>
        <el-icon v-if="expandable" class="chevron" aria-hidden="true"><ArrowRight /></el-icon>
      </button>
    </div>
    <div v-if="expanded && expandable" ref="body" class="process-body" @scroll="rememberPosition" role="region" aria-label="思考与操作详情">
      <details v-if="context.length" class="context">
        <summary>会话上下文 · {{ context.length }} 项</summary>
        <details v-for="item in context" :key="item.id">
          <summary>{{ workbenchNoticeHeading(item.text) }}</summary>
          <pre>{{ item.text }}</pre>
        </details>
      </details>
      <template v-for="step in assistantSteps" :key="step.id">
        <div v-if="step.reasoning" class="reasoning">{{ step.reasoning }}</div>
        <div v-if="step.text && step.id !== message.id" class="commentary">{{ step.text }}</div>
        <details v-for="tool in step.tools" :key="tool.id" class="tool-record" @toggle="toggleTool(tool.id, $event)">
          <summary :class="{ failed: tool.status === 'failed' }">
            <el-icon aria-hidden="true">
              <Clock v-if="tool.status === 'running'" /><Warning v-else-if="tool.status === 'failed'" />
              <CircleClose v-else-if="tool.status === 'cancelled'" /><Check v-else />
            </el-icon>
            <span class="tool-name">{{ tool.name }}</span>
            <span class="tool-status">{{ statusLabels[tool.status] }}</span>
            <el-icon class="chevron" aria-hidden="true"><ArrowRight /></el-icon>
          </summary>
          <div v-if="openTools.has(tool.id)" class="tool-content">
            <template v-for="part in toolParts(tool)" :key="part.label">
              <h4>{{ part.label }}</h4>
              <pre>{{ part.text }}</pre>
              <p v-if="part.truncated">内容较长，此处只显示前 48,000 个字符。</p>
            </template>
            <p v-if="tool.error" class="failed" role="alert">{{ tool.error }}</p>
          </div>
        </details>
      </template>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ArrowRight, Check, CircleClose, Clock, Warning } from '@element-plus/icons-vue'
import type { WorkbenchMessage, WorkbenchTool } from '@/services/dsh/types'
import type { Activity } from './activity'
import { activityPreview } from './transcript'
import { formatToolValue, workbenchNoticeHeading } from './reading'
import WorkbenchActivity from './WorkbenchActivity.vue'

const props = defineProps<{ message: WorkbenchMessage; steps: WorkbenchMessage[]; phase?: Activity['phase'] }>()
const expanded = ref(false)
const openTools = ref(new Set<string>())
const statusLabels = { running: '执行中', completed: '已完成', failed: '失败', cancelled: '已停止' }
const activeLabels = { thinking: '正在思考', tool: '正在执行', reply: '正在回复', stopping: '正在停止' }
const context = computed(() => props.steps.filter(step => step.role === 'notice'))
const assistantSteps = computed(() => props.steps.filter(step => step.role === 'assistant'))
const hasThoughts = computed(() => assistantSteps.value.some(step => step.reasoning || (step.text && step.id !== props.message.id)))
const expandable = computed(() => !!(context.value.length || hasThoughts.value || props.message.tools.length))
const preview = computed(() => activityPreview(props.steps, props.phase))
const failures = computed(() => props.message.tools.filter(tool => tool.status === 'failed').length)
const summary = computed(() => {
  const tools = props.message.tools
  if (tools.length) {
    const label = tools.length + ' 项操作记录'
    if (failures.value) return label + ' · ' + failures.value + ' 项失败'
    if (tools.some(tool => tool.status === 'cancelled')) return label + ' · 已停止'
    return label
  }
  if (hasThoughts.value) return '思考过程'
  return context.value.length && !props.message.text ? '会话上下文' : 'Skerry'
})
const body = ref<HTMLElement | null>(null)
let follow = true
function rememberPosition() {
  const el = body.value
  if (el) follow = el.scrollHeight - el.clientHeight - el.scrollTop < 24
}
watch(expanded, open => {
  follow = true
  if (!open) openTools.value.clear()
})
// Keep live details in view until the reader scrolls back to an earlier step.
watch([body, preview, () => props.message.tools.length], () => {
  if (body.value && props.phase && follow) body.value.scrollTop = body.value.scrollHeight
}, { flush: 'post' })
function toggleTool(id: string, event: Event) {
  if ((event.target as HTMLDetailsElement).open) openTools.value.add(id)
  else openTools.value.delete(id)
}
function toolParts(tool: WorkbenchTool) {
  return [{ label: '输入', value: tool.input }, { label: '输出', value: tool.output }]
    .map(part => ({ label: part.label, ...formatToolValue(part.value) })).filter(part => part.text)
}
</script>

<style scoped>
.process { min-width: 0; color: var(--text-muted); font-size: 13px; }
.process-heading, .process-toggle, .tool-record > summary { display: flex; align-items: center; gap: 6px; }
.process-heading { gap: 8px; }
.process-heading img { border-radius: 6px; flex: none; }
.process-toggle {
  min-width: 0; min-height: 28px; padding: 0; border: 0; border-radius: 4px;
  font: inherit; color: inherit; background: transparent; cursor: pointer;
}
.process-toggle:disabled { cursor: default; opacity: 1; }
.process-toggle:enabled:hover, summary:hover { color: var(--text-primary); }
.process-toggle:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.process-toggle > :first-child, .chevron, .tool-status { flex: none; }
.preview { display: flex; min-width: 0; overflow: hidden; white-space: nowrap; align-items: center; }
.preview::before { content: ''; width: 3px; height: 3px; border-radius: 50%; background: currentColor; margin: 0 7px 0 1px; flex: none; }
.preview > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; direction: rtl; }
.chevron { font-size: 12px; transition: transform var(--motion-fast) var(--ease-standard); }
[aria-expanded=true] > .chevron, details[open] > summary .chevron { transform: rotate(90deg); }
.process-body {
  margin: 5px 0 8px 10px; padding: 1px 12px 1px 18px; border-left: 1px solid var(--border-subtle);
  max-height: min(46vh, 440px); overflow: auto; font-size: 13px; line-height: 1.65; overflow-wrap: anywhere;
}
.reasoning, .commentary { white-space: pre-wrap; padding: 4px 0; }
.commentary { color: var(--text-secondary); }
summary { cursor: pointer; font-size: 12px; line-height: 26px; }
.context details { padding-left: 14px; }
.tool-record > summary { list-style: none; }
.tool-record > summary::-webkit-details-marker { display: none; }
.tool-name { min-width: 0; }
.tool-status { font-size: 11px; margin-left: auto; }
.failed { color: var(--glass-danger-label); }
.tool-content { padding-left: 20px; font-size: 12px; }
h4 { margin: 4px 0; font-size: 12px; font-weight: 500; }
pre { white-space: pre-wrap; overflow-wrap: anywhere; margin: 0 0 6px; padding: 8px; background: var(--bg-glass-subtle); border-radius: 8px; font: 11px/1.6 var(--font-mono); }
@media (max-width: 768px) {
  .process-toggle, summary { min-height: 38px; line-height: 38px; }
  .process-body { padding-inline: 12px 4px; }
}
@media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
