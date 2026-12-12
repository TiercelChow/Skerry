import { dsh } from '@/api/dsh'
import * as Cordis from '@deepseek-ai/cordis'
import * as Connection from '@/vendor/dsh/connection.js'
import * as Gateway from '@/vendor/dsh/gateway.js'
import * as Registry from '@/vendor/dsh/registry.js'
import * as Store from '@/vendor/dsh/store.js'
import makeSessions from '@/vendor/dsh/sessions.js'
import makeUploads from '@/vendor/dsh/uploads.js'
import session from '@/vendor/dsh/session-remote.js'
import questions from '@/vendor/dsh/questions-remote.js'
import commands from '@/vendor/dsh/commands-remote.js'
import subagents from '@/vendor/dsh/subagents-remote.js'
import workspace from '@/vendor/dsh/workspace-remote.js'
import files from '@/vendor/dsh/files-remote.js'
import upload from '@/vendor/dsh/upload-remote.js'
import office from '@/vendor/dsh/office-remote.js'

// This boundary carries the upstream Cordis declaration-merged services. The
// pinned generated descriptors validate every value before it reaches the UI.
export type NativeContext = any
let context: NativeContext | undefined
let pending: Promise<NativeContext> | undefined
const nativeBase = () => new URL('/dsh/', location.origin)
export function nativeUrl(path: string): string {
  const url = new URL(path.replace(/^\/api\//, 'api/'), nativeBase())
  if (url.origin !== location.origin || !url.pathname.startsWith('/dsh/')) throw new Error('原生资源地址无效')
  return url.href
}
export async function getNativeContext(): Promise<NativeContext> {
  if (context) return context
  if (pending) return pending
  pending = createNativeContext().then(value => { context = value; return value }).catch(error => { pending = undefined; throw error })
  return pending
}
async function createNativeContext(): Promise<NativeContext> {
  const auth = await dsh.login()
  if (!auth.connected) throw new Error(auth.message || '无法登录执行服务，请检查工作台连接设置')
  const ctx: NativeContext = new Cordis.Context()
  try {
    Registry.apply(ctx)
    Connection.installConnection(ctx, { interactions: 'answer', location: window.location, transport: {
      fetch: (input: string, init: RequestInit) => fetch(nativeUrl(String(input)), { ...init, credentials: 'same-origin' }),
      streamBaseUrl: nativeBase().href,
    } })
    Gateway.apply(ctx)
    for (const descriptor of [commands, subagents, session, workspace, files, upload, office, questions]) await ctx.remote.$mount(descriptor)
    const require = (name: string) => {
      if (name === '@deepseek-ai/cordis') return Cordis
      if (name === '@deepseek-ai/dsh-api-gateway/client') return Gateway
      if (name === '@deepseek-ai/dsh-client-store') return Store
      throw new Error('不支持的原生客户端依赖：' + name)
    }
    // Explicit upload transport keeps native byte uploads under the same mount.
    const globals = globalThis as typeof globalThis & { __DSH_FILE_UPLOAD__?: unknown }
    const previous = globals.__DSH_FILE_UPLOAD__
    globals.__DSH_FILE_UPLOAD__ = { fetch: (input: string, init: RequestInit) => fetch(nativeUrl(String(input)), init) }
    try {
      makeUploads(require).apply(ctx)
      // Cordis constructs Service plugins on its effect queue. Keep the mount
      // hook installed until the upload service has captured its transport.
      await new Promise(resolve => setTimeout(resolve, 0))
      if (!ctx.fileUpload) throw new Error('文件上传服务未能初始化')
    } finally { globals.__DSH_FILE_UPLOAD__ = previous }
    await waitForGeneration(ctx)
    makeSessions(require).apply(ctx)
    await ctx.sessions.refresh()
    return ctx
  } catch (error) { await ctx.dispose(); throw error }
}
export function unwrap<T = any>(result: { ok: boolean; value?: T; error?: { message?: string } }): T {
  if (!result.ok) throw new Error(result.error?.message || '执行服务未完成请求')
  return result.value as T
}

async function waitForGeneration(ctx: NativeContext): Promise<void> {
  if (ctx.connection.generation.getSnapshot() !== undefined) return
  const signal = AbortSignal.timeout(15000)
  await new Promise<void>((resolve, reject) => {
    let unsubscribe: (() => void) | undefined
    const cleanup = () => { unsubscribe?.(); signal.removeEventListener('abort', abort) }
    const check = () => { if (ctx.connection.generation.getSnapshot() !== undefined) { cleanup(); resolve() } }
    const abort = () => { cleanup(); reject(new Error('执行服务连接超时，请重新连接')) }
    unsubscribe = ctx.connection.generation.subscribe(check)
    signal.addEventListener('abort', abort, { once: true })
    check()
  })
}

// Use the same reconnecting carrier and snapshot ordering as dsh's workspace UI.
export function followWorkspaces(ctx: NativeContext, accept: (frame: any) => void, offline: () => void, failed: (error: unknown) => void) {
  const name = 'Skerry workspace'
  const stream = ctx.remote.$stream({
    name,
    open: (signal: AbortSignal) => ctx.remote.workspace.follow(signal),
    ended: () => new Gateway.RemoteStreamCarrierError('工作区连接已中断'),
    carrierFailed: offline,
  })
  const control = new Gateway.RemoteSnapshotStream(stream, {
    name, isSnapshot: (frame: any) => frame.type === 'baseline',
    replace: accept, update: accept, failed,
  })
  control.start()
  return control
}
