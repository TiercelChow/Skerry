<template>
  <div class="workbench-composer-wrap">
    <div v-if="state.queue.length" class="workbench-queue" aria-label="等待处理的补充要求">
      <div class="workbench-queue-heading"><span>已排队 {{ state.queue.length }} 条</span><small>会在当前会话中处理</small></div>
      <div v-for="item in state.queue" :key="item.id" class="workbench-queue-item">
        <p>{{ item.text || '附件消息' }}</p>
        <el-button data-icon-only text circle aria-label="移除这条排队消息" :disabled="state.connection !== 'ready'" @click="$emit('remove-queued', item.id)"><el-icon><Close /></el-icon></el-button>
      </div>
    </div>
    <form class="workbench-composer knowledge-surface" data-glass="floating" data-glass-rim aria-label="会话输入" @submit.prevent="send">
      <input ref="fileInput" hidden type="file" multiple @change="selectFiles" />
      <div v-if="selectedBases.length" class="workbench-attached-files" aria-label="已选知识库">
        <span v-for="id in selectedBases" :key="id" class="workbench-attached-file is-base">
          <el-icon><Collection /></el-icon><span>{{ baseName(id) }}</span>
          <button type="button" data-icon-only :aria-label="'移除知识库 ' + baseName(id)" :disabled="state.sending" @click="toggleBase(id)"><el-icon><Close /></el-icon></button>
        </span>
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
        :autosize="{ minRows: 1, maxRows: 7 }"
        :placeholder="pending ? '可以保留草稿，先回应上方请求再发送' : '输入问题，或描述你想完成的任务…'"
        aria-label="输入你的需求" title="Enter 发送 · Shift + Enter 换行"
        class="workbench-draft-input"
        :disabled="state.sending"
        @update:model-value="$emit('update:modelValue', $event)"
        @keydown="onKeydown"
      />
      <div class="workbench-composer-footer">
        <div class="workbench-composer-settings">
          <button data-icon-only type="button" class="composer-tool" aria-label="添加文件" title="添加文件" :disabled="state.sending" @click="fileInput?.click()"><el-icon><Paperclip /></el-icon></button>
          <el-popover placement="top-start" :width="260" trigger="click">
            <template #reference>
              <button type="button" class="composer-tool composer-bases" aria-label="选择会话知识库" title="选择会话知识库" :class="{ active: selectedBases.length }" :disabled="state.sending">
                <el-icon><Collection /></el-icon><span>知识库</span>
              </button>
            </template>
            <div class="composer-menu">
              <strong>会话知识库</strong>
              <input v-if="bases.length > 6" v-model="filter" aria-label="筛选知识库" placeholder="筛选知识库" />
              <button v-if="sourcesError" type="button" @click="$emit('reload-bases')">读取失败，点击重试</button>
              <p v-else-if="!bases.length">暂无可用知识库</p>
              <p v-else-if="!filteredBases.length">没有匹配的知识库</p>
              <button v-for="base in filteredBases" :key="base.id" type="button" :aria-pressed="selectedBases.includes(base.id)" :disabled="state.sending" @click="toggleBase(base.id)">
                <span>{{ base.title }}</span><el-icon v-if="selectedBases.includes(base.id)"><Check /></el-icon>
              </button>
            </div>
          </el-popover>
          <el-popover v-model:visible="skillOpen" placement="top-start" :width="260" trigger="click">
            <template #reference>
              <button type="button" class="composer-tool" aria-label="选择 Skill" :title="skillLabel(skill) || '选择 Skill'" :class="{ active: skill }" :disabled="state.sending">
                <el-icon><MagicStick /></el-icon><span>{{ skillLabel(skill) || '技能' }}</span>
              </button>
            </template>
            <div class="composer-menu composer-skill-menu">
              <button type="button" :aria-pressed="!skill" @click="selectSkill('')">
                <span>自动选择</span><el-icon v-if="!skill"><Check /></el-icon>
              </button>
              <strong v-if="builtInSkills.length" class="skill-group-title">Skerry 内置能力</strong>
              <button v-for="item in builtInSkills" :key="item.name" type="button" :title="item.description" :aria-pressed="item.name === skill" @click="selectSkill(item.name)">
                <span class="skill-item-copy">
                  <span>{{ skillLabel(item.name) }}</span>
                  <small v-if="skillHint(item.name, item.description)">{{ skillHint(item.name, item.description) }}</small>
                </span>
                <el-icon v-if="item.name === skill"><Check /></el-icon>
              </button>
              <template v-if="extraSkills.length">
                <button type="button" class="skill-extra-toggle" @click.stop="showExtraSkills = !showExtraSkills">
                  <span>{{ showExtraSkills ? '收起扩展技能' : `更多扩展技能 (${extraSkills.length})` }}</span>
                </button>
                <template v-if="showExtraSkills">
                  <button v-for="item in extraSkills" :key="item.name" type="button" :title="item.description" :aria-pressed="item.name === skill" @click="selectSkill(item.name)">
                    <span>{{ skillLabel(item.name) }}</span><el-icon v-if="item.name === skill"><Check /></el-icon>
                  </button>
                </template>
              </template>
            </div>
          </el-popover>
        </div>
        <div class="workbench-send-actions">
          <el-popover v-model:visible="modelOpen" placement="top-end" :width="260" trigger="click">
            <template #reference>
              <button type="button" class="composer-tool composer-model" aria-label="当前会话模型" :title="modelLabel" :disabled="state.sending || !state.models.length || state.connection !== 'ready'">
                <el-icon class="model-icon"><Cpu /></el-icon><span>{{ modelLabel.split(' · ')[0] }}</span><el-icon><ArrowDown /></el-icon>
              </button>
            </template>
            <div class="composer-menu">
              <strong>会话模型</strong>
              <button v-for="model in state.models" :key="model.id" type="button" :disabled="!model.available || state.sending" :aria-pressed="model.id === state.modelId" @click="selectModel(model.id)">
                <span>{{ model.label }}</span><el-icon v-if="model.id === state.modelId"><Check /></el-icon>
              </button>
            </div>
          </el-popover>
          <el-button v-if="state.running" data-icon-only circle class="workbench-stop" :loading="state.stopping" :disabled="state.stopping || state.connection !== 'ready'" aria-label="停止本轮" @click="$emit('stop')"><span class="stop-square" aria-hidden="true" /></el-button>
          <span class="workbench-send-surface" :class="{ disabled: !canSend }">
            <el-button class="workbench-send" data-icon-only native-type="submit" circle :type="canSend ? 'primary' : 'default'" :loading="state.sending" :disabled="!canSend" :aria-label="state.running ? '补充要求并排队' : '发送需求'"><el-icon><Top /></el-icon></el-button>
          </span>
        </div>
      </div>
    </form>
    <div v-if="pending || state.running || state.stopping" class="workbench-composer-hint"><span>{{ pending ? '等待你的回应' : state.stopping ? '已请求停止，等待执行状态更新' : '补充要求会进入当前会话队列' }}</span></div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { ArrowDown, Check, Close, Collection, Cpu, Document, MagicStick, Paperclip, Top } from '@element-plus/icons-vue'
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
  'remove-queued': [id: string]
  'reload-bases': []
}>()
const skillOpen = ref(false)
const showExtraSkills = ref(false)
const modelOpen = ref(false)
const filter = ref('')
const filteredBases = computed(() => props.bases.filter(base => base.title.toLocaleLowerCase().includes(filter.value.trim().toLocaleLowerCase())))
const modelLabel = computed(() => props.state.models.find(m => m.id === props.state.modelId)?.label || props.state.modelId || '默认模型')
function baseName(id: string) { return props.bases.find(base => base.id === id)?.title || '不可用的知识库' }
function toggleBase(id: string) {
  emit('update:selectedBases', props.selectedBases.includes(id) ? props.selectedBases.filter(base => base !== id) : [...props.selectedBases, id])
}
function selectSkill(name: string) { skillOpen.value = false; emit('update:skill', name) }
function selectModel(id: string) { modelOpen.value = false; emit('choose-model', id) }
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
const skillNames: Record<string, string> = { 'skerry-knowledge': '知识问答', 'skerry-research': '研究与报告', 'skerry-ingest': '知识编译', 'skerry-lint': '知识体检', 'skerry-presentation': '演示文稿' }
const skillHints: Record<string, string> = {
  'skerry-knowledge': '检索主题目录与原文并带来源作答',
  'skerry-research': '多视角取证与深度研究报告',
  'skerry-ingest': '编译跨章节互联主题 Wiki 草稿',
  'skerry-lint': '检查知识库断链、缺口与过期来源',
  'skerry-presentation': '生成故事板与原生可编辑 PPTX',
}
const builtInSkills = computed(() => props.state.skills.filter(s => s.name in skillNames))
const extraSkills = computed(() => props.state.skills.filter(s => !(s.name in skillNames)))
function skillLabel(name: string) { return skillNames[name] || name }
function skillHint(name: string, fallback?: string) { return skillHints[name] || (fallback ? fallback.slice(0, 28) : '') }
defineExpose({ focus: () => textInput.value?.focus() })
</script>

<style scoped>
.composer-skill-menu .skill-group-title {
  margin-top: 6px;
  padding: 4px 10px 2px;
  font-size: 11px;
  color: var(--text-faint);
}
.composer-skill-menu .skill-item-copy {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 1px;
  min-width: 0;
}
.composer-skill-menu .skill-item-copy small {
  font-size: 11px;
  color: var(--text-faint);
  font-weight: 400;
  line-height: 1.35;
}
.composer-skill-menu .skill-extra-toggle {
  margin-top: 4px;
  border-top: 1px solid var(--border-faint);
  color: var(--text-muted);
  font-size: 12px;
}
</style>
