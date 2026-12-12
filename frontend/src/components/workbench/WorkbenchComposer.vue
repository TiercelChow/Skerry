<template>
  <div class="workbench-composer-wrap">
    <div v-if="state.queue.length" class="workbench-queue" aria-label="等待处理的补充要求">
      <div class="workbench-queue-heading"><span>已排队 {{ state.queue.length }} 条</span><small>会在当前会话中处理</small></div>
      <div v-for="item in state.queue" :key="item.id" class="workbench-queue-item">
        <p>{{ item.text || '附件消息' }}</p>
        <el-button data-icon-only text circle aria-label="移除这条排队消息" :disabled="state.connection !== 'ready'" @click="$emit('remove-queued', item.id)"><el-icon><Close /></el-icon></el-button>
      </div>
    </div>
    <form class="workbench-composer knowledge-surface" data-glass="card" aria-label="会话输入" @submit.prevent="send">
      <div class="workbench-composer-context">
        <span class="workbench-field-caption">参考资料</span>
        <el-select
          :model-value="selectedBases"
          multiple collapse-tags collapse-tags-tooltip filterable clearable
          placeholder="选择知识库"
          aria-label="选择参考知识库"
          class="workbench-bases-select"
          :disabled="state.sending"
          @update:model-value="$emit('update:selectedBases', $event)"
        ><el-option v-for="base in bases" :key="base.id" :value="base.id" :label="base.title" /></el-select>
        <el-button text class="workbench-attach" :disabled="state.sending" @click="fileInput?.click()"><el-icon><Paperclip /></el-icon><span>添加文件</span></el-button>
        <input ref="fileInput" hidden type="file" multiple @change="selectFiles" />
        <el-button v-if="sourcesError" text class="workbench-source-retry" @click="$emit('reload-bases')">资料读取失败，重试</el-button>
      </div>
      <div v-if="files.length" class="workbench-attached-files" aria-label="待发送附件">
        <span v-for="(file, index) in files" :key="`${file.name}:${file.size}:${index}`" class="workbench-attached-file">
          <el-icon><Document /></el-icon><span :title="file.name">{{ file.name }}</span><small>{{ formatSize(file.size) }}</small>
          <button data-icon-only type="button" :aria-label="`移除附件 ${file.name}`" :disabled="state.sending" @click="removeFile(index)"><el-icon><Close /></el-icon></button>
        </span>
      </div>
      <el-input
        ref="textInput"
        :model-value="modelValue"
        type="textarea" resize="none"
        :autosize="{ minRows: 2, maxRows: 7 }"
        :placeholder="pending ? '可以保留草稿，先回应上方请求再发送' : '提出问题，或描述你希望得到的成果…'"
        aria-label="输入你的需求"
        class="workbench-draft-input"
        :disabled="state.sending"
        @update:model-value="$emit('update:modelValue', $event)"
        @keydown="onKeydown"
      />
      <div class="workbench-composer-footer">
        <div class="workbench-composer-settings">
          <el-select :model-value="skill || ''" clearable placeholder="自动选择 Skill" aria-label="选择 Skill" class="workbench-skill-select" :disabled="state.sending" @update:model-value="$emit('update:skill', $event || '')">
            <el-option v-for="item in state.skills" :key="item.name" :label="skillLabel(item.name)" :value="item.name"><div class="workbench-skill-option"><span>{{ skillLabel(item.name) }}</span><small>{{ item.description }}</small></div></el-option>
          </el-select>
          <el-select :model-value="state.modelId" placeholder="沿用当前模型" aria-label="当前会话模型" class="workbench-model-select" :disabled="state.sending || !state.models.length || state.connection !== 'ready'" @update:model-value="$emit('choose-model', $event)">
            <el-option v-for="model in state.models" :key="model.id" :label="model.label" :value="model.id" :disabled="!model.available" />
          </el-select>
          <el-popover v-if="state.workspaces.length || state.models.length" placement="top-start" :width="300" trigger="click">
            <template #reference><el-button data-icon-only text circle aria-label="会话设置" :disabled="state.sending || state.connection !== 'ready'"><el-icon><Setting /></el-icon></el-button></template>
            <div class="workbench-popover-model"><label class="workbench-field-caption">当前模型</label><el-select :model-value="state.modelId" placeholder="沿用当前模型" aria-label="会话设置中的模型" class="workbench-workspace-select" :disabled="!state.models.length" @update:model-value="$emit('choose-model', $event)"><el-option v-for="model in state.models" :key="model.id" :value="model.id" :label="model.label" :disabled="!model.available" /></el-select></div>
            <label v-if="state.workspaces.length" class="workbench-field-caption">当前工作区</label>
            <el-select v-if="state.workspaces.length" :model-value="state.workspaceId" placeholder="选择工作区" aria-label="当前工作区" class="workbench-workspace-select" :disabled="Boolean(state.sessionId)" @update:model-value="$emit('choose-workspace', $event)"><el-option v-for="workspace in state.workspaces" :key="workspace.id" :label="workspace.name" :value="workspace.id" /></el-select>
            <p v-if="state.workspaces.length && state.sessionId" class="workbench-field-caption">新会话可选择工作区</p>
          </el-popover>
        </div>
        <div class="workbench-send-actions">
          <el-button v-if="state.running" data-icon-only circle class="workbench-stop" :loading="state.stopping" :disabled="state.stopping || state.connection !== 'ready'" aria-label="停止本轮" @click="$emit('stop')"><span class="stop-square" aria-hidden="true" /></el-button>
          <span class="workbench-send-surface" data-glass-action="primary"><el-button data-icon-only native-type="submit" circle type="primary" :loading="state.sending" :disabled="!canSend" :aria-label="state.running ? '补充要求并排队' : '发送需求'"><el-icon><Top /></el-icon></el-button></span>
        </div>
      </div>
    </form>
    <div class="workbench-composer-hint"><span>{{ pending ? '等待你的回应' : state.stopping ? '已请求停止，等待执行状态更新' : state.running ? '补充要求会进入当前会话队列' : 'Enter 发送 · Shift + Enter 换行' }}</span><span>参考资料仅影响后续消息</span></div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { Close, Document, Paperclip, Setting, Top } from '@element-plus/icons-vue'
import { ElPopover, type ElInput } from 'element-plus'
import type { WorkbenchState } from '@/services/dsh/types'
import { isComposerSubmitKey } from './inputPolicy'

const props = defineProps<{
  modelValue: string
  bases: Array<{ id: string; title: string }>
  selectedBases: string[]
  skill: string
  files: File[]
  state: WorkbenchState
  sourcesError?: string
}>()
const emit = defineEmits<{
  'update:modelValue': [text: string]
  'update:selectedBases': [ids: string[]]
  'update:skill': [name: string]
  'update:files': [files: File[]]
  send: []
  stop: []
  'choose-model': [id: string]
  'choose-workspace': [id: string]
  'remove-queued': [id: string]
  'reload-bases': []
}>()
const fileInput = ref<HTMLInputElement | null>(null)
const textInput = ref<InstanceType<typeof ElInput> | null>(null)
const pending = computed(() => props.state.interactions.length > 0)
const canSend = computed(() => props.state.connection === 'ready' && !props.state.sending && !props.state.stopping && !pending.value && Boolean(props.modelValue.trim() || props.files.length))
function send() { if (canSend.value) emit('send') }
function onKeydown(event: KeyboardEvent) {
  if (!isComposerSubmitKey(event)) return
  event.preventDefault()
  send()
}
function selectFiles(event: Event) {
  const input = event.target as HTMLInputElement
  const selected = [...props.files]
  for (const file of Array.from(input.files ?? [])) {
    if (!selected.some(previous => previous.name === file.name && previous.size === file.size && previous.lastModified === file.lastModified)) selected.push(file)
  }
  input.value = ''
  emit('update:files', selected)
}
function removeFile(index: number) { emit('update:files', props.files.filter((_, position) => index !== position)) }
function formatSize(bytes: number) { return bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${Math.round(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB` }
const skillNames: Record<string, string> = { 'skerry-knowledge': '知识问答', 'skerry-research': '研究与报告', 'skerry-ingest': '知识编译', 'skerry-presentation': '演示文稿' }
function skillLabel(name: string) { return skillNames[name] || name }
defineExpose({ focus: () => textInput.value?.focus() })
</script>
