<template>
  <div class="sidebar" :class="{ collapsed: isCollapsed }">
    <!-- Logo -->
    <button class="logo-section" type="button" aria-label="关于 Skerry" title="关于 Skerry" @click="appStore.openAbout()">
      <img class="logo-mark" src="/skerry-icon-64.png" alt="" aria-hidden="true" />
      <div class="logo-brand" :aria-hidden="isCollapsed ? true : undefined">
        <span class="logo-name">Skerry</span>
        <span class="logo-slogan">Your private sanctuary of clarity.</span>
      </div>
    </button>

    <!-- Global Command Palette Trigger (⌘K) -->
    <button
      class="cmd-trigger"
      type="button"
      aria-label="全局搜索与指令 (⌘K)"
      :title="isCollapsed ? '全局搜索 (⌘K)' : undefined"
      @click="appStore.openCommandPalette()"
    >
      <el-icon :size="16" class="nav-icon"><Search /></el-icon>
      <span class="cmd-trigger-copy" :aria-hidden="isCollapsed ? true : undefined">
        <span class="nav-label">快速搜索</span>
        <kbd class="cmd-kbd">{{ isMac ? '⌘K' : 'Ctrl K' }}</kbd>
      </span>
    </button>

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
    </nav>

    <!-- Collapse Toggle -->
    <div class="sidebar-footer">
      <button class="collapse-btn" type="button" aria-label="关于 Skerry" title="关于 Skerry" @click="appStore.openAbout()">
        <el-icon :size="17"><InfoFilled /></el-icon>
        <span class="nav-label" :aria-hidden="isCollapsed ? true : undefined">关于 Skerry</span>
      </button>
      <button class="collapse-btn theme-toggle" type="button" :aria-label="`切换主题，当前${themeName}`" :title="`切换主题，当前${themeName}`" @click="appStore.toggleTheme()">
        <el-icon :size="17"><component :is="themeIcon" /></el-icon>
        <span class="nav-label" :aria-hidden="isCollapsed ? true : undefined">外观 · {{ themeName }}</span>
      </button>
      <button class="collapse-btn" type="button" :aria-label="isCollapsed ? '展开导航' : '收起导航'" :aria-expanded="!isCollapsed" aria-controls="app-navigation" @click="appStore.toggleSidebar()">
        <el-icon :size="16">
          <component :is="isCollapsed ? Expand : Fold" />
        </el-icon>
        <span class="nav-label" :aria-hidden="isCollapsed ? true : undefined">收起侧栏</span>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { useAppStore } from '@/stores/app'
import {
  House,
  Notebook,
  FolderOpened,
  Calendar,
  ChatDotRound,
  Files,
  Finished,
  Setting,
  Expand,
  Fold,
  Search,
  InfoFilled,
  Sunny,
  Moon,
  View,
} from '@element-plus/icons-vue'

const route = useRoute()
const appStore = useAppStore()
const isCollapsed = computed(() => appStore.sidebarCollapsed)
const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/i.test(navigator.platform || navigator.userAgent)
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
      { path: '/knowledge/agent', label: '工作台', icon: ChatDotRound },
      { path: '/knowledge/settings', label: 'Wiki 配置', icon: Setting },
    ],
  },
]

function isActive(path: string) {
  if (path === '/knowledge' && route.path.startsWith('/knowledge/wiki')) return true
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
  background: var(--glass-structural-fill);
  backdrop-filter: var(--glass-structural-filter);
  -webkit-backdrop-filter: var(--glass-structural-filter);
  border-right: 1px solid var(--border-faint);
  padding: 6px 12px 10px;
}

/* ── Logo ── */
.logo-section {
  width: 100%;
  min-height: 56px;
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  padding: 4px 0;
  margin-bottom: 10px;
  border: 0;
  border-radius: 12px;
  background: transparent;
  text-align: left;
  cursor: pointer;
  flex-shrink: 0;
  transition: background-color var(--motion-fast) var(--ease-emphasized);
}
.logo-section:hover {
  background: var(--bg-hover);
}

.logo-mark {
  width: 30px;
  height: 30px;
  display: block;
  justify-self: center;
  flex-shrink: 0;
  border-radius: 9px;
  object-fit: cover;
  box-shadow: var(--shadow-sm);
}

.logo-brand {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding-inline-end: 6px;
}

.logo-name {
  font-family: var(--font-display);
  font-size: 16px;
  font-weight: 680;
  line-height: 1.15;
  color: var(--text-primary);
  letter-spacing: -0.025em;
  white-space: nowrap;
}

.logo-slogan {
  font-size: 10.5px;
  line-height: 1.28;
  color: var(--text-faint);
  letter-spacing: 0.01em;
}

/* ── Command Palette Trigger ── */
.cmd-trigger {
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  min-height: 36px;
  width: 100%;
  padding: 5px 0;
  margin-bottom: 10px;
  border: 1px solid var(--border-faint);
  border-radius: 11px;
  background: var(--surface-subtle);
  color: var(--text-muted);
  font-size: 13px;
  text-align: left;
  cursor: pointer;
  flex-shrink: 0;
  transition: background-color var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized),
              color var(--motion-fast) var(--ease-emphasized);
}
.cmd-trigger:hover {
  background: var(--bg-hover);
  border-color: var(--border-subtle);
  color: var(--text-primary);
}
.cmd-trigger-copy {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  min-width: 0;
  padding-inline-end: 8px;
}
.cmd-kbd {
  flex: none;
  padding: 1px 6px;
  border-radius: 6px;
  border: 1px solid var(--border-subtle);
  background: var(--glass-control-fill);
  color: var(--text-faint);
  font-family: var(--font-mono);
  font-size: 10.5px;
  line-height: 1.4;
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
.nav-group + .nav-group { margin-top: 10px; }
.nav-group-label {
  height: 22px;
  flex: none;
  display: flex;
  align-items: center;
  padding: 2px 12px 2px;
  color: var(--text-faint);
  font-size: 11px;
  font-weight: 650;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.nav-active-indicator {
  position: absolute;
  inset-inline: 0;
  top: 0;
  z-index: 0;
  border-radius: 11px;
  background: var(--glass-selection-fill);
  border: 1px solid var(--glass-edge);
  box-shadow: var(--glass-selection-shadow);
  pointer-events: none;
  transition: transform 320ms var(--ease-spring-gentle),
              height 240ms var(--ease-spring-gentle),
              opacity var(--motion-fast) var(--ease-emphasized);
}

.nav-item {
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  min-height: 38px;
  padding: 7px 0;
  border-radius: 10px;
  text-decoration: none;
  color: var(--text-muted);
  font-size: 13.5px;
  font-weight: 520;
  cursor: pointer;
  position: relative;
  z-index: 1;
  transform-origin: calc(var(--sidebar-icon-track) / 2) 50%;
  transition: color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized),
              transform var(--motion-instant) var(--ease-emphasized);
}

.nav-item:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.nav-item.active {
  background: transparent;
  color: var(--text-primary);
  font-weight: 620;
}

.nav-icon {
  justify-self: center;
  flex-shrink: 0;
  opacity: 0.78;
  transition: opacity var(--motion-fast) var(--ease-emphasized),
              color var(--motion-fast) var(--ease-emphasized),
              transform var(--motion-fast) var(--ease-spring-snappy);
}

.nav-item:hover .nav-icon {
  opacity: 1;
}

.nav-item.active .nav-icon {
  opacity: 1;
  color: var(--accent);
}

.nav-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  padding-inline-end: 8px;
  white-space: nowrap;
}

/* ── Footer ── */
.sidebar-footer {
  border-top: 1px solid var(--border-faint);
  padding-top: 10px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  flex-shrink: 0;
}

.collapse-btn {
  display: grid;
  grid-template-columns: var(--sidebar-icon-track) minmax(0, 1fr);
  align-items: center;
  min-height: 38px;
  width: 100%;
  padding: 7px 0;
  border: none;
  border-radius: 10px;
  background: transparent;
  color: var(--text-muted);
  font-size: 13px;
  font-weight: 500;
  text-align: left;
  cursor: pointer;
  transform-origin: calc(var(--sidebar-icon-track) / 2) 50%;
  transition: color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized),
              transform var(--motion-instant) var(--ease-emphasized);
}

.collapse-btn > .el-icon { justify-self: center; }

.collapse-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

/* Keep grid participants mounted: label fading never re-centers the icons. */
@media (min-width: 769px) {
  .sidebar.collapsed .nav-group-label { height: 0; padding-block: 0; }
  .sidebar.collapsed .nav-group + .nav-group { margin-top: 4px; padding-top: 8px; border-top: 1px solid var(--border-faint); }
  .sidebar.collapsed .cmd-trigger { border-color: transparent; background: transparent; }
  .sidebar.collapsed .cmd-trigger:hover { background: var(--bg-hover); }
  .logo-brand, .logo-name, .nav-label, .nav-group-label, .cmd-trigger-copy {
    transition: opacity var(--motion-fast) var(--ease-emphasized),
                visibility 0s;
  }
  .sidebar.collapsed .logo-brand,
  .sidebar.collapsed .logo-name,
  .sidebar.collapsed .nav-label,
  .sidebar.collapsed .nav-group-label,
  .sidebar.collapsed .cmd-trigger-copy {
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    transition: opacity var(--motion-instant) var(--ease-emphasized),
                visibility 0s var(--motion-instant);
  }
}

@media (min-width: 1680px) {
  .logo-name { font-size: 17px; }
  .logo-slogan { font-size: 11px; }
  .cmd-trigger { min-height: 38px; font-size: 13.5px; }
  .nav-item { min-height: 40px; font-size: 14px; }
}

:global(html[data-os="windows"]) .logo-name {
  font-weight: 700;
  letter-spacing: -0.008em;
}
:global(html[data-os="windows"]) .logo-slogan,
:global(html[data-os="windows"]) .cmd-kbd {
  font-size: 11px;
}
:global(html[data-os="windows"]) .nav-item {
  font-size: 14px;
  font-weight: 400;
}
:global(html[data-os="windows"]) .nav-item.active {
  font-weight: 600;
}

@media (prefers-reduced-motion: reduce) {
  .logo-brand, .logo-name, .nav-label, .nav-group-label, .nav-active-indicator { transition: none; }
}
</style>
