<template>
  <KnowledgePageShell title="连接与 Skills">
    <section class="settings-card knowledge-surface" data-glass="card" aria-labelledby="native-settings-title">
      <h2 id="native-settings-title">dsh 原生工作台</h2>
      <p>连接你正在使用的 dsh Web，复用工作区、模型设置、预设与历史。模型和凭据在 dsh 原生设置中管理。</p>
      <p role="status">{{ status?.connected ? '已连接' : status?.configured ? '已配置，当前无法连接' : '尚未配置' }}<span v-if="status?.managed"> · 由 Skerry 启动的常驻实例</span></p>
      <code v-if="safeUrl">{{ safeUrl }}</code>
      <p v-if="status?.message">{{ status.message }}</p>
      <form class="connect-form" @submit.prevent="connect">
        <label for="native-host-url">dsh Web 地址或原生登录链接</label>
        <el-input id="native-host-url" v-model="hostUrl" type="password" autocomplete="off" placeholder="http://127.0.0.1:…/" :disabled="busy" />
        <small>登录链接中的令牌只用于连接；保存后不会显示在页面中。保存连接不会发送消息或创建会话。</small>
        <div class="settings-actions"><el-button native-type="submit" type="primary" :disabled="!hostUrl.trim()" :loading="busy">连接此实例</el-button><el-button :loading="starting" :disabled="busy" @click="start">启动 dsh Web</el-button><el-button :disabled="busy" @click="refreshStatus">检查连接</el-button><RouterLink to="/knowledge/agent">进入工作台</RouterLink><a href="/dsh/" target="_blank" rel="noopener">独立页面打开 ↗</a></div>
      </form>
      <p v-if="connectionError" class="settings-error" role="alert">{{ connectionError }}</p>
      <p v-if="connectionMessage" role="status">{{ connectionMessage }}</p>
    </section>
    <section class="settings-card knowledge-surface" data-glass="card" aria-labelledby="mcp-settings-title">
      <h2 id="mcp-settings-title">独立知识检索 MCP</h2>
      <p>在你自己的 dsh 原生设置中连接知识服务。知识范围由连接授权和每次检索的显式范围共同决定。</p>
      <code v-if="status?.mcp_url">{{ status.mcp_url }}</code>
      <el-button :loading="mcpLoading" @click="showMcp">显示本地连接配置</el-button>
      <p v-if="mcpError" class="settings-error" role="alert">{{ mcpError }}</p>
      <template v-if="mcpConfig"><p>以下 MCP 插件配置可能包含本地连接凭据。仅复制到你信任的客户端，并添加到 dsh 当前生效预设的插件列表。</p><pre class="mcp-config">{{ mcpConfig }}</pre><el-button @click="copyMcp">复制 MCP 插件</el-button><el-button @click="mcpConfig = ''; skillsPluginConfig = ''">隐藏配置</el-button><template v-if="skillsPluginConfig"><h3>Skill 目录插件</h3><p>把此插件追加到同一有效预设的插件列表，保留原有插件和 Skill 目录。</p><pre class="mcp-config">{{ skillsPluginConfig }}</pre><el-button @click="copyConfig(skillsPluginConfig)">复制 Skill 插件</el-button></template></template>
    </section>
    <section class="settings-card knowledge-surface" data-glass="card" aria-labelledby="native-skills-title">
      <div class="skills-heading"><h2 id="native-skills-title">文件式 Skills</h2><div class="settings-actions"><el-button :loading="skillsLoading" @click="loadSkills">刷新目录</el-button><el-button :disabled="skillBusy" @click="importInput?.click()">导入完整 ZIP 包</el-button><input ref="importInput" hidden type="file" accept=".zip,application/zip" class="hidden-input" @change="importBundle" /></div></div>
      <p>当前文件保存在真实目录中。导入、导出和版本回滚保留 scripts、references、assets 等完整资源。导入本身不会执行脚本。</p>
      <code>{{ skillsRoot || status?.skills_directory }}</code>
      <p>dsh 需要在有效预设中添加此 Skill 目录，并保留原有目录；在原生界面按当前版本的发现规则刷新。仅保存文件不代表 dsh 已加载。</p>
      <p v-if="skillsError" class="settings-error" role="alert">{{ skillsError }}</p>
      <div class="skills-layout">
        <nav aria-label="受管 Skill 列表" class="skills-list">
          <button v-for="skill in skills" :key="skill.slug" type="button" :class="{ selected: detail?.skill.slug === skill.slug }" :aria-pressed="detail?.skill.slug === skill.slug" :disabled="skillBusy" @click="selectSkill(skill.slug)"><strong>{{ skill.name || skill.slug }}</strong><span>{{ skill.description }}</span><small>{{ skill.file_count }} 个文件 · {{ skill.source }}</small></button>
          <p v-if="!skills.length && !skillsLoading">目录中没有 Skill。可导入包含 SKILL.md 的 ZIP 包。</p>
        </nav>
        <section v-if="detail" class="skill-editor" aria-label="Skill 文件编辑器">
          <h3>{{ detail.skill.name }}</h3><code>{{ detail.skill.path }}</code><small>当前版本 {{ detail.skill.revision }}</small>
          <label for="native-skill-file">包内文件</label>
          <el-select id="native-skill-file" v-model="selectedFile" class="knowledge-select is-responsive" :disabled="skillBusy || dirty" @change="loadFile"><el-option v-for="file in detail.files" :key="file.path" :value="file.path" :label="`${file.path}${file.executable ? ' · 可执行' : ''}${!file.editable ? ' · 二进制' : ''}`" /></el-select>
          <template v-if="currentFile?.editable"><el-input v-model="fileText" type="textarea" :rows="16" :disabled="skillBusy" aria-label="Skill 文件正文" class="skill-file-content" /><el-checkbox v-model="fileExecutable" :disabled="skillBusy">保留可执行权限</el-checkbox><div class="settings-actions"><el-button type="primary" :disabled="!dirty" :loading="skillBusy" @click="saveFile">保存文件并归档旧版本</el-button><el-button :disabled="!dirty || skillBusy" @click="loadFile">放弃修改</el-button></div></template>
          <p v-else>此文件保留在完整包中。请导出包后使用合适的工具查看。</p>
          <div class="settings-actions"><a :href="skillExportUrl(detail.skill.slug)" download>导出完整包</a><el-select v-model="rollbackRevision" class="knowledge-select" aria-label="选择回滚版本" placeholder="选择历史版本" :disabled="skillBusy || dirty"><el-option v-for="revision in detail.revisions.filter(r => r.revision !== detail?.skill.revision)" :key="revision.revision" :value="revision.revision" :label="`${revision.created_at} · ${revision.revision.slice(0, 12)}`" /></el-select><el-button :disabled="!rollbackRevision || dirty" :loading="skillBusy" @click="rollback">回滚完整包</el-button></div>
          <p v-if="dirty" role="status">有未保存修改。保存或放弃后再切换文件或 Skill。</p>
        </section>
      </div>
    </section>
  </KnowledgePageShell>
</template>
<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import KnowledgePageShell from '@/components/knowledge/KnowledgePageShell.vue'
import { dsh, skillExportUrl, type DshStatus, type NativeSkill, type NativeSkillDetail } from '@/api/dsh'
import { redactNativeUrl } from '@/utils/nativeDsh'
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
async function refreshStatus() { try { status.value = await dsh.status(); connectionError.value = '' } catch (error) { connectionError.value = (error as Error).message } }
async function connect() {
  busy.value = true; connectionError.value = ''; connectionMessage.value = ''
  const url = hostUrl.value.trim(); hostUrl.value = ''
  try { status.value = await dsh.connect(url); connectionMessage.value = '连接配置已保存。打开原生工作台完成登录或继续会话。' }
  catch (error) { connectionError.value = (error as Error).message }
  finally { busy.value = false }
}
async function start() { starting.value = true; busy.value = true; connectionError.value = ''; connectionMessage.value = '正在启动常驻 dsh Web，首次运行可能需要下载组件…'; try { status.value = await dsh.start(); connectionMessage.value = status.value.connected ? 'dsh Web 已启动。' : '启动请求已完成，请检查连接状态。' } catch (error) { connectionError.value = (error as Error).message; connectionMessage.value = '' } finally { busy.value = false; starting.value = false } }
async function showMcp() { mcpLoading.value = true; mcpError.value = ''; try { const config = await dsh.mcpConfig(); mcpConfig.value = JSON.stringify(config.plugin, null, 2); skillsPluginConfig.value = JSON.stringify(config.skills_plugin, null, 2) } catch (error) { mcpError.value = (error as Error).message } finally { mcpLoading.value = false } }
async function copyMcp() { await copyConfig(mcpConfig.value) }
async function copyConfig(value: string) { try { await navigator.clipboard.writeText(value) } catch { mcpError.value = '无法访问剪贴板，请手动选择并复制配置。' } }
async function loadSkills() { skillsLoading.value = true; skillsError.value = ''; try { const result = await dsh.skills(); skills.value = result.skills; skillsRoot.value = result.root } catch (error) { skillsError.value = (error as Error).message } finally { skillsLoading.value = false } }
function loadFile() { fileText.value = currentFile.value?.content_text ?? ''; fileExecutable.value = currentFile.value?.executable ?? false }
function setDetail(result: NativeSkillDetail) { detail.value = result; if (!result.files.some(file => file.path === selectedFile.value)) selectedFile.value = 'SKILL.md'; rollbackRevision.value = ''; loadFile() }
async function selectSkill(slug: string) { if (dirty.value) { skillsError.value = '请先保存或放弃当前文件的修改。'; return }; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.skill(slug)) } catch (error) { skillsError.value = (error as Error).message } finally { skillBusy.value = false } }
async function saveFile() { if (!detail.value || !currentFile.value?.editable) return; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.saveSkill(detail.value.skill.slug, { expected_revision: detail.value.skill.revision, files: [{ path: selectedFile.value, content_text: fileText.value, executable: fileExecutable.value }] })); await loadSkills() } catch (error) { skillsError.value = `${(error as Error).message}。如文件已在外部修改，请保留你的内容后重新打开该 Skill。` } finally { skillBusy.value = false } }
async function importBundle(event: Event) { const input = event.target as HTMLInputElement; const file = input.files?.[0]; input.value = ''; if (!file) return; if (dirty.value) { skillsError.value = '请先保存或放弃当前文件的修改。'; return }; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.importSkill(file)); await loadSkills() } catch (error) { skillsError.value = `${(error as Error).message}。请确认 ZIP 包含 SKILL.md，且名称未与现有目录重复。` } finally { skillBusy.value = false } }
async function rollback() { if (!detail.value || !rollbackRevision.value || dirty.value) return; skillBusy.value = true; skillsError.value = ''; try { setDetail(await dsh.rollbackSkill(detail.value.skill.slug, rollbackRevision.value)); await loadSkills() } catch (error) { skillsError.value = (error as Error).message } finally { skillBusy.value = false } }
onMounted(() => { void refreshStatus(); void loadSkills() })
</script>
<style scoped>
.settings-card { display:grid; gap:14px; padding:22px; margin-bottom:18px; min-width:0; }.settings-card h2 { font-size:18px; }.settings-card p,.settings-card small { font-size:13px; color:var(--text-muted); line-height:1.65; }.settings-card code { font-size:12px; overflow-wrap:anywhere; }.connect-form { display:grid; gap:10px; }.settings-actions,.skills-heading { display:flex; align-items:center; gap:10px; flex-wrap:wrap; }.settings-actions .el-button { margin:0; }.settings-actions a { min-height:44px; display:inline-flex; align-items:center; color:var(--accent); font-size:13px; }.skills-heading { justify-content:space-between; }.settings-error { color:var(--el-color-danger) !important; overflow-wrap:anywhere; }.skills-layout { display:grid; grid-template-columns:minmax(180px, 250px) minmax(0, 1fr); gap:20px; }.skills-list { display:grid; align-content:start; gap:8px; }.skills-list button { display:grid; gap:5px; text-align:left; font:inherit; color:inherit; background:var(--bg-glass-subtle); padding:14px; border:1px solid var(--border-subtle); border-radius:12px; cursor:pointer; overflow-wrap:anywhere; }.skills-list button.selected { border-color:var(--accent); }.skills-list span { font-size:12px; }.skill-editor { display:grid; gap:12px; min-width:0; }.mcp-config { max-height:400px; overflow:auto; padding:12px; background:var(--bg-glass-subtle); border-radius:10px; white-space:pre-wrap; overflow-wrap:anywhere; }.hidden-input { display:none; }.skill-file-content :deep(textarea) { font-family:var(--font-mono); font-size:13px; }
@media(max-width:768px) { .settings-card { padding:14px; }.skills-layout { grid-template-columns:minmax(0, 1fr); }.skills-list { max-height:320px; overflow:auto; }.skill-file-content :deep(textarea) { font-size:16px; } }
</style>
