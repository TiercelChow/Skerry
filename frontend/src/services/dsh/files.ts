import { getNativeContext, nativeUrl, unwrap } from './native'
import type { WorkbenchArtifact } from './types'
const mime = (path: string) => /\.md$/i.test(path) ? 'text/markdown' : /\.pdf$/i.test(path) ? 'application/pdf' : /\.png$/i.test(path) ? 'image/png' : /\.jpe?g$/i.test(path) ? 'image/jpeg' : /\.svg$/i.test(path) ? 'image/svg+xml' : /\.html?$/i.test(path) ? 'text/html' : /\.pptx$/i.test(path) ? 'application/vnd.openxmlformats-officedocument.presentationml.presentation' : /\.docx$/i.test(path) ? 'application/vnd.openxmlformats-officedocument.wordprocessingml.document' : 'application/octet-stream'
async function validate(artifact: WorkbenchArtifact, signal?: AbortSignal) {
  if (artifact.eventSeq === undefined || artifact.index === undefined) throw new Error('缺少文件交付坐标，不能读取文件')
  const ctx = await getNativeContext()
  const child = ctx.sessions.subagentAddress(artifact.sessionId)
  const address = child ? { kind: 'subagent', ...child } : { kind: 'session', sessionId: artifact.sessionId }
  const page = unwrap<any>(await ctx.remote.session.events({ address, throughSeq: artifact.eventSeq, maxMessages: 1 }, signal))
  const event = page.records.find((r: any) => r.event.seq === artifact.eventSeq)?.event
  if (event?.type !== 'deliverables/presented' || event.data.files[artifact.index]?.path !== artifact.path) throw new Error('文件交付记录已失效')
  return ctx
}
export async function readWorkbenchArtifact(artifact: WorkbenchArtifact, signal?: AbortSignal): Promise<{ blob: Blob; mimeType: string; version?: string }> {
  const ctx = await validate(artifact, signal)
  const value = unwrap<any>(await ctx.remote.workspaceFiles.readBytes(artifact.sessionId, artifact.path, {}, signal))
  const mimeType = artifact.mimeType || mime(artifact.path)
  return { blob: new Blob([new Uint8Array(value.data)], { type: mimeType }), mimeType, version: value.version }
}
export async function renderWorkbenchOffice(artifact: WorkbenchArtifact, signal?: AbortSignal, expectedVersion?: string): Promise<{ blob: Blob; mimeType: string }> {
  const ctx = await validate(artifact, signal)
  const before = unwrap<any>(await ctx.remote.workspaceFiles.stat(artifact.sessionId, artifact.path, signal))
  if (expectedVersion && before.version !== expectedVersion) throw new Error('文件已更新，请重新读取后预览')
  const value = unwrap<any>(await ctx.remote.officeKit.render(artifact.sessionId, artifact.path, 'foreground', signal))
  const after = unwrap<any>(await ctx.remote.workspaceFiles.stat(artifact.sessionId, artifact.path, signal))
  if (before.version !== after.version) throw new Error('文件在预览期间已更新，请重新读取')
  return { blob: new Blob([new Uint8Array(value.data)], { type: 'application/pdf' }), mimeType: 'application/pdf' }
}
export async function openWorkbenchArtifact(artifact: WorkbenchArtifact): Promise<void> {
  await validate(artifact)
  const query = new URLSearchParams({ sessionId: artifact.sessionId, seq: String(artifact.eventSeq), index: String(artifact.index) })
  const response = await fetch(nativeUrl(`api/present.open?${query}`), { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ action: 'open' }) })
  if (!response.ok) throw new Error('当前设备无法打开该文件，请下载后查看')
}
