export interface TopicDraftImportSource {
  document_id: string
  span_id: string
  version_id: string
  offset?: number
  length?: number
  quote?: string
  quote_start?: string
  quote_end?: string
}

export interface TopicDraftImportLink {
  target_page_id?: string
  target_title?: string
  reason?: string
}

export interface TopicDraftImport {
  title: string
  page_id?: string
  expected_revision_id?: string | null
  markdown: string
  sources: TopicDraftImportSource[]
  links?: TopicDraftImportLink[]
}

export interface TopicDraftBatchImport {
  overview?: string
  pages: TopicDraftImport[]
}

export type ParsedTopicImportPayload =
  | { kind: 'single'; draft: TopicDraftImport }
  | { kind: 'batch'; batch: TopicDraftBatchImport }

function validateDraftObject(value: unknown, label = '草稿'): TopicDraftImport {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error(`${label}必须是 JSON 对象`)
  const draft = value as Record<string, unknown>
  if (typeof draft.title !== 'string' || !draft.title.trim()) throw new Error(`${label}缺少标题`)
  if (typeof draft.markdown !== 'string' || !draft.markdown.trim() || draft.markdown.length > 12000) throw new Error(`${label}的 Markdown 正文必须为 1–12000 个字符`)
  if (!Array.isArray(draft.sources) || !draft.sources.length || draft.sources.length > 24) throw new Error(`${label}需要 1–24 项版本化来源`)
  let total = 0
  for (const source of draft.sources) {
    if (!source || typeof source !== 'object' || ['document_id', 'span_id', 'version_id'].some(key => typeof (source as Record<string, unknown>)[key] !== 'string' || !String((source as Record<string, unknown>)[key]).trim())) {
      throw new Error(`${label}每项来源需要 document_id、span_id 和 version_id`)
    }
    const item = source as Record<string, unknown>
    const hasQuote = typeof item.quote === 'string' && item.quote.trim().length > 0
    const hasAnchors = typeof item.quote_start === 'string' && item.quote_start.trim().length > 0
      && typeof item.quote_end === 'string' && item.quote_end.trim().length > 0
    if (hasQuote || hasAnchors) {
      total += hasQuote ? String(item.quote).length : (String(item.quote_start).length + String(item.quote_end).length)
    } else {
      if (!Number.isSafeInteger(item.length) || Number(item.length) <= 0 || (item.offset != null && (!Number.isSafeInteger(item.offset) || Number(item.offset) < 0))) {
        throw new Error(`${label}来源范围必须为有效整数或提供原文摘录 quote`)
      }
      total += Number(item.length)
    }
  }
  if (total > 20000) throw new Error(`${label}来源合计不能超过 20000 个字符`)
  if (draft.page_id != null && (typeof draft.page_id !== 'string' || !draft.page_id || typeof draft.expected_revision_id !== 'string' || !draft.expected_revision_id)) {
    throw new Error(`${label}修订已有主题时需提供 page_id 与 expected_revision_id`)
  }
  if (draft.links != null) {
    if (!Array.isArray(draft.links) || draft.links.length > 24) throw new Error(`${label}主题关联最多 24 条`)
    for (const link of draft.links) {
      if (!link || typeof link !== 'object') throw new Error(`${label}每条主题关联必须是对象`)
      const entry = link as Record<string, unknown>
      const hasTarget = (typeof entry.target_page_id === 'string' && entry.target_page_id.trim().length > 0)
        || (typeof entry.target_title === 'string' && entry.target_title.trim().length > 0)
      if (!hasTarget) throw new Error(`${label}每条主题关联需提供 target_title 或 target_page_id`)
    }
  }
  return draft as unknown as TopicDraftImport
}

export function parseTopicDraftImport(text: string): TopicDraftImport {
  return validateDraftObject(JSON.parse(text))
}

export function parseTopicImportPayload(text: string): ParsedTopicImportPayload {
  const value: unknown = JSON.parse(text)
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('导入内容必须是 JSON 对象')
  const obj = value as Record<string, unknown>
  if (Array.isArray(obj.pages)) {
    if (!obj.pages.length || obj.pages.length > 60) throw new Error('批量导入包需包含 1–60 篇主题草稿')
    const pages = obj.pages.map((item, idx) => validateDraftObject(item, `第 ${idx + 1} 篇草稿`))
    const overview = typeof obj.overview === 'string' && obj.overview.trim() ? obj.overview.trim() : undefined
    if (overview && overview.length > 8000) throw new Error('全书导览 overview 不能超过 8000 个字符')
    return { kind: 'batch', batch: overview ? { overview, pages } : { pages } }
  }
  return { kind: 'single', draft: validateDraftObject(obj) }
}
