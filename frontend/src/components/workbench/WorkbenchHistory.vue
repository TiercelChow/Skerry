<template>
  <section class="workbench-history" aria-label="会话列表">
    <header class="workbench-history-heading">
      <h2>最近会话</h2>
      <div v-if="closable" class="workbench-actions">
        <el-button text :disabled="state.sending" @click="$emit('new-session')"><el-icon><Plus /></el-icon>新会话</el-button>
        <el-button data-icon-only text circle aria-label="关闭会话列表" @click="$emit('close')"><el-icon><Close /></el-icon></el-button>
      </div>
    </header>
    <el-select
      v-model="filter" class="history-base-filter knowledge-select is-fluid" aria-label="按知识库筛选会话"
      popper-class="system-select-popper" placement="bottom-start" :offset="0"
      :fit-input-width="true" :empty-values="[null, undefined]"
    >
      <template #prefix><el-icon><Collection /></el-icon></template>
      <el-option label="全部知识库" value="" />
      <el-option v-for="base in bases" :key="base.id" :value="base.id" :label="base.title">
        <span class="history-base-title" :title="base.title">{{ base.title }}</span>
      </el-option>
      <el-option label="未绑定知识库" value="unbound" />
    </el-select>
    <form class="workbench-history-search" @submit.prevent="search">
      <el-input v-model="query" clearable aria-label="搜索会话内容" placeholder="搜索会话" @input="resetSearch">
        <template #prefix><el-icon><Search /></el-icon></template>
        <template #suffix><button v-if="query.trim()" data-icon-only type="submit" aria-label="搜索正文" :disabled="searching"><el-icon><Right /></el-icon></button></template>
      </el-input>
    </form>
    <p v-if="error" class="workbench-inline-error" role="alert">{{ error }}</p>
    <p v-if="searched" class="workbench-history-search-label">{{ titleOnly ? '正文搜索不可用，仅匹配标题' : '搜索结果' }} <button type="button" @click="query = ''; resetSearch()">返回全部会话</button></p>
    <div class="workbench-history-list">
      <button v-for="session in shownSessions" :key="session.id" type="button" class="workbench-history-item"
        :class="{ selected: state.sessionId === session.id }" :title="session.title"
        :aria-current="state.sessionId === session.id ? 'true' : undefined" :disabled="state.sending"
        @click="$emit('select', session.id)">
        <span class="workbench-history-title"><span>{{ session.title }}</span><i v-if="session.running" class="workbench-live-dot" aria-label="正在执行" /></span>
        <small class="session-info"><span :title="baseLabel(session.baseIds)">{{ baseLabel(session.baseIds) }}</span><time>{{ dateLabel(session.updatedAt) }}</time></small>
      </button>
      <p v-if="!shownSessions.length && !searching" class="workbench-empty-note">{{ query.trim() || filter ? '没有匹配的会话' : state.connection === 'ready' ? '还没有会话' : '等待连接…' }}</p>
    </div>
    <div class="workbench-folder" :title="state.workspacePath"><el-icon><FolderOpened /></el-icon>Skerry 工作区</div>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { Close, Collection, FolderOpened, Plus, Right, Search } from '@element-plus/icons-vue'
import { matchesLibrary } from '@/services/dsh/libraries'
import type { WorkbenchController, WorkbenchState } from '@/services/dsh/types'

const props = withDefaults(defineProps<{ bases: Array<{ id: string; title: string }>; state: WorkbenchState; controller: WorkbenchController; closable?: boolean }>(), { closable: true })
defineEmits<{ select: [id: string]; 'new-session': []; close: [] }>()
const filter = defineModel<string>('filter', { default: '' })
const titles = computed(() => new Map(props.bases.map(base => [base.id, base.title])))
function baseLabel(ids?: string[]) {
  if (!ids) return '待确认'
  return ids.map(id => titles.value.get(id) || '不可用的知识库').join('、') || '未绑定'
}
const query = ref('')
const results = ref<string[]>([])
const searched = ref(false)
const titleOnly = ref(false)
const searching = ref(false)
const error = ref('')
let searchVersion = 0
const shownSessions = computed(() => {
  const text = query.value.trim().toLocaleLowerCase()
  const hits = new Set(results.value)
  return props.state.sessions.filter(s => !s.child && matchesLibrary(s.baseIds, filter.value) && (hits.has(s.id) || s.title.toLocaleLowerCase().includes(text)))
})
async function search() {
  if (!query.value.trim()) { resetSearch(); return }
  const version = ++searchVersion
  searching.value = true
  error.value = ''
  try {
    const response = await props.controller.searchSessions(query.value.trim())
    if (version === searchVersion) { results.value = response.sessions.map(s => s.id); titleOnly.value = response.titleOnly; searched.value = true }
  } catch (failure) { if (version === searchVersion) error.value = (failure as Error).message }
  finally { if (version === searchVersion) searching.value = false }
}
function resetSearch() { ++searchVersion; searching.value = false; searched.value = false; results.value = []; error.value = '' }
function dateLabel(value: number) {
  const date = new Date(value)
  return Number.isFinite(date.getTime()) ? new Intl.DateTimeFormat('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(date) : ''
}
onBeforeUnmount(() => { ++searchVersion })
</script>
