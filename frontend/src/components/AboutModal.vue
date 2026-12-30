<template>
  <Teleport to="body">
    <Transition name="about-fade">
      <div
        v-if="open"
        class="about-overlay"
        role="dialog"
        aria-modal="true"
        aria-labelledby="about-skerry-title"
        @click.self="close"
      >
        <div class="about-panel" data-glass="panel">
          <header class="about-hero">
            <img class="about-icon" src="/skerry-icon-192.png" alt="Skerry 图标" />
            <div class="about-hero-copy">
              <div class="about-title-row">
                <h2 id="about-skerry-title">Skerry</h2>
                <span class="about-version-pill">v{{ versionLabel }}</span>
                <span class="about-status-pill" :class="{ online: isOnline }">
                  <i aria-hidden="true" />{{ isOnline ? '运行中' : '未连接' }}
                </span>
              </div>
              <p class="about-slogan">Your private sanctuary of clarity.</p>
            </div>
            <button
              data-icon-only
              type="button"
              class="about-close"
              aria-label="关闭关于弹窗"
              @click="close"
            >
              <el-icon><Close /></el-icon>
            </button>
          </header>

          <div class="about-body">
            <p class="about-desc">
              本地优先的个人知识引擎与私人工作台——集阅读、记录、任务推进、代码仓与 AI 知识库于一体，全部数据安全存储在你的本地设备中。
            </p>

            <div class="about-modules" aria-label="核心模块">
              <span>阅境轩</span>
              <span>时光机</span>
              <span>任务中枢</span>
              <span>代码仓</span>
              <span>AI 知识库</span>
            </div>

            <section class="about-info-card" aria-label="运行信息">
              <div class="about-info-head">
                <strong>运行状态与本地信息</strong>
                <button
                  data-icon-only
                  type="button"
                  class="about-mini-btn"
                  aria-label="刷新状态"
                  title="刷新状态"
                  :disabled="loading"
                  @click="loadHealth"
                >
                  <el-icon :class="{ 'is-loading': loading }"><Refresh /></el-icon>
                </button>
              </div>

              <div class="about-kv">
                <span class="about-kv-key">运行时长</span>
                <span class="about-kv-val">{{ uptimeLabel }}</span>
              </div>
              <div class="about-kv">
                <span class="about-kv-key">核心组件</span>
                <span class="about-kv-val">{{ componentsLabel }}</span>
              </div>
              <div class="about-kv">
                <span class="about-kv-key">访问地址</span>
                <code class="about-kv-code">{{ originUrl }}</code>
                <button
                  data-icon-only
                  type="button"
                  class="about-mini-btn"
                  aria-label="复制访问地址"
                  title="复制访问地址"
                  @click="copyValue(originUrl, '访问地址已复制')"
                >
                  <el-icon><CopyDocument /></el-icon>
                </button>
              </div>
              <div v-if="dataPath" class="about-kv">
                <span class="about-kv-key">数据目录</span>
                <code class="about-kv-code" :title="dataPath">{{ dataPath }}</code>
                <button
                  data-icon-only
                  type="button"
                  class="about-mini-btn"
                  aria-label="复制数据目录路径"
                  title="复制数据目录路径"
                  @click="copyValue(dataPath, '数据目录路径已复制')"
                >
                  <el-icon><CopyDocument /></el-icon>
                </button>
              </div>
            </section>

            <section class="about-links-card" aria-label="项目与配置">
              <a
                class="about-link-row"
                :href="REPO_URL"
                target="_blank"
                rel="noopener noreferrer"
              >
                <span class="about-link-copy">
                  <strong>GitHub 开源仓库</strong>
                  <small>{{ REPO_URL }}</small>
                </span>
                <el-icon class="about-link-arrow"><TopRight /></el-icon>
              </a>
              <a
                class="about-link-row"
                :href="MANUAL_URL"
                target="_blank"
                rel="noopener noreferrer"
              >
                <span class="about-link-copy">
                  <strong>产品官网与使用手册</strong>
                  <small>{{ MANUAL_URL }}</small>
                </span>
                <el-icon class="about-link-arrow"><TopRight /></el-icon>
              </a>
              <div class="about-quick-actions">
                <button type="button" class="about-action-pill" @click="goToSettings">
                  <el-icon><Setting /></el-icon><span>打开 Wiki 配置</span>
                </button>
                <button type="button" class="about-action-pill" @click="copyDiagnostics">
                  <el-icon><CopyDocument /></el-icon><span>复制诊断信息</span>
                </button>
                <a class="about-action-pill" :href="RELEASES_URL" target="_blank" rel="noopener noreferrer">
                  <span>更新日志</span><el-icon><TopRight /></el-icon>
                </a>
                <a class="about-action-pill" :href="ISSUES_URL" target="_blank" rel="noopener noreferrer">
                  <span>反馈问题</span><el-icon><TopRight /></el-icon>
                </a>
              </div>
            </section>
          </div>

          <footer class="about-footer">
            <span>Skerry · MIT License · Local-First Sanctuary</span>
            <kbd class="about-esc">ESC</kbd>
          </footer>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import { Close, CopyDocument, Refresh, Setting, TopRight } from '@element-plus/icons-vue'
import { useAppStore } from '@/stores/app'

const REPO_URL = 'https://github.com/TiercelChow/Skerry'
const MANUAL_URL = 'https://tiercelchow.github.io/Skerry/manual/'
const RELEASES_URL = 'https://github.com/TiercelChow/Skerry/releases'
const ISSUES_URL = 'https://github.com/TiercelChow/Skerry/issues'

const appStore = useAppStore()
const router = useRouter()

const open = computed(() => appStore.aboutOpen)
const loading = ref(false)
const originUrl = typeof window !== 'undefined' ? window.location.origin : 'http://127.0.0.1:9876'

const health = computed(() => appStore.healthStatus)
const isOnline = computed(() => health.value?.status === 'ok')
const versionLabel = computed(() => health.value?.version || '1.0.1')
const dataPath = computed(() => health.value?.storage?.path || '')

const uptimeLabel = computed(() => {
  const secs = health.value?.uptime_seconds
  if (typeof secs !== 'number' || !Number.isFinite(secs)) return loading.value ? '正在读取…' : '—'
  if (secs < 60) return `${secs} 秒`
  const mins = Math.floor(secs / 60)
  if (mins < 60) return `${mins} 分钟`
  const hours = Math.floor(mins / 60)
  const remMins = mins % 60
  if (hours < 24) return remMins > 0 ? `${hours} 小时 ${remMins} 分钟` : `${hours} 小时`
  const days = Math.floor(hours / 24)
  const remHours = hours % 24
  return remHours > 0 ? `${days} 天 ${remHours} 小时` : `${days} 天`
})

const componentsLabel = computed(() => {
  const h = health.value
  if (!h) return loading.value ? '正在检查…' : '等待连接'
  const tools = typeof h.tools_count === 'number' ? `${h.tools_count} 个工具` : ''
  const entries = Object.entries(h.components || {})
  const allOk = entries.length > 0 && entries.every(([, v]) => v === 'ok')
  const compText = allOk ? 'Server · SQLite 正常' : entries.map(([k, v]) => `${k}: ${v}`).join(' · ')
  return [tools, compText].filter(Boolean).join(' · ') || '正常'
})

async function loadHealth() {
  loading.value = true
  try {
    await appStore.fetchHealth()
  } finally {
    loading.value = false
  }
}

function close() {
  appStore.closeAbout()
}

function goToSettings() {
  close()
  void router.push('/knowledge/settings')
}

async function copyDiagnostics() {
  const lines = [
    `Skerry Version: v${versionLabel.value}`,
    `Status: ${isOnline.value ? 'ok' : 'offline'}`,
    `Origin: ${originUrl}`,
    `Components: ${componentsLabel.value}`,
    `Uptime: ${uptimeLabel.value}`,
    ...(dataPath.value ? [`Data Dir: ${dataPath.value}`] : []),
    `User-Agent: ${typeof navigator !== 'undefined' ? navigator.userAgent : 'unknown'}`,
  ]
  await copyValue(lines.join('\n'), '诊断信息已复制，可直接粘贴到 Issue')
}

async function copyValue(value: string, successText: string) {
  try {
    await navigator.clipboard.writeText(value)
    ElMessage.success(successText)
  } catch {
    ElMessage.warning('无法访问剪贴板，请手动复制')
  }
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && open.value) {
    e.preventDefault()
    close()
  }
}

watch(open, isOpen => {
  if (isOpen) {
    void loadHealth()
    window.addEventListener('keydown', onKeydown)
  } else {
    window.removeEventListener('keydown', onKeydown)
  }
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
})
</script>

<style scoped>
.about-overlay {
  position: fixed;
  inset: 0;
  z-index: 2650;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px 16px;
  background: var(--glass-scrim-fill);
  backdrop-filter: var(--glass-scrim-filter);
  -webkit-backdrop-filter: var(--glass-scrim-filter);
}

.about-panel {
  width: min(480px, 100%);
  max-height: min(86dvh, 660px);
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-panel);
  border: 1px solid var(--glass-panel-edge);
  overflow: hidden;
}

.about-hero {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 20px 20px 16px;
  border-bottom: 1px solid var(--border-faint);
}

.about-icon {
  width: 56px;
  height: 56px;
  border-radius: 15px;
  flex: none;
  box-shadow: var(--shadow-md);
  object-fit: cover;
}

.about-hero-copy {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.about-title-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.about-title-row h2 {
  margin: 0;
  font-family: var(--font-display);
  font-size: 20px;
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--text-primary);
}

.about-version-pill {
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--surface-subtle);
  border: 1px solid var(--border-faint);
  font-family: var(--font-mono);
  font-size: 11px;
  font-weight: 600;
  color: var(--text-muted);
}

.about-status-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--surface-subtle);
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 600;
}
.about-status-pill i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-faint);
}
.about-status-pill.online {
  background: color-mix(in srgb, var(--success) 13%, transparent);
  color: var(--glass-success-label, var(--success));
}
.about-status-pill.online i { background: var(--success); }

.about-slogan {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-muted);
}

.about-close {
  align-self: flex-start;
  width: 30px;
  height: 30px;
  color: var(--text-muted);
  cursor: pointer;
}

.about-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 20px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.about-desc {
  margin: 0;
  font-size: 13px;
  line-height: 1.65;
  color: var(--text-secondary);
}

.about-modules {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.about-modules span {
  padding: 3px 10px;
  border-radius: 999px;
  background: var(--accent-light);
  border: 1px solid var(--accent-border);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 560;
}

.about-info-card,
.about-links-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 13px 15px;
  border-radius: 14px;
  background: var(--surface-subtle);
  border: 1px solid var(--border-faint);
}

.about-info-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.about-info-head strong {
  font-size: 12px;
  font-weight: 650;
  color: var(--text-secondary);
}

.about-kv {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  font-size: 12.5px;
}
.about-kv-key {
  flex: none;
  width: 56px;
  font-size: 12px;
  color: var(--text-faint);
}
.about-kv-val {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
  font-weight: 500;
}
.about-kv-code {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.about-mini-btn {
  flex: none;
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  border-radius: 8px;
  color: var(--text-muted);
  cursor: pointer;
}
.about-mini-btn:hover { color: var(--accent); }

.about-link-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 2px 0;
  color: inherit;
  text-decoration: none;
}
.about-link-row:hover strong { color: var(--accent); }
.about-link-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.about-link-copy strong {
  font-size: 13px;
  font-weight: 620;
  color: var(--text-primary);
  transition: color var(--motion-fast) ease;
}
.about-link-copy small {
  font-family: var(--font-mono);
  font-size: 11px;
  color: var(--text-faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.about-link-arrow {
  flex: none;
  color: var(--text-faint);
  font-size: 14px;
}

.about-quick-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  padding-top: 4px;
  border-top: 1px solid var(--border-faint);
}
.about-action-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid var(--border-subtle);
  background: var(--surface-card);
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 560;
  text-decoration: none;
  cursor: pointer;
  transition: background-color var(--motion-fast) ease, border-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.about-action-pill:hover {
  background: var(--accent-light);
  border-color: var(--accent-border);
  color: var(--accent);
}

.about-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 20px;
  border-top: 1px solid var(--border-faint);
  font-size: 11.5px;
  color: var(--text-faint);
}

.about-esc {
  padding: 2px 7px;
  border-radius: 6px;
  border: 1px solid var(--border-subtle);
  background: var(--surface-subtle);
  font-family: var(--font-mono);
  font-size: 10.5px;
  color: var(--text-faint);
}

.about-fade-enter-active,
.about-fade-leave-active {
  transition: opacity 160ms var(--ease-emphasized);
}
.about-fade-enter-active .about-panel,
.about-fade-leave-active .about-panel {
  transition: transform 200ms var(--ease-spring-gentle), opacity 160ms var(--ease-emphasized);
}
.about-fade-enter-from,
.about-fade-leave-to { opacity: 0; }
.about-fade-enter-from .about-panel,
.about-fade-leave-to .about-panel {
  opacity: 0;
  transform: translateY(-6px) scale(0.98);
}
</style>
