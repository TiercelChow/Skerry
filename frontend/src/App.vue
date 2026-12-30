<template>
  <div
    ref="appShellRef"
    class="app-shell"
    :class="{ 'mobile-focus': isMobile && mobileFocusMode, 'has-mobile-subnav': !!mobileSubnav?.items.length, 'mobile-keyboard-open': dockKeyboardOpen }"
    :style="mobileChatDockStyle"
  >
    <SkerryBackdrop :visible="showBackdrop" />
    <CommandPalette />
    <AboutModal />
    <!-- Mobile root header: one title. Page-level actions occupy the right slot. -->
    <div v-if="isMobile && !mobileFocusMode && !isNativeAgent" v-glass-lens="'css'" class="mobile-global-header" data-glass="scroll-edge" :class="{ 'header-scrolled': isScrolled }">
      <div class="mobile-header-spacer"></div>
      <span class="mobile-page-title">{{ currentTitle }}</span>
      <div class="mobile-header-spacer"></div>
    </div>

    <el-container class="app-container">
      <aside
        v-if="!isMobile"
        class="app-aside"
        :class="{ 'is-immersive-hidden': appStore.desktopImmersive }"
        :style="{ width: appStore.desktopImmersive ? '0px' : (isCollapsed ? 'var(--sidebar-collapsed-width)' : 'var(--sidebar-width)') }"
      >
        <Sidebar />
      </aside>
      <el-main
        class="app-main"
        :class="{
          'mobile-full': isMobile,
          'mobile-focus': isMobile && mobileFocusMode,
          'desktop-immersive': !isMobile && appStore.desktopImmersive,
          'reader-scroll-locked': lockMobileReaderOuterScroll,
          'task-scroll-locked': lockMobileTaskOuterScroll,
          'native-workspace': isNativeAgent,
        }"
        @scroll="onMainScroll"
      >
        <div class="route-stage">
          <KnowledgeAgent v-if="nativeVisited" v-show="isNativeAgent" :active="isNativeAgent" />
          <router-view v-if="!isNativeAgent" v-slot="{ Component, route }">
            <transition name="page-slide" mode="out-in" @before-enter="enableEnteringPage" @before-leave="disableLeavingPage">
              <component :is="Component" :key="route.path" />
            </transition>
          </router-view>
        </div>
      </el-main>
    </el-container>

    <MobileDock
      v-if="isMobile && !mobileFocusMode && !dockKeyboardOpen"
      :progress="dockProgress"
      :section="mobileNavSection"
      :subnav="mobileSubnav"
      :action="mobilePageAction"
      @expand="expandDock"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, ref, watch, onMounted, onUnmounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useAppStore } from './stores/app'
import SkerryBackdrop from './components/SkerryBackdrop.vue'
import Sidebar from './components/Sidebar.vue'
import CommandPalette from './components/CommandPalette.vue'
import AboutModal from './components/AboutModal.vue'
const KnowledgeAgent = defineAsyncComponent(() => import('./views/knowledge/KnowledgeAgent.vue'))
import MobileDock from './components/MobileDock.vue'
import { shouldLockMobileReaderOuterScroll, shouldLockMobileTaskOuterScroll } from './utils/mobileLayoutPolicy'
import { getMobileNavSection, getMobileRouteRedirect, isMobileFocusRoute } from './utils/mobileNavigationPolicy'
import { usePhoneViewport } from './composables/usePhoneViewport'
import { provideMobileSubnav } from './composables/useMobileSubnav'
import { provideMobilePageAction } from './composables/useMobilePageAction'
import { useMobileDockMotion } from './composables/useMobileDockMotion'
import { dockGeometry } from './utils/mobileDockMotion'

const route = useRoute()
const router = useRouter()
const isNativeAgent = computed(() => route.path === '/knowledge/agent' || route.path === '/wiki/agent')
const nativeVisited = ref(isNativeAgent.value)
watch(isNativeAgent, active => { if (active) nativeVisited.value = true })
const appStore = useAppStore()
watch(() => route.query.about, val => {
  if (val === '1') {
    appStore.openAbout()
    const nextQuery = { ...route.query }
    delete nextQuery.about
    void router.replace({ path: route.path, query: nextQuery })
  }
}, { immediate: true })
// Reset scroll state when navigating between pages.
watch(() => route.path, async path => {
  appStore.handleScroll(0)
  await nextTick()
  // Home owns its return position; other destinations start with controls visible.
  if (path !== '/') {
    const main = appShellRef.value?.querySelector('.app-main')
    if (main) main.scrollTop = 0
  }
})
const isCollapsed = computed(() => appStore.sidebarCollapsed)
const showBackdrop = computed(() => !appStore.desktopImmersive)
const currentTitle = computed(() => (route.meta?.title as string) || '')
const appShellRef = ref<HTMLElement | null>(null)
const registeredMobileSubnav = provideMobileSubnav()
const mobileSubnav = computed(() => isNativeAgent.value ? null : registeredMobileSubnav.value)
const mobilePageAction = provideMobilePageAction()

// Mobile detection
const { width: windowWidth, isMobile } = usePhoneViewport()
// Desktop-only content returns home if the same window changes to phone layout.
watch(isMobile, (mobile) => {
  if (mobile) {
    appStore.setSidebarCollapsed(true)
    const redirect = getMobileRouteRedirect(route.path, windowWidth.value)
    if (redirect) void router.replace(redirect)
  }
})
const mobileFocusMode = computed(() => isMobileFocusRoute(route.path, route.query))
const mobileNavSection = computed(() => getMobileNavSection(route.path))
const { progress: dockProgress, keyboardOpen: dockKeyboardOpen, expand: expandDock } = useMobileDockMotion(
  appShellRef,
  () => isMobile.value && !mobileFocusMode.value && !!mobileSubnav.value?.items.length,
  () => route.path,
)
// Only a bounded chat viewport reclaims space; scrolling lists keep a stable reserve.
const mobileChatDockStyle = computed(() => {
  if (!isMobile.value || !isNativeAgent.value) return undefined
  const geometry = dockGeometry(mobileSubnav.value?.items.length ? dockProgress.value : 0)
  return {
    '--chat-dock-sink': geometry.sink,
    '--chat-dock-travel-y': geometry.travelY,
    '--chat-dock-visible': dockKeyboardOpen.value ? 0 : 1,
  }
})
const lockMobileReaderOuterScroll = computed(() => (
  shouldLockMobileReaderOuterScroll(windowWidth.value, route.path)
))
const lockMobileTaskOuterScroll = computed(() => shouldLockMobileTaskOuterScroll(windowWidth.value, route.path, route.query.view))

function disableLeavingPage(element: Element) {
  // Fixed descendants can override pointer-events:none; inert also removes
  // outgoing controls from keyboard/assistive navigation during the cross-fade.
  if (element instanceof HTMLElement) element.inert = true
}
function enableEnteringPage(element: Element) {
  if (element instanceof HTMLElement) element.inert = false
}
function syncVisualViewport() {
  const viewport = window.visualViewport
  document.documentElement.style.setProperty('--visual-viewport-height', `${viewport?.height ?? window.innerHeight}px`)
  document.documentElement.style.setProperty('--visual-viewport-top', `${viewport?.offsetTop ?? 0}px`)
}

// Scroll detection for mobile header (shared via store so the Reader's internal
// pane-center scroll can also drive the global header + page-header collapse).
const isScrolled = computed(() => appStore.isScrolled)
function onMainScroll(e: Event) {
  const el = e.target as HTMLElement
  appStore.handleScroll(el.scrollTop)
}

function onGlobalKeydown(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault()
    appStore.toggleCommandPalette()
  }
}

onMounted(() => {
  syncVisualViewport()
  window.visualViewport?.addEventListener('resize', syncVisualViewport)
  window.visualViewport?.addEventListener('scroll', syncVisualViewport)
  window.addEventListener('keydown', onGlobalKeydown)
  if (isMobile.value && !isCollapsed.value) appStore.setSidebarCollapsed(true)
})
onUnmounted(() => {
  window.visualViewport?.removeEventListener('resize', syncVisualViewport)
  window.visualViewport?.removeEventListener('scroll', syncVisualViewport)
  window.removeEventListener('keydown', onGlobalKeydown)
  document.documentElement.style.removeProperty('--visual-viewport-height')
  document.documentElement.style.removeProperty('--visual-viewport-top')
})
</script>

<style>
/* ── Global Reset ── */
*,
*::before,
*::after {
  margin: 0;
  padding: 0;
  box-sizing: border-box;
  -webkit-tap-highlight-color: transparent;
}

html, body, #app {
  height: 100%;
  width: 100%;
  overflow: hidden;
  background: var(--bg-base);
  color: var(--text-primary);
  font-family: var(--font-sans);
  font-size: var(--font-ui);
  line-height: var(--leading-normal);
  font-optical-sizing: auto;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
}

/* Preserve DirectWrite ClearType stroke weight on Windows instead of thinning glyphs */
html[data-os="windows"],
html[data-os="windows"] body,
html[data-os="windows"] #app {
  -webkit-font-smoothing: auto;
}

html.reader-mobile-immersive .mobile-global-header {
  display: none !important;
}

/* ── Typography: size-specific tracking (Apple Design §15) ── */
.page-title, h1, h2, h3 { letter-spacing: var(--tracking-tight); }
.page-subtitle, .el-tag, .stat-chip .stat-label { letter-spacing: var(--tracking-wide); }
code, pre, .code-block { font-family: var(--font-mono); }

/* ── Global page-header (shared by all views) ── */
.page-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
  margin-bottom: 22px;
  flex-shrink: 0;
}
.page-title {
  font-family: var(--font-display);
  font-size: 24px;
  font-weight: 700;
  line-height: var(--leading-tight);
  color: var(--text-primary);
  letter-spacing: -0.028em;
  margin: 0;
}
.page-subtitle {
  margin: 4px 0 0;
  color: var(--text-muted);
  font-size: 13.5px;
  letter-spacing: var(--tracking-normal);
}
html[data-os="windows"] .page-title {
  letter-spacing: -0.01em;
}
html[data-os="windows"] .page-subtitle {
  font-size: 14px;
}
@media (min-width: 1680px) {
  .page-title { font-size: 26px; }
  .page-subtitle { font-size: 14px; }
}
@media (min-width: 2160px) {
  .page-title { font-size: 28px; }
}
.header-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}
.header-actions .el-button {
  min-height: 38px;
  padding: 0 14px;
  border-radius: var(--radius-control) !important;
  font-weight: 560 !important;
}
.header-actions .el-button[data-icon-only] {
  width: 38px;
  min-width: 38px;
  padding: 0 !important;
}

/* ── Task attribute pills (shared by Tasks view + subtask drawer) ── */
.task-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-height: 22px;
  padding: 3px 10px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 620;
  line-height: 1;
  white-space: nowrap;
}
.task-pill.status-open, .task-pill.status-cancelled { background: color-mix(in srgb, #8e8e93 15%, transparent); color: color-mix(in srgb, #8e8e93 85%, var(--text-primary)); }
.task-pill.status-planned { background: color-mix(in srgb, var(--text-primary) 7%, transparent); color: var(--text-secondary); }
.task-pill.status-in_progress { background: color-mix(in srgb, var(--accent) 13%, transparent); color: color-mix(in srgb, var(--accent) 82%, var(--text-primary)); }
.task-pill.status-blocked { background: color-mix(in srgb, var(--warning) 12%, transparent); color: var(--warning); }
.task-pill.status-completed { background: color-mix(in srgb, var(--success) 12%, transparent); color: var(--success); }
.task-pill.importance-low { background: color-mix(in srgb, #8e8e93 13%, transparent); color: var(--text-muted); }
.task-pill.importance-normal { background: color-mix(in srgb, var(--text-primary) 6%, transparent); color: var(--text-secondary); }
.task-pill.importance-high { background: color-mix(in srgb, var(--warning) 12%, transparent); color: var(--warning); }
.task-pill.importance-urgent { background: color-mix(in srgb, var(--danger) 12%, transparent); color: var(--danger); }
.task-pill.type-progress { background: color-mix(in srgb, var(--accent) 12%, transparent); color: color-mix(in srgb, var(--accent) 82%, var(--text-primary)); }
.task-pill.type-audit { background: color-mix(in srgb, var(--text-primary) 6%, transparent); color: var(--text-secondary); }

/* ── Scrollbar ── */
::-webkit-scrollbar { width: 6px; height: 6px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb {
  background: color-mix(in srgb, var(--text-primary) 14%, transparent);
  border-radius: 999px;
}
::-webkit-scrollbar-thumb:hover {
  background: color-mix(in srgb, var(--text-primary) 24%, transparent);
}
html[data-os="windows"] ::-webkit-scrollbar { width: 10px; height: 10px; }
html[data-os="windows"] ::-webkit-scrollbar-thumb {
  background: color-mix(in srgb, var(--text-primary) 18%, transparent);
  border: 2px solid transparent;
  background-clip: padding-box;
  border-radius: 999px;
}
html[data-os="windows"] ::-webkit-scrollbar-thumb:hover {
  background: color-mix(in srgb, var(--text-primary) 32%, transparent);
  border: 2px solid transparent;
  background-clip: padding-box;
}
html[data-os="windows"] ::-webkit-scrollbar-corner { background: transparent; }

/* Mobile scroll planes: a desktop track must not consume one side of the page
   or disappear when a sheet locks its background. Local tables/code keep rails. */
@media (max-width: 768px) {
  :is(
    .app-main.mobile-full, .pane-center, .memo-scroll, .task-list-scroll,
    .task-detail-zone, .mobile-detail-scroll, .pdf-viewer, .message-list,
    .entry-list, .entry-detail, .progress-body, .column-scroll
  ) {
    scrollbar-width: none;
    scrollbar-gutter: auto;
  }
  :is(
    .app-main.mobile-full, .pane-center, .memo-scroll, .task-list-scroll,
    .task-detail-zone, .mobile-detail-scroll, .pdf-viewer, .message-list,
    .entry-list, .entry-detail, .progress-body, .column-scroll
  )::-webkit-scrollbar {
    width: 0;
    height: 0;
  }
}

/* Theme colors and shared geometry are owned by styles/tokens.css. */

/* Material palettes and surface weights are owned by styles/materials.css. */

/* ── Element Plus overrides ── */
.el-card {
  border-radius: var(--radius-content) !important;
  transition: box-shadow var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized) !important;
}
.el-card:hover {
  box-shadow: var(--shadow-md) !important;
}

.el-tag {
  border-radius: var(--radius-xs) !important;
  font-weight: 550 !important;
}

.el-button {
  border-radius: var(--radius-control) !important;
  font-weight: 560 !important;
}

/* Mobile: buttons should be bigger and easier to tap. */
@media (max-width: 768px) {
  .el-button {
    min-height: var(--tap-target) !important;
    font-size: 14px !important;
    padding: 8px 16px !important;
  }
  .el-button--small {
    min-height: var(--tap-target) !important;
    font-size: 13px !important;
    padding: 7px 14px !important;
  }
  .header-actions .el-button {
    min-height: var(--tap-target) !important;
  }

  .el-input__inner,
  .el-textarea__inner,
  .el-select__selected-item,
  input,
  textarea,
  select {
    font-size: 16px !important;
  }

  .el-input__wrapper,
  .el-select__wrapper,
  .el-input-number,
  .el-date-editor {
    min-height: var(--tap-target) !important;
  }
}

.el-empty__description p {
  color: var(--text-faint);
}

/* el-message frosted toast styling */
.el-message {
  border-radius: 14px !important;
  border: 1px solid var(--glass-panel-edge) !important;
  background: var(--glass-panel-fill) !important;
  backdrop-filter: var(--glass-panel-filter) !important;
  -webkit-backdrop-filter: var(--glass-panel-filter) !important;
  box-shadow: var(--glass-panel-shadow) !important;
  padding: 12px 20px !important;
}
.el-message .el-message__content {
  font-size: 13.5px !important;
  font-weight: 550 !important;
  color: var(--text-primary) !important;
}
html[data-os="windows"] .el-message .el-message__content {
  font-size: 14px !important;
  font-weight: 500 !important;
}

/* ── Mobile: a single app title with one page action in the right slot. ── */
@media (max-width: 768px) {
  .page-header {
    position: fixed;
    inset: 0 0 auto 0;
    z-index: 1002;
    height: calc(var(--mobile-header-height) + var(--safe-top));
    margin: 0 !important;
    padding: var(--safe-top) max(12px, var(--safe-right)) 0 max(12px, var(--safe-left));
    display: flex;
    align-items: center;
    justify-content: flex-end;
    pointer-events: none;
  }

  .page-header > :first-child { display: none !important; }
  .page-header > :not(:first-child) { pointer-events: auto; }

  .header-actions {
    position: relative;
    z-index: 1;
    max-width: min(44vw, 152px);
    pointer-events: auto;
    overflow: visible;
  }

  .header-actions .el-button:not(:last-child) { display: none; }
  .header-actions .el-button { min-height: var(--tap-target); }

  .app-shell.mobile-focus .page-header { display: none !important; }
}

/* ── Unified keyframes (deduplicated) ── */
@keyframes spin { to { transform: rotate(360deg); } }
@keyframes fade-in {
  from { opacity: 0; transform: translateY(8px) scale(0.992); }
  to { opacity: 1; transform: translateY(0) scale(1); }
}
@keyframes slide-up {
  from { opacity: 0; transform: translateY(12px); }
  to { opacity: 1; transform: translateY(0); }
}
</style>

<style scoped>
.app-shell {
  height: 100vh;
  height: 100dvh;
  width: 100%;
  position: relative;
  overflow: hidden;
  background: var(--bg-base);
  transition: background-color var(--motion-fast) var(--ease-emphasized);
}

.app-container {
  height: 100vh;
  height: 100dvh;
  position: relative;
}

.app-aside {
  flex-shrink: 0;
  transition: width var(--motion-slow) var(--ease-spring-gentle);
  overflow: hidden;
  background: transparent;
}

.app-aside.is-immersive-hidden {
  width: 0 !important;
  opacity: 0;
  pointer-events: none;
}

.app-main {
  background: transparent;
  padding: 32px var(--page-gutter);
  overflow-y: auto;
  overflow-x: hidden;
}

.app-main.desktop-immersive {
  padding: 0;
  overflow: hidden;
}

.route-stage {
  position: relative;
  min-height: 100%;
}

.route-stage > * { width: 100%; }

/* The conversation owns its scroll plane within the existing app shell. */
.app-main.native-workspace { padding: 0; overflow: hidden; }
.app-main.native-workspace .route-stage { height: 100%; min-height: 0; }
.app-main.native-workspace.mobile-full {
  padding: 0 0 calc(var(--mobile-navigation-height) + var(--safe-bottom) + 12px);
  height: var(--visual-viewport-height, 100dvh);
}
.mobile-keyboard-open .app-main.native-workspace.mobile-full { padding-bottom: 0; }

/* ── Page Transition — crisp out-in fade without dual-page ghosting or transform containing-block ── */
.page-slide-enter-active {
  transition: opacity 160ms var(--ease-emphasized);
}
.page-slide-leave-active {
  pointer-events: none;
  transition: opacity 90ms var(--ease-emphasized);
}
.page-slide-enter-from {
  opacity: 0;
}
.page-slide-leave-to {
  opacity: 0;
}

/* ── Mobile Global Header ── */
.mobile-global-header {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  z-index: 1001;
  min-height: calc(var(--mobile-header-height) + var(--safe-top));
  display: flex;
  align-items: center;
  padding: var(--safe-top) calc(12px + var(--safe-right)) 0 calc(12px + var(--safe-left));
}

.mobile-page-title {
  flex: 1;
  text-align: center;
  font-size: 19px;
  font-weight: 700;
  color: var(--text-primary);
  letter-spacing: -0.2px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mobile-header-spacer {
  width: var(--tap-target);
  flex-shrink: 0;
}

.has-mobile-subnav { --mobile-navigation-height: calc(var(--mobile-dock-height) + var(--mobile-sub-dock-height) + 8px); }
.mobile-keyboard-open :deep(.mobile-page-action) { visibility: hidden; pointer-events: none; }

@media (min-width: 769px) and (prefers-reduced-motion: reduce) {
  .app-aside { transition-property: box-shadow; }
}

.app-main.mobile-full {
  padding: 16px max(12px, var(--safe-right)) calc(var(--mobile-navigation-height) + max(8px, var(--safe-bottom)) + 12px) max(12px, var(--safe-left));
  padding-top: calc(var(--mobile-header-height) + var(--safe-top) + 8px);
  overflow-x: hidden;
  width: 100%;
  max-width: 100%;
}

.app-main.mobile-full.mobile-focus {
  padding-top: max(8px, var(--safe-top));
  padding-bottom: max(8px, var(--safe-bottom));
}

/* Reader owns its vertical scroll on phones. Keeping the shell fixed prevents
   a gesture at the document boundary from exposing persistent outer padding. */
.app-main.mobile-full.reader-scroll-locked {
  overflow-y: hidden;
  overscroll-behavior-y: none;
}
.app-main.mobile-full.reader-scroll-locked .route-stage {
  min-height: 0;
  height: 100%;
}
.app-main.mobile-full.task-scroll-locked { overflow-y:hidden; overscroll-behavior-y:none; }
.app-main.mobile-full.task-scroll-locked .route-stage { min-height:0; height:100%; }

@media (max-width: 768px) {
  .app-shell { touch-action: auto; }

  .route-stage {
    min-height: calc(100dvh - var(--mobile-header-height) - var(--safe-top));
  }

}

@media (max-width: 480px) {
  .app-main.mobile-full {
    padding-left: max(10px, var(--safe-left));
    padding-right: max(10px, var(--safe-right));
  }
}
</style>

<style src="./styles/materials.css"></style>
<style src="./styles/tokens.css"></style>
<style src="./styles/controls.css"></style>
