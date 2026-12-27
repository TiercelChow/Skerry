<template>
  <KnowledgePageShell title="Wiki 配置" class="wiki-settings">
    <nav ref="tabsNavRef" class="settings-sections" aria-label="Wiki 配置分区">
      <span class="settings-tab-indicator sliding-indicator" aria-hidden="true" :style="tabIndicatorStyle"></span>
      <button v-for="section in sections" :key="section.id" type="button" :class="{ active: activeSection === section.id }" :aria-pressed="activeSection === section.id" @click="activeSection = section.id">{{ section.label }}</button>
    </nav>

    <section v-show="activeSection === 'connection'" class="settings-card knowledge-surface" data-glass="card" aria-labelledby="native-settings-title">
      <header class="settings-section-heading"><div><h2 id="native-settings-title">本地服务状态</h2><p>检查本机 AI 工作台运行状态与登录授权；实时会话以工作台页面为准。</p></div><span class="connection-status" :class="{ connected: status?.connected }" role="status"><i aria-hidden="true" />{{ nativeConnectionLabel(status) }}</span></header>
      <div v-if="status?.configured" class="current-connection"><div><span>知识工作区</span><strong>{{ status?.connected ? '已就绪 · 本地服务正常运行中' : '等待连接本地服务' }}</strong></div><div class="settings-actions"><el-button :loading="busy" @click="refreshStatus">检查连接</el-button><RouterLink v-if="status.connected" to="/knowledge/agent" class="primary-link">进入工作台 <span aria-hidden="true">↗</span></RouterLink></div></div>
      <p v-if="!status?.workspace_directory && status?.connected" class="settings-error" role="alert">无法准备 Skerry 工作区，请检查数据目录权限和服务端版本。</p>
      <p v-if="status?.configured && status.message" class="connection-detail" role="status">{{ status.message }}</p>
      <details v-if="status?.configured || status?.workspace_directory" class="connection-method">
        <summary>高级详情（本地地址与工作区路径）</summary>
        <div class="connect-form">
          <div v-if="status?.configured" class="endpoint-row"><span>当前实例地址</span><code>{{ safeUrl }}</code></div>
          <div v-if="status?.workspace_directory" class="endpoint-row"><span>本地工作区目录</span><code>{{ status.workspace_directory }}</code></div>
        </div>
      </details>
      <details class="connection-method" :open="!status?.configured || status.connection_state === 'auth_required'"><summary>{{ status?.connection_state === 'auth_required' ? '更新登录链接' : status?.configured ? '更换连接' : '连接已有本地 AI 服务' }}</summary><form class="connect-form" @submit.prevent="connect"><label for="native-host-url">实例地址或登录链接</label><div class="connection-input-row"><el-input id="native-host-url" v-model="hostUrl" type="password" autocomplete="off" placeholder="http://127.0.0.1:…/" :disabled="busy" /><el-button native-type="submit" type="primary" :disabled="!hostUrl.trim()" :loading="busy">连接</el-button></div><small>粘贴本机 AI 服务地址；带令牌的登录链接也可直接使用。</small></form></details>
      <div v-if="!(status?.reachable ?? status?.connected) && status?.connection_state !== 'starting'" class="launch-method"><div><h3>还没有运行中的实例？</h3><p>在本机一键启动 AI 服务，自动接入知识库与 Skills。</p></div><el-button :loading="starting" :disabled="busy" @click="start">启动本地服务</el-button></div>
      <p v-if="connectionError" class="settings-error" role="alert">{{ connectionError }}</p><p v-if="connectionMessage" class="connection-detail" role="status">{{ connectionMessage }}</p>
    </section>

    <section v-show="activeSection === 'skills'" class="settings-card knowledge-surface" data-glass="card" aria-labelledby="native-skills-title">
      <header class="settings-section-heading"><div><h2 id="native-skills-title">Skills <span class="section-count">{{ skills.length }}</span></h2><p>管理工作台使用的指令与资源文件。</p></div><div class="settings-actions"><el-button :loading="skillsLoading" @click="loadSkills">刷新</el-button><el-button :disabled="skillBusy || dirty" @click="importInput?.click()">导入 ZIP</el-button><input ref="importInput" hidden type="file" accept=".zip,application/zip" @change="importBundle" /></div></header>
      <p v-if="skillsError" class="settings-error" role="alert">{{ skillsError }}</p>
      <div v-if="skills.length" class="skills-layout">
        <nav aria-label="受管 Skill 列表" class="skills-list"><button v-for="skill in skills" :key="skill.slug" type="button" :class="{ selected: detail?.skill.slug === skill.slug }" :aria-pressed="detail?.skill.slug === skill.slug" :disabled="skillBusy" @click="selectSkill(skill.slug)"><strong>{{ skillLabel(skill) }}</strong><span class="skill-description">{{ skill.description }}</span><small>{{ skill.file_count }} 个文件</small></button></nav>
        <section v-if="detail" class="skill-editor" aria-label="Skill 文件编辑器">
          <header class="editor-heading"><div><h3>{{ skillLabel(detail.skill) }}</h3><code>{{ detail.skill.slug }}</code></div><a :href="skillExportUrl(detail.skill.slug)" class="text-action" download>导出完整包 <span aria-hidden="true">↗</span></a></header>
          <label class="file-label" for="native-skill-file">包内文件</label><el-select id="native-skill-file" v-model="selectedFile" class="knowledge-select is-responsive file-select" :disabled="skillBusy || dirty" @change="loadFile"><el-option v-for="file in detail.files" :key="file.path" :value="file.path" :label="`${file.path}${!file.editable ? ' · 二进制' : ''}`" /></el-select>
          <template v-if="currentFile?.editable"><el-input v-model="fileText" type="textarea" :rows="16" resize="vertical" :disabled="skillBusy" aria-label="Skill 文件正文" class="skill-file-content" /><footer class="editor-actions"><div class="settings-actions"><el-button type="primary" :disabled="!dirty" :loading="skillBusy" @click="saveFile">保存修改</el-button><el-button :disabled="!dirty || skillBusy" @click="loadFile">放弃修改</el-button></div><span v-if="dirty" class="unsaved-label" role="status">未保存</span></footer></template>
          <p v-else class="connection-detail">二进制资源已保留在包中，导出后可查看。</p>
          <details class="file-options"><summary>文件属性与版本历史</summary><div class="file-options-content"><el-checkbox v-if="currentFile?.editable" v-model="fileExecutable" :disabled="skillBusy">可执行文件</el-checkbox><small>当前版本 {{ detail.skill.revision.slice(0, 12) }}</small><div class="settings-actions"><el-select v-model="rollbackRevision" class="knowledge-select is-responsive" aria-label="选择回滚版本" placeholder="选择历史版本" :disabled="skillBusy || dirty"><el-option v-for="revision in detail.revisions.filter(r => r.revision !== detail?.skill.revision)" :key="revision.revision" :value="revision.revision" :label="`${revision.created_at} · ${revision.revision.slice(0, 12)}`" /></el-select><el-button :disabled="!rollbackRevision || dirty" :loading="skillBusy" @click="rollback">回滚</el-button></div></div></details>
        </section><p v-else class="skills-placeholder">{{ skillBusy ? '正在读取 Skill…' : '选择一个 Skill 查看文件。' }}</p>
      </div><p v-else class="empty-skills">{{ skillsLoading ? '正在读取目录…' : '还没有 Skill，可以导入包含 SKILL.md 的 ZIP 包。' }}</p>
      <details class="directory-info"><summary>目录与接入说明</summary><code>{{ skillsRoot || status?.skills_directory }}</code><p>本机启动的工作台会加载此目录；连接已有实例时，在“外部接入”复制 Skill 插件配置。包内的 scripts、references 和 assets 会完整保留。</p></details>
    </section>

    <section v-show="activeSection === 'clients'" class="settings-card knowledge-surface" data-glass="card" aria-labelledby="mcp-settings-title">
      <header class="settings-section-heading"><div><h2 id="mcp-settings-title">外部扩展接入</h2><p>将 Skerry 的本地知识检索与技能插件开放给其他桌面 AI 客户端。</p></div></header>
      <details class="connection-method">
        <summary>查看本地 MCP 服务地址</summary>
        <div class="connect-form">
          <div class="endpoint-row"><span>知识 MCP 地址</span><code>{{ status?.mcp_url }}</code></div>
        </div>
      </details>
      <p class="connection-detail">在外部客户端的插件配置中追加以下片段即可接入，不会覆盖原有工具与目录。</p>
      <div class="settings-actions"><el-button :loading="mcpLoading" @click="showMcp">{{ mcpConfig ? '重新生成配置' : '显示连接配置' }}</el-button><el-button v-if="mcpConfig" @click="mcpConfig = ''; skillsPluginConfig = ''">隐藏配置</el-button><span v-if="copyNotice" class="copy-notice" role="status">{{ copyNotice }}</span></div>
      <p v-if="mcpError" class="settings-error" role="alert">{{ mcpError }}</p>
      <template v-if="mcpConfig"><p class="connection-detail">配置包含本地连接凭据，请只复制到信任的客户端。</p><div class="plugin-config"><div class="config-heading"><h3>知识检索插件</h3><el-button text @click="copyMcp">复制</el-button></div><pre>{{ mcpConfig }}</pre></div><div v-if="skillsPluginConfig" class="plugin-config"><div class="config-heading"><h3>Skill 目录插件</h3><el-button text @click="copyConfig(skillsPluginConfig)">复制</el-button></div><pre>{{ skillsPluginConfig }}</pre></div></template>
    </section>
  </KnowledgePageShell>
</template>
<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import KnowledgePageShell from '@/components/knowledge/KnowledgePageShell.vue'
import { dsh, skillExportUrl, type DshStatus, type NativeSkill, type NativeSkillDetail } from '@/api/dsh'
import { nativeConnectionLabel, redactNativeUrl } from '@/utils/nativeDsh'
import { useSlidingIndicator } from '@/composables/useSlidingIndicator'
const route = useRoute()
type SettingsSection = 'connection' | 'skills' | 'clients'
const sections: Array<{ id: SettingsSection; label: string }> = [
  { id: 'connection', label: '工作台连接' },
  { id: 'skills', label: 'Skills' },
  { id: 'clients', label: '外部接入' },
]
const activeSection = ref<SettingsSection>(route.query.section === 'skills' || route.query.section === 'clients' ? route.query.section : 'connection')
const tabsNavRef = ref<HTMLElement | null>(null)
const { style: tabIndicatorStyle } = useSlidingIndicator(tabsNavRef, () => activeSection.value)
const copyNotice = ref('')
watch(activeSection, section => { if (section !== 'clients') { mcpConfig.value = ''; skillsPluginConfig.value = ''; copyNotice.value = '' } })
const builtInLabels: Record<string, string> = { 'skerry-knowledge': '知识问答', 'skerry-research': '研究与报告', 'skerry-presentation': '演示文稿', 'skerry-ingest': '知识编译', 'skerry-lint': '知识体检' }
function skillLabel(skill: NativeSkill) { return builtInLabels[skill.slug] || skill.name || skill.slug }
const status = ref<DshStatus | null>(null)
const safeUrl = computed(() => redactNativeUrl(status.value?.upstream_url))
const hostUrl = ref('')
const busy = ref(false)
const starting = ref(false)
const connectionError = ref('')
const connectionMessage = ref('')
const mcpLoading = ref(false)
const mcpConfig = ref('')
const skillsPluginConfig = ref('')
const mcpError = ref('')
const skills = ref<NativeSkill[]>([])
const skillsRoot = ref('')
const skillsLoading = ref(false)
const skillsError = ref('')
const skillBusy = ref(false)
const detail = ref<NativeSkillDetail | null>(null)
const selectedFile = ref('SKILL.md')
const fileText = ref('')
const fileExecutable = ref(false)
const rollbackRevision = ref('')
const importInput = ref<HTMLInputElement | null>(null)
const currentFile = computed(() => detail.value?.files.find(file => file.path === selectedFile.value))
const dirty = computed(() => Boolean(currentFile.value?.editable && (fileText.value !== (currentFile.value.content_text ?? '') || fileExecutable.value !== currentFile.value.executable)))
async function refreshStatus() {
  try { status.value = await dsh.status(); connectionError.value = '' }
  catch (error) {
    connectionError.value = (error as Error).message
    if (status.value) status.value = { ...status.value, connected: false, reachable: false, connection_state: 'unreachable', message: connectionError.value }
  }
}
async function connect() {
  busy.value = true; connectionError.value = ''; connectionMessage.value = ''
  const url = hostUrl.value.trim(); hostUrl.value = ''
  try { status.value = await dsh.connect(url); connectionMessage.value = status.value.connected ? '登录检查通过，可以进入工作台。' : '连接配置已保存；请根据上方提示完成登录检查。' }
  catch (error) { connectionError.value = (error as Error).message }
  finally { busy.value = false }
}
async function start() { starting.value = true; busy.value = true; connectionError.value = ''; connectionMessage.value = '正在启动常驻 dsh Web，首次运行可能需要下载组件…'; try { status.value = await dsh.start(); connectionMessage.value = status.value.connected ? 'dsh Web 已启动。' : '启动请求已完成，请检查连接状态。' } catch (error) { connectionError.value = (error as Error).message; connectionMessage.value = '' } finally { busy.value = false; starting.value = false } }
async function showMcp() { mcpLoading.value = true; mcpError.value = ''; try { const config = await dsh.mcpConfig(); mcpConfig.value = JSON.stringify(config.plugin, null, 2); skillsPluginConfig.value = JSON.stringify(config.skills_plugin, null, 2) } catch (error) { mcpError.value = (error as Error).message } finally { mcpLoading.value = false } }
async function copyMcp() { await copyConfig(mcpConfig.value) }
async function copyConfig(value: string) { try { await navigator.clipboard.writeText(value); copyNotice.value = '已复制' } catch { mcpError.value = '无法访问剪贴板，请手动选择并复制配置。' } }
async function loadSkills() { skillsLoading.value = true; skillsError.value = ''; try { const result = await dsh.skills(); skills.value = result.skills; skillsRoot.value = result.root; if (!detail.value && result.skills[0]) await selectSkill(result.skills[0].slug) } catch (error) { skillsError.value = (error as Error).message } finally { skillsLoading.value = false } }
function loadFile() { fileText.value = currentFile.value?.content_text ?? ''; fileExecutable.value = currentFile.value?.executable ?? false }
function setDetail(result: NativeSkillDetail) { detail.value = result; if (!result.files.some(file => file.path === selectedFile.value)) selectedFile.value = 'SKILL.md'; rollbackRevision.value = ''; loadFile() }
async function selectSkill(slug: string) { if (dirty.value) { skillsError.value = '请先保存或放弃当前文件的修改。'; return }; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.skill(slug)) } catch (error) { skillsError.value = (error as Error).message } finally { skillBusy.value = false } }
async function saveFile() { if (!detail.value || !currentFile.value?.editable) return; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.saveSkill(detail.value.skill.slug, { expected_revision: detail.value.skill.revision, files: [{ path: selectedFile.value, content_text: fileText.value, executable: fileExecutable.value }] })); await loadSkills() } catch (error) { skillsError.value = `${(error as Error).message}。如文件已在外部修改，请保留你的内容后重新打开该 Skill。` } finally { skillBusy.value = false } }
async function importBundle(event: Event) { const input = event.target as HTMLInputElement; const file = input.files?.[0]; input.value = ''; if (!file) return; if (dirty.value) { skillsError.value = '请先保存或放弃当前文件的修改。'; return }; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.importSkill(file)); await loadSkills() } catch (error) { skillsError.value = `${(error as Error).message}。请确认 ZIP 包含 SKILL.md，且名称未与现有目录重复。` } finally { skillBusy.value = false } }
async function rollback() { if (!detail.value || !rollbackRevision.value || dirty.value) return; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.rollbackSkill(detail.value.skill.slug, rollbackRevision.value)); await loadSkills() } catch (error) { skillsError.value = (error as Error).message } finally { skillBusy.value = false } }
onMounted(() => { void refreshStatus(); void loadSkills() })
</script>
<style scoped>
.wiki-settings :deep(.knowledge-content) { max-width: 1080px; }
.settings-sections { position: relative; display: flex; gap: 28px; border-bottom: 1px solid var(--border-faint); margin-bottom: 22px; }
.settings-tab-indicator { bottom: -1px; left: 0; height: 2px; border-radius: 2px; background: var(--accent); }
.settings-sections button { position: relative; padding: 0 0 12px; min-height: 40px; border: 0; background: none; color: var(--text-muted); font: inherit; font-size: 14px; font-weight: 520; cursor: pointer; white-space: nowrap; }
.settings-sections button:hover { color: var(--text-primary); }
.settings-sections button.active { color: var(--text-primary); font-weight: 640; }
.settings-card { padding: 26px 28px; min-width: 0; border: 1px solid var(--border-faint); border-radius: var(--radius-content); }
.settings-section-heading { display: flex; align-items: flex-start; justify-content: space-between; gap: 20px; margin-bottom: 24px; }
.settings-section-heading h2 { font-size: 17px; font-weight: 650; line-height: 1.4; }
.settings-section-heading p,.launch-method p { margin-top: 6px; font-size: 13px; color: var(--text-muted); line-height: 1.6; }
.settings-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.settings-actions .el-button,.connection-input-row .el-button { margin: 0; }
.connection-status { display: inline-flex; align-items: center; gap: 7px; font-size: 12px; color: var(--text-muted); white-space: nowrap; padding-top: 4px; }
.connection-status i { width: 6px; height: 6px; border-radius: 50%; background: var(--text-faint); }
.connection-status.connected { color: var(--glass-success-label); }.connection-status.connected i { background: currentColor; }
.current-connection { display: flex; justify-content: space-between; align-items: center; gap: 20px; padding-bottom: 22px; }
.current-connection > div:first-child { display: grid; gap: 8px; min-width: 0; }
.current-connection span,.endpoint-row span { color: var(--text-muted); font-size: 12px; }
.settings-card code { font-size: 12px; overflow-wrap: anywhere; line-height: 1.6; }
.primary-link { display: inline-flex; align-items: center; gap: 10px; color: var(--accent); text-decoration: none; font-size: 13px; min-height: 40px; padding-inline: 10px; }
.connection-method { border-top: 1px solid var(--border-subtle); padding-top: 18px; }
.connection-method:first-of-type { border-top: 0; padding-top: 0; }
summary { cursor: pointer; color: var(--text-muted); font-size: 13px; line-height: 1.5; min-height: 32px; }
.connect-form { display: grid; gap: 10px; padding: 14px 0 4px; max-width: 680px; }
.connect-form label,.file-label { font-size: 12px; color: var(--text-muted); }
.connection-input-row { display: flex; align-items: center; gap: 10px; }.connection-input-row .el-input { min-width: 0; flex: 1; }
.connect-form small { font-size: 12px; color: var(--text-muted); line-height: 1.6; }
.launch-method { margin-top: 24px; padding-top: 22px; border-top: 1px solid var(--border-subtle); display: flex; align-items: center; justify-content: space-between; gap: 20px; }
.launch-method h3 { font-size: 13px; font-weight: 550; }.launch-method .el-button { flex: none; }
.connection-detail,.settings-error { font-size: 13px; line-height: 1.7; margin-top: 12px; color: var(--text-muted); overflow-wrap: anywhere; }.settings-error { color: var(--el-color-danger); }
.section-count { margin-left: 6px; color: var(--text-faint); font-size: 13px; font-weight: 450; }
.skills-layout { display: grid; grid-template-columns: 240px minmax(0, 1fr); gap: 24px; align-items: start; }
.skills-list { display: grid; gap: 4px; align-content: start; }
.skills-list button { display: grid; gap: 5px; text-align: left; width: 100%; padding: 12px 14px; border: 1px solid transparent; border-radius: 12px; background: transparent; font: inherit; color: var(--text-muted); cursor: pointer; transition: background-color var(--motion-fast) ease, border-color var(--motion-fast) ease, color var(--motion-fast) ease; }
.skills-list button:hover { background: var(--bg-hover); color: var(--text-primary); }.skills-list button.selected { background: var(--accent-light); border-color: var(--accent-border); color: var(--text-primary); }
.skills-list strong { font-size: 14px; font-weight: 600; }.skill-description { font-size: 12px; line-height: 1.6; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }.skills-list small { font-size: 11px; color: var(--text-faint); }
.skill-editor { display: grid; gap: 12px; min-width: 0; padding-left: 24px; border-left: 1px solid var(--border-subtle); }
.editor-heading,.editor-actions,.config-heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.editor-heading h3,.config-heading h3 { font-size: 14px; font-weight: 600; }.editor-heading code { font-size: 11px; color: var(--text-faint); }
.text-action { font-size: 12px; color: var(--text-muted); text-decoration: none; min-height: 40px; display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
.text-action:hover { color: var(--accent); }.file-select { width: 100%; }.skill-file-content :deep(textarea) { font-family: var(--font-mono); font-size: 13px; line-height: 1.7; padding: 14px 16px; border-radius: 12px; background: var(--surface-subtle) !important; resize: none; scrollbar-width: thin; }
.unsaved-label { font-size: 12px; color: var(--text-muted); }.file-options { border-top: 1px solid var(--border-subtle); padding-top: 12px; }.file-options-content { display: grid; gap: 12px; }.file-options-content small { color: var(--text-muted); font-size: 12px; }
.directory-info { margin-top: 24px; padding-top: 16px; border-top: 1px solid var(--border-subtle); }.directory-info p { font-size: 12px; color: var(--text-muted); line-height: 1.7; margin-top: 8px; }
.skills-placeholder,.empty-skills { padding: 40px 16px; color: var(--text-muted); font-size: 13px; text-align: center; }
.endpoint-row { display: grid; gap: 8px; margin-bottom: 12px; }.endpoint-row + p { margin-bottom: 18px; }.plugin-config { margin-top: 20px; }.plugin-config pre { max-height: 320px; overflow: auto; padding: 16px; border-radius: 10px; border: 1px solid var(--border-subtle); background: var(--bg-base); font-size: 12px; line-height: 1.7; white-space: pre-wrap; overflow-wrap: anywhere; }.copy-notice { color: var(--glass-success-label); font-size: 12px; }
@media (max-width: 1000px) { .skills-layout { grid-template-columns: 200px minmax(0, 1fr); gap: 16px; }.skill-editor { padding-left: 16px; } }
@media (max-width: 768px) {
  .settings-card { padding: 20px 16px; }.settings-sections { margin-bottom: 18px; gap: 24px; }.settings-section-heading { gap: 12px; margin-bottom: 20px; flex-wrap: wrap; }
  .current-connection { align-items: flex-start; flex-direction: column; gap: 14px; }.launch-method { align-items: flex-start; gap: 12px; }.launch-method p { font-size: 12px; }
  .skills-layout { grid-template-columns: minmax(0, 1fr); gap: 18px; }.skills-list { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }.skills-list button { padding: 10px; }.skill-description { -webkit-line-clamp: 1; }.skills-list small { display: none; }
  .skill-editor { border-left: 0; border-top: 1px solid var(--border-subtle); padding: 18px 0 0; }.skill-file-content :deep(textarea) { font-size: 16px; }.file-options .knowledge-select { width: 100%; }
  .connection-input-row { align-items: stretch; }.connection-input-row .el-button { padding-inline: 14px; }
}
</style>
