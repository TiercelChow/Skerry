import type { WorkbenchArtifact, WorkbenchCitation } from '../../services/dsh/types.ts'

/** Only known local reading surfaces can be opened by generated prose. */
export function safeWorkbenchHref(value: string | undefined, origin: string): string | null {
  if (!value) return null
  if (value.startsWith('#')) return value
  try {
    const url = new URL(value, origin)
    if (url.origin !== origin || !['http:', 'https:'].includes(url.protocol) || url.username || url.password) return null
    if ([...url.searchParams.keys()].some(key => /^(?:token|authorization|api[-_]?key|password|access[-_]?token)$/i.test(key))) return null
    const allowed = url.pathname === '/reader' || url.pathname === '/knowledge/wiki'
      || url.pathname.startsWith('/dsh/api/') || url.pathname.startsWith('/v1/knowledge/artifacts/')
    return allowed ? `${url.pathname}${url.search}${url.hash}` : null
  } catch { return null }
}

/** Numbered references are clickable only when the record names that exact marker. */
export function citationMarkerMap(citations: readonly WorkbenchCitation[]) {
  const result = new Map<string, WorkbenchCitation>()
  const ambiguous = new Set<string>()
  for (const citation of citations) {
    for (const candidate of [citation.id, citation.label]) {
      const marker = /^\[?(S[1-9]\d*)\]?$/.exec(candidate)?.[1]
      if (!marker || ambiguous.has(marker)) continue
      const previous = result.get(marker)
      if (previous && previous !== citation) { result.delete(marker); ambiguous.add(marker) }
      else result.set(marker, citation)
    }
  }
  return result
}

export function resolveRecordedLink(
  href: string, citations: readonly WorkbenchCitation[], artifacts: readonly WorkbenchArtifact[],
): { kind: 'citation'; value: WorkbenchCitation } | { kind: 'artifact'; value: WorkbenchArtifact } | null {
  let decoded = href
  try { decoded = decodeURI(href) } catch { /* Malformed URLs never gain an alternative target. */ }
  const exact = (target: string | undefined) => Boolean(target && (href === target || decoded === target))
  const citation = citations.find(value => exact(value.href))
  if (citation) return { kind: 'citation', value: citation }
  const artifact = artifacts.find(value => exact(value.path) || exact(value.url) || exact(value.downloadUrl))
  return artifact ? { kind: 'artifact', value: artifact } : null
}

export type ArtifactPreviewKind = 'markdown' | 'html' | 'text' | 'image' | 'pdf' | 'presentation' | 'unsupported'
export function artifactPreviewKind(path: string, mimeType = ''): ArtifactPreviewKind {
  const mime = mimeType.split(';')[0].trim().toLowerCase()
  const extension = /\.([^.\\/]+)$/.exec(path)?.[1].toLowerCase() ?? ''
  if (mime === 'image/svg+xml' || extension === 'svg') return 'unsupported'
  if (mime === 'application/pdf' || extension === 'pdf') return 'pdf'
  if (['ppt', 'pptx', 'odp'].includes(extension) || /presentation|powerpoint/.test(mime)) return 'presentation'
  if (['md', 'markdown', 'mdown'].includes(extension) || mime === 'text/markdown') return 'markdown'
  if (['htm', 'html'].includes(extension) || mime === 'text/html') return 'html'
  if (/^image\/(?:png|jpe?g|webp|gif|bmp|avif)$/.test(mime) || ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'avif'].includes(extension)) return 'image'
  if (mime.startsWith('text/') || ['application/json', 'application/yaml', 'application/xml'].includes(mime)
    || ['txt', 'json', 'jsonl', 'yaml', 'yml', 'toml', 'xml', 'csv', 'tsv', 'log', 'rs', 'py', 'js', 'ts', 'css', 'sh'].includes(extension)) return 'text'
  return 'unsupported'
}

/** Bound diagnostics without cutting a UTF-16 surrogate pair or claiming a full result. */
export function formatToolValue(value: unknown, limit = 48_000): { text: string; truncated: boolean } {
  if (value === undefined || value === null) return { text: '', truncated: false }
  let text: string
  try { text = typeof value === 'string' ? value : JSON.stringify(value, null, 2) ?? String(value) }
  catch { text = '此结构化内容无法展开显示。' }
  if (text.length <= limit) return { text, truncated: false }
  let end = limit
  if (end > 0 && /[\uD800-\uDBFF]/.test(text[end - 1])) end -= 1
  return { text: text.slice(0, end), truncated: true }
}

/** Context notices explain execution state; the main conversation stays focused on readable answers. */
export function workbenchNoticeHeading(text: string): string {
  const first = text.split(/\r?\n/).map(line => line.trim()).find(Boolean) || ''
  const nativeKind = first.match(/^上下文\s*·\s*(.+)$/)?.[1]
  const nativeLabels: Record<string, string> = { 'time-context': '时间信息', 'runtime-context': '运行环境', 'agent-instructions': '工作区指引', 'skill-catalog': '可用技能', 'skill-invocation': '技能指引' }
  if (nativeKind && nativeLabels[nativeKind]) return `上下文 · ${nativeLabels[nativeKind]}`
  if (/time[-_ ]context|<current_date>|current (?:date|time)|<timezone>/i.test(text.slice(0, 1200))) return '上下文 · 时间信息'
  if (/environment[-_ ]context|<cwd>|working directory|运行环境/i.test(text.slice(0, 1200))) return '上下文 · 运行环境'
  if (/\bcompact(?:ion|ed|ing)?\b|上下文.{0,8}压缩/i.test(text.slice(0, 1200))) return '上下文压缩说明'
  const title = first.replace(/^上下文\s*·\s*/, '').replace(/^#{1,6}\s*/, '').replace(/^<[^>]+>$/, '').replace(/\s+/g, ' ')
  return title ? `上下文 · ${title.length > 72 ? `${title.slice(0, 72)}…` : title}` : '上下文记录'
}

/** Attachment cards show recorded metadata without guessing an accessible file endpoint. */
export function formatAttachmentSize(bytes: number | undefined): string {
  if (bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return ''
  if (bytes < 1024) return `${Math.floor(bytes)} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1 }
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1).replace(/\.0$/, '')} ${units[unit]}`
}

export function citationCaption(source: WorkbenchCitation) {
  const file = source.path?.split(/[\\/]/).pop()
  const title = file && /^\[?S[1-9]\d*\]?$/.test(source.label) ? source.label + ' · ' + file : source.label
  if (source.lineStart === undefined) return title
  const range = source.lineEnd && source.lineEnd > source.lineStart
    ? source.lineStart + '–' + source.lineEnd : String(source.lineStart)
  return title + ' · ' + range + ' 行'
}
