<template>
  <div ref="pageRef" class="home-page">
    <header class="page-header">
      <div><h1 class="page-title">首页</h1><p class="page-subtitle">{{ dateLabel }}</p></div>
      <div v-if="!isMobile" class="header-actions">
        <el-button data-icon-only class="home-theme-action ui-icon-action" @click="appStore.toggleTheme()" :title="`切换主题，当前${themeName}`" :aria-label="`切换主题，当前${themeName}`"><el-icon><component :is="themeIcon" /></el-icon></el-button>
        <el-button data-icon-only class="ui-icon-action" @click="loadOverview()" :loading="loading" aria-label="刷新工作台" title="刷新工作台"><el-icon v-if="!loading"><Refresh /></el-icon></el-button>
      </div>
    </header>
    <MobilePageAction
      v-if="isMobile"
      :icon="themeIcon"
      :label="`切换主题，当前${themeName}`"
      @click="appStore.toggleTheme()"
    />
    <div class="workbench-heading"><span>今日关注</span><small v-if="overview">{{ error ? '更新失败 · 显示上次结果' : `更新于 ${updatedLabel}` }}</small></div>
    <p v-if="error" class="home-notice" role="status">{{ error }} <button @click="loadOverview()">重试</button></p>
    <p v-else-if="systemProblem" class="home-notice" role="alert">本地服务或数据库状态异常，请刷新检查。</p>
    <div class="attention-grid" aria-label="今日关注">
      <RouterLink v-for="tile in attention" :key="tile.label" class="attention-tile glass-surface" :class="tile.tone" data-glass="card" :to="tile.to">
        <span class="attention-top">
          <span class="attention-icon"><el-icon><component :is="tile.icon" /></el-icon></span>
          <el-icon class="entry-chevron"><ArrowRight /></el-icon>
        </span>
        <strong>{{ tile.value }}</strong>
        <span class="attention-label">{{ tile.label }}</span>
        <small>{{ tile.hint }}</small>
      </RouterLink>
    </div>
    <RouterLink v-if="overview?.wiki.data?.failed_count" :to="{path:'/knowledge',query:{activity:'attention'}}" class="home-notice">有 {{ overview.wiki.data.failed_count }} 项 Wiki 工作需要检查 <el-icon><ArrowRight /></el-icon></RouterLink>
    <div class="workbench-grid">
      <div class="workbench-main">
      <HomePanel class="task-panel" title="我的任务" :subtitle="overview?.tasks.data ? `${overview.tasks.data.active_count} 项未关闭` : undefined" to="/tasks" :loading="loading" :ready="!!overview?.tasks.data" :error="overview?.tasks.error" @retry="loadOverview()">
        <div v-if="overview?.tasks.data?.items.length" class="home-list">
          <div v-for="task in shownTasks" :key="task.id" class="task-row">
            <RouterLink class="home-row" :to="{path:'/tasks',query:{view:'tasks',task:task.id}}">
              <span class="row-icon"><el-icon><component :is="task.kind === 'long' ? Flag : CircleCheck" /></el-icon></span>
              <span class="row-content"><strong>{{ task.title }}</strong><span class="row-meta"><span :class="{'is-warning':task.end_date < today}">{{ task.end_date < today ? '已逾期' : task.end_date === today ? '今天截止' : `${task.end_date} 截止` }}</span><span>{{ importanceLabel(task.importance) }}</span></span>
                <span v-if="task.kind === 'long'" class="home-progress"><span :style="{width:`${task.progress_percent}%`}"></span></span>
              </span>
              <span class="row-end"><small>{{ task.kind === 'long' ? `${task.progress_percent}%` : '待办' }}</small><el-icon><ArrowRight /></el-icon></span>
            </RouterLink>
            <RouterLink v-if="task.child_risk_id" class="child-risk" :to="{path:'/tasks',query:{view:'tasks',task:task.id,child:task.child_risk_id}}">子任务需关注：{{ task.child_risk_title }}<el-icon><ArrowRight /></el-icon></RouterLink>
          </div>
        </div>
        <div v-else class="panel-empty"><el-icon><CircleCheck /></el-icon><p>没有未关闭的任务</p><RouterLink to="/tasks">去安排下一件事</RouterLink></div>
      </HomePanel>
      <HomePanel class="reading-panel" title="最近阅读" :to="{path:'/reader',query:{view:'shelf'}}" :loading="loading" :ready="!!overview?.reading.data" :error="overview?.reading.error" @retry="loadOverview()">
        <div v-if="overview?.reading.data?.length" class="home-list">
          <RouterLink v-for="book in shownBooks" :key="book.id" class="home-row" :to="{path:'/reader',query:{book:book.id}}">
            <span class="book-spine"><el-icon><component :is="book.kind === 'pdf' ? Document : Reading" /></el-icon></span>
            <span class="row-content"><strong>{{ book.name }}</strong><span class="row-meta reading-position">{{ readingPosition(book) }}</span><small>{{ recentReadLabel(book.read_at) }}阅读 · {{ book.kind === 'pdf' ? 'PDF' : 'Markdown 文集' }}</small></span><el-icon class="entry-chevron"><ArrowRight /></el-icon>
          </RouterLink>
        </div>
        <div v-else class="panel-empty"><el-icon><Reading /></el-icon><p>还没有阅读记录</p><RouterLink :to="{path:'/reader',query:{view:'shelf'}}">从书架选一本书</RouterLink></div>
      </HomePanel>
      </div>
      <div class="workbench-side">
      <HomePanel class="wiki-panel" title="Wiki 动态" to="/knowledge" :loading="loading" :ready="!!overview?.wiki.data" :error="overview?.wiki.error" @retry="loadOverview()">
        <div v-if="overview?.wiki.data?.items.length" class="home-list">
          <RouterLink v-for="item in overview.wiki.data.items" :key="`${item.kind}-${item.id}`" class="home-row wiki-row" :to="wikiItemRoute(item)">
            <span class="row-icon" :class="{'is-warning':item.status === 'failed' || item.artifact_state === 'failed'}"><el-icon><component :is="item.kind === 'review' ? EditPen : item.kind === 'compile' ? Collection : DataAnalysis" /></el-icon></span>
            <span class="row-content">
              <span class="wiki-row-heading"><strong :title="item.title">{{ item.title }}</strong><small class="wiki-status" :class="{'is-warning':item.status === 'failed' || item.artifact_state === 'failed'}">{{ wikiStatus(item) }}</small></span>
              <span class="row-meta" :title="item.book_name">{{ item.book_name }}</span>
              <span v-if="item.detail && item.kind !== 'research'" class="wiki-detail">{{ item.detail }}</span>
            </span><el-icon class="entry-chevron"><ArrowRight /></el-icon>
          </RouterLink>
        </div>
        <div v-else class="panel-empty"><el-icon><Collection /></el-icon><p>暂时没有 Wiki 动态</p><RouterLink to="/knowledge">查看书籍知识库</RouterLink></div>
      </HomePanel>
      <HomePanel class="memo-panel" title="最近小记" to="/timeline" :loading="loading" :ready="!!overview?.memos.data" :error="overview?.memos.error" @retry="loadOverview()">
        <RouterLink v-if="overview?.memos.data" class="week-link" :to="{path:'/timeline',query:{start:overview.week_start,end:today}}">本周 {{ overview.memos.data.week_count }} 条 <span>查看本周<el-icon><ArrowRight /></el-icon></span></RouterLink>
        <div v-if="overview?.memos.data?.items.length" class="home-list">
          <RouterLink v-for="memo in overview.memos.data.items" :key="memo.id" class="home-row memo-row" :to="{path:'/timeline',query:{memo:memo.id}}">
            <span class="row-content"><small>{{ memoTime(memo.timestamp) }}</small><strong class="memo-excerpt">{{ plainExcerpt(memo.excerpt) || '一段影像记录' }}</strong><span v-if="memo.tags.length" class="row-meta memo-tags">{{ memo.tags.map(tag=>`#${tag}`).join('  ') }}</span></span>
            <img v-if="memo.thumbnail && !failedImages.has(memo.id)" :src="memoImageUrl(memo.thumbnail,true)" loading="lazy" decoding="async" class="memo-thumb" alt="小记图片" @error="failedImages.add(memo.id)" /><el-icon v-else class="entry-chevron"><ArrowRight /></el-icon>
          </RouterLink>
        </div>
        <div v-else class="panel-empty"><el-icon><EditPen /></el-icon><p>还没有小记</p><RouterLink to="/timeline">记下今天的第一段想法</RouterLink></div>
      </HomePanel>
      </div>
    </div>
    <section class="home-system glass-surface" data-glass="card" aria-label="系统概况">
      <header><h2>系统概况</h2><span v-if="overview">v{{ overview.system.version }}</span></header>
      <div v-if="overview" class="system-grid">
        <div><span>本地服务 / 数据库</span><strong :class="{'is-warning':systemProblem}">{{ systemProblem ? '状态异常' : '运行正常' }}</strong></div>
        <div><span>持续运行</span><strong>{{ formatUptime(overview.system.uptime_seconds) }}</strong></div>
        <RouterLink :to="{path:'/timeline',query:{storage:'1'}}"><span>原图存储 · 登记用量</span><strong>{{ overview.storage.data ? formatHomeBytes(overview.storage.data.originals_bytes) : '—' }}<el-icon><ArrowRight /></el-icon></strong></RouterLink>
        <RouterLink :to="{path:'/timeline',query:{storage:'1'}}"><span>图片缓存 / 上限</span><strong>{{ overview.storage.data ? `${formatHomeBytes(overview.storage.data.cache_bytes)} / ${formatHomeBytes(overview.storage.data.cache_limit_bytes)}` : '—' }}<el-icon><ArrowRight /></el-icon></strong></RouterLink>
      </div>
      <p v-else class="system-unavailable">{{ loading ? '正在读取系统状态…' : '系统状态暂时无法读取' }}</p>
      <footer><span v-if="overview?.storage.error">{{ overview.storage.error }}</span><span v-else-if="overview?.storage.data?.pending_cleanup">{{ overview.storage.data.pending_cleanup }} 张图片等待清理</span><span v-else>数据保存在本机 · 原图不参与缓存淘汰</span><RouterLink :to="{path:'/knowledge/settings',query:{section:'usage'}}">查看 AI 用量<el-icon><ArrowRight /></el-icon></RouterLink></footer>
    </section>
    <p class="home-brand-slogan">Skerry · Your private sanctuary of clarity.</p>
  </div>
</template>
<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { ArrowRight, Refresh, Sunny, Moon, View, Calendar, Warning, Collection, EditPen, Flag, CircleCheck, Reading, Document, DataAnalysis } from '@element-plus/icons-vue'
import { getHomeOverview, type HomeOverview } from '@/api/home'
import HomePanel from '@/components/home/HomePanel.vue'
import MobilePageAction from '@/components/MobilePageAction.vue'
import { useAppStore } from '@/stores/app'
import { usePhoneViewport } from '@/composables/usePhoneViewport'
import { todayLocal } from '@/utils/taskDates'
import { memoImageUrl } from '@/utils/timelineMemo'
import { readingPosition, wikiItemRoute, wikiStatus, mergeHomeOverview, formatHomeBytes, formatUptime, recentReadLabel, homeSnapshot, saveHomeSnapshot } from '@/utils/homeWorkbench'

const appStore = useAppStore()
const { isMobile } = usePhoneViewport()
const themeName = computed(() => ({light:'浅色',dark:'深色','eye-care':'护眼'}[appStore.theme]))
const themeIcon = computed(() => appStore.theme === 'dark' ? Moon : appStore.theme === 'eye-care' ? View : Sunny)
const snapshot = homeSnapshot()
const overview = ref<HomeOverview|null>(snapshot.data)
const loading = ref(!snapshot.data)
const error = ref('')
const today = ref(todayLocal())
const pageRef = ref<HTMLElement|null>(null)
const failedImages = reactive(new Set<string>())
let controller: AbortController | null = null
let active = true
let request = 0
const dateLabel = computed(() => new Date(`${today.value}T12:00:00`).toLocaleDateString('zh-CN',{month:'long',day:'numeric',weekday:'long'}))
const updatedLabel = computed(() => overview.value ? new Date(overview.value.generated_at).toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit'}) : '')
const shownTasks = computed(() => overview.value?.tasks.data?.items.slice(0,isMobile.value ? 3 : 4) || [])
const shownBooks = computed(() => overview.value?.reading.data?.slice(0,isMobile.value ? 3 : 4) || [])
const systemProblem = computed(() => !!overview.value && Object.values(overview.value.system.components).some(status => status !== 'ok'))
const attention = computed(() => {
  const data = overview.value
  const overdue = data?.tasks.data?.overdue_count ?? 0
  const pendingReview = data?.wiki.data?.review_count ?? 0
  return [
    {label:'今日安排',icon:Calendar,tone:'tone-accent',value:data?.tasks.error ? '—' : data?.tasks.data?.today_count ?? '—',hint:'顶层任务 · 今日开始或截止',to:{path:'/tasks',query:{focus:'today'}}},
    {label:'已逾期',icon:Warning,tone:overdue > 0 ? 'tone-danger' : 'tone-neutral',value:data?.tasks.error ? '—' : overdue,hint:'顶层任务 · 尚未关闭',to:{path:'/tasks',query:{focus:'overdue'}}},
    {label:'AI 工作台',icon:Collection,tone:'tone-indigo',value:'dsh',hint:'原生会话 · 知识检索与协作',to:{path:'/knowledge/agent'}},
    {label:'等待审核',icon:EditPen,tone:pendingReview > 0 ? 'tone-warning' : 'tone-neutral',value:data?.wiki.error ? '—' : pendingReview,hint:'主题草稿 · 待发布',to:{path:'/knowledge/wiki',query:{pending:'1'}}},
  ]
})
function importanceLabel(value:string) { return ({urgent:'紧急',high:'重要',normal:'普通',low:'低优先'} as Record<string,string>)[value] || '普通' }
function memoTime(value:string) { return new Date(value).toLocaleString('zh-CN',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'}) }
function plainExcerpt(value:string) { return value.replace(/!\[[^\]]*\]\([^)]*\)|!\[\[[^\]]*\]\]/g,'').replace(/\[([^\]]+)\]\([^)]*\)/g,'$1').replace(/[#>*`_~]/g,'').replace(/\s+/g,' ').trim() }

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
    saveHomeSnapshot(overview.value); error.value = ''
  } catch {
    if (active && sequence === request) error.value = '工作台暂时无法更新，请检查本地服务。'
  } finally {
    if (active && sequence === request) { loading.value = false }
  }
}
function visibilityChanged() {
  if (document.visibilityState === 'visible') void loadOverview(true)
  else { ++request; controller?.abort(); loading.value = false }
}
function readingSaved() { void loadOverview(true) }
onBeforeRouteLeave(() => saveHomeSnapshot(overview.value, pageRef.value?.closest('.app-main')?.scrollTop ?? 0))
onMounted(async () => {
  await nextTick()
  const main = pageRef.value?.closest('.app-main')
  if (main) main.scrollTop = snapshot.scroll
  document.addEventListener('visibilitychange', visibilityChanged)
  window.addEventListener('reader-progress-saved', readingSaved)
  void loadOverview()
})
onBeforeUnmount(() => { active = false; ++request; controller?.abort(); document.removeEventListener('visibilitychange', visibilityChanged); window.removeEventListener('reader-progress-saved', readingSaved) })
</script>
<style scoped>
.home-page { min-height:100%; width:100%; max-width:100%; color:var(--text-primary); }
.workbench-heading { display:flex; justify-content:space-between; gap:12px; align-items:center; margin:0 0 12px; font-size:13px; font-weight:650; letter-spacing:.02em; color:var(--text-muted); }
.workbench-heading small { font-size:12px; font-weight:450; color:var(--text-faint); }
.attention-grid { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:14px; margin-bottom:22px; }
.attention-tile { display:flex; flex-direction:column; padding:18px 20px; border:1px solid var(--border-faint); border-radius:var(--radius-content); text-decoration:none; color:inherit; min-width:0; gap:4px; transition:border-color var(--motion-fast) var(--ease-emphasized),box-shadow var(--motion-fast) var(--ease-emphasized),transform var(--motion-instant) var(--ease-emphasized); }
.attention-top { display:flex; justify-content:space-between; align-items:center; margin-bottom:10px; }
.attention-icon { width:34px; height:34px; border-radius:10px; display:grid; place-items:center; font-size:17px; background:var(--surface-subtle); color:var(--text-secondary); }
.attention-tile.tone-accent .attention-icon { background:var(--accent-light); color:var(--accent); }
.attention-tile.tone-indigo .attention-icon { background:var(--accent-light); color:var(--accent); }
.attention-tile.tone-warning .attention-icon { background:color-mix(in srgb, var(--warning) 12%, transparent); color:var(--warning); }
.attention-tile.tone-danger .attention-icon { background:color-mix(in srgb, var(--danger) 12%, transparent); color:var(--danger); }
.attention-tile.tone-danger strong { color:var(--danger); }
.attention-tile strong { font-family:var(--font-display); font-size:28px; font-weight:720; line-height:1.15; font-variant-numeric:tabular-nums; letter-spacing:-.03em; }
.attention-label { font-size:13.5px; font-weight:600; color:var(--text-primary); margin-top:2px; }
.attention-tile small { font-size:11.5px; color:var(--text-faint); line-height:1.45; }
.entry-chevron { flex-shrink:0; color:var(--text-faint); font-size:13px; transition:transform var(--motion-fast) var(--ease-spring-snappy),color var(--motion-fast) var(--ease-emphasized); }
@media (hover: hover) {
  .attention-tile:hover { border-color:var(--border-subtle); box-shadow:var(--shadow-md); }
  .attention-tile:hover .entry-chevron,
  .home-row:hover .entry-chevron { transform:translateX(2px); color:var(--text-secondary); }
}
.workbench-grid { display:grid; grid-template-columns:minmax(0,1.42fr) minmax(0,1fr); gap:18px; align-items:stretch; margin-bottom:20px; }
.workbench-main,.workbench-side { min-width:0; display:flex; flex-direction:column; gap:18px; }
.workbench-main > .home-panel,.workbench-side > .home-panel { flex:1 1 auto; }
.task-panel { grid-area:tasks; } .reading-panel { grid-area:reading; } .wiki-panel { grid-area:wiki; } .memo-panel { grid-area:memos; }
.home-list { display:grid; gap:2px; }
.home-row { display:flex; align-items:center; gap:12px; min-height:70px; padding:10px 10px; margin-inline:-10px; border-radius:12px; text-decoration:none; color:inherit; min-width:0; transition:background-color var(--motion-fast) var(--ease-emphasized),transform var(--motion-instant) var(--ease-emphasized); }
.home-row:hover { background-color:var(--bg-hover); }
.home-row:active,.attention-tile:active { transform:scale(.985); }
.home-row:focus-visible,.attention-tile:focus-visible,.child-risk:focus-visible { outline:2px solid var(--accent); outline-offset:2px; }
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
.home-system { padding:18px 22px; border:1px solid var(--border-faint); border-radius:var(--radius-content); }
.home-system header { display:flex; align-items:center; justify-content:space-between; gap:10px; margin-bottom:14px; padding-bottom:12px; border-bottom:1px solid var(--border-faint); }
.home-system h2 { font-size:14.5px; margin:0; font-weight:650; }
.home-system header span { font-family:var(--font-mono); font-size:11.5px; padding:2px 8px; border-radius:999px; background:var(--surface-subtle); color:var(--text-muted); }
.system-grid { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:16px; }
.system-grid > * { display:grid; gap:6px; text-decoration:none; color:inherit; min-width:0; min-height:44px; padding:6px 8px; margin:-6px -8px; border-radius:10px; transition:background-color var(--motion-fast) ease; }
.system-grid > a:hover { background:var(--bg-hover); }
.system-grid span { color:var(--text-faint); font-size:12px; line-height:1.4; }
.system-grid strong { font-size:13.5px; font-weight:600; display:flex; gap:6px; align-items:center; flex-wrap:wrap; overflow-wrap:anywhere; font-variant-numeric:tabular-nums; }
.home-system footer { display:flex; align-items:center; justify-content:space-between; flex-wrap:wrap; gap:8px; margin-top:14px; padding-top:10px; border-top:1px solid var(--border-faint); font-size:12px; color:var(--text-faint); }
.home-system footer a { display:flex; align-items:center; gap:4px; min-height:36px; text-decoration:none; color:var(--accent); font-weight:560; font-size:12.5px; }
.home-system footer a:hover { text-decoration:underline; text-underline-offset:3px; }
.system-unavailable { font-size:13px; color:var(--text-muted); }
.home-brand-slogan { margin:18px 0 4px; text-align:center; font-size:11.5px; letter-spacing:0.02em; color:var(--text-faint); opacity:0.82; }
@media(max-width:1080px) { .workbench-grid { grid-template-columns:minmax(0,1.2fr) minmax(0,1fr); } .system-grid { grid-template-columns:repeat(2,minmax(0,1fr)); } }
@media (max-width: 768px) {
  .home-page { padding-bottom: var(--mobile-page-action-clearance); }
  .workbench-heading { font-size:13px; margin-bottom:10px; } .workbench-heading small { font-size:11px; }
  .attention-grid { grid-template-columns:repeat(2,minmax(0,1fr)); gap:10px; margin-bottom:16px; }
  .attention-tile { padding:14px; border-radius:16px; position:relative; gap:3px; }
  .attention-tile strong { font-size:25px; }
  .attention-tile small { font-size:10.5px; }
  .attention-top { margin-bottom:8px; }
  .attention-icon { width:30px; height:30px; font-size:15px; border-radius:8px; }
  .attention-top .entry-chevron { display:none; }
  .workbench-grid { grid-template-columns:minmax(0,1fr); grid-template-areas:'tasks' 'reading' 'wiki' 'memos'; gap:14px; }
  .workbench-main,.workbench-side { display:contents; }
  .home-row { padding:10px 6px; margin-inline:-6px; gap:10px; } .row-content strong { font-size:15px; } .child-risk { padding-left:48px; }
  .wiki-row { padding:9px 6px; }
  .home-system { padding:16px; } .system-grid { gap:14px 10px; }
}
@media(prefers-reduced-motion:reduce) { .home-row,.attention-tile,.entry-chevron { transition:none; transform:none!important; } }
</style>
