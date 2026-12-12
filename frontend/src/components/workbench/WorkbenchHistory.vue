<template>
  <section class="workbench-history" aria-label="会话列表">
    <header class="workbench-history-heading"><h2>会话</h2><div class="workbench-actions"><el-button text @click="$emit('new-session')"><el-icon><Plus /></el-icon>新会话</el-button><el-button v-if="closable" data-icon-only text circle aria-label="关闭会话列表" @click="$emit('close')"><el-icon><Close /></el-icon></el-button></div></header>
    <form class="workbench-history-search" @submit.prevent="search"><el-input v-model="query" clearable aria-label="搜索会话内容" placeholder="搜索会话内容" @clear="resetSearch"><template #prefix><el-icon><Search /></el-icon></template></el-input><el-button :loading="searching" native-type="submit" :disabled="!query.trim()">搜索</el-button></form>
    <p v-if="error" class="workbench-inline-error" role="alert">{{ error }}</p>
    <p v-if="searched" class="workbench-history-search-label">搜索结果 <button type="button" @click="resetSearch">返回全部会话</button></p>
    <div class="workbench-history-list">
      <button v-for="session in shownSessions" :key="session.id" type="button" class="workbench-history-item" :class="{ selected: state.sessionId === session.id }" :aria-current="state.sessionId === session.id ? 'true' : undefined" @click="$emit('select', session.id)"><span class="workbench-history-title"><el-icon v-if="session.child"><Connection /></el-icon><span>{{ session.title || '未命名会话' }}</span><i v-if="session.running" class="workbench-live-dot" aria-label="正在执行" /></span><small>{{ dateLabel(session.updatedAt) }}<span v-if="session.cwd"> · {{ workspaceName(session.cwd) }}</span></small></button>
      <p v-if="!shownSessions.length && !searching" class="workbench-empty-note">{{ searched ? '没有找到匹配的会话' : '还没有会话，从一个问题开始。' }}</p>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { Close, Connection, Plus, Search } from '@element-plus/icons-vue'
import type { WorkbenchController, WorkbenchSession, WorkbenchState } from '@/services/dsh/types'

const props = withDefaults(defineProps<{ state: WorkbenchState; controller: WorkbenchController; closable?: boolean }>(), { closable: true })
defineEmits<{ select: [id: string]; 'new-session': []; close: [] }>()
const query = ref('')
const results = ref<WorkbenchSession[]>([])
const searched = ref(false)
const searching = ref(false)
const error = ref('')
let searchVersion = 0
const shownSessions = computed(() => searched.value ? results.value : props.state.sessions)
async function search() {
  if (!query.value.trim()) { resetSearch(); return }
  const version = ++searchVersion
  searching.value = true
  error.value = ''
  try {
    const sessions = await props.controller.searchSessions(query.value.trim())
    if (version === searchVersion) { results.value = sessions; searched.value = true }
  } catch (failure) { if (version === searchVersion) error.value = (failure as Error).message }
  finally { if (version === searchVersion) searching.value = false }
}
function resetSearch() { ++searchVersion; searching.value = false; searched.value = false; results.value = []; error.value = '' }
function dateLabel(value: number) {
  const date = new Date(value)
  return Number.isFinite(date.getTime()) ? new Intl.DateTimeFormat('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(date) : ''
}
function workspaceName(path: string) { const parts = path.split(/[\\/]/).filter(Boolean); return parts[parts.length - 1] || path }
onBeforeUnmount(() => { ++searchVersion })
</script>
