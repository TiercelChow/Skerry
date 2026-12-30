<template>
  <div ref="pageRef" class="home-page">
    <header class="page-header home-header">
      <div>
        <h1 class="page-title">{{ greetingLabel }}</h1>
        <p class="page-subtitle">{{ dateLabel }}</p>
      </div>
      <div v-if="!isMobile" class="header-actions">
        <el-button data-icon-only class="ui-icon-action" @click="loadOverview()" :loading="loading" aria-label="刷新工作台" title="刷新工作台">
          <el-icon v-if="!loading"><Refresh /></el-icon>
        </el-button>
      </div>
    </header>

    <MobilePageAction
      v-if="isMobile"
      :icon="themeIcon"
      :label="`切换主题，当前${themeName}`"
      @click="appStore.toggleTheme()"
    />

    <!-- 1-Second Quick Capture & Ask Bar -->
    <form class="sanctuary-capture glass-surface" data-glass="search" data-glass-rim @submit.prevent="submitQuickBar">
      <div class="capture-mode-switch" data-glass="inset" role="tablist" aria-label="快捷栏模式">
        <button
          type="button"
          role="tab"
          :aria-selected="captureMode === 'memo'"
          :class="{ active: captureMode === 'memo' }"
          @click="captureMode = 'memo'"
        >
          <el-icon><EditPen /></el-icon><span>记小记</span>
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="captureMode === 'ask'"
          :class="{ active: captureMode === 'ask' }"
          @click="captureMode = 'ask'"
        >
          <el-icon><ChatDotRound /></el-icon><span>问工作台</span>
        </button>
      </div>
      <input
        v-model="quickDraft"
        type="text"
        class="capture-input"
        :placeholder="captureMode === 'memo' ? '记下一闪而过的念头，按回车存入时光机…' : '向知识工作台提问，按回车直接发起研究…'"
        :disabled="quickSaving"
        @keydown.meta.enter.prevent="submitQuickBar"
        @keydown.ctrl.enter.prevent="submitQuickBar"
      />
      <div class="capture-actions">
        <button
          type="submit"
          class="capture-submit-btn"
          :disabled="!quickDraft.trim() || quickSaving"
        >
          {{ quickSaving ? '保存中…' : captureMode === 'memo' ? '记一笔' : '去提问' }}
        </button>
      </div>
    </form>

    <!-- Adaptive Signals Strip (zero-value metrics never clutter the view) -->
    <div class="workbench-heading">
      <span>今日关注</span>
      <small v-if="overview">{{ error ? '更新失败 · 显示上次结果' : `更新于 ${updatedLabel}` }}</small>
    </div>

    <p v-if="error" class="home-notice" role="status">{{ error }} <button type="button" @click="loadOverview()">重试</button></p>
    <p v-else-if="systemProblem" class="home-notice" role="alert">本地服务或数据库状态异常，请刷新检查。</p>

    <div class="signals-strip" aria-label="今日关注">
      <template v-if="activeSignals.length">
        <RouterLink
          v-for="sig in activeSignals"
          :key="sig.id"
          class="signal-pill glass-surface"
          :class="sig.tone"
          data-glass="card"
          :to="sig.to"
        >
          <span class="signal-icon"><el-icon><component :is="sig.icon" /></el-icon></span>
          <span class="signal-copy">
            <strong>{{ sig.value }}</strong>
            <span>{{ sig.label }}</span>
          </span>
          <el-icon class="entry-chevron"><ArrowRight /></el-icon>
        </RouterLink>
      </template>
      <div v-else-if="overview" class="signals-calm">
        <el-icon><CircleCheck /></el-icon>
        <span>今日清爽无积压，适合沉浸阅读与深度思考</span>
      </div>
    </div>

    <!-- First-Run Onboarding (shown only when workspace is completely empty and not dismissed) -->
    <section v-if="showOnboarding" class="onboarding-card glass-surface" data-glass="card" aria-label="快速上手引导">
      <div class="onboarding-head">
        <div>
          <span class="onboarding-eyebrow">WELCOME TO SKERRY</span>
          <h2>三步开启你的本地知识工作台</h2>
        </div>
        <button type="button" class="onboarding-dismiss" aria-label="不再显示引导" @click="dismissOnboarding">暂不显示</button>
      </div>
      <div class="onboarding-steps">
        <RouterLink class="onboarding-step" :to="{ path: '/reader', query: { view: 'shelf' } }">
          <span class="onboarding-num">01</span>
          <div class="onboarding-copy">
            <strong>添加第一本书</strong>
            <small>登记本机 Markdown 文件夹、PDF 或 EPUB，原文保持只读</small>
          </div>
          <el-icon class="entry-chevron"><ArrowRight /></el-icon>
        </RouterLink>
        <RouterLink class="onboarding-step" :to="{ path: '/tasks', query: { create: '1' } }">
          <span class="onboarding-num">02</span>
          <div class="onboarding-copy">
            <strong>记录待办或闪念</strong>
            <small>使用上方快捷栏记下第一条小记，或在任务中枢拆解计划</small>
          </div>
          <el-icon class="entry-chevron"><ArrowRight /></el-icon>
        </RouterLink>
        <RouterLink class="onboarding-step" :to="{ path: '/knowledge/settings', query: { section: 'connection' } }">
          <span class="onboarding-num">03</span>
          <div class="onboarding-copy">
            <strong>按需接入 AI 书籍 Wiki</strong>
            <small>基础阅读与记录零依赖；需要深度问答或 PPTX 时再配置工作台</small>
          </div>
          <el-icon class="entry-chevron"><ArrowRight /></el-icon>
        </RouterLink>
      </div>
    </section>

    <!-- Now Focus Hero: Tactile Hardcover Continue-Reading Spotlight -->
    <section v-if="heroBook" class="now-focus glass-surface" data-glass="card" aria-label="此刻聚焦">
      <RouterLink class="now-focus-main" :to="{ path: '/reader', query: { book: heroBook.id } }">
        <div class="hero-book-cover" :style="heroBookCoverStyle">
          <span class="hero-book-spine" aria-hidden="true"></span>
          <span class="hero-book-kind">{{ heroBook.kind === 'pdf' ? 'PDF' : heroBook.kind === 'epub' ? 'EPUB' : '文集' }}</span>
          <strong class="hero-book-title">{{ heroBook.name }}</strong>
        </div>
        <div class="now-focus-body">
          <span class="now-focus-eyebrow">此刻继续阅读 · {{ recentReadLabel(heroBook.read_at) }}</span>
          <h2 class="now-focus-title">{{ heroBook.name }}</h2>
          <p class="now-focus-pos">{{ readingPosition(heroBook) }}</p>
          <div class="now-focus-cta-row">
            <span class="now-focus-btn">
              <el-icon><Reading /></el-icon><span>继续阅读</span>
            </span>
            <RouterLink class="now-focus-secondary" :to="{ path: '/reader', query: { view: 'shelf' } }" @click.stop>
              查看全部书架
            </RouterLink>
          </div>
        </div>
      </RouterLink>
      <div v-if="secondaryBooks.length" class="now-focus-side">
        <span class="now-side-heading">最近打开</span>
        <RouterLink
          v-for="book in secondaryBooks"
          :key="book.id"
          class="now-side-row"
          :to="{ path: '/reader', query: { book: book.id } }"
        >
          <span class="now-side-dot" :style="{ background: bookAccentDot(book.id || book.name) }"></span>
          <span class="now-side-copy">
            <strong>{{ book.name }}</strong>
            <small>{{ readingPosition(book) }}</small>
          </span>
          <el-icon class="entry-chevron"><ArrowRight /></el-icon>
        </RouterLink>
      </div>
    </section>

    <!-- Primary Workbench Grid -->
    <div class="workbench-grid">
      <div class="workbench-main">
        <HomePanel class="task-panel" title="我的任务" :subtitle="overview?.tasks.data ? `${overview.tasks.data.active_count} 项未关闭` : undefined" to="/tasks" :loading="loading" :ready="!!overview?.tasks.data" :error="overview?.tasks.error" @retry="loadOverview()">
          <div v-if="overview?.tasks.data?.items.length" class="home-list">
            <div v-for="task in shownTasks" :key="task.id" class="task-row">
              <RouterLink class="home-row" :to="{ path: '/tasks', query: { view: 'tasks', task: task.id } }">
                <span class="row-icon"><el-icon><component :is="task.kind === 'long' ? Flag : CircleCheck" /></el-icon></span>
                <span class="row-content">
                  <strong>{{ task.title }}</strong>
                  <span class="row-meta">
                    <span :class="{ 'is-warning': task.end_date < today }">{{ task.end_date < today ? '已逾期' : task.end_date === today ? '今天截止' : `${task.end_date} 截止` }}</span>
                    <span>{{ importanceLabel(task.importance) }}</span>
                  </span>
                  <span v-if="task.kind === 'long'" class="home-progress"><span :style="{ width: `${task.progress_percent}%` }"></span></span>
                </span>
                <span class="row-end"><small>{{ task.kind === 'long' ? `${task.progress_percent}%` : '待办' }}</small><el-icon><ArrowRight /></el-icon></span>
              </RouterLink>
              <RouterLink v-if="task.child_risk_id" class="child-risk" :to="{ path: '/tasks', query: { view: 'tasks', task: task.id, child: task.child_risk_id } }">
                子任务需关注：{{ task.child_risk_title }}<el-icon><ArrowRight /></el-icon>
              </RouterLink>
            </div>
          </div>
          <div v-else class="panel-empty"><el-icon><CircleCheck /></el-icon><p>没有未关闭的任务</p><RouterLink to="/tasks">去安排下一件事</RouterLink></div>
        </HomePanel>

        <HomePanel class="wiki-panel" title="Wiki 动态" to="/knowledge" :loading="loading" :ready="!!overview?.wiki.data" :error="overview?.wiki.error" @retry="loadOverview()">
          <div v-if="overview?.wiki.data?.items.length" class="home-list">
            <RouterLink v-for="item in overview.wiki.data.items" :key="`${item.kind}-${item.id}`" class="home-row wiki-row" :to="wikiItemRoute(item)">
              <span class="row-icon" :class="{ 'is-warning': item.status === 'failed' || item.artifact_state === 'failed' }"><el-icon><component :is="item.kind === 'review' ? EditPen : item.kind === 'compile' ? Collection : DataAnalysis" /></el-icon></span>
              <span class="row-content">
                <span class="wiki-row-heading"><strong :title="item.title">{{ item.title }}</strong><small class="wiki-status" :class="{ 'is-warning': item.status === 'failed' || item.artifact_state === 'failed' }">{{ wikiStatus(item) }}</small></span>
                <span class="row-meta" :title="item.book_name">{{ item.book_name }}</span>
                <span v-if="item.detail && item.kind !== 'research'" class="wiki-detail">{{ item.detail }}</span>
              </span>
              <el-icon class="entry-chevron"><ArrowRight /></el-icon>
            </RouterLink>
          </div>
          <div v-else class="panel-empty"><el-icon><Collection /></el-icon><p>暂时没有 Wiki 动态</p><RouterLink to="/knowledge">查看书籍知识库</RouterLink></div>
        </HomePanel>
      </div>

      <div class="workbench-side">
        <HomePanel v-if="!heroBook" class="reading-panel" title="最近阅读" :to="{ path: '/reader', query: { view: 'shelf' } }" :loading="loading" :ready="!!overview?.reading.data" :error="overview?.reading.error" @retry="loadOverview()">
          <div class="panel-empty"><el-icon><Reading /></el-icon><p>还没有阅读记录</p><RouterLink :to="{ path: '/reader', query: { view: 'shelf' } }">从书架选一本书</RouterLink></div>
        </HomePanel>

        <HomePanel class="memo-panel" title="最近小记" to="/timeline" :loading="loading" :ready="!!overview?.memos.data" :error="overview?.memos.error" @retry="loadOverview()">
          <RouterLink v-if="overview?.memos.data" class="week-link" :to="{ path: '/timeline', query: { start: overview.week_start, end: today } }">
            本周 {{ overview.memos.data.week_count }} 条 <span>查看本周<el-icon><ArrowRight /></el-icon></span>
          </RouterLink>
          <div v-if="overview?.memos.data?.items.length" class="home-list">
            <RouterLink v-for="memo in overview.memos.data.items" :key="memo.id" class="home-row memo-row" :to="{ path: '/timeline', query: { memo: memo.id } }">
              <span class="row-content">
                <small>{{ memoTime(memo.timestamp) }}</small>
                <strong class="memo-excerpt">{{ plainExcerpt(memo.excerpt) || '一段影像记录' }}</strong>
                <span v-if="memo.tags.length" class="row-meta memo-tags">{{ memo.tags.map(tag => `#${tag}`).join('  ') }}</span>
              </span>
              <img v-if="memo.thumbnail && !failedImages.has(memo.id)" :src="memoImageUrl(memo.thumbnail, true)" loading="lazy" decoding="async" class="memo-thumb" alt="小记图片" @error="failedImages.add(memo.id)" />
              <el-icon v-else class="entry-chevron"><ArrowRight /></el-icon>
            </RouterLink>
          </div>
          <div v-else class="panel-empty"><el-icon><EditPen /></el-icon><p>还没有小记</p><RouterLink to="/timeline">记下今天的第一段想法</RouterLink></div>
        </HomePanel>
      </div>
    </div>

    <!-- Compact Single-Row System Status Strip -->
    <section class="home-system glass-surface" data-glass="card" aria-label="系统概况">
      <div class="system-strip">
        <button type="button" class="system-status-pill" :class="{ 'is-warning': systemProblem }" aria-label="查看关于 Skerry 与系统状态" @click="appStore.openAbout()">
          <i class="status-dot" aria-hidden="true"></i>
          <span>{{ systemProblem ? '本地服务异常' : '本地服务运行正常' }}</span>
          <code v-if="overview">v{{ overview.system.version }}</code>
        </button>
        <span v-if="overview" class="system-meta-item">持续运行 {{ formatUptime(overview.system.uptime_seconds) }}</span>
        <RouterLink v-if="overview?.storage.data" class="system-meta-link" :to="{ path: '/timeline', query: { storage: '1' } }">
          原图 {{ formatHomeBytes(overview.storage.data.originals_bytes) }} · 缓存 {{ formatHomeBytes(overview.storage.data.cache_bytes) }} / {{ formatHomeBytes(overview.storage.data.cache_limit_bytes) }}
        </RouterLink>
        <RouterLink class="system-meta-link is-accent" :to="{ path: '/knowledge/settings', query: { section: 'connection' } }">
          工作台与设置 <el-icon><ArrowRight /></el-icon>
        </RouterLink>
      </div>
    </section>

    <p class="home-brand-slogan">Skerry · Your private sanctuary of clarity.</p>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import { onBeforeRouteLeave, useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import {
  ArrowRight,
  Calendar,
  ChatDotRound,
  CircleCheck,
  Collection,
  DataAnalysis,
  EditPen,
  Flag,
  Moon,
  Reading,
  Refresh,
  Sunny,
  View,
  Warning,
} from '@element-plus/icons-vue'
import { createMemo } from '@/api'
import { getHomeOverview, type HomeOverview } from '@/api/home'
import HomePanel from '@/components/home/HomePanel.vue'
import MobilePageAction from '@/components/MobilePageAction.vue'
import { useAppStore } from '@/stores/app'
import { usePhoneViewport } from '@/composables/usePhoneViewport'
import { todayLocal } from '@/utils/taskDates'
import { memoImageUrl } from '@/utils/timelineMemo'
import { coverPalette } from '@/utils/bookWheelModel'
import {
  formatHomeBytes,
  formatUptime,
  homeSnapshot,
  mergeHomeOverview,
  readingPosition,
  recentReadLabel,
  saveHomeSnapshot,
  wikiItemRoute,
  wikiStatus,
} from '@/utils/homeWorkbench'

const appStore = useAppStore()
const router = useRouter()
const { isMobile } = usePhoneViewport()
const themeName = computed(() => ({ light: '浅色', dark: '深色', 'eye-care': '护眼' }[appStore.theme]))
const themeIcon = computed(() => (appStore.theme === 'dark' ? Moon : appStore.theme === 'eye-care' ? View : Sunny))
const snapshot = homeSnapshot()
const overview = ref<HomeOverview | null>(snapshot.data)
const loading = ref(!snapshot.data)
const error = ref('')
const today = ref(todayLocal())
const pageRef = ref<HTMLElement | null>(null)
const failedImages = reactive(new Set<string>())
const quickDraft = ref('')
const quickSaving = ref(false)
const captureMode = ref<'memo' | 'ask'>('memo')
const ONBOARDING_KEY = 'skerry.onboarding.dismissed'
const onboardingDismissed = ref(
  typeof localStorage !== 'undefined' && localStorage.getItem(ONBOARDING_KEY) === '1',
)
let controller: AbortController | null = null
let active = true
let request = 0

const greetingLabel = computed(() => {
  const hour = new Date().getHours()
  if (hour < 6) return '夜深了'
  if (hour < 11) return '早安'
  if (hour < 14) return '午安'
  if (hour < 18) return '下午好'
  return '晚上好'
})
const dateLabel = computed(() => new Date(`${today.value}T12:00:00`).toLocaleDateString('zh-CN', { month: 'long', day: 'numeric', weekday: 'long' }))
const updatedLabel = computed(() => (overview.value ? new Date(overview.value.generated_at).toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' }) : ''))
const shownTasks = computed(() => overview.value?.tasks.data?.items.slice(0, isMobile.value ? 3 : 4) || [])
const heroBook = computed(() => overview.value?.reading.data?.[0] || null)
const secondaryBooks = computed(() => overview.value?.reading.data?.slice(1, 4) || [])
const systemProblem = computed(() => !!overview.value && Object.values(overview.value.system.components).some(status => status !== 'ok'))
const showOnboarding = computed(() => {
  if (onboardingDismissed.value || !overview.value) return false
  const hasBooks = (overview.value.reading.data?.length ?? 0) > 0
  const hasTasks = (overview.value.tasks.data?.active_count ?? 0) > 0 || (overview.value.tasks.data?.items.length ?? 0) > 0
  const hasMemos = (overview.value.memos.data?.items.length ?? 0) > 0 || (overview.value.memos.data?.week_count ?? 0) > 0
  const hasWiki = (overview.value.wiki.data?.items.length ?? 0) > 0
  return !hasBooks && !hasTasks && !hasMemos && !hasWiki
})

function dismissOnboarding() {
  onboardingDismissed.value = true
  try {
    localStorage.setItem(ONBOARDING_KEY, '1')
  } catch {
    // ignore storage quota errors
  }
}

const heroBookCoverStyle = computed(() => {
  const book = heroBook.value
  if (!book) return {}
  const palette = coverPalette(book.id || book.name, book.kind, appStore.theme)
  return {
    background: `linear-gradient(148deg, ${palette.surface}, ${palette.surfaceDeep})`,
    color: palette.title,
    '--spine-color': palette.spine,
  }
})

function bookAccentDot(seed: string) {
  return coverPalette(seed, 'folder', appStore.theme).spine
}

const activeSignals = computed(() => {
  const data = overview.value
  if (!data) return []
  const list: Array<{ id: string; label: string; value: number | string; icon: typeof Calendar; tone: string; to: Record<string, unknown> }> = []
  const todayCount = data.tasks.data?.today_count ?? 0
  const overdue = data.tasks.data?.overdue_count ?? 0
  const pendingReview = data.wiki.data?.review_count ?? 0
  const failedWiki = data.wiki.data?.failed_count ?? 0

  if (overdue > 0) {
    list.push({ id: 'overdue', label: '项任务已逾期', value: overdue, icon: Warning, tone: 'tone-danger', to: { path: '/tasks', query: { focus: 'overdue' } } })
  }
  if (todayCount > 0) {
    list.push({ id: 'today', label: '项今日安排', value: todayCount, icon: Calendar, tone: 'tone-accent', to: { path: '/tasks', query: { focus: 'today' } } })
  }
  if (pendingReview > 0) {
    list.push({ id: 'review', label: '篇 Wiki 草稿待审核', value: pendingReview, icon: EditPen, tone: 'tone-warning', to: { path: '/knowledge', query: { filter: 'review' } } })
  }
  if (failedWiki > 0) {
    list.push({ id: 'failed', label: '项 Wiki 编译需检查', value: failedWiki, icon: Collection, tone: 'tone-warning', to: { path: '/knowledge', query: { activity: 'attention' } } })
  }
  return list
})

function importanceLabel(value: string) {
  return ({ urgent: '紧急', high: '重要', normal: '普通', low: '低优先' } as Record<string, string>)[value] || '普通'
}
function memoTime(value: string) {
  return new Date(value).toLocaleString('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' })
}
function plainExcerpt(value: string) {
  return value.replace(/!\[[^\]]*\]\([^)]*\)|!\[\[[^\]]*\]\]/g, '').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/[#>*`_~]/g, '').replace(/\s+/g, ' ').trim()
}

function submitQuickBar() {
  if (captureMode.value === 'ask') {
    askWorkbench()
    return
  }
  void submitQuickMemo()
}

async function submitQuickMemo() {
  const text = quickDraft.value.trim()
  if (!text || quickSaving.value) return
  quickSaving.value = true
  try {
    await createMemo(text)
    quickDraft.value = ''
    ElMessage.success('已存入时光机')
    void loadOverview(true)
  } catch {
    ElMessage.error('保存失败，请检查本地服务')
  } finally {
    quickSaving.value = false
  }
}

function askWorkbench() {
  const text = quickDraft.value.trim()
  quickDraft.value = ''
  void router.push({ path: '/knowledge/agent', query: text ? { prompt: text } : undefined })
}

async function loadOverview(quiet = false) {
  if (!active || document.visibilityState !== 'visible') return
  const sequence = ++request
  controller?.abort()
  controller = new AbortController()
  if (!quiet) loading.value = true
  today.value = todayLocal()
  try {
    const fresh = await getHomeOverview(today.value, controller.signal)
    if (!active || sequence !== request) return
    overview.value = mergeHomeOverview(overview.value, fresh)
    saveHomeSnapshot(overview.value)
    error.value = ''
  } catch {
    if (active && sequence === request) error.value = '工作台暂时无法更新，请检查本地服务。'
  } finally {
    if (active && sequence === request) loading.value = false
  }
}

function visibilityChanged() {
  if (document.visibilityState === 'visible') void loadOverview(true)
  else {
    ++request
    controller?.abort()
    loading.value = false
  }
}
function readingSaved() {
  void loadOverview(true)
}
function memoCreated() {
  void loadOverview(true)
}

onBeforeRouteLeave(() => saveHomeSnapshot(overview.value, pageRef.value?.closest('.app-main')?.scrollTop ?? 0))
onMounted(async () => {
  await nextTick()
  const main = pageRef.value?.closest('.app-main')
  if (main) main.scrollTop = snapshot.scroll
  document.addEventListener('visibilitychange', visibilityChanged)
  window.addEventListener('reader-progress-saved', readingSaved)
  window.addEventListener('skerry-memo-created', memoCreated)
  void loadOverview()
})
onBeforeUnmount(() => {
  active = false
  ++request
  controller?.abort()
  document.removeEventListener('visibilitychange', visibilityChanged)
  window.removeEventListener('reader-progress-saved', readingSaved)
  window.removeEventListener('skerry-memo-created', memoCreated)
})
</script>

<style scoped>
.home-page { min-height:100%; width:100%; max-width:var(--page-max-width); margin:0 auto; color:var(--text-primary); }
.home-header { margin-bottom:18px; }
.home-cmd-pill {
  display:inline-flex; align-items:center; gap:8px; height:36px; padding:0 12px;
  border-radius:var(--radius-pill); border:1px solid var(--border-subtle);
  background:var(--glass-control-fill); color:var(--text-muted); font-size:13px; cursor:pointer;
  transition:background-color var(--motion-fast) var(--ease-emphasized), border-color var(--motion-fast) var(--ease-emphasized), color var(--motion-fast) var(--ease-emphasized);
}
.home-cmd-pill:hover { background:var(--glass-selection-fill); border-color:var(--border-strong); color:var(--text-primary); }
.home-cmd-pill kbd {
  padding:1px 6px; border-radius:6px; border:1px solid var(--border-subtle);
  background:var(--surface-subtle); font-family:var(--font-mono); font-size:11px; color:var(--text-faint);
}

/* 1-Second Quick Capture Bar (concentric 4px inset: 11px inner + 4px = 15px outer) */
.home-page .sanctuary-capture[data-glass="search"] {
  height:46px; min-height:46px; padding:0 6px 0 4px; margin-bottom:20px;
  border-radius:15px !important; gap:10px;
}
.capture-mode-switch {
  display:inline-flex; align-items:center; gap:2px; padding:3px; border-radius:11px; flex:none;
}
.capture-mode-switch button {
  display:inline-flex; align-items:center; gap:5px; height:30px; padding:0 10px;
  border:0; border-radius:8px; background:transparent; color:var(--text-muted);
  font-size:12.5px; font-weight:560; cursor:pointer;
  transition:background-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.capture-mode-switch button:hover { color:var(--text-primary); }
.capture-mode-switch button.active {
  background:var(--surface-card); color:var(--accent); font-weight:640;
  box-shadow:0 1px 3px rgba(0, 0, 0, 0.08);
}
.capture-input { flex:1; min-width:0; border:0; background:transparent; color:var(--text-primary); font-size:14px; }
.capture-actions { display:flex; align-items:center; gap:6px; flex:none; }
.capture-submit-btn {
  height:34px; padding:0 14px; border-radius:11px; border:0;
  background:var(--accent); color:var(--accent-contrast); font-size:12.5px; font-weight:600; cursor:pointer;
  transition:opacity var(--motion-fast) var(--ease-emphasized), background-color var(--motion-fast) var(--ease-emphasized);
}
.capture-submit-btn:hover:not(:disabled) { background:var(--accent-hover); }
.capture-submit-btn:disabled { opacity:0.42; cursor:default; }

/* Adaptive Signals */
.workbench-heading { display:flex; justify-content:space-between; gap:12px; align-items:center; margin:0 0 10px; font-size:12.5px; font-weight:650; letter-spacing:.02em; color:var(--text-muted); }
.workbench-heading small { font-size:12px; font-weight:450; color:var(--text-faint); }
.signals-strip { display:flex; flex-wrap:wrap; align-items:center; gap:10px; margin-bottom:20px; }
.signal-pill {
  display:inline-flex; align-items:center; gap:10px; padding:9px 14px;
  border-radius:var(--radius-pill); border:1px solid var(--border-faint);
  text-decoration:none; color:var(--text-primary);
  transition:border-color var(--motion-fast) var(--ease-emphasized), transform var(--motion-instant) var(--ease-emphasized), box-shadow var(--motion-fast) var(--ease-emphasized);
}
.signal-pill:hover { border-color:var(--border-strong); transform:translateY(-1px); }
.signal-icon {
  width:26px; height:26px; border-radius:999px; display:grid; place-items:center; font-size:14px;
  background:var(--accent-light); color:var(--accent); flex:none;
}
.signal-pill.tone-danger .signal-icon { background:color-mix(in srgb, var(--danger) 14%, transparent); color:var(--danger); }
.signal-pill.tone-warning .signal-icon { background:color-mix(in srgb, var(--warning) 14%, transparent); color:var(--warning); }
.signal-copy { display:inline-flex; align-items:baseline; gap:5px; font-size:13px; }
.signal-copy strong { font-family:var(--font-display); font-size:15px; font-weight:700; font-variant-numeric:tabular-nums; }
.signal-pill.tone-danger .signal-copy strong { color:var(--danger); }
.signal-pill.tone-warning .signal-copy strong { color:var(--warning); }
.signals-calm {
  display:inline-flex; align-items:center; gap:8px; padding:8px 14px; border-radius:var(--radius-pill);
  background:var(--surface-subtle); color:var(--text-muted); font-size:13px;
}
.signals-calm .el-icon { color:var(--success); }

/* Now Focus Hero */
.now-focus {
  display:grid; grid-template-columns:minmax(0,1.45fr) minmax(0,1fr); gap:20px;
  padding:20px 22px; margin-bottom:20px; border-radius:var(--radius-content); border:1px solid var(--border-faint);
}
.now-focus-main {
  display:flex; align-items:center; gap:20px; text-decoration:none; color:inherit; min-width:0;
}
.hero-book-cover {
  position:relative; width:96px; height:128px; flex:none; padding:11px 9px 11px 15px;
  border-radius:5px 12px 12px 5px; display:flex; flex-direction:column; justify-content:space-between;
  box-shadow:0 12px 24px -8px rgba(0, 0, 0, 0.34), inset 0 1px 0 rgba(255, 255, 255, 0.22);
  overflow:hidden; transition:transform var(--motion-fast) var(--ease-spring-snappy);
}
.now-focus-main:hover .hero-book-cover { transform:translateY(-2px) rotate(-1deg); }
.hero-book-spine {
  position:absolute; inset:0 auto 0 0; width:9px;
  background:linear-gradient(90deg, var(--spine-color), rgba(0,0,0,0.08) 65%, rgba(255,255,255,0.22) 88%, transparent);
}
.hero-book-kind { font-size:10px; font-weight:650; opacity:0.82; letter-spacing:0.04em; }
.hero-book-title { font-size:11.5px; font-weight:700; line-height:1.3; overflow-wrap:anywhere; word-break:break-word; display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:3; overflow:hidden; }
.now-focus-body { flex:1; min-width:0; display:flex; flex-direction:column; gap:6px; }
.now-focus-eyebrow { font-size:12px; font-weight:600; color:var(--accent); }
.now-focus-title { font-family:var(--font-display); font-size:20px; font-weight:700; line-height:1.25; margin:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.now-focus-pos { font-size:13px; color:var(--text-muted); margin:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.now-focus-cta-row { display:flex; align-items:center; gap:14px; margin-top:8px; }
.now-focus-btn {
  display:inline-flex; align-items:center; gap:6px; height:36px; padding:0 16px;
  border-radius:var(--radius-pill); background:var(--accent); color:var(--accent-contrast);
  font-size:13px; font-weight:600;
}
.now-focus-secondary { font-size:12.5px; color:var(--text-muted); text-decoration:none; }
.now-focus-secondary:hover { color:var(--accent); }

.now-focus-side {
  display:flex; flex-direction:column; justify-content:center; gap:4px;
  padding-left:20px; border-left:1px solid var(--border-faint); min-width:0;
}
.now-side-heading { font-size:11.5px; font-weight:640; color:var(--text-faint); margin-bottom:4px; }
.now-side-row {
  display:flex; align-items:center; gap:10px; padding:7px 8px; margin-inline:-8px;
  border-radius:10px; text-decoration:none; color:inherit; min-width:0;
  transition:background-color var(--motion-fast) var(--ease-emphasized);
}
.now-side-row:hover { background:var(--bg-hover); }
.now-side-dot { width:8px; height:8px; border-radius:999px; flex:none; }
.now-side-copy { flex:1; min-width:0; display:flex; flex-direction:column; gap:1px; }
.now-side-copy strong { font-size:13px; font-weight:600; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.now-side-copy small { font-size:11.5px; color:var(--text-faint); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }

.entry-chevron { flex-shrink:0; color:var(--text-faint); font-size:13px; transition:transform var(--motion-fast) var(--ease-spring-snappy), color var(--motion-fast) var(--ease-emphasized); }
@media (hover: hover) {
  .signal-pill:hover .entry-chevron,
  .home-row:hover .entry-chevron,
  .now-side-row:hover .entry-chevron { transform:translateX(2px); color:var(--text-secondary); }
}

/* Workbench Grid */
.workbench-grid { display:grid; grid-template-columns:minmax(0,1.42fr) minmax(0,1fr); gap:18px; align-items:stretch; margin-bottom:20px; }
.workbench-main,.workbench-side { min-width:0; display:flex; flex-direction:column; gap:18px; }
.workbench-main > .home-panel,.workbench-side > .home-panel { flex:1 1 auto; }
.task-panel { grid-area:tasks; } .reading-panel { grid-area:reading; } .wiki-panel { grid-area:wiki; } .memo-panel { grid-area:memos; }
.home-list { display:grid; gap:2px; }
.home-row { display:flex; align-items:center; gap:12px; min-height:70px; padding:10px 10px; margin-inline:-10px; border-radius:12px; text-decoration:none; color:inherit; min-width:0; transition:background-color var(--motion-fast) var(--ease-emphasized),transform var(--motion-instant) var(--ease-emphasized); }
.home-row:hover { background-color:var(--bg-hover); }
.home-row:active { transform:scale(.985); }
.home-row:focus-visible,.child-risk:focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
.row-icon { flex:none; display:grid; place-items:center; width:36px; height:36px; border-radius:10px; background:var(--surface-subtle); color:var(--text-secondary); font-size:18px; }
.row-content { display:flex; flex:1; min-width:0; flex-direction:column; gap:4px; }
.row-content strong { font-size:14.5px; font-weight:600; line-height:1.42; overflow:hidden; text-overflow:ellipsis; display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:2; overflow-wrap:anywhere; }
.row-meta { display:flex; gap:10px; font-size:12px; line-height:1.45; color:var(--text-muted); }
.row-content small { color:var(--text-faint); font-size:12px; line-height:1.45; }
.row-end { display:flex; gap:8px; align-items:center; color:var(--text-muted); flex:none; font-variant-numeric:tabular-nums; }
.row-end small { font-size:12px; font-weight:560; }
.home-progress { height:4px; border-radius:999px; background:var(--surface-subtle); margin-top:3px; overflow:hidden; }
.home-progress > span { display:block; height:100%; background:var(--accent); border-radius:inherit; transition:width var(--motion-slow) var(--ease-spring-gentle); }
.child-risk { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:4px 10px 4px 52px; min-height:36px; color:var(--glass-warning-label,var(--text-secondary)); font-size:12px; text-decoration:none; overflow-wrap:anywhere; border-radius:8px; }
.child-risk:hover { background:color-mix(in srgb, var(--warning) 8%, transparent); }
.is-warning { color:var(--glass-warning-label,var(--text-secondary))!important; }
.book-spine { flex:none; display:grid; place-items:center; width:38px; height:48px; border-radius:6px 10px 10px 6px; background:var(--accent-light); color:var(--accent); box-shadow:inset 3px 0 0 color-mix(in srgb, var(--accent) 45%, transparent); font-size:19px; }
.reading-position,.memo-tags { overflow:hidden; white-space:nowrap; text-overflow:ellipsis; display:block; }
.wiki-row { align-items:center; min-height:64px; padding:9px 10px; }
.wiki-row .row-content { gap:3px; }
.wiki-row-heading { display:flex; align-items:center; gap:8px; min-width:0; }
.wiki-row-heading strong { flex:0 1 auto; min-width:0; }
.wiki-row .wiki-status { flex:none; max-width:60%; padding:1px 8px; border:1px solid var(--border-faint); border-radius:999px; background:var(--surface-subtle); font-size:11px; font-weight:600; line-height:1.5; overflow-wrap:anywhere; }
.wiki-row .wiki-status.is-warning { background:color-mix(in srgb, var(--glass-warning-label,var(--text-secondary)) 10%, transparent); border-color:color-mix(in srgb, var(--glass-warning-label,var(--text-secondary)) 22%, transparent); }
.wiki-row .row-meta { display:block; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.wiki-detail { font-size:12px; color:var(--text-muted); line-height:1.5; display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:2; overflow:hidden; overflow-wrap:anywhere; }
.week-link { display:flex; justify-content:space-between; gap:8px; align-items:center; min-height:36px; padding:0 10px; margin:0 -10px 4px; border-radius:10px; font-size:12px; color:var(--text-muted); text-decoration:none; transition:background-color var(--motion-fast) ease,color var(--motion-fast) ease; }
.week-link:hover { background:var(--bg-hover); color:var(--text-primary); }
.week-link > span { display:flex; align-items:center; gap:3px; color:var(--accent); font-weight:550; }
.memo-thumb { width:52px; height:52px; object-fit:cover; border-radius:10px; flex:none; border:1px solid var(--border-faint); }
.panel-empty { display:flex; flex-direction:column; align-items:flex-start; justify-content:center; padding:18px 4px; min-height:112px; color:var(--text-muted); }
.panel-empty > .el-icon { font-size:24px; margin-bottom:4px; color:var(--text-faint); }
.panel-empty p { font-size:13.5px; margin:6px 0 0; }
.panel-empty a { display:inline-flex; align-items:center; min-height:38px; color:var(--accent); font-size:13px; font-weight:560; text-decoration:none; }
.panel-empty a:hover { text-decoration:underline; text-underline-offset:3px; }
.home-notice { display:flex; align-items:center; justify-content:space-between; gap:12px; margin:0 0 16px; padding:10px 14px; border-radius:12px; border:1px solid color-mix(in srgb, var(--warning) 26%, transparent); background:color-mix(in srgb, var(--warning) 8%, var(--surface-card)); font-size:13px; color:var(--text-primary); min-height:44px; text-decoration:none; }
.home-notice button { background:none; border:0; font:inherit; color:var(--accent); font-weight:600; min-height:36px; cursor:pointer; }

/* First-Run Onboarding Card */
.onboarding-card { margin-bottom:20px; padding:18px 20px; border:1px solid var(--border-faint); border-radius:var(--radius-panel); display:flex; flex-direction:column; gap:14px; }
.onboarding-head { display:flex; align-items:flex-start; justify-content:space-between; gap:12px; }
.onboarding-eyebrow { display:block; font-size:10.5px; font-weight:700; letter-spacing:0.08em; color:var(--accent); margin-bottom:3px; }
.onboarding-head h2 { margin:0; font-family:var(--font-display); font-size:17px; font-weight:700; color:var(--text-primary); letter-spacing:-0.02em; }
.onboarding-dismiss { flex:none; min-height:30px; padding:0 10px; border:1px solid var(--border-subtle); border-radius:999px; background:var(--surface-subtle); color:var(--text-muted); font-size:12px; cursor:pointer; transition:color var(--motion-fast) ease, border-color var(--motion-fast) ease; }
.onboarding-dismiss:hover { color:var(--text-primary); border-color:var(--border-strong); }
.onboarding-steps { display:grid; grid-template-columns:repeat(3, minmax(0, 1fr)); gap:10px; }
.onboarding-step { display:flex; align-items:center; gap:11px; padding:12px 13px; border-radius:13px; border:1px solid var(--border-faint); background:var(--surface-subtle); color:inherit; text-decoration:none; transition:border-color var(--motion-fast) ease, background-color var(--motion-fast) ease; }
.onboarding-step:hover { border-color:var(--accent-border); background:var(--bg-hover); }
.onboarding-num { flex:none; width:28px; height:28px; border-radius:9px; display:grid; place-items:center; background:var(--accent-light); color:var(--accent); font-family:var(--font-mono); font-size:11.5px; font-weight:700; }
.onboarding-copy { flex:1; min-width:0; display:flex; flex-direction:column; gap:2px; }
.onboarding-copy strong { font-size:13.5px; font-weight:620; color:var(--text-primary); }
.onboarding-copy small { font-size:12px; line-height:1.45; color:var(--text-muted); }

/* Compact Single-Row System Strip */
.home-system { padding:12px 18px; border:1px solid var(--border-faint); border-radius:16px; }
.system-strip { display:flex; align-items:center; flex-wrap:wrap; gap:10px 20px; font-size:12.5px; color:var(--text-muted); }
.system-status-pill { display:inline-flex; align-items:center; gap:7px; padding:0; border:0; background:transparent; font:inherit; font-weight:600; color:var(--text-primary); cursor:pointer; }
.system-status-pill:hover code { color:var(--accent); border-color:var(--accent-border); }
.system-status-pill code { font-family:var(--font-mono); font-size:11px; padding:1px 7px; border-radius:999px; border:1px solid transparent; background:var(--surface-subtle); color:var(--text-muted); font-weight:500; transition:color var(--motion-fast) ease, border-color var(--motion-fast) ease; }
.status-dot { width:7px; height:7px; border-radius:50%; background:var(--success); }
.system-status-pill.is-warning .status-dot { background:var(--warning); }
.system-meta-item { font-variant-numeric:tabular-nums; }
.system-meta-link { display:inline-flex; align-items:center; gap:4px; color:var(--text-muted); text-decoration:none; transition:color var(--motion-fast) ease; }
.system-meta-link:hover { color:var(--text-primary); }
.system-meta-link.is-accent { margin-left:auto; color:var(--accent); font-weight:560; }
.home-brand-slogan { margin:18px 0 4px; text-align:center; font-size:11.5px; letter-spacing:0.02em; color:var(--text-faint); opacity:0.82; }

@media (min-width: 1680px) {
  .now-focus { padding:24px 26px; gap:24px; }
  .hero-book-cover { width:104px; height:138px; }
  .now-focus-title { font-size:22px; }
  .workbench-grid { gap:22px; }
  .workbench-main,.workbench-side { gap:22px; }
}
@media(max-width:1080px) {
  .onboarding-steps { grid-template-columns:1fr; }
  .now-focus { grid-template-columns:1fr; }
  .now-focus-side { padding-left:0; padding-top:14px; border-left:0; border-top:1px solid var(--border-faint); }
  .workbench-grid { grid-template-columns:minmax(0,1.2fr) minmax(0,1fr); }
}
@media (max-width: 768px) {
  .home-page { padding-bottom: var(--mobile-page-action-clearance); }
  .home-page .sanctuary-capture[data-glass="search"] { height:44px; min-height:44px; padding:0 5px 0 4px; }
  .capture-ask-btn { display:none; }
  .now-focus { padding:16px; }
  .hero-book-cover { width:72px; height:102px; }
  .workbench-grid { grid-template-columns:minmax(0,1fr); grid-template-areas:'tasks' 'reading' 'wiki' 'memos'; gap:14px; }
  .workbench-main,.workbench-side { display:contents; }
  .home-row { padding:10px 6px; margin-inline:-6px; gap:10px; }
  .row-content strong { font-size:15px; }
  .child-risk { padding-left:48px; }
  .wiki-row { padding:9px 6px; }
  .system-meta-link.is-accent { margin-left:0; }
}
@media(prefers-reduced-motion:reduce) { .home-row,.signal-pill,.entry-chevron,.hero-book-cover { transition:none; transform:none!important; } }
</style>
