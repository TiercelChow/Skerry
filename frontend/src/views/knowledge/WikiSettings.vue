<template>
  <KnowledgePageShell title="Wiki 配置" class="wiki-settings">
    <template #actions>
      <el-button :loading="busy" @click="refreshStatus">
        <el-icon><Refresh /></el-icon><span>检查连接</span>
      </el-button>
      <RouterLink v-if="status?.connected" to="/knowledge/agent" class="settings-hero-cta">
        <el-icon><ChatDotRound /></el-icon><span>进入工作台</span>
      </RouterLink>
    </template>

    <div class="settings-single-page">
      <!-- Top Bento Row: Workbench Connection + External Clients side by side -->
      <div class="settings-top-grid">
        <!-- Card 1: Workbench Connection -->
        <section ref="connectionCardRef" class="settings-card knowledge-surface" data-glass="card" aria-labelledby="native-settings-title">
          <header class="card-head">
            <div class="card-head-main">
              <span class="card-icon is-accent"><el-icon><Connection /></el-icon></span>
              <div class="card-head-copy">
                <h2 id="native-settings-title">工作台连接</h2>
                <p>本机 AI 工作台运行状态、工作区目录与实例授权</p>
              </div>
            </div>
            <span class="status-pill" :class="{ connected: status?.connected, warning: status?.connection_state === 'auth_required' }" role="status">
              <i aria-hidden="true" />{{ nativeConnectionLabel(status) }}
            </span>
          </header>

          <div class="status-inset">
            <div class="status-inset-copy">
              <strong>{{ status?.connected ? '本地工作台已就绪' : status?.configured ? '等待连接本地服务' : '尚未连接工作台实例' }}</strong>
              <span>{{ status?.message || (status?.connected ? '知识库编译、问答与 Skills 均可直接使用' : '可一键在本机启动，或粘贴已有实例地址') }}</span>
            </div>
            <el-button
              v-if="!(status?.reachable ?? status?.connected) && status?.connection_state !== 'starting'"
              type="primary"
              size="small"
              :loading="starting"
              :disabled="busy"
              @click="start"
            >
              启动本地服务
            </el-button>
            <el-button
              v-else-if="status?.managed && status?.connection_state !== 'starting'"
              :type="status?.connection_state === 'unavailable' ? 'primary' : 'default'"
              size="small"
              :loading="starting"
              :disabled="busy"
              @click="restart"
            >
              重启服务
            </el-button>
          </div>

          <p v-if="!status?.workspace_directory && status?.connected" class="settings-error" role="alert">
            无法准备 Skerry 工作区，请检查数据目录权限和服务端版本。
          </p>

          <div class="card-toggle-bar">
            <button
              type="button"
              class="subtle-toggle"
              :aria-expanded="showConnectionConfig"
              @click="showConnectionConfig = !showConnectionConfig"
            >
              <span>{{ status?.connection_state === 'auth_required' ? '更新登录链接' : status?.configured ? '更换实例或查看路径详情' : '连接已有本地 AI 服务' }}</span>
              <el-icon class="toggle-chevron" :class="{ open: showConnectionConfig }"><ArrowDown /></el-icon>
            </button>
          </div>

          <div v-if="showConnectionConfig" class="expand-tray">
            <div v-if="status?.configured || status?.workspace_directory" class="meta-kv-list">
              <div v-if="status?.configured" class="meta-kv-row">
                <span class="meta-kv-label">实例地址</span>
                <code>{{ safeUrl }}</code>
                <button data-icon-only type="button" class="mini-copy-btn" aria-label="复制实例地址" title="复制" @click="copyText(safeUrl, '实例地址已复制')">
                  <el-icon><CopyDocument /></el-icon>
                </button>
              </div>
              <div v-if="status?.workspace_directory" class="meta-kv-row">
                <span class="meta-kv-label">工作区</span>
                <code>{{ status.workspace_directory }}</code>
                <button data-icon-only type="button" class="mini-copy-btn" aria-label="复制工作区路径" title="复制" @click="copyText(status.workspace_directory, '路径已复制')">
                  <el-icon><CopyDocument /></el-icon>
                </button>
              </div>
            </div>

            <form class="connect-form" @submit.prevent="connect">
              <label for="native-host-url">实例地址或登录链接</label>
              <div class="connection-input-row">
                <el-input
                  id="native-host-url"
                  v-model="hostUrl"
                  type="password"
                  autocomplete="off"
                  placeholder="http://127.0.0.1:…/"
                  :disabled="busy"
                />
                <el-button native-type="submit" type="primary" :disabled="!hostUrl.trim()" :loading="busy">连接</el-button>
              </div>
              <small>支持粘贴本机地址或含令牌的登录链接。</small>
            </form>
          </div>

          <p v-if="connectionError" class="settings-error" role="alert">{{ connectionError }}</p>
          <p v-if="connectionMessage" class="settings-hint" role="status">{{ connectionMessage }}</p>
        </section>

        <!-- Card 2: External Clients / MCP Integration -->
        <section ref="clientsCardRef" class="settings-card knowledge-surface" data-glass="card" aria-labelledby="mcp-settings-title">
          <header class="card-head">
            <div class="card-head-main">
              <span class="card-icon"><el-icon><Share /></el-icon></span>
              <div class="card-head-copy">
                <h2 id="mcp-settings-title">外部扩展接入</h2>
                <p>将 Skerry 知识检索 MCP 与 Skills 开放给其他桌面 AI 客户端</p>
              </div>
            </div>
          </header>

          <div class="mcp-summary-box">
            <div class="mcp-endpoint-line">
              <span class="meta-kv-label">MCP 端点</span>
              <code v-if="status?.mcp_url">{{ status.mcp_url }}</code>
              <span v-else class="muted-text">等待本地服务启动</span>
              <button
                v-if="status?.mcp_url"
                data-icon-only
                type="button"
                class="mini-copy-btn"
                aria-label="复制 MCP 地址"
                title="复制 MCP 地址"
                @click="copyText(status.mcp_url, 'MCP 地址已复制')"
              >
                <el-icon><CopyDocument /></el-icon>
              </button>
            </div>
            <p class="mcp-note">追加生成的 JSON 片段至外部客户端插件配置，不会覆盖原有工具。</p>
            <div class="settings-actions">
              <el-button type="primary" plain :loading="mcpLoading" @click="showMcp">
                <el-icon><Key /></el-icon><span>{{ mcpConfig ? '重新生成配置' : '生成连接配置' }}</span>
              </el-button>
              <el-button v-if="mcpConfig" text @click="mcpConfig = ''; skillsPluginConfig = ''; copyNotice = ''">隐藏</el-button>
              <span v-if="copyNotice" class="copy-notice" role="status">{{ copyNotice }}</span>
            </div>
          </div>

          <p v-if="mcpError" class="settings-error" role="alert">{{ mcpError }}</p>

          <div v-if="mcpConfig" class="mcp-configs">
            <div class="mcp-config-tabs" data-glass="inset" role="tablist" aria-label="外部配置片段">
              <button type="button" role="tab" :class="{ active: mcpTab === 'knowledge' }" :aria-selected="mcpTab === 'knowledge'" @click="mcpTab = 'knowledge'">知识检索 MCP</button>
              <button v-if="skillsPluginConfig" type="button" role="tab" :class="{ active: mcpTab === 'skills' }" :aria-selected="mcpTab === 'skills'" @click="mcpTab = 'skills'">Skill 目录插件</button>
            </div>
            <div class="plugin-config">
              <div class="config-heading">
                <span>含本地凭据，请仅复制到受信任客户端</span>
                <button type="button" class="copy-pill-btn" @click="mcpTab === 'skills' && skillsPluginConfig ? copyConfig(skillsPluginConfig) : copyMcp()">
                  <el-icon><CopyDocument /></el-icon><span>复制 JSON</span>
                </button>
              </div>
              <pre>{{ mcpTab === 'skills' && skillsPluginConfig ? skillsPluginConfig : mcpConfig }}</pre>
            </div>
          </div>
        </section>
      </div>

      <!-- Card 3: Full-Width Skills Workspace -->
      <section ref="skillsCardRef" class="settings-card knowledge-surface" data-glass="card" aria-labelledby="native-skills-title">
        <header class="card-head skills-card-head">
          <div class="card-head-main">
            <span class="card-icon is-accent"><el-icon><MagicStick /></el-icon></span>
            <div class="card-head-copy">
              <h2 id="native-skills-title">Skills 技能包 <span class="section-count">{{ skills.length }}</span></h2>
              <p>查看与编辑工作台内置能力及自定义扩展指令、脚本与参考文件</p>
            </div>
          </div>
          <div class="settings-actions">
            <el-button :loading="skillsLoading" @click="loadSkills">
              <el-icon><Refresh /></el-icon><span>刷新</span>
            </el-button>
            <el-button type="primary" plain :disabled="skillBusy || dirty" @click="importInput?.click()">
              <el-icon><Upload /></el-icon><span>导入 ZIP</span>
            </el-button>
            <input ref="importInput" hidden type="file" accept=".zip,application/zip" @change="importBundle" />
          </div>
        </header>

        <p v-if="skillsError" class="settings-error" role="alert">{{ skillsError }}</p>

        <div v-if="skills.length" class="skills-layout">
          <!-- Left Skill Rail -->
          <nav aria-label="受管 Skill 列表" class="skills-list">
            <button
              v-for="skill in skills"
              :key="skill.slug"
              type="button"
              class="skill-list-item"
              :class="{ selected: detail?.skill.slug === skill.slug }"
              :aria-pressed="detail?.skill.slug === skill.slug"
              :disabled="skillBusy"
              @click="selectSkill(skill.slug)"
            >
              <div class="skill-item-top">
                <strong>{{ skillLabel(skill) }}</strong>
                <span class="skill-origin-pill" :class="{ builtin: isBuiltIn(skill.slug) }">
                  {{ isBuiltIn(skill.slug) ? '内置' : '自定义' }}
                </span>
              </div>
              <span class="skill-description">{{ skill.description }}</span>
              <div class="skill-item-foot">
                <code>{{ skill.slug }}</code>
                <small>{{ skill.file_count }} 文件</small>
              </div>
            </button>
          </nav>

          <!-- Right File Editor Stage -->
          <section v-if="detail" class="skill-editor" aria-label="Skill 文件编辑器">
            <header class="editor-topbar">
              <div class="editor-title-block">
                <div class="editor-title-line">
                  <h3>{{ skillLabel(detail.skill) }}</h3>
                  <code class="slug-pill">{{ detail.skill.slug }}</code>
                  <span class="rev-pill">v·{{ detail.skill.revision.slice(0, 8) }}</span>
                </div>
              </div>
              <div class="editor-topbar-actions">
                <button
                  type="button"
                  class="editor-pill-action"
                  :class="{ active: showHistory }"
                  :aria-expanded="showHistory"
                  @click="showHistory = !showHistory"
                >
                  <el-icon><Clock /></el-icon><span>版本历史</span>
                </button>
                <a :href="skillExportUrl(detail.skill.slug)" class="editor-pill-action" download>
                  <el-icon><Download /></el-icon><span>导出 ZIP</span>
                </a>
              </div>
            </header>

            <!-- Collapsible Version History Tray -->
            <div v-if="showHistory" class="history-tray">
              <div class="history-tray-copy">
                <strong>回滚到历史版本</strong>
                <span>当前修订 {{ detail.skill.revision.slice(0, 12) }} · 共 {{ detail.revisions.length }} 条记录</span>
              </div>
              <div class="settings-actions">
                <el-select
                  v-model="rollbackRevision"
                  class="knowledge-select is-responsive history-select"
                  aria-label="选择回滚版本"
                  placeholder="选择历史版本"
                  :disabled="skillBusy || dirty"
                >
                  <el-option
                    v-for="revision in detail.revisions.filter(r => r.revision !== detail?.skill.revision)"
                    :key="revision.revision"
                    :value="revision.revision"
                    :label="`${revision.created_at} · ${revision.revision.slice(0, 12)}`"
                  />
                </el-select>
                <el-button :disabled="!rollbackRevision || dirty" :loading="skillBusy" @click="rollback">回滚</el-button>
              </div>
            </div>

            <!-- File Switcher Tabs -->
            <div class="skill-file-bar" role="tablist" aria-label="包内文件">
              <button
                v-for="file in detail.files"
                :key="file.path"
                type="button"
                role="tab"
                class="file-pill"
                :class="{ active: selectedFile === file.path }"
                :aria-selected="selectedFile === file.path"
                :disabled="skillBusy || dirty"
                @click="chooseFile(file.path)"
              >
                <el-icon><Document /></el-icon>
                <span>{{ file.path }}</span>
                <small v-if="!file.editable">二进制</small>
              </button>
            </div>

            <template v-if="currentFile?.editable">
              <el-input
                v-model="fileText"
                type="textarea"
                :rows="15"
                resize="vertical"
                :disabled="skillBusy"
                aria-label="Skill 文件正文"
                class="skill-file-content"
              />
              <footer class="editor-footer">
                <div class="editor-footer-left">
                  <el-checkbox v-model="fileExecutable" :disabled="skillBusy">可执行文件</el-checkbox>
                  <span v-if="dirty" class="unsaved-pill" role="status"><i aria-hidden="true" />有未保存修改</span>
                </div>
                <div class="settings-actions">
                  <el-button :disabled="!dirty || skillBusy" @click="loadFile">放弃修改</el-button>
                  <el-button type="primary" :disabled="!dirty" :loading="skillBusy" @click="saveFile">保存修改</el-button>
                </div>
              </footer>
            </template>
            <div v-else class="binary-placeholder">
              <el-icon><Document /></el-icon>
              <span>二进制资源已保留在包中，可点击右上角「导出 ZIP」查看完整内容。</span>
            </div>
          </section>
          <p v-else class="skills-placeholder">{{ skillBusy ? '正在读取 Skill…' : '从左侧选择一个 Skill 查看或编辑文件。' }}</p>
        </div>
        <p v-else class="empty-skills">{{ skillsLoading ? '正在读取目录…' : '还没有 Skill，点击右上角「导入 ZIP」即可添加技能包。' }}</p>

        <footer v-if="skillsRoot || status?.skills_directory" class="skills-root-footer">
          <span class="meta-kv-label">存储目录</span>
          <code>{{ skillsRoot || status?.skills_directory }}</code>
          <button
            data-icon-only
            type="button"
            class="mini-copy-btn"
            aria-label="复制技能目录路径"
            title="复制目录路径"
            @click="copyText(skillsRoot || status?.skills_directory || '', '目录路径已复制')"
          >
            <el-icon><CopyDocument /></el-icon>
          </button>
        </footer>
      </section>
    </div>
  </KnowledgePageShell>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { ElMessage } from 'element-plus'
import {
  ArrowDown,
  ChatDotRound,
  Clock,
  Connection,
  CopyDocument,
  Document,
  Download,
  Key,
  MagicStick,
  Refresh,
  Share,
  Upload,
} from '@element-plus/icons-vue'
import KnowledgePageShell from '@/components/knowledge/KnowledgePageShell.vue'
import { dsh, skillExportUrl, type DshStatus, type NativeSkill, type NativeSkillDetail } from '@/api/dsh'
import { nativeConnectionLabel, redactNativeUrl } from '@/utils/nativeDsh'

const route = useRoute()
const connectionCardRef = ref<HTMLElement | null>(null)
const clientsCardRef = ref<HTMLElement | null>(null)
const skillsCardRef = ref<HTMLElement | null>(null)

const showConnectionConfig = ref(false)
const showHistory = ref(false)
const mcpTab = ref<'knowledge' | 'skills'>('knowledge')
const copyNotice = ref('')

const builtInLabels: Record<string, string> = {
  'skerry-knowledge': '知识问答',
  'skerry-research': '研究与报告',
  'skerry-presentation': '演示文稿',
  'skerry-ingest': '知识编译',
  'skerry-lint': '知识体检',
}
function isBuiltIn(slug: string) { return slug in builtInLabels }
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

watch(status, next => {
  if (next && (!next.configured || next.connection_state === 'auth_required')) {
    showConnectionConfig.value = true
  }
})

async function copyText(value: string, label: string) {
  if (!value) return
  try {
    await navigator.clipboard.writeText(value)
    ElMessage.success(label)
  } catch {
    ElMessage.warning('无法访问剪贴板，请手动复制')
  }
}

async function refreshStatus() {
  busy.value = true
  try {
    status.value = await dsh.status()
    connectionError.value = ''
  } catch (error) {
    connectionError.value = (error as Error).message
    if (status.value) status.value = { ...status.value, connected: false, reachable: false, connection_state: 'unreachable', message: connectionError.value }
  } finally {
    busy.value = false
  }
}

async function connect() {
  busy.value = true; connectionError.value = ''; connectionMessage.value = ''
  const url = hostUrl.value.trim(); hostUrl.value = ''
  try {
    status.value = await dsh.connect(url)
    connectionMessage.value = status.value.connected ? '登录检查通过，可以进入工作台。' : '连接配置已保存；请根据上方提示完成登录检查。'
  } catch (error) {
    connectionError.value = (error as Error).message
  } finally {
    busy.value = false
  }
}

async function start() {
  starting.value = true; busy.value = true; connectionError.value = ''
  connectionMessage.value = '正在启动常驻 dsh Web，首次运行可能需要下载组件…'
  try {
    status.value = await dsh.start()
    connectionMessage.value = status.value.connected ? 'dsh Web 已启动。' : '启动请求已完成，请检查连接状态。'
  } catch (error) {
    connectionError.value = (error as Error).message; connectionMessage.value = ''
  } finally {
    busy.value = false; starting.value = false
  }
}

async function restart() {
  starting.value = true; busy.value = true; connectionError.value = ''
  connectionMessage.value = '正在重启本地 dsh Web 服务…'
  try {
    status.value = await dsh.restart()
    connectionMessage.value = status.value.connected ? 'dsh Web 已重启并就绪。' : '重启已完成，请检查上方连接状态。'
  } catch (error) {
    connectionError.value = (error as Error).message; connectionMessage.value = ''
  } finally {
    busy.value = false; starting.value = false
  }
}

async function showMcp() {
  mcpLoading.value = true; mcpError.value = ''
  try {
    const config = await dsh.mcpConfig()
    mcpConfig.value = JSON.stringify(config.plugin, null, 2)
    skillsPluginConfig.value = JSON.stringify(config.skills_plugin, null, 2)
    mcpTab.value = 'knowledge'
  } catch (error) {
    mcpError.value = (error as Error).message
  } finally {
    mcpLoading.value = false
  }
}

async function copyMcp() { await copyConfig(mcpConfig.value) }
async function copyConfig(value: string) {
  try {
    await navigator.clipboard.writeText(value)
    copyNotice.value = '已复制'
    ElMessage.success('配置 JSON 已复制')
  } catch {
    mcpError.value = '无法访问剪贴板，请手动选择并复制配置。'
  }
}

async function loadSkills() {
  skillsLoading.value = true; skillsError.value = ''
  try {
    const result = await dsh.skills()
    skills.value = result.skills
    skillsRoot.value = result.root
    if (!detail.value && result.skills[0]) await selectSkill(result.skills[0].slug)
  } catch (error) {
    skillsError.value = (error as Error).message
  } finally {
    skillsLoading.value = false
  }
}

function loadFile() {
  fileText.value = currentFile.value?.content_text ?? ''
  fileExecutable.value = currentFile.value?.executable ?? false
}

function chooseFile(path: string) {
  if (skillBusy.value || dirty.value || selectedFile.value === path) return
  selectedFile.value = path
  loadFile()
}

function setDetail(result: NativeSkillDetail) {
  detail.value = result
  if (!result.files.some(file => file.path === selectedFile.value)) selectedFile.value = 'SKILL.md'
  rollbackRevision.value = ''
  showHistory.value = false
  loadFile()
}

async function selectSkill(slug: string) {
  if (dirty.value) { skillsError.value = '请先保存或放弃当前文件的修改。'; return }
  skillBusy.value = true; skillsError.value = ''
  try { setDetail(await dsh.skill(slug)) }
  catch (error) { skillsError.value = (error as Error).message }
  finally { skillBusy.value = false }
}

async function saveFile() {
  if (!detail.value || !currentFile.value?.editable) return
  skillBusy.value = true; skillsError.value = ''
  try {
    setDetail(await dsh.saveSkill(detail.value.skill.slug, {
      expected_revision: detail.value.skill.revision,
      files: [{ path: selectedFile.value, content_text: fileText.value, executable: fileExecutable.value }],
    }))
    await loadSkills()
    ElMessage.success('已保存修改')
  } catch (error) {
    skillsError.value = `${(error as Error).message}。如文件已在外部修改，请保留你的内容后重新打开该 Skill。`
  } finally {
    skillBusy.value = false
  }
}

async function importBundle(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]; input.value = ''
  if (!file) return
  if (dirty.value) { skillsError.value = '请先保存或放弃当前文件的修改。'; return }
  skillBusy.value = true; skillsError.value = ''
  try {
    setDetail(await dsh.importSkill(file))
    await loadSkills()
    ElMessage.success('Skill 导入成功')
  } catch (error) {
    skillsError.value = `${(error as Error).message}。请确认 ZIP 包含 SKILL.md，且名称未与现有目录重复。`
  } finally {
    skillBusy.value = false
  }
}

async function rollback() {
  if (!detail.value || !rollbackRevision.value || dirty.value) return
  skillBusy.value = true; skillsError.value = ''
  try {
    setDetail(await dsh.rollbackSkill(detail.value.skill.slug, rollbackRevision.value))
    await loadSkills()
    ElMessage.success('已回滚至所选版本')
  } catch (error) {
    skillsError.value = (error as Error).message
  } finally {
    skillBusy.value = false
  }
}

onMounted(() => {
  void refreshStatus()
  void loadSkills()
  void nextTick(() => {
    const target = route.query.section === 'skills'
      ? skillsCardRef.value
      : route.query.section === 'clients'
        ? clientsCardRef.value
        : null
    target?.scrollIntoView({ behavior: 'smooth', block: 'start' })
  })
})
</script>

<style scoped>
.wiki-settings {
  max-width: var(--page-max-width);
  margin: 0 auto;
}
.wiki-settings :deep(.knowledge-content) {
  max-width: 100%;
}

.settings-hero-cta {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 36px;
  padding: 0 15px;
  border-radius: 999px;
  background: var(--accent);
  color: var(--accent-contrast);
  font-size: 13px;
  font-weight: 600;
  text-decoration: none;
  transition: background-color var(--motion-fast) ease, transform var(--motion-instant) ease;
}
.settings-hero-cta:hover { background: var(--accent-hover); }
.settings-hero-cta:active { transform: scale(0.97); }

.settings-single-page {
  display: flex;
  flex-direction: column;
  gap: 18px;
  padding-bottom: 24px;
}

.settings-top-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
  gap: 18px;
  align-items: stretch;
}

.settings-card {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 22px 24px;
  min-width: 0;
  border: 1px solid var(--border-faint);
  border-radius: var(--radius-content);
}

.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 14px;
}
.card-head-main {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  min-width: 0;
}
.card-icon {
  flex: none;
  width: 38px;
  height: 38px;
  border-radius: 12px;
  display: grid;
  place-items: center;
  background: var(--surface-subtle);
  color: var(--text-secondary);
  font-size: 18px;
}
.card-icon.is-accent {
  background: var(--accent-light);
  color: var(--accent);
}
.card-head-copy { min-width: 0; }
.card-head-copy h2 {
  margin: 0;
  font-size: 16px;
  font-weight: 660;
  line-height: 1.35;
  color: var(--text-primary);
}
.card-head-copy p {
  margin: 3px 0 0;
  font-size: 12.5px;
  color: var(--text-muted);
  line-height: 1.5;
}
.section-count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 22px;
  height: 20px;
  padding: 0 7px;
  margin-left: 6px;
  border-radius: 999px;
  background: var(--accent-light);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 650;
  vertical-align: 1px;
}

.status-pill {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 26px;
  padding: 0 11px;
  border-radius: 999px;
  background: var(--surface-subtle);
  border: 1px solid var(--border-faint);
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 560;
  white-space: nowrap;
}
.status-pill i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-faint);
}
.status-pill.connected {
  background: color-mix(in srgb, var(--success) 12%, transparent);
  border-color: color-mix(in srgb, var(--success) 26%, transparent);
  color: var(--glass-success-label, var(--success));
}
.status-pill.connected i { background: var(--success); }
.status-pill.warning {
  background: color-mix(in srgb, var(--warning) 12%, transparent);
  border-color: color-mix(in srgb, var(--warning) 26%, transparent);
  color: var(--glass-warning-label, var(--warning));
}
.status-pill.warning i { background: var(--warning); }

.status-inset,
.mcp-summary-box {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px 16px;
  border-radius: 14px;
  background: var(--surface-subtle);
  border: 1px solid var(--border-faint);
}
.status-inset {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
}
.status-inset-copy {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.status-inset-copy strong {
  font-size: 13.5px;
  font-weight: 620;
  color: var(--text-primary);
}
.status-inset-copy span,
.mcp-note {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-muted);
  line-height: 1.5;
}

.card-toggle-bar {
  display: flex;
  align-items: center;
  margin-top: auto;
}
.subtle-toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 2px;
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 12.5px;
  font-weight: 540;
  cursor: pointer;
  transition: color var(--motion-fast) ease;
}
.subtle-toggle:hover { color: var(--accent); }
.toggle-chevron {
  font-size: 12px;
  transition: transform var(--motion-fast) ease;
}
.toggle-chevron.open { transform: rotate(180deg); }

.expand-tray {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border-faint);
}

.meta-kv-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.meta-kv-row,
.mcp-endpoint-line {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.meta-kv-label {
  flex: none;
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-faint);
  min-width: 52px;
}
.settings-card code {
  min-width: 0;
  flex: 1;
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.muted-text { font-size: 12px; color: var(--text-faint); }

.mini-copy-btn {
  flex: none;
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  border-radius: 8px;
  color: var(--text-muted);
  cursor: pointer;
}
.mini-copy-btn:hover { color: var(--accent); }

.connect-form {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.connect-form label { font-size: 12px; font-weight: 560; color: var(--text-secondary); }
.connection-input-row { display: flex; align-items: center; gap: 8px; }
.connection-input-row .el-input { flex: 1; min-width: 0; }
.connect-form small { font-size: 11.5px; color: var(--text-faint); line-height: 1.5; }

.settings-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.settings-actions .el-button,
.connection-input-row .el-button { margin: 0; }

.settings-error { margin: 0; font-size: 12.5px; color: var(--el-color-danger); line-height: 1.6; }
.settings-hint { margin: 0; font-size: 12.5px; color: var(--text-muted); line-height: 1.6; }
.copy-notice { font-size: 12px; color: var(--glass-success-label, var(--success)); font-weight: 560; }

/* MCP Config Drawer */
.mcp-configs {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.mcp-config-tabs {
  display: inline-flex;
  align-self: flex-start;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border-radius: 999px;
}
.mcp-config-tabs button {
  height: 28px;
  padding: 0 12px;
  border: 0;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 560;
  cursor: pointer;
}
.plugin-config {
  border-radius: 14px;
  border: 1px solid var(--border-subtle);
  background: var(--surface-subtle);
  overflow: hidden;
}
.config-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--border-faint);
  font-size: 11.5px;
  color: var(--text-muted);
}
.copy-pill-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 10px;
  border-radius: 999px;
  border: 1px solid var(--accent-border);
  background: var(--accent-light);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.copy-pill-btn:hover { filter: brightness(0.97); }
.plugin-config pre {
  margin: 0;
  max-height: 220px;
  overflow: auto;
  padding: 12px 14px;
  font-family: var(--font-mono);
  font-size: 11.5px;
  line-height: 1.65;
  color: var(--text-primary);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

/* Skills 2-Pane Workspace */
.skills-layout {
  display: grid;
  grid-template-columns: 272px minmax(0, 1fr);
  gap: 20px;
  align-items: start;
}
.skills-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 540px;
  overflow-y: auto;
  padding-right: 4px;
}
.skill-list-item {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 5px;
  width: 100%;
  padding: 11px 13px;
  border-radius: 13px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  text-align: left;
  font: inherit;
  cursor: pointer;
  transition: background-color var(--motion-fast) ease, border-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.skill-list-item:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}
.skill-list-item.selected {
  background: var(--accent-light);
  border-color: var(--accent-border);
  color: var(--text-primary);
}
.skill-item-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.skill-item-top strong {
  font-size: 13.5px;
  font-weight: 640;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.skill-origin-pill {
  flex: none;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--surface-subtle);
  color: var(--text-faint);
  font-size: 10.5px;
  font-weight: 600;
}
.skill-origin-pill.builtin {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--accent);
}
.skill-description {
  font-size: 12px;
  color: var(--text-muted);
  line-height: 1.5;
  display: -webkit-box;
  -webkit-line-clamp: 1;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.skill-item-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.skill-item-foot code {
  font-size: 11px;
  color: var(--text-faint);
}
.skill-item-foot small {
  flex: none;
  font-size: 11px;
  color: var(--text-faint);
}

.skill-editor {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  padding-left: 20px;
  border-left: 1px solid var(--border-faint);
}
.editor-topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.editor-title-line {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.editor-title-line h3 {
  margin: 0;
  font-size: 15px;
  font-weight: 660;
  color: var(--text-primary);
}
.slug-pill,
.rev-pill {
  flex: none !important;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--surface-subtle);
  color: var(--text-muted) !important;
  font-family: var(--font-mono);
  font-size: 11px;
}
.editor-topbar-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}
.editor-pill-action {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid var(--border-subtle);
  background: var(--surface-subtle);
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 550;
  text-decoration: none;
  cursor: pointer;
  transition: background-color var(--motion-fast) ease, border-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.editor-pill-action:hover,
.editor-pill-action.active {
  background: var(--accent-light);
  border-color: var(--accent-border);
  color: var(--accent);
}

.history-tray {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 10px 14px;
  border-radius: 12px;
  background: var(--surface-subtle);
  border: 1px solid var(--border-faint);
}
.history-tray-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.history-tray-copy strong { font-size: 12.5px; color: var(--text-primary); }
.history-tray-copy span { font-size: 11.5px; color: var(--text-muted); }
.history-select { width: 220px; }

.skill-file-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.file-pill {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 11px;
  border-radius: 999px;
  border: 1px solid var(--border-subtle);
  background: transparent;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: 12px;
  cursor: pointer;
  transition: background-color var(--motion-fast) ease, border-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.file-pill:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}
.file-pill.active {
  background: var(--accent-light);
  border-color: var(--accent-border);
  color: var(--accent);
  font-weight: 600;
}
.file-pill:disabled { opacity: 0.5; cursor: not-allowed; }
.file-pill small {
  font-family: var(--font-sans);
  font-size: 10px;
  opacity: 0.75;
}

.skill-file-content :deep(textarea) {
  font-family: var(--font-mono);
  font-size: 12.5px;
  line-height: 1.7;
  padding: 14px 16px;
  border-radius: 14px !important;
  background: var(--surface-subtle) !important;
}

.editor-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.editor-footer-left {
  display: flex;
  align-items: center;
  gap: 12px;
}
.unsaved-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 2px 9px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--warning) 14%, transparent);
  color: var(--glass-warning-label, var(--warning));
  font-size: 11.5px;
  font-weight: 600;
}
.unsaved-pill i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--warning);
}

.binary-placeholder,
.skills-placeholder,
.empty-skills {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 36px 16px;
  border-radius: 14px;
  background: var(--surface-subtle);
  color: var(--text-muted);
  font-size: 13px;
  text-align: center;
}

.skills-root-footer {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-top: 12px;
  border-top: 1px solid var(--border-faint);
}

@media (max-width: 1020px) {
  .settings-top-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .skills-layout {
    grid-template-columns: 220px minmax(0, 1fr);
    gap: 16px;
  }
  .skill-editor { padding-left: 16px; }
}

@media (max-width: 768px) {
  .settings-card { padding: 18px 16px; }
  .status-inset { flex-direction: column; align-items: flex-start; }
  .skills-layout { grid-template-columns: minmax(0, 1fr); gap: 16px; }
  .skills-list {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    max-height: none;
    padding-right: 0;
  }
  .skill-item-foot { display: none; }
  .skill-editor {
    border-left: 0;
    border-top: 1px solid var(--border-faint);
    padding: 16px 0 0;
  }
  .skill-file-content :deep(textarea) { font-size: 16px; }
  .history-select { width: 100%; }
}
</style>
