<template>
  <div class="history-archive">
    <el-button class="history-refresh" text :disabled="resultLoading" :loading="loading" @click="load">刷新</el-button>
    <p class="history-note">历史研究任务及已生成的报告只读保留，新研究、报告与演示文稿可在工作台发起。</p>
    <p v-if="error" class="history-error" role="alert">{{ error }}</p>
    <div v-if="loading" class="knowledge-empty" role="status">正在读取历史成果…</div>
    <p v-else-if="!tasks.length && !error" class="knowledge-empty">没有已保存的历史成果。</p>
    <section v-else-if="tasks.length" class="history-layout">
      <nav class="history-list" aria-label="历史研究任务">
        <button v-for="task in tasks" :key="task.id" type="button" :class="{ selected: selected?.id === task.id }" :disabled="resultLoading" @click="open(task)"><strong>{{ task.title }}</strong><span>{{ task.book_name }} · {{ statusLabels[task.status] || task.status }}</span><small>{{ formatDate(task.updated_at) }}</small></button>
      </nav>
      <article class="history-result knowledge-surface" data-glass="card">
        <p v-if="resultLoading" role="status">正在读取报告…</p>
        <template v-else-if="selected"><h2>{{ selected.title }}</h2><p>{{ selected.description }}</p><p v-if="resultError" class="history-error" role="alert">{{ resultError }}</p><KnowledgeAnswerMarkdown v-if="selected.result_summary" :content="selected.result_summary" :evidence-count="result?.evidence.length ?? 0" @citation="viewCitation" /><p v-else class="history-note">此历史任务没有保存报告正文。</p><section v-if="result?.artifacts.length" class="history-artifacts"><h3>已保存文件</h3><a v-for="artifact in result.artifacts" :key="artifact.id" :href="knowledgeArtifactDownloadUrl(artifact.id)" download>{{ artifact.title }} · {{ artifact.artifact_type.toUpperCase() }} ↓</a></section></template>
        <p v-else>选择一项历史任务，阅读已保存报告或下载成果文件。</p>
      </article>
    </section>
    <KnowledgeCitationPreview v-model="citationVisible" :entry="citationEntry" :run-id="result?.run_id" :source-index="citationIndex" />
  </div>
</template>
<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import KnowledgeAnswerMarkdown from '@/components/knowledge/KnowledgeAnswerMarkdown.vue'
import KnowledgeCitationPreview from '@/components/knowledge/KnowledgeCitationPreview.vue'
import { getKnowledgeTaskResult, knowledgeArtifactDownloadUrl, listKnowledgeTasks, type KnowledgeTask, type KnowledgeTaskExecution, type KnowledgeEntrySummary } from '@/api/knowledge'
const route = useRoute()
const tasks = ref<KnowledgeTask[]>([])
const selected = ref<KnowledgeTask | null>(null)
const result = ref<KnowledgeTaskExecution | null>(null)
const loading = ref(false)
const resultLoading = ref(false)
const error = ref('')
const resultError = ref('')
const citationVisible = ref(false)
const citationEntry = ref<KnowledgeEntrySummary | null>(null)
const citationIndex = ref(0)
const statusLabels: Record<string, string> = { draft: '历史草稿', queued: '历史待运行', running: '历史未完成', completed: '已完成', failed: '历史失败', cancelled: '已取消' }
const formatDate = (value: string) => new Date(value).toLocaleString('zh-CN')
async function load() { loading.value = true; error.value = ''; try { const response = await listKnowledgeTasks(typeof route.query.base === 'string' ? route.query.base : undefined); if (response.status !== 'success' || !response.result) throw new Error(response.error?.message || '历史成果读取失败'); tasks.value = response.result.tasks; const target = tasks.value.find(task => task.id === (selected.value?.id ?? route.query.task)) ?? tasks.value[0]; selected.value = null; result.value = null; if (target) await open(target) } catch (failure) { error.value = (failure as Error).message } finally { loading.value = false } }
async function open(task: KnowledgeTask) { selected.value = task; result.value = null; resultLoading.value = true; resultError.value = ''; try { const response = await getKnowledgeTaskResult(task.id); if (response.status !== 'success' || !response.result) throw new Error(response.error?.message || '此历史任务没有可用的报告结果'); result.value = response.result; selected.value = response.result.task } catch (failure) { resultError.value = (failure as Error).message } finally { resultLoading.value = false } }
function viewCitation(index: number) { citationIndex.value = index; citationEntry.value = result.value?.evidence[index] ?? null; citationVisible.value = true }
onMounted(load)
</script>
<style scoped>
.history-refresh { float: right; }
.history-note { padding-block: 6px; }
@media(min-width:769px) {
  .history-archive { display:flex; flex-direction:column; height:100%; position:relative; }
  .history-refresh { position:absolute; top:0; right:0; }
  .history-note { padding-right:58px; }
  .history-layout { flex:1; min-height:0; }
  .history-list,.history-result { overflow:auto; min-height:0; }
}
.history-note { font-size:13px; color:var(--text-muted); margin-bottom:16px; }.history-error { color:var(--el-color-danger); overflow-wrap:anywhere; }.history-layout { display:grid; grid-template-columns:minmax(190px, 300px) minmax(0, 1fr); gap:18px; }.history-list { display:grid; gap:10px; align-content:start; }.history-list button { display:grid; gap:7px; text-align:left; color:inherit; font:inherit; padding:16px; background:var(--bg-glass); border:1px solid var(--border-subtle); border-radius:14px; cursor:pointer; overflow-wrap:anywhere; }.history-list .selected { border-color:var(--accent); }.history-list span,.history-list small { color:var(--text-muted); font-size:12px; }.history-result { padding:22px; min-width:0; display:grid; grid-template-columns:minmax(0, 1fr); gap:16px; align-content:start; }.history-result h2 { font-size:20px; }.history-artifacts { display:grid; gap:12px; }.history-artifacts a { color:var(--accent); min-height:44px; display:flex; align-items:center; }
@media(max-width:768px) { .history-layout { grid-template-columns:minmax(0, 1fr); }.history-list { max-height:300px; overflow:auto; }.history-result { padding:14px; } }
</style>
