<template>
  <Teleport to="body">
    <Transition name="cmd-fade">
      <div
        v-if="open"
        class="cmd-overlay"
        role="dialog"
        aria-modal="true"
        aria-label="全局搜索与快速指令"
        @click.self="close"
      >
        <div class="cmd-panel" data-glass="panel">
          <div class="cmd-input-row">
            <el-icon class="cmd-search-icon"><Search /></el-icon>
            <span v-if="isCommandMode" class="cmd-mode-badge">指令</span>
            <input
              ref="inputRef"
              v-model="query"
              type="text"
              class="cmd-input"
              placeholder="搜索藏书、任务、小记、知识库，或输入 > 执行指令…"
              autocomplete="off"
              @keydown="onKeydown"
            />
            <button
              v-if="query"
              data-icon-only
              type="button"
              class="cmd-clear"
              aria-label="清空搜索"
              @click="query = ''"
            >
              <el-icon><Close /></el-icon>
            </button>
            <kbd class="cmd-esc">ESC</kbd>
          </div>

          <div class="cmd-body" role="listbox">
            <div v-if="searching && !items.length" class="cmd-status">
              <el-icon class="is-loading"><Loading /></el-icon>
              <span>正在跨模块检索…</span>
            </div>

            <template v-else-if="groupedItems.length">
              <div v-for="group in groupedItems" :key="group.label" class="cmd-group">
                <div class="cmd-group-label">{{ group.label }}</div>
                <button
                  v-for="item in group.items"
                  :key="item.id"
                  type="button"
                  role="option"
                  class="cmd-item"
                  :class="{ active: activeIndex === item.flatIndex }"
                  :aria-selected="activeIndex === item.flatIndex"
                  @mouseenter="activeIndex = item.flatIndex"
                  @click="runItem(item)"
                >
                  <span class="cmd-item-icon" :class="item.tone">
                    <el-icon><component :is="item.icon" /></el-icon>
                  </span>
                  <span class="cmd-item-copy">
                    <strong>{{ item.title }}</strong>
                    <small v-if="item.subtitle">{{ item.subtitle }}</small>
                  </span>
                  <span v-if="item.shortcut" class="cmd-item-hint">{{ item.shortcut }}</span>
                  <el-icon v-else class="cmd-item-arrow"><ArrowRight /></el-icon>
                </button>
              </div>
            </template>

            <div v-else class="cmd-empty">
              <span>未找到匹配结果，按 Enter 可直接存为时光机小记</span>
            </div>
          </div>

          <footer class="cmd-footer">
            <span><kbd>↑</kbd><kbd>↓</kbd> 选择</span>
            <span><kbd>↵</kbd> 执行</span>
            <span><kbd>{{ '>' }}</kbd> 指令模式</span>
            <span><kbd>ESC</kbd> 关闭</span>
          </footer>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, markRaw, nextTick, onBeforeUnmount, ref, watch, type Component } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import {
  ArrowRight,
  Calendar,
  ChatDotRound,
  Close,
  Document,
  EditPen,
  Files,
  Finished,
  FolderOpened,
  House,
  InfoFilled,
  Loading,
  Notebook,
  Plus,
  Reading,
  Search,
  Setting,
  Sunny,
} from '@element-plus/icons-vue'
import { useAppStore } from '@/stores/app'
import { useBookshelf } from '@/composables/useBookshelf'
import { listTasks } from '@/api/tasks'
import { listBookKnowledgeBases } from '@/api/knowledge'
import { createMemo, listCodeRepos, searchMemos } from '@/api'

function plainExcerpt(value: string) {
  return value
    .replace(/!\[[^\]]*\]\([^)]*\)|!\[\[[^\]]*\]\]/g, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[#>*`_~]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
}

interface RecentVisitRecord {
  id: string
  kind: 'book' | 'task' | 'memo' | 'wiki' | 'repo'
  title: string
  subtitle?: string
  path: string
  query?: Record<string, string>
}

interface PaletteItem {
  id: string
  group: string
  title: string
  subtitle?: string
  shortcut?: string
  tone?: string
  keywords?: string
  icon: Component
  recentMeta?: RecentVisitRecord
  action: () => void | Promise<void>
}

interface IndexedPaletteItem extends PaletteItem {
  flatIndex: number
}

const RECENT_STORAGE_KEY = 'skerry.cmdk.recent'

function loadRecentVisits(): RecentVisitRecord[] {
  try {
    const raw = localStorage.getItem(RECENT_STORAGE_KEY)
    if (!raw) return []
    const parsed = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed
      .filter((r): r is RecentVisitRecord => Boolean(r && typeof r.id === 'string' && typeof r.title === 'string' && typeof r.path === 'string'))
      .slice(0, 5)
  } catch {
    return []
  }
}

function saveRecentVisits(list: RecentVisitRecord[]) {
  try {
    localStorage.setItem(RECENT_STORAGE_KEY, JSON.stringify(list.slice(0, 5)))
  } catch {
    // ignore storage quota errors
  }
}

const appStore = useAppStore()
const router = useRouter()
const shelf = useBookshelf()

const open = computed(() => appStore.commandPaletteOpen)
const query = ref('')
const isCommandMode = computed(() => query.value.trim().startsWith('>'))
const activeIndex = ref(0)
const inputRef = ref<HTMLInputElement | null>(null)
const searching = ref(false)
const quickSaving = ref(false)
const recentVisits = ref<RecentVisitRecord[]>(loadRecentVisits())

function recordRecentVisit(record: RecentVisitRecord) {
  const next = [record, ...recentVisits.value.filter(r => r.id !== record.id)].slice(0, 5)
  recentVisits.value = next
  saveRecentVisits(next)
}

function iconForRecentKind(kind: RecentVisitRecord['kind']): Component {
  if (kind === 'book') return markRaw(Reading)
  if (kind === 'task') return markRaw(Finished)
  if (kind === 'memo') return markRaw(EditPen)
  if (kind === 'wiki') return markRaw(Notebook)
  return markRaw(FolderOpened)
}

const remoteMemoItems = ref<PaletteItem[]>([])
const cachedTasks = ref<Array<{ id: string; root_id: string; title: string; kind: string; role: string; progress_percent: number; end_date: string }>>([])
const cachedBases = ref<Array<{ id: string; name: string; category: string; entryCount: number }>>([])
const cachedRepos = ref<Array<{ name: string; current_branch: string; path: string }>>([])
let searchTimer: number | null = null
let searchGen = 0
let cacheWarming = false

async function warmPaletteData() {
  if (cacheWarming) return
  cacheWarming = true
  try {
    const [, tasksRes, basesRes, reposRes] = await Promise.allSettled([
      shelf.ensureLoaded(),
      listTasks({ include_subtasks: true, limit: 200 }),
      listBookKnowledgeBases(),
      listCodeRepos(),
    ])
    if (tasksRes.status === 'fulfilled' && Array.isArray(tasksRes.value.tasks)) {
      cachedTasks.value = tasksRes.value.tasks.map(t => ({
        id: t.id,
        root_id: t.root_id || t.id,
        title: t.title,
        kind: t.kind,
        role: t.role,
        progress_percent: t.progress_percent,
        end_date: t.end_date,
      }))
    }
    if (basesRes.status === 'fulfilled' && basesRes.value.result?.items) {
      cachedBases.value = basesRes.value.result.items
        .filter(card => Boolean(card.knowledge_base))
        .map(card => ({
          id: card.knowledge_base!.id,
          name: card.book.name,
          category: card.book.category || '',
          entryCount: card.knowledge_base!.entry_count,
        }))
    }
    if (reposRes.status === 'fulfilled') {
      const payload = reposRes.value as unknown as { result?: { repos?: Array<{ name: string; current_branch: string; path: string }> } }
      cachedRepos.value = payload.result?.repos || []
    }
  } finally {
    cacheWarming = false
  }
}

const quickCommands = computed<PaletteItem[]>(() => {
  const themeNext = appStore.theme === 'light' ? '深色' : appStore.theme === 'dark' ? '护眼' : '浅色'
  return [
    {
      id: 'nav-home',
      group: '前往页面',
      title: '首页 · 今日圣殿',
      subtitle: '聚焦此刻阅读与待办推进',
      icon: markRaw(House),
      action: () => { void router.push('/') },
    },
    {
      id: 'nav-reader',
      group: '前往页面',
      title: '阅境轩 · 书架',
      subtitle: '浏览精装书架与继续精读',
      icon: markRaw(Files),
      action: () => { void router.push({ path: '/reader', query: { view: 'shelf' } }) },
    },
    {
      id: 'nav-timeline',
      group: '前往页面',
      title: '时光机',
      subtitle: '时间流、照片墙与记录热力图',
      icon: markRaw(Calendar),
      action: () => { void router.push('/timeline') },
    },
    {
      id: 'nav-tasks',
      group: '前往页面',
      title: '任务中枢',
      subtitle: '管理短期待办与长期目标',
      icon: markRaw(Finished),
      action: () => { void router.push('/tasks') },
    },
    {
      id: 'nav-knowledge',
      group: '前往页面',
      title: '书籍知识库',
      subtitle: '浏览每书独立 Wiki 与编译状态',
      icon: markRaw(Notebook),
      action: () => { void router.push('/knowledge') },
    },
    {
      id: 'nav-agent',
      group: '前往页面',
      title: 'AI 工作台',
      subtitle: '围绕知识库深度问答、研究与产出',
      icon: markRaw(ChatDotRound),
      action: () => { void router.push('/knowledge/agent') },
    },
    {
      id: 'nav-repo',
      group: '前往页面',
      title: '代码仓',
      subtitle: '查看本地 Git 仓库与语言占比',
      icon: markRaw(FolderOpened),
      action: () => { void router.push('/code-repo') },
    },
    {
      id: 'act-new-task',
      group: '快捷操作',
      title: '新建任务',
      subtitle: '打开任务中枢创建待办或长期目标',
      tone: 'is-accent',
      icon: markRaw(Plus),
      action: () => { void router.push({ path: '/tasks', query: { create: '1' } }) },
    },
    {
      id: 'act-theme',
      group: '快捷操作',
      title: `切换外观至${themeNext}模式`,
      subtitle: '在浅色、深色与护眼主题间循环切换',
      icon: markRaw(Sunny),
      action: () => { appStore.toggleTheme() },
    },
    {
      id: 'nav-settings',
      group: '快捷操作',
      title: 'Wiki 配置与 Skills',
      subtitle: '管理本地 AI 工作台连接与技能包',
      icon: markRaw(Setting),
      action: () => { void router.push('/knowledge/settings') },
    },
    {
      id: 'act-about',
      group: '快捷操作',
      title: '关于 Skerry',
      subtitle: '查看版本、运行状态、数据目录与开源仓库',
      keywords: 'about version info github 关于 版本',
      icon: markRaw(InfoFilled),
      action: () => { appStore.openAbout() },
    },
  ]
})

function makeQuickCaptureItem(captureContent: string, group = '快速记录'): PaletteItem {
  return {
    id: `quick-memo-capture-${captureContent}`,
    group,
    title: `存为时光机小记：「${captureContent.length > 36 ? `${captureContent.slice(0, 36)}…` : captureContent}」`,
    subtitle: quickSaving.value ? '正在保存…' : '立即写入时光机，不离开当前页面',
    tone: 'is-accent',
    icon: markRaw(EditPen),
    action: async () => {
      if (quickSaving.value) return
      quickSaving.value = true
      try {
        await createMemo(captureContent)
        ElMessage.success('已保存到时光机')
        window.dispatchEvent(new CustomEvent('skerry-memo-created'))
      } catch {
        ElMessage.error('保存小记失败，请检查本地服务')
      } finally {
        quickSaving.value = false
      }
    },
  }
}

const commandModeActions = computed<PaletteItem[]>(() => [
  {
    id: 'cmd-write-memo',
    group: '快捷指令',
    title: '写小记',
    subtitle: '前往时光机记录想法（或直接输入 > 写小记 正文）',
    keywords: 'memo note write xiaji 记小记 闪念',
    tone: 'is-accent',
    icon: markRaw(EditPen),
    action: () => { void router.push('/timeline') },
  },
  {
    id: 'cmd-new-task',
    group: '快捷指令',
    title: '新建任务',
    subtitle: '打开任务中枢创建待办或长期目标',
    keywords: 'task todo new create renwu 待办',
    tone: 'is-accent',
    icon: markRaw(Plus),
    action: () => { void router.push({ path: '/tasks', query: { create: '1' } }) },
  },
  {
    id: 'cmd-ask-agent',
    group: '快捷指令',
    title: '问 AI 工作台',
    subtitle: '开启基于书籍知识库的深度问答与研究',
    keywords: 'ai agent chat wiki ask gongzuotai 问答',
    tone: 'is-accent',
    icon: markRaw(ChatDotRound),
    action: () => { void router.push('/knowledge/agent') },
  },
  {
    id: 'cmd-theme-light',
    group: '外观切换',
    title: '切换至浅色模式',
    subtitle: appStore.theme === 'light' ? '当前已启用' : '明亮通透的日间玻璃界面',
    keywords: 'theme light day mode 浅色 亮色 主题',
    shortcut: appStore.theme === 'light' ? '当前' : undefined,
    icon: markRaw(Sunny),
    action: () => { appStore.setTheme('light'); ElMessage.success('已切换至浅色模式') },
  },
  {
    id: 'cmd-theme-dark',
    group: '外观切换',
    title: '切换至深色模式',
    subtitle: appStore.theme === 'dark' ? '当前已启用' : '深海暗色高对比沉浸界面',
    keywords: 'theme dark night mode 深色 暗色 夜间 主题',
    shortcut: appStore.theme === 'dark' ? '当前' : undefined,
    icon: markRaw(Sunny),
    action: () => { appStore.setTheme('dark'); ElMessage.success('已切换至深色模式') },
  },
  {
    id: 'cmd-theme-eyecare',
    group: '外观切换',
    title: '切换至护眼模式',
    subtitle: appStore.theme === 'eye-care' ? '当前已启用' : '温暖柔纸色调，适合长时间阅读',
    keywords: 'theme eye care warm sepia 护眼 暖色 主题',
    shortcut: appStore.theme === 'eye-care' ? '当前' : undefined,
    icon: markRaw(Sunny),
    action: () => { appStore.setTheme('eye-care'); ElMessage.success('已切换至护眼模式') },
  },
  ...quickCommands.value.filter(c => c.id.startsWith('nav-') || c.id === 'act-about'),
])

const items = computed<PaletteItem[]>(() => {
  const q = query.value.trim()
  if (!q) {
    const recentItems: PaletteItem[] = recentVisits.value.map(rec => ({
      id: `recent-visit-${rec.id}`,
      group: '最近访问',
      title: rec.title,
      subtitle: rec.subtitle,
      tone: rec.kind === 'book' ? 'is-accent' : undefined,
      icon: iconForRecentKind(rec.kind),
      recentMeta: rec,
      action: () => { void router.push({ path: rec.path, query: rec.query }) },
    }))
    const recentBookIds = new Set(recentVisits.value.filter(r => r.kind === 'book').map(r => r.id))
    const recentBooks = shelf.books.value
      .filter(b => !recentBookIds.has(`book-${b.id}`))
      .slice(0, 3)
      .map((b): PaletteItem => {
        const subtitle = b.kind === 'pdf' ? 'PDF 书籍' : b.kind === 'epub' ? 'EPUB 书籍' : 'Markdown 文集'
        return {
          id: `recent-book-${b.id}`,
          group: '继续阅读',
          title: b.name,
          subtitle,
          tone: 'is-accent',
          icon: markRaw(b.kind === 'pdf' ? Document : Reading),
          recentMeta: { id: `book-${b.id}`, kind: 'book', title: b.name, subtitle, path: '/reader', query: { book: b.id } },
          action: () => { void router.push({ path: '/reader', query: { book: b.id } }) },
        }
      })
    return [...recentItems, ...recentBooks, ...quickCommands.value]
  }

  if (q.startsWith('>')) {
    const rawCmd = q.slice(1).trim()
    const lowerCmd = rawCmd.toLowerCase()
    const directMemoMatch = rawCmd.match(/^(?:写小记|记小记|记|memo)\s+(.+)$/i)
    const directMemo = directMemoMatch ? [makeQuickCaptureItem(directMemoMatch[1].trim(), '立即执行')] : []
    const matched = !lowerCmd
      ? commandModeActions.value
      : commandModeActions.value.filter(item =>
          `${item.title} ${item.subtitle || ''} ${item.keywords || ''}`.toLowerCase().includes(lowerCmd),
        )
    if (directMemo.length) return [...directMemo, ...matched]
    if (matched.length) return matched
    return rawCmd ? [makeQuickCaptureItem(rawCmd, '快捷指令')] : commandModeActions.value
  }

  const lower = q.toLowerCase()

  const matchedBooks: PaletteItem[] = shelf.books.value
    .filter(b => `${b.name} ${b.category || ''} ${b.description || ''} ${b.path || ''}`.toLowerCase().includes(lower))
    .slice(0, 6)
    .map(b => {
      const subtitle = [b.kind === 'pdf' ? 'PDF' : b.kind === 'epub' ? 'EPUB' : '文集', b.category].filter(Boolean).join(' · ')
      return {
        id: `book-${b.id}`,
        group: '阅境轩',
        title: b.name,
        subtitle,
        tone: 'is-accent',
        icon: markRaw(b.kind === 'pdf' ? Document : Reading),
        recentMeta: { id: `book-${b.id}`, kind: 'book', title: b.name, subtitle, path: '/reader', query: { book: b.id } },
        action: () => { void router.push({ path: '/reader', query: { book: b.id } }) },
      }
    })

  const matchedTasks: PaletteItem[] = cachedTasks.value
    .filter(t => t.title.toLowerCase().includes(lower))
    .slice(0, 6)
    .map(t => {
      const subtitle = `${t.role === 'subtask' ? '子任务' : t.kind === 'long' ? `长期 · ${t.progress_percent}%` : '待办'} · ${t.end_date} 截止`
      return {
        id: `task-${t.id}`,
        group: '任务中枢',
        title: t.title,
        subtitle,
        icon: markRaw(Finished),
        recentMeta: { id: `task-${t.root_id}`, kind: 'task', title: t.title, subtitle, path: '/tasks', query: { view: 'tasks', task: t.root_id } },
        action: () => { void router.push({ path: '/tasks', query: { view: 'tasks', task: t.root_id } }) },
      }
    })

  const matchedBases: PaletteItem[] = cachedBases.value
    .filter(base => `${base.name} ${base.category}`.toLowerCase().includes(lower))
    .slice(0, 4)
    .map(base => {
      const subtitle = `${base.entryCount} 章节已索引`
      return {
        id: `wiki-${base.id}`,
        group: '书籍知识库',
        title: base.name,
        subtitle,
        icon: markRaw(Notebook),
        recentMeta: { id: `wiki-${base.id}`, kind: 'wiki', title: base.name, subtitle, path: `/knowledge/wiki/${base.id}` },
        action: () => { void router.push({ path: `/knowledge/wiki/${base.id}` }) },
      }
    })

  const matchedRepos: PaletteItem[] = cachedRepos.value
    .filter(repo => `${repo.name} ${repo.current_branch}`.toLowerCase().includes(lower))
    .slice(0, 4)
    .map(repo => {
      const subtitle = `${repo.current_branch} · ${repo.path}`
      return {
        id: `repo-${repo.name}`,
        group: '代码仓',
        title: repo.name,
        subtitle,
        icon: markRaw(FolderOpened),
        recentMeta: { id: `repo-${repo.name}`, kind: 'repo', title: repo.name, subtitle, path: '/code-repo', query: { repo: repo.name } },
        action: () => { void router.push({ path: '/code-repo', query: { repo: repo.name } }) },
      }
    })

  const matchedCommands = quickCommands.value.filter(
    item => item.title.toLowerCase().includes(lower) || (item.subtitle || '').toLowerCase().includes(lower),
  )

  const quickCapture: PaletteItem[] = [makeQuickCaptureItem(q)]

  return [...matchedBooks, ...matchedTasks, ...remoteMemoItems.value, ...matchedBases, ...matchedRepos, ...matchedCommands, ...quickCapture]
})

const groupedItems = computed(() => {
  const groups: Array<{ label: string; items: IndexedPaletteItem[] }> = []
  const map = new Map<string, IndexedPaletteItem[]>()
  items.value.forEach((item, flatIndex) => {
    let bucket = map.get(item.group)
    if (!bucket) {
      bucket = []
      map.set(item.group, bucket)
      groups.push({ label: item.group, items: bucket })
    }
    bucket.push({ ...item, flatIndex })
  })
  return groups
})

async function runSearch(keyword: string) {
  const gen = ++searchGen
  searching.value = true
  try {
    if (!shelf.loaded.value) await warmPaletteData()
    const memosRes = await searchMemos(keyword, undefined, undefined, undefined, 5, 0)
    if (gen !== searchGen) return

    const results: PaletteItem[] = []
    const payload = memosRes as unknown as { result?: { memos?: Array<{ id: string; content: string; timestamp: string }> } }
    for (const memo of (payload.result?.memos || []).slice(0, 5)) {
      const excerpt = plainExcerpt(memo.content) || '一段影像记录'
      const title = excerpt.length > 48 ? `${excerpt.slice(0, 48)}…` : excerpt
      const subtitle = new Date(memo.timestamp).toLocaleDateString('zh-CN')
      results.push({
        id: `memo-${memo.id}`,
        group: '时光机',
        title,
        subtitle,
        icon: markRaw(EditPen),
        recentMeta: { id: `memo-${memo.id}`, kind: 'memo', title, subtitle, path: '/timeline', query: { memo: memo.id } },
        action: () => { void router.push({ path: '/timeline', query: { memo: memo.id } }) },
      })
    }
    remoteMemoItems.value = results
  } catch {
    if (gen === searchGen) remoteMemoItems.value = []
  } finally {
    if (gen === searchGen) searching.value = false
  }
}

watch(query, val => {
  activeIndex.value = 0
  if (searchTimer !== null) window.clearTimeout(searchTimer)
  const trimmed = val.trim()
  if (!trimmed || trimmed.startsWith('>')) {
    ++searchGen
    searching.value = false
    remoteMemoItems.value = []
    return
  }
  searchTimer = window.setTimeout(() => { void runSearch(trimmed) }, 160)
})

watch(open, async isOpen => {
  if (isOpen) {
    query.value = ''
    remoteMemoItems.value = []
    activeIndex.value = 0
    void warmPaletteData()
    await nextTick()
    inputRef.value?.focus()
  }
})

function close() {
  appStore.closeCommandPalette()
}

async function runItem(item: PaletteItem) {
  if (item.recentMeta) recordRecentVisit(item.recentMeta)
  close()
  await item.action()
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault()
    close()
    return
  }
  const list = items.value
  if (!list.length) return
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    activeIndex.value = (activeIndex.value + 1) % list.length
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    activeIndex.value = (activeIndex.value - 1 + list.length) % list.length
  } else if (e.key === 'Enter') {
    e.preventDefault()
    const target = list[activeIndex.value] || list[0]
    if (target) void runItem(target)
  }
}

onBeforeUnmount(() => {
  if (searchTimer !== null) window.clearTimeout(searchTimer)
})
</script>

<style scoped>
.cmd-overlay {
  position: fixed;
  inset: 0;
  z-index: 2600;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: min(13vh, 112px) 20px 24px;
  background: var(--glass-scrim-fill);
  backdrop-filter: var(--glass-scrim-filter);
  -webkit-backdrop-filter: var(--glass-scrim-filter);
}

.cmd-panel {
  width: min(620px, 100%);
  max-height: min(68vh, 560px);
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-panel);
  border: 1px solid var(--glass-panel-edge);
  overflow: hidden;
}

.cmd-input-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 14px 16px;
  border-bottom: 1px solid var(--border-faint);
}

.cmd-search-icon {
  font-size: 18px;
  color: var(--accent);
  flex: none;
}

.cmd-mode-badge {
  flex: none;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--accent-light);
  border: 1px solid var(--accent-border);
  color: var(--accent);
  font-size: 11px;
  font-weight: 650;
}

.cmd-input {
  flex: 1;
  min-width: 0;
  border: 0;
  background: transparent;
  color: var(--text-primary);
  font: inherit;
  font-size: 15px;
  line-height: 1.4;
}

.cmd-clear {
  width: 28px;
  height: 28px;
  color: var(--text-muted);
  cursor: pointer;
}

.cmd-esc {
  flex: none;
  padding: 2px 7px;
  border-radius: 6px;
  border: 1px solid var(--border-subtle);
  background: var(--surface-subtle);
  color: var(--text-faint);
  font-family: var(--font-mono);
  font-size: 11px;
}

.cmd-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px;
}

.cmd-group + .cmd-group {
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--border-faint);
}

.cmd-group-label {
  padding: 4px 10px 6px;
  font-size: 11px;
  font-weight: 640;
  letter-spacing: 0.04em;
  color: var(--text-faint);
}

.cmd-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 9px 10px;
  border: 0;
  border-radius: 12px;
  background: transparent;
  color: var(--text-primary);
  text-align: left;
  cursor: pointer;
  transition: background-color var(--motion-instant) var(--ease-emphasized);
}

.cmd-item.active {
  background: var(--accent-light);
}

.cmd-item-icon {
  width: 32px;
  height: 32px;
  border-radius: 9px;
  display: grid;
  place-items: center;
  flex: none;
  background: var(--surface-subtle);
  color: var(--text-secondary);
  font-size: 16px;
}

.cmd-item-icon.is-accent,
.cmd-item.active .cmd-item-icon {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--accent);
}

.cmd-item-copy {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.cmd-item-copy strong {
  font-size: 13.5px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cmd-item-copy small {
  font-size: 12px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cmd-item-hint {
  font-family: var(--font-mono);
  font-size: 11px;
  color: var(--text-faint);
}

.cmd-item-arrow {
  font-size: 13px;
  color: var(--text-faint);
  opacity: 0;
  transition: opacity var(--motion-instant) var(--ease-emphasized), transform var(--motion-instant) var(--ease-emphasized);
}

.cmd-item.active .cmd-item-arrow {
  opacity: 1;
  color: var(--accent);
  transform: translateX(2px);
}

.cmd-status,
.cmd-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 28px 16px;
  font-size: 13px;
  color: var(--text-muted);
}

.cmd-footer {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 9px 16px;
  border-top: 1px solid var(--border-faint);
  font-size: 11.5px;
  color: var(--text-faint);
}

.cmd-footer kbd {
  display: inline-block;
  min-width: 18px;
  padding: 1px 5px;
  margin-right: 4px;
  border-radius: 5px;
  border: 1px solid var(--border-subtle);
  background: var(--surface-subtle);
  font-family: var(--font-mono);
  font-size: 10.5px;
  text-align: center;
}

.cmd-fade-enter-active,
.cmd-fade-leave-active {
  transition: opacity 160ms var(--ease-emphasized);
}
.cmd-fade-enter-active .cmd-panel,
.cmd-fade-leave-active .cmd-panel {
  transition: transform 200ms var(--ease-spring-gentle), opacity 160ms var(--ease-emphasized);
}
.cmd-fade-enter-from,
.cmd-fade-leave-to {
  opacity: 0;
}
.cmd-fade-enter-from .cmd-panel,
.cmd-fade-leave-to .cmd-panel {
  opacity: 0;
  transform: translateY(-8px) scale(0.98);
}
</style>
