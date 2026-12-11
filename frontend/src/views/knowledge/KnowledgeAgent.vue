<template>
  <KnowledgePageShell title="原生工作台">
    <template #actions><a class="native-open" href="/dsh/" target="_blank" rel="noopener">在独立页面打开 dsh ↗</a></template>
    <div class="native-toolbar">
      <span role="status">{{ status?.connected ? '已连接 dsh' : '等待连接 dsh' }}<small v-if="status?.version"> · {{ status.version }}</small></span>
      <div><el-button :loading="loading" @click="refresh">检查连接</el-button><el-button v-if="frameMounted" @click="reloadFrame">重新载入界面</el-button><el-button @click="$router.push('/knowledge/settings')">连接与 Skills</el-button></div>
    </div>
    <p v-if="contextLabel" class="native-context">{{ contextLabel }}。在 dsh 中选择工作区并输入需求；此入口不会自动发送消息。</p>
    <div class="native-viewport">
      <!-- App keeps this entire component in the DOM with v-show across routes. -->
      <iframe v-if="frameMounted" :key="frameRevision" class="native-frame" src="/dsh/" title="dsh 原生会话工作台" allow="clipboard-read; clipboard-write; fullscreen" @error="frameError = true" />
      <section v-if="!status?.connected || error || frameError" class="native-connection knowledge-surface" data-glass="card" role="alert">
        <h2>{{ loading ? '正在检查原生工作台…' : '原生工作台尚未连接' }}</h2>
        <p>{{ error || (frameError ? '嵌入界面无法载入，请在独立页面打开同一个 dsh 实例。' : status?.message) || '连接已有的 dsh Web 实例，或在设置中启动一个常驻实例。' }}</p>
        <div><el-button type="primary" @click="$router.push('/knowledge/settings')">打开连接设置</el-button><a class="native-open" href="/dsh/" target="_blank" rel="noopener">在独立页面打开 dsh ↗</a></div>
      </section>
    </div>
    <p v-if="status?.connected && status.message" class="native-note" role="status">{{ status.message }}</p>
    <p class="native-note">会话、历史、模型、审批和文件由 dsh 管理。若嵌入页面无法登录或显示，请使用上方独立页面入口连接同一实例。</p>
  </KnowledgePageShell>
</template>
<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import KnowledgePageShell from '@/components/knowledge/KnowledgePageShell.vue'
import { dsh, type DshStatus } from '@/api/dsh'
import { nativeFrameState } from '@/utils/nativeDsh'
const props = defineProps<{ active: boolean }>()
const route = useRoute()
const status = ref<DshStatus | null>(null)
const loading = ref(false)
const error = ref('')
const frameError = ref(false)
const frameMounted = ref(false)
const frameRevision = ref(0)
const contextLabel = computed(() => typeof route.query.base === 'string' ? `知识库 ${route.query.base}` : '')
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
watch(() => props.active, active => { if (active) void refresh() }, { immediate: true })
const poll = window.setInterval(() => { if (props.active && !document.hidden) void refresh() }, 15000)
onBeforeUnmount(() => window.clearInterval(poll))
</script>
<style scoped>
.native-toolbar,.native-toolbar > div,.native-connection > div { display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
.native-toolbar { justify-content:space-between; margin-bottom:12px; font-size:13px; }
.native-context,.native-note { color:var(--text-muted); font-size:12px; margin:8px 0; overflow-wrap:anywhere; }
.native-open { color:var(--accent); font-size:13px; min-height:44px; display:inline-flex; align-items:center; }
.native-viewport { position:relative; height:max(560px, calc(100dvh - 260px)); border:1px solid var(--border-subtle); border-radius:14px; overflow:hidden; background:var(--bg-base); }
.native-frame { width:100%; height:100%; border:0; display:block; }
.native-connection { position:absolute; inset:0; display:flex; flex-direction:column; justify-content:center; padding:24px; gap:14px; }
.native-connection h2 { font-size:19px; }.native-connection p { color:var(--text-muted); overflow-wrap:anywhere; }
@media(max-width:768px) { .native-viewport { height:calc(var(--visual-viewport-height, 100dvh) - 240px); min-height:360px; }.native-toolbar > div { width:100%; }.native-toolbar .el-button { margin:0; } }
</style>
