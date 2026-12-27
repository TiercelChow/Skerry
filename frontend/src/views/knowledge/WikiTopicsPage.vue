<template>
  <section class="wiki-standalone-page" aria-label="主题 Wiki 工作区">
    <header class="wiki-page-header">
      <div class="wiki-page-heading">
        <RouterLink to="/knowledge" class="wiki-back-link">
          <el-icon><ArrowLeft /></el-icon>
          <span>书籍知识库</span>
        </RouterLink>
        <span class="wiki-crumb-sep" aria-hidden="true">/</span>
        <h1 class="page-title">主题 Wiki</h1>
      </div>
    </header>
    <div class="wiki-standalone-body">
      <WikiTopics :compiling="workbench.state.sending" @compile="compileBase" @lint="lintBase" />
    </div>
  </section>
</template>

<script setup lang="ts">
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import { ArrowLeft } from '@element-plus/icons-vue'
import WikiTopics from './WikiTopics.vue'
import { listBookKnowledgeBases } from '@/api/knowledge'
import { startCompilation, startLint } from '@/services/dsh/libraries'
import { useWorkbench } from '@/services/dsh/workbench'

const router = useRouter()
const workbench = useWorkbench()

async function resolveCard(id: string) {
  const response = await listBookKnowledgeBases()
  if (response.status !== 'success' || !response.result) return null
  return response.result.items.find(item => item.knowledge_base?.id === id) ?? null
}

async function compileBase(id: string) {
  const card = await resolveCard(id)
  const base = card?.knowledge_base
  if (!card || !base || base.lifecycle !== 'active' || !base.source_available || workbench.state.sending) {
    ElMessage.error('知识库当前不可编译，请检查来源状态。')
    return
  }
  void startCompilation(workbench, { id: base.id, title: base.book_name || card.book.name })
    .catch(error => ElMessage.error('编译提交未确认：' + (error as Error).message))
  void router.push('/knowledge/agent')
}

async function lintBase(id: string) {
  const card = await resolveCard(id)
  const base = card?.knowledge_base
  if (!card || !base || base.lifecycle !== 'active' || !base.source_available || workbench.state.sending) {
    ElMessage.error('知识库当前不可体检，请检查来源状态。')
    return
  }
  void startLint(workbench, { id: base.id, title: base.book_name || card.book.name })
    .catch(error => ElMessage.error('体检提交未确认：' + (error as Error).message))
  void router.push('/knowledge/agent')
}
</script>

<style scoped>
.wiki-standalone-page {
  height: calc(100vh - 64px);
  height: calc(100dvh - 64px);
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-height: 0;
}
.wiki-page-header {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.wiki-page-heading {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.wiki-back-link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 32px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid var(--border-subtle);
  background: var(--glass-control-fill);
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 560;
  text-decoration: none;
  transition: background-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.wiki-back-link:hover {
  background: var(--glass-selection-fill);
  color: var(--text-primary);
}
.wiki-crumb-sep {
  color: var(--text-faint);
  font-size: 15px;
}
.wiki-standalone-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
@media (max-width: 768px) {
  .wiki-standalone-page {
    height: auto;
    min-height: 100%;
  }
}
</style>
