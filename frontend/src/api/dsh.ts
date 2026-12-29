export type DshConnectionState = 'unconfigured' | 'starting' | 'unreachable' | 'auth_required' | 'unavailable' | 'ready'
export interface DshStatus {
  configured: boolean
  connected: boolean
  reachable?: boolean
  connection_state?: DshConnectionState
  http_status?: number | null
  upstream_url: string | null
  iframe_url: string
  managed: boolean
  message: string | null
  version: string | null
  workspace_directory?: string | null
  skills_directory: string
  mcp_url: string
}
export interface DshMcpConfig {
  plugin: Record<string, unknown>
  skills_plugin: Record<string, unknown>
  skills_directory: string
}
export interface NativeSkill {
  slug: string
  name: string
  description: string
  path: string
  revision: string
  source: string
  updated_at: string
  file_count: number
}
export interface NativeSkillFile {
  path: string
  size_bytes: number
  media_type: string
  editable: boolean
  content_text?: string
  executable: boolean
}
export interface NativeSkillDetail {
  skill: NativeSkill
  content: string
  files: NativeSkillFile[]
  revisions: Array<{ revision: string; created_at: string }>
}
export interface NativeSkillEdit {
  content?: string
  expected_revision?: string
  files?: Array<{ path: string; content_text: string; executable?: boolean }>
}

export interface NativeLoginResult {
  connected: boolean
  connection_state: DshConnectionState
  http_status: number | null
  message: string | null
}

// The settings page and the native client must test the same browser login.
// Native cookies are scoped to /dsh/ and cannot be inferred from /v1/dsh alone.
async function checkNativeLogin(fetcher: typeof fetch): Promise<NativeLoginResult> {
  try {
    const response = await fetcher('/dsh/', { credentials: 'same-origin', signal: AbortSignal.timeout(15000) })
    if (response.ok) return { connected: true, connection_state: 'ready', http_status: response.status, message: null }
    const auth = response.status === 401 || response.status === 403
    return { connected: false, connection_state: auth ? 'auth_required' : 'unavailable', http_status: response.status,
      message: auth ? `服务正在运行，但当前登录未通过（${response.status}）；请在连接设置中重新填写有效的 dsh 登录链接。` : `工作台登录入口不可用（${response.status}），请检查当前实例。` }
  } catch { return { connected: false, connection_state: 'unreachable', http_status: null, message: '无法连接工作台服务，请检查现有实例后重试。' } }
}

// Native connection credentials never pass through the general API logger.
export function createDshClient(fetcher: typeof fetch = (...args) => fetch(...args)) {
  async function request<T>(path = '', init?: RequestInit): Promise<T> {
    let response: Response
    try { response = await fetcher(`/v1/dsh${path}`, { ...init, signal: AbortSignal.timeout(path === '/start' || path === '/restart' ? 180000 : 30000) }) }
    catch { throw new Error('无法连接原生工作台服务，请检查 Skerry 是否运行') }
    if (!response.ok) {
      const fallback = `原生工作台请求未完成（${response.status}）`
      const envelope = await response.json().catch(() => null)
      const reason = envelope?.error?.message ?? envelope?.message ?? envelope?.error
      // Display supported server errors, while excluding login URLs and credential values.
      let safe = typeof reason === 'string' ? reason.slice(0, 1200) : ''
      safe = safe.replace(/https?:\/\/[^\s"'<>]+/gi, '[连接地址已隐藏]')
        .replace(/((?:token|authorization|password|api[_-]?key)\s*[:=]\s*)[^\s,;"'}]+/gi, '$1[已隐藏]')
      if (typeof init?.body === 'string') {
        try {
          const submitted = JSON.parse(init.body)
          if (typeof submitted.url === 'string') {
            const url = new URL(submitted.url)
            for (const [key, value] of url.searchParams) {
              if (/token|auth|key|password/i.test(key) && value) safe = safe.split(value).join('[已隐藏]')
            }
          }
        } catch { /* Error formatting never changes request behavior. */ }
      }
      throw new Error(safe || fallback)
    }
    return response.json() as Promise<T>
  }
  async function checkedStatus(status: DshStatus): Promise<DshStatus> {
    if (!(status.reachable ?? status.connected)) return status
    if (status.connection_state === 'unavailable') return status
    const login = await checkNativeLogin(fetcher)
    return { ...status, ...login, message: login.connected ? (status.connected ? status.message : null) : login.message }
  }
  const json = (method: string, body: unknown): RequestInit => ({ method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
  const skillPath = (slug: string) => `/skills/${encodeURIComponent(slug)}`
  return {
    status: () => request<DshStatus>().then(checkedStatus),
    login: () => checkNativeLogin(fetcher),
    connect: (url: string) => request<DshStatus>('', json('PUT', { url })).then(checkedStatus),
    start: () => request<DshStatus>('/start', json('POST', {})).then(checkedStatus),
    restart: () => request<DshStatus>('/restart', json('POST', {})).then(checkedStatus),
    mcpConfig: () => request<DshMcpConfig>('/mcp-config'),
    skills: () => request<{ skills: NativeSkill[]; root: string }>('/skills'),
    skill: (slug: string) => request<NativeSkillDetail>(skillPath(slug)),
    saveSkill: (slug: string, edit: NativeSkillEdit) => request<NativeSkillDetail>(skillPath(slug), json('PUT', edit)),
    importSkill: (file: File) => {
      const data = new FormData()
      data.append('archive', file)
      return request<NativeSkillDetail>('/skills/import', { method: 'POST', body: data })
    },
    rollbackSkill: (slug: string, revision: string) => request<NativeSkillDetail>(`${skillPath(slug)}/rollback`, json('POST', { revision })),
  }
}
export const dsh = createDshClient()
export const skillExportUrl = (slug: string) => `/v1/dsh/skills/${encodeURIComponent(slug)}/export`
