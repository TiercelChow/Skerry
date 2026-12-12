<template>
  <div class="sidebar" :class="{ collapsed: isCollapsed }">
    <!-- Logo -->
    <div class="logo-section">
      <img class="logo-mark" src="/skerry-icon-64.png" alt="" aria-hidden="true" />
      <span class="logo-name" :aria-hidden="isCollapsed ? true : undefined">Skerry</span>
    </div>

    <!-- Navigation -->
    <nav id="app-navigation" ref="navListRef" class="nav-list" aria-label="主导航">
      <span
        v-if="activeIndicator.visible"
        class="nav-active-indicator"
        aria-hidden="true"
        :style="activeIndicatorStyle"
      ></span>
      <div v-for="group in navGroups" :key="group.label" class="nav-group">
        <span class="nav-group-label" :aria-hidden="isCollapsed ? true : undefined">{{ group.label }}</span>
        <router-link
          v-for="item in group.items"
          :key="item.path"
          :to="item.path"
          class="nav-item"
          :class="{ active: isActive(item.path) }"
          :aria-current="isActive(item.path) ? 'page' : undefined"
          :data-nav-path="item.path"
          :aria-label="item.label"
          :title="isCollapsed ? item.label : undefined"
        >
          <el-icon :size="18" class="nav-icon"><component :is="item.icon" /></el-icon>
          <span class="nav-label" :aria-hidden="isCollapsed ? true : undefined">{{ item.label }}</span>
        </router-link>
      </div>
      <section v-if="isWorkbench && !isCollapsed" class="sidebar-sessions" aria-label="工作台会话">
        <div class="sidebar-sessions-heading"><span>最近会话</span><button data-icon-only type="button" :disabled="workbench.state.sending" aria-label="开始新会话" title="开始新会话" @click="workbench.newSession()"><el-icon><Plus /></el-icon></button></div>
        <input v-if="rootSessions.length > 8" v-model="sessionFilter" class="sidebar-session-filter" aria-label="筛选会话标题" placeholder="筛选会话…" />
        <p v-if="sessionError" class="sidebar-session-error" role="alert">{{ sessionError }}</p>
        <div class="sidebar-sessions-list">
          <button v-for="session in visibleSessions" :key="session.id" type="button" class="sidebar-session" :class="{ selected: session.id === workbench.state.sessionId }" :aria-current="session.id === workbench.state.sessionId ? 'true' : undefined" :disabled="workbench.state.sending" :title="session.title" @click="openSession(session.id)"><span v-if="session.running" class="sidebar-session-running" aria-label="运行中" /><span>{{ session.title }}</span></button>
          <p v-if="!visibleSessions.length" class="sidebar-session-empty">{{ sessionFilter ? '没有匹配的会话' : '从一个问题开始新会话' }}</p>
        </div>
      </section>
    </nav>

    <!-- Collapse Toggle -->
    <div class="sidebar-footer">
      <button class="collapse-btn theme-toggle" data-glass-action type="button" :aria-label="`切换主题，当前${themeName}`" :title="`切换主题，当前${themeName}`" @click="appStore.toggleTheme()">
        <el-icon :size="18"><component :is="themeIcon" /></el-icon>
        <span class="nav-label" :aria-hidden="isCollapsed ? true : undefined">外观 · {{ themeName }}</span>
      </button>
      <button class="collapse-btn" type="button" :aria-label="isCollapsed ? '展开导航' : '收起导航'" :aria-expanded="!isCollapsed" aria-controls="app-navigation" @click="appStore.toggleSidebar()">
        <el-icon :size="16">
          <component :is="isCollapsed ? Expand : Fold" />
        </el-icon>
        <span class="nav-label" :aria-hidden="isCollapsed ? true : undefined">收起</span>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { useAppStore } from '@/stores/app'
import { useWorkbench } from '@/services/dsh/workbench'
import {
  Plus,
  House,
  Notebook,
  FolderOpened,
  Calendar,
  Document,
  ChatDotRound,
  Files,
  Finished,
  Operation,
  Setting,
  Expand,
  Fold,
  Sunny,
  Moon,
  View,
} from '@element-plus/icons-vue'

const route = useRoute()
const appStore = useAppStore()
const workbench = useWorkbench()
const isWorkbench = computed(() => route.path === '/knowledge/agent' || route.path === '/wiki/agent')
const sessionFilter = ref('')
const sessionError = ref('')
const rootSessions = computed(() => workbench.state.sessions.filter(session => !session.child))
const visibleSessions = computed(() => rootSessions.value.filter(session => session.title.toLocaleLowerCase().includes(sessionFilter.value.toLocaleLowerCase())))
async function openSession(id: string) {
  sessionError.value = ''
  try { await workbench.selectSession(id) } catch (error) { sessionError.value = error instanceof Error ? error.message : '会话读取失败，请重试' }
}
const isCollapsed = computed(() => appStore.sidebarCollapsed)
const themeName = computed(() => ({ light: '浅色', dark: '深色', 'eye-care': '护眼' }[appStore.theme]))
const themeIcon = computed(() => ({ light: Sunny, dark: Moon, 'eye-care': View }[appStore.theme]))
const navListRef = ref<HTMLElement | null>(null)
const activeIndicator = reactive({ top: 0, height: 0, visible: false })
const activeIndicatorStyle = computed(() => ({
  height: `${activeIndicator.height}px`,
  transform: `translate3d(0, ${activeIndicator.top}px, 0)`,
}))

function updateActiveIndicator() {
  nextTick(() => {
    const list = navListRef.value
    const active = list?.querySelector<HTMLElement>('.nav-item.active')
    if (!active || !list) {
      activeIndicator.visible = false
      return
    }
    const listRect = list.getBoundingClientRect()
    const activeRect = active.getBoundingClientRect()
    activeIndicator.top = activeRect.top - listRect.top + list.scrollTop
    activeIndicator.height = active.offsetHeight
    activeIndicator.visible = true
  })
}

watch(() => route.path, () => {
  updateActiveIndicator()
})
watch(isCollapsed, updateActiveIndicator)
onMounted(() => {
  updateActiveIndicator()
  window.addEventListener('resize', updateActiveIndicator)
})
onUnmounted(() => window.removeEventListener('resize', updateActiveIndicator))

const navGroups = [
  {
    label: '日常',
    items: [
      { path: '/', label: '首页', icon: House },
      { path: '/reader', label: '阅境轩', icon: Files },
      { path: '/timeline', label: '时光机', icon: Calendar },
      { path: '/tasks', label: '任务中枢', icon: Finished },
      { path: '/code-repo', label: '代码仓', icon: FolderOpened },
    ],
  },
  {
    label: '知识',
    items: [
      { path: '/knowledge', label: '书籍知识库', icon: Notebook },
      { path: '/knowledge/wiki', label: 'Wiki 工作台', icon: Document },
      { path: '/knowledge/agent', label: '工作台', icon: ChatDotRound },
      { path: '/knowledge/tasks', label: '历史成果', icon: Operation },
      { path: '/knowledge/settings', label: 'Wiki 配置', icon: Setting },
    ],
  },
]

function isActive(path: string) {
  return route.path === path
}
</script>

<style scoped>
.sidebar {
  /* 72px rail - 24px padding - 1px outer edge, identical in both states. */
  --sidebar-icon-track: 47px;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-glass);
  backdrop-filter: var(--glass-structural-filter);
  -webkit-backdrop-filter: var(--glass-structural-filter);
  border-right: 1px solid var(--border-glass);
  box-shadow: inset -1px 0 0 var(--border-faint);
  padding: 0 12px;
}

/* ── Logo ── */
.logo-section {
  height: 56px;
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  padding: 0;
  margin-bottom: 8px;
  flex-shrink: 0;
}

.logo-mark {
  width: 32px;
  height: 32px;
  display: block;
  justify-self: center;
  flex-shrink: 0;
  border-radius: 9px;
  object-fit: cover;
  box-shadow: 0 5px 14px rgba(46, 43, 38, .14);
}

.logo-name {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
  letter-spacing: var(--tracking-tight);
  white-space: nowrap;
}

/* ── Navigation ── */
.nav-list {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow-y: auto;
  overflow-x: hidden;
  position: relative;
}

.nav-group { display: flex; flex-direction: column; gap: 2px; }
.nav-group + .nav-group { margin-top: 4px; }
.nav-group-label {
  height: 22px;
  flex: none;
  display: flex;
  align-items: center;
  padding: 4px 12px 2px;
  color: var(--text-faint);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.nav-active-indicator {
  position: absolute;
  inset-inline: 0;
  top: 0;
  z-index: 0;
  border-radius: 12px;
  background: var(--bg-glass);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm), var(--inset-highlight);
  pointer-events: none;
  transition: transform var(--motion-slow) var(--ease-spring-gentle),
              height var(--motion-normal) var(--ease-spring-gentle),
              opacity var(--motion-fast) var(--ease-emphasized);
}

.nav-item {
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  min-height: 40px;
  padding: 8px 0;
  border-radius: 12px;
  text-decoration: none;
  color: var(--text-muted);
  font-size: 14px;
  font-weight: 500;
  cursor: pointer;
  position: relative;
  z-index: 1;
  transform-origin: calc(var(--sidebar-icon-track) / 2) 50%;
  transition: color var(--motion-fast) var(--ease-emphasized),
              transform var(--motion-instant) var(--ease-emphasized);
}

.nav-item:hover {
  background: var(--bg-glass);
  color: var(--text-secondary);
}

.nav-item.active {
  background: transparent;
  color: var(--text-primary);
  font-weight: 650;
}

.nav-icon {
  justify-self: center;
  flex-shrink: 0;
  opacity: 0.85;
  transition: opacity var(--motion-fast) var(--ease-emphasized);
}

.nav-item:hover .nav-icon,
.nav-item.active .nav-icon {
  opacity: 1;
}

.nav-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  padding-inline-end: 8px;
  white-space: nowrap;
}

/* Native history stays within Skerry's existing navigation. */
.sidebar-sessions { border-top: 1px solid var(--border-faint); margin-top: 12px; padding-top: 12px; min-height: 90px; flex: 1; display: flex; flex-direction: column; }
.sidebar-sessions-heading { display: flex; align-items: center; justify-content: space-between; padding-inline: 12px 4px; color: var(--text-faint); font-size: 11px; font-weight: 600; }
.sidebar-sessions-heading button { border: 0; background: transparent; color: var(--text-muted); width: 32px; height: 32px; cursor: pointer; border-radius: 8px; }
.sidebar-sessions-heading button:hover { background: var(--bg-glass); }
.sidebar-sessions-list { overflow-y: auto; min-height: 0; }
.sidebar-session { width: 100%; min-height: 36px; border: 0; border-radius: 9px; padding: 8px 12px; display: flex; align-items: center; gap: 6px; text-align: left; background: transparent; color: var(--text-muted); font: inherit; font-size: 12px; cursor: pointer; }
.sidebar-session > span:last-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.sidebar-session:hover, .sidebar-session.selected { color: var(--text-primary); background: var(--bg-glass); }
.sidebar-session-running { width: 5px; height: 5px; background: var(--success); border-radius: 50%; flex: none; }
.sidebar-session-filter { margin: 4px 4px 8px; padding: 7px; border: 1px solid var(--border-subtle); border-radius: 8px; background: var(--bg-glass); color: var(--text-primary); min-width: 0; font: inherit; font-size: 12px; }
.sidebar-session-empty, .sidebar-session-error { color: var(--text-faint); font-size: 11px; padding: 8px 12px; line-height: 1.7; }
.sidebar-session-error { color: var(--danger); }
.sidebar-session:focus-visible, .sidebar-sessions-heading button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
.sidebar-session:disabled, .sidebar-sessions-heading button:disabled { opacity: .5; cursor: default; }

/* ── Footer ── */
.sidebar-footer {
  border-top: 1px solid var(--border-faint);
  padding: 12px 0;
  flex-shrink: 0;
}

.collapse-btn {
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  min-height: 44px;
  width: 100%;
  padding: 8px 0;
  border: none;
  border-radius: 12px;
  background: transparent;
  color: var(--text-faint);
  font-size: 13px;
  text-align: left;
  cursor: pointer;
  transform-origin: calc(var(--sidebar-icon-track) / 2) 50%;
  transition: color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized),
              transform var(--motion-instant) var(--ease-emphasized);
}

.collapse-btn > .el-icon { justify-self: center; }

.collapse-btn:hover {
  background: var(--bg-glass);
  color: var(--text-tertiary);
}

/* Keep grid participants mounted: label fading never re-centers the icons. */
@media (min-width: 769px) {
  .sidebar.collapsed .nav-group-label { height: 0; padding-block: 0; }
  .logo-name, .nav-label, .nav-group-label {
    transition: opacity var(--motion-fast) var(--ease-emphasized),
                visibility 0s;
  }
  .sidebar.collapsed .logo-name,
  .sidebar.collapsed .nav-label,
  .sidebar.collapsed .nav-group-label {
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    transition: opacity var(--motion-instant) var(--ease-emphasized),
                visibility 0s var(--motion-instant);
  }
}

@media (prefers-reduced-motion: reduce) {
  .logo-name, .nav-label, .nav-group-label { transition-delay: 0s; }
}
</style>
