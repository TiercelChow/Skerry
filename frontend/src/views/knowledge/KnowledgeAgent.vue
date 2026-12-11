<template>
  <section class="native-workbench" aria-label="dsh 工作台">
    <header class="workbench-bar">
      <div class="workbench-identity">
        <el-button data-icon-only class="app-navigation-toggle" text :aria-label="navigationHidden ? '展开应用导航' : '收起应用导航'" :aria-expanded="!navigationHidden" @click="$emit('toggle-navigation')"><el-icon><Expand v-if="navigationHidden" /><Fold v-else /></el-icon></el-button>
        <img src="/skerry-icon-64.png" alt="" width="22" height="22" />
        <h1>工作台</h1>
        <span class="host-status" :class="{ connected: status?.connected }" role="status"><i aria-hidden="true" />{{ status?.connected ? '已连接' : loading ? '连接中' : '未连接' }}</span>
      </div>
      <div class="workbench-actions">
        <a v-if="status?.connected" href="/dsh/" target="_blank" rel="noopener" class="workbench-link" aria-label="独立打开 dsh"><el-icon><TopRight /></el-icon><span>独立打开</span></a>
        <RouterLink to="/knowledge/settings" class="workbench-link" aria-label="连接设置"><el-icon><Setting /></el-icon><span>连接设置</span></RouterLink>
        <el-dropdown trigger="click" @command="handleCommand">
          <el-button data-icon-only text circle aria-label="工作台选项"><el-icon><MoreFilled /></el-icon></el-button>
          <template #dropdown><el-dropdown-menu><el-dropdown-item command="check">检查连接</el-dropdown-item><el-dropdown-item v-if="frameMounted" command="reload">重新载入界面</el-dropdown-item></el-dropdown-menu></template>
        </el-dropdown>
      </div>
    </header>
    <p v-if="status?.connected && status.message" class="native-notice" role="status">{{ status.message }}</p>
    <div class="native-viewport">
      <!-- App keeps this component mounted across routes; layout changes never create sessions. -->
      <iframe v-if="frameMounted" :key="frameRevision" class="native-frame" src="/dsh/" title="dsh 原生会话工作台" allow="clipboard-read; clipboard-write; fullscreen" @error="frameError = true" />
      <div v-if="!status?.connected || error || frameError" class="connection-backdrop">
        <section class="native-connection knowledge-surface" data-glass="card" role="status">
          <el-icon class="connection-icon"><ChatDotRound /></el-icon>
          <h2>{{ loading ? '正在连接工作台' : '连接你的 dsh' }}</h2>
          <p>{{ error || (frameError ? '界面加载失败，可重新载入或独立打开。' : status?.configured ? status.message || '当前实例暂时无法连接，请检查后重试。' : '连接已有实例，或在本机启动，即可继续原生会话。') }}</p>
          <div class="connection-actions"><el-button type="primary" @click="$router.push('/knowledge/settings')">{{ status?.configured ? '查看连接设置' : '设置连接' }}</el-button><el-button v-if="status?.configured" :loading="loading" @click="frameError ? reloadFrame() : refresh()">重试</el-button></div>
        </section>
      </div>
    </div>
  </section>
</template>
<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { ChatDotRound, Expand, Fold, MoreFilled, Setting, TopRight } from '@element-plus/icons-vue'
import { dsh, type DshStatus } from '@/api/dsh'
import { nativeFrameState } from '@/utils/nativeDsh'
const props = defineProps<{ active: boolean; navigationHidden: boolean }>()
defineEmits<{ 'toggle-navigation': [] }>()
const status = ref<DshStatus | null>(null)
const loading = ref(false)
const error = ref('')
const frameError = ref(false)
const frameMounted = ref(false)
const frameRevision = ref(0)
let pending = false
async function refresh() {
  if (pending) return
  pending = true
  loading.value = true
  error.value = ''
  try {
    status.value = await dsh.status()
    frameMounted.value = nativeFrameState(frameMounted.value, status.value.connected).mounted
  } catch (failure) { error.value = (failure as Error).message }
  finally { loading.value = false; pending = false }
}
function reloadFrame() { frameError.value = false; frameRevision.value++; void refresh() }
function handleCommand(command: string) { if (command === 'reload') reloadFrame(); else void refresh() }
watch(() => props.active, active => { if (active) void refresh() }, { immediate: true })
const poll = window.setInterval(() => { if (props.active && !document.hidden) void refresh() }, 15000)
onBeforeUnmount(() => window.clearInterval(poll))
</script>
<style scoped>
.native-workbench { height: 100%; min-height: 0; display: flex; flex-direction: column; }
.workbench-bar { display: flex; flex: none; align-items: center; justify-content: space-between; gap: 12px; min-height: 52px; padding: 6px 16px; border-bottom: 1px solid var(--border-subtle); }
.workbench-identity,.workbench-actions { display: flex; align-items: center; gap: 12px; min-width: 0; }
.workbench-bar :deep(.el-button[data-icon-only]) { width: 36px; height: 36px; flex: none; }
.workbench-identity h1 { font-size: 14px; font-weight: 650; white-space: nowrap; }
.workbench-identity img { border-radius: 6px; }
.host-status { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-muted); white-space: nowrap; }
.host-status i { width: 6px; height: 6px; border-radius: 50%; background: var(--text-faint); }
.host-status.connected i { background: var(--glass-success-label); }
.workbench-link { display: inline-flex; align-items: center; gap: 6px; min-height: 36px; padding: 0 6px; color: var(--text-muted); text-decoration: none; font-size: 12px; border-radius: 8px; }
.workbench-link:hover { color: var(--text-primary); background: var(--bg-hover); }
.native-viewport { flex: 1; min-height: 0; position: relative; }
.native-frame { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; display: block; }
.connection-backdrop { position: absolute; inset: 0; display: grid; place-items: center; overflow: auto; padding: 24px; background: var(--bg-base); }
.native-connection { width: 100%; max-width: 440px; padding: 36px; text-align: center; }
.connection-icon { font-size: 30px; color: var(--text-muted); margin-bottom: 18px; }
.native-connection h2 { font-size: 21px; font-weight: 650; margin-bottom: 10px; }
.native-connection p { font-size: 14px; line-height: 1.7; color: var(--text-muted); overflow-wrap: anywhere; }
.connection-actions { display: flex; justify-content: center; flex-wrap: wrap; gap: 8px; margin-top: 24px; }
.connection-actions .el-button { margin: 0; }
.native-notice { flex: none; padding: 8px 20px; font-size: 12px; line-height: 1.5; color: var(--text-muted); border-bottom: 1px solid var(--border-subtle); }
@media (max-width: 768px) {
  .workbench-bar { padding: calc(6px + var(--safe-top)) 10px 6px; gap: 4px; }
  .workbench-identity,.workbench-actions { gap: 6px; }
  .workbench-bar :deep(.el-button[data-icon-only]) { width: 44px; height: 44px; }
  .app-navigation-toggle { display: none; }
  .workbench-link { min-height: 44px; padding: 0 8px; }
  .workbench-link span { display: none; }
  .workbench-link :deep(.el-icon) { font-size: 18px; }
  .native-connection { padding: 28px 20px; }
  .connection-backdrop { padding: 18px; }
}
</style>
