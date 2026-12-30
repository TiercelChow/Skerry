<template>
  <div class="code-repo-page">
    <header class="page-header">
      <div>
        <h1 class="page-title">代码仓管理</h1>
      </div>
      <div class="header-actions">
        <UiAction :icon="Refresh" label="刷新仓库" :loading="loading" @click="loadRepos" />
        <el-button type="primary" aria-label="注册仓库" title="注册仓库" @click="showAddDialog = true">
          <el-icon><Plus /></el-icon><span v-if="!isMobile">注册仓库</span>
        </el-button>
      </div>
    </header>

    <!-- 仓库列表 -->
    <TransitionGroup name="collection-flow" tag="div" class="repo-grid" v-if="repos.length > 0" @before-leave="freezeCollectionLeave" @before-enter="resetCollectionEnter">
      <div v-for="repo in repos" :key="repo.name" class="repo-card" data-glass="card">
        <div class="repo-header">
          <div class="repo-name">{{ repo.name }}</div>
          <el-tag :type="repo.is_dirty ? 'warning' : 'success'">
            {{ repo.is_dirty ? '有未提交' : '干净' }}
          </el-tag>
        </div>
        <div class="repo-branch">
          <el-icon><Connection /></el-icon>
          <span class="repo-branch-name">{{ repo.current_branch }}</span>
        </div>
        <button type="button" class="repo-path" :title="`${repo.path}（点击复制）`" @click="copyRepoPath(repo.path)">
          <span>{{ compactPath(repo.path) }}</span>
        </button>
        <div class="repo-lang-summary" v-if="repo.languages && Object.keys(repo.languages).length > 0">
          <div class="lang-bar" role="img" :aria-label="`${repo.name} 语言占比`">
            <span
              v-for="seg in sortedLanguages(repo.languages)"
              :key="seg.lang"
              class="lang-bar-seg"
              :style="{ width: `${Math.max(2, seg.pct)}%`, background: langColor(seg.lang) }"
              :title="`${seg.lang} ${seg.pct.toFixed(1)}%`"
            />
          </div>
          <div class="repo-meta">
            <span v-for="seg in visibleLangLegend(repo.languages)" :key="seg.lang" class="lang-tag">
              <i class="lang-dot" :style="{ background: seg.color }" aria-hidden="true"></i>
              {{ seg.lang }} {{ seg.pct.toFixed(0) }}%
            </span>
          </div>
        </div>
        <div class="repo-actions">
          <template v-if="!isMobile">
            <UiAction :icon="Delete" label="移出列表" @click="confirmRemoveRepo(repo)" />
            <el-button size="small" @click="viewDetail(repo.name)">
              <el-icon><View /></el-icon><span>查看详情</span>
            </el-button>
            <el-button size="small" type="primary" @click="openRepo(repo)">
              <el-icon><Monitor /></el-icon><span>VSCode 打开</span>
            </el-button>
          </template>
          <template v-else>
            <UiAction :icon="View" label="查看仓库详情" @click="viewDetail(repo.name)" />
            <UiAction :icon="CopyDocument" label="复制仓库路径" @click="openRepo(repo)" />
            <UiAction :icon="Delete" label="移出列表" @click="confirmRemoveRepo(repo)" />
          </template>
        </div>
      </div>
    </TransitionGroup>

    <el-empty v-else-if="!loading" description="暂无注册的代码仓库">
      <el-button data-icon-only type="primary" class="ui-icon-action" aria-label="注册第一个仓库" title="注册仓库" @click="showAddDialog = true"><el-icon><Plus /></el-icon></el-button>
    </el-empty>

    <!-- 仓库详情对话框 -->
    <el-dialog v-model="showDetailDialog" class="repo-detail-dialog" title="仓库详情" width="720px" align-center destroy-on-close v-if="selectedRepo">
      <div class="repo-detail-content" tabindex="0" role="region" aria-label="仓库详情内容">
        <el-descriptions :column="isMobile ? 1 : 2" border>
          <el-descriptions-item label="名称">{{ selectedRepo.name }}</el-descriptions-item>
          <el-descriptions-item label="分支">{{ selectedRepo.current_branch }}</el-descriptions-item>
          <el-descriptions-item label="HEAD">{{ selectedRepo.head_hash?.substring(0, 7) || '-' }}</el-descriptions-item>
          <el-descriptions-item label="总提交数">
            <span :title="(selectedRepo.total_commits || 0) >= 1000 ? '仅统计最近 1000 次提交' : undefined">
              {{ (selectedRepo.total_commits || 0) >= 1000 ? '1000+' : (selectedRepo.total_commits || 0) }}
            </span>
          </el-descriptions-item>
          <el-descriptions-item label="贡献者" :span="isMobile ? 1 : 2">
            <template v-if="selectedRepo.contributors?.length">
              <span>{{ (contributorsExpanded ? selectedRepo.contributors : selectedRepo.contributors.slice(0, 8)).join(', ') }}</span>
              <button
                v-if="selectedRepo.contributors.length > 8"
                type="button"
                class="contributors-toggle"
                @click="contributorsExpanded = !contributorsExpanded"
              >
                {{ contributorsExpanded ? '收起' : `展开其余 ${selectedRepo.contributors.length - 8} 位` }}
              </button>
            </template>
            <template v-else>无</template>
          </el-descriptions-item>
          <el-descriptions-item label="路径" :span="isMobile ? 1 : 2">
            <span class="detail-path">{{ selectedRepo.path }}</span>
          </el-descriptions-item>
          <el-descriptions-item label="语言统计" :span="isMobile ? 1 : 2" v-if="selectedRepo.languages && Object.keys(selectedRepo.languages).length > 0">
            <div class="language-tags">
              <el-tag v-for="(ratio, lang) in selectedRepo.languages" :key="lang" effect="plain">
                {{ lang }} {{ (ratio * 100).toFixed(0) }}%
              </el-tag>
            </div>
          </el-descriptions-item>
        </el-descriptions>

        <div class="commits-section">
          <h4>最近提交</h4>
          <div v-if="selectedRepo.recent_commits && selectedRepo.recent_commits.length > 0" class="commit-list">
            <div v-for="commit in selectedRepo.recent_commits" :key="commit.hash" class="commit-item">
              <span class="commit-hash">{{ commit.hash?.substring(0, 7) || '-' }}</span>
              <span class="commit-msg">{{ commit.message || '无提交消息' }}</span>
              <span class="commit-author">{{ commit.author || '未知' }}</span>
            </div>
          </div>
          <div v-else class="no-commits">
            <el-empty description="暂无提交记录" :image-size="60" />
          </div>
        </div>
      </div>
    </el-dialog>

    <!-- 注册仓库对话框 -->
    <el-dialog v-model="showAddDialog" title="注册代码仓库" width="440px">
      <el-form :model="addForm" label-position="top">
        <el-form-item label="仓库路径" required>
          <div class="repo-path-input-row">
            <el-input v-model="addForm.path" placeholder="/path/to/repo" />
            <UiAction :icon="FolderOpened" label="浏览本地文件夹" @click="showPathPicker = true" />
          </div>
        </el-form-item>
        <el-form-item label="仓库名称" required>
          <el-input v-model="addForm.name" placeholder="my-project" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="showAddDialog = false">取消</el-button>
        <el-button type="primary" @click="registerRepo" :loading="adding">注册</el-button>
      </template>
    </el-dialog>

    <PathPickerModal
      v-model="showPathPicker"
      :initial-path="addForm.path"
      @select="onPickedRepoPath"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted } from 'vue'
import { useRoute } from 'vue-router'
import { addCodeRepo, listCodeRepos, getRepoDetail, openInVscode, removeCodeRepo } from '@/api'
import { Refresh, Plus, Connection, View, Monitor, CopyDocument, Delete, FolderOpened } from '@element-plus/icons-vue'
import { freezeCollectionLeave, resetCollectionEnter } from '@/utils/collectionMotion'
import UiAction from '@/components/motion/UiAction'
import PathPickerModal from '@/components/reader/PathPickerModal.vue'
import { ElDescriptions, ElDescriptionsItem, ElMessage, ElMessageBox } from 'element-plus'

interface RepoInfo {
  name: string
  path: string
  current_branch: string
  is_dirty: boolean
  languages: Record<string, number>
  language_stats?: Record<string, number>
  linked_notes_count: number
}

interface RepoDetail extends RepoInfo {
  head_hash: string
  total_commits: number
  contributors: string[]
  branches: string[]
  recent_commits: Array<{ hash: string; author: string; message: string; timestamp: string }>
}

const repos = ref<RepoInfo[]>([])
const loading = ref(false)
const showAddDialog = ref(false)
const showPathPicker = ref(false)
const showDetailDialog = ref(false)
const adding = ref(false)
const selectedRepo = ref<RepoDetail | null>(null)
const contributorsExpanded = ref(false)
const addForm = ref({ path: '', name: '' })
const route = useRoute()
const windowWidth = ref(window.innerWidth)
const isMobile = computed(() => windowWidth.value <= 768)
function onResize() { windowWidth.value = window.innerWidth }

const LANG_COLORS: Record<string, string> = {
  TypeScript: '#3178c6',
  JavaScript: '#f1e05a',
  Python: '#3572a5',
  Rust: '#dea584',
  Vue: '#41b883',
  Go: '#00add8',
  'C++': '#f34b7d',
  C: '#555555',
  Markdown: '#5c6bc0',
  JSON: '#8c92ac',
  Shell: '#89e051',
  YAML: '#cb171e',
  TOML: '#9c4221',
  SQL: '#e38c00',
  HTML: '#e34c26',
  CSS: '#563d7c',
}

function langColor(lang: string) {
  return LANG_COLORS[lang] || '#7c85a6'
}

function sortedLanguages(langs: Record<string, number>) {
  return Object.entries(langs)
    .map(([lang, ratio]) => ({ lang, pct: ratio * 100 }))
    .filter(item => item.pct >= 0.5)
    .sort((a, b) => b.pct - a.pct)
}

function visibleLangLegend(langs: Record<string, number>) {
  const all = sortedLanguages(langs)
  const top = all.slice(0, 4).map(seg => ({ lang: seg.lang, pct: seg.pct, color: langColor(seg.lang) }))
  if (all.length > 4) {
    const restPct = all.slice(4).reduce((sum, seg) => sum + seg.pct, 0)
    if (restPct >= 0.5) {
      top.push({ lang: '其他', pct: restPct, color: '#9ca3af' })
    }
  }
  return top
}

function compactPath(path: string) {
  if (path.length <= 46) return path
  const parts = path.split('/').filter(Boolean)
  if (parts.length <= 3) return path
  return `~/${parts.slice(-3).join('/')}`
}

async function copyRepoPath(path: string) {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(path)
    } else {
      const ta = document.createElement('textarea')
      ta.value = path
      ta.style.position = 'fixed'
      ta.style.opacity = '0'
      document.body.appendChild(ta)
      ta.select()
      document.execCommand('copy')
      document.body.removeChild(ta)
    }
    ElMessage.success('已复制路径')
  } catch {
    ElMessage.info(`路径：${path}`)
  }
}

async function loadRepos() {
  loading.value = true
  try {
    const res = await listCodeRepos() as unknown as { result: { repos: RepoInfo[] } }
    repos.value = res.result?.repos || []
  } catch (e) {
    console.error('加载仓库列表失败:', e)
    repos.value = []
  } finally {
    loading.value = false
  }
}

async function registerRepo() {
  if (!addForm.value.path || !addForm.value.name) {
    ElMessage.warning('请填写完整信息')
    return
  }
  adding.value = true
  try {
    await addCodeRepo(addForm.value.path, addForm.value.name)
    ElMessage.success('仓库注册成功')
    showAddDialog.value = false
    addForm.value = { path: '', name: '' }
    await loadRepos()
  } catch (e) {
    ElMessage.error('注册失败: ' + (e as Error).message)
  } finally {
    adding.value = false
  }
}

async function viewDetail(name: string) {
  try {
    const res = await getRepoDetail(name) as unknown as { result: RepoDetail }
    contributorsExpanded.value = false
    selectedRepo.value = res.result
    showDetailDialog.value = true
  } catch {
    ElMessage.error('获取详情失败')
  }
}

async function openVscode(name: string) {
  try {
    await openInVscode(name)
    ElMessage.success('VSCode 已打开')
  } catch {
    ElMessage.error('打开失败')
  }
}

function onPickedRepoPath(pickedPath: string) {
  addForm.value.path = pickedPath
  if (!addForm.value.name.trim()) {
    const cleaned = pickedPath.replace(/[\\/]+$/, '')
    const base = cleaned.split(/[\\/]/).pop() || ''
    if (base) addForm.value.name = base
  }
}

async function confirmRemoveRepo(repo: RepoInfo) {
  try {
    await ElMessageBox.confirm(
      `确定将「${repo.name}」移出代码仓列表吗？仅取消登记，不会删除磁盘上的本地文件。`,
      '移出代码仓库',
      { confirmButtonText: '移出', cancelButtonText: '取消', type: 'warning' },
    )
  } catch {
    return
  }
  try {
    await removeCodeRepo(repo.name)
    ElMessage.success(`已移出「${repo.name}」`)
    if (selectedRepo.value?.name === repo.name) {
      showDetailDialog.value = false
      selectedRepo.value = null
    }
    await loadRepos()
  } catch (e) {
    ElMessage.error('移出失败: ' + (e as Error).message)
  }
}

async function openRepo(repo: RepoInfo) {
  if (!isMobile.value) {
    await openVscode(repo.name)
    return
  }
  try {
    await navigator.clipboard.writeText(repo.path)
    ElMessage.success('仓库路径已复制')
  } catch {
    ElMessage.info(repo.path)
  }
}

onMounted(async () => {
  window.addEventListener('resize', onResize)
  await loadRepos()
  if (typeof route.query.repo === 'string' && route.query.repo) {
    void viewDetail(route.query.repo)
  }
})
onUnmounted(() => window.removeEventListener('resize', onResize))
</script>

<style scoped>
.code-repo-page {
  width: 100%;
  max-width: var(--page-wide-max-width);
  margin: 0 auto;
  min-height: 100%;
}
.code-repo-page .repo-card {
  animation: fade-in var(--duration-normal) var(--ease-out) both;
}
.code-repo-page .repo-card:nth-child(2) { animation-delay: 0.04s; }
.code-repo-page .repo-card:nth-child(3) { animation-delay: 0.08s; }
.code-repo-page .repo-card:nth-child(4) { animation-delay: 0.12s; }

.repo-grid { position: relative; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 320px), 1fr)); gap: 16px; }
.repo-card { min-width: 0; padding: 20px; border: 1px solid var(--border-faint); border-radius: var(--radius-content); transition: box-shadow var(--duration-fast) var(--ease-out), border-color var(--duration-fast) var(--ease-out); display: flex; flex-direction: column; }
.repo-card:hover { border-color: var(--border-subtle); box-shadow: var(--shadow-md); }
.repo-header { display: flex; justify-content: space-between; align-items: center; gap: 10px; margin-bottom: 8px; }
.repo-name { min-width: 0; overflow-wrap: anywhere; font-size: 16px; font-weight: 650; color: var(--text-primary); letter-spacing: var(--tracking-tight); }
.repo-branch { display: inline-flex; align-items: center; gap: 5px; font-size: 12.5px; font-weight: 550; color: var(--accent); margin-bottom: 6px; }
.repo-branch-name { min-width: 0; overflow-wrap: anywhere; }
.repo-branch :deep(.el-icon) { flex-shrink: 0; }
.repo-path {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  padding: 0;
  border: 0;
  background: transparent;
  text-align: left;
  font-size: 12px;
  color: var(--text-faint);
  font-family: var(--font-mono);
  margin-bottom: 14px;
  cursor: pointer;
}
.repo-path:hover { color: var(--text-secondary); }
.repo-path span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.repo-lang-summary { display: flex; flex-direction: column; gap: 10px; margin-bottom: 14px; }
.lang-bar {
  display: flex;
  height: 7px;
  width: 100%;
  border-radius: 999px;
  overflow: hidden;
  gap: 2px;
  background: var(--surface-subtle);
}
.lang-bar-seg { display: block; height: 100%; border-radius: 2px; }
.repo-meta { display: flex; gap: 8px 12px; flex-wrap: wrap; margin-bottom: 0; }
.lang-tag { display: inline-flex; align-items: center; gap: 5px; max-width: 100%; overflow-wrap: anywhere; font-size: 11.5px; font-weight: 550; padding: 0; border-radius: 999px; background: transparent; color: var(--text-secondary); }
.lang-dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
.repo-actions { display: flex; align-items: center; gap: 8px; margin-top: auto; padding-top: 12px; border-top: 1px solid var(--border-faint); justify-content: flex-end; }
.repo-path-input-row { display: flex; align-items: center; gap: 8px; width: 100%; }
.repo-path-input-row :deep(.el-input) { flex: 1; min-width: 0; }

/* Target only this dialog: Element Plus overlays may render outside the page. */
:global(:root[data-theme] .repo-detail-dialog) {
  display: flex;
  flex-direction: column;
  height: min(640px, calc(var(--visual-viewport-height, 100dvh) - 64px));
  max-width: calc(100vw - 32px);
  overflow: hidden;
}
:global(:root[data-theme] .repo-detail-dialog .el-dialog__header) { flex: none; }
:global(:root[data-theme] .repo-detail-dialog .el-dialog__body) {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}
.repo-detail-content {
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
  -webkit-overflow-scrolling: touch;
}
.repo-detail-content:focus-visible { outline: 2px solid var(--accent-border); outline-offset: -2px; border-radius: 6px; }
:global(:root[data-theme] .repo-detail-dialog .el-descriptions__table) { width: 100%; table-layout: fixed; }
:global(:root[data-theme] .repo-detail-dialog .el-descriptions__label) { width: 92px; }
:global(:root[data-theme] .repo-detail-dialog .el-descriptions__cell) { overflow-wrap: anywhere; }

.commits-section { margin-top: 20px; }
.commits-section h4 { font-size: 15px; font-weight: 600; color: var(--text-primary); margin-bottom: 12px; }
.commit-list { display: flex; flex-direction: column; gap: 8px; }
.commit-item { display: grid; grid-template-columns: 64px minmax(0, 1fr) minmax(0, 112px); gap: 12px; align-items: start; padding: 10px 12px; border-radius: 10px; font-size: 13px; }
.commit-hash { font-family: var(--font-mono); color: var(--accent); font-weight: 500; }
.commit-msg { min-width: 0; color: var(--text-primary); overflow-wrap: anywhere; white-space: pre-wrap; line-height: 1.6; }
.commit-author { min-width: 0; color: var(--text-faint); font-size: 12px; overflow-wrap: anywhere; }
.no-commits { padding: 20px; text-align: center; }
.detail-path { font-family: var(--font-mono); font-size: 12px; color: var(--accent); word-break: break-all; }
.contributors-toggle {
  display: inline-flex;
  margin-left: 8px;
  padding: 2px 8px;
  border: 1px solid var(--border-subtle);
  border-radius: 999px;
  background: var(--surface-subtle);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 560;
  cursor: pointer;
}
.contributors-toggle:hover { background: var(--accent-light); border-color: var(--accent-border); }
.language-tags { display: flex; gap: 6px; flex-wrap: wrap; }
.language-tags :deep(.el-tag) { max-width: 100%; height: auto; min-height: 24px; white-space: normal; overflow-wrap: anywhere; }

@media (min-width: 1680px) {
  .repo-grid { grid-template-columns: repeat(auto-fill, minmax(min(100%, 350px), 1fr)); gap: 20px; }
}

@media (max-width: 768px) {
  :global(:root[data-theme] .repo-detail-dialog) { height: min(720px, calc(var(--visual-viewport-height, 100dvh) - var(--safe-top, 0px) - 24px)); }
  :global(:root[data-theme] .repo-detail-dialog .el-dialog__body) { padding-bottom: calc(16px + var(--safe-bottom, 0px)) !important; }
  .repo-grid { grid-template-columns: minmax(0, 1fr); gap: 12px; }
  .repo-card { padding: 14px; border-radius: 14px; }
  .repo-actions { display: grid; grid-template-columns: repeat(3, 1fr); }
  .repo-actions :deep(.el-button) { width: 100%; margin: 0; }
  .commit-item { display: grid; grid-template-columns: 64px minmax(0, 1fr); gap: 5px 8px; align-items: start; }
  .commit-author { grid-column: 2; }
  .detail-path { font-size: 11px; }
  :deep(.el-descriptions__label) { width: 92px !important; min-width: 92px !important; }
  :deep(.el-dialog__footer) { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  :deep(.el-dialog__footer .el-button) { width: 100%; margin: 0; }
}
</style>
