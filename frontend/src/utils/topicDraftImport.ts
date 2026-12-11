export interface TopicDraftImport {
  title: string
  page_id?: string
  expected_revision_id?: string | null
  markdown: string
  sources: Array<{ document_id: string; span_id: string; version_id: string; offset?: number; length: number }>
}
export function parseTopicDraftImport(text: string): TopicDraftImport {
  const value: unknown = JSON.parse(text)
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('草稿必须是 JSON 对象')
  const draft = value as Record<string, unknown>
  if (typeof draft.title !== 'string' || !draft.title.trim()) throw new Error('草稿缺少标题')
  if (typeof draft.markdown !== 'string' || !draft.markdown.trim() || draft.markdown.length > 12000) throw new Error('Markdown 正文必须为 1–12000 个字符')
  if (!Array.isArray(draft.sources) || !draft.sources.length || draft.sources.length > 12) throw new Error('草稿需要 1–12 项版本化来源')
  let total = 0
  for (const source of draft.sources) {
    if (!source || typeof source !== 'object' || ['document_id', 'span_id', 'version_id'].some(key => typeof source[key] !== 'string' || !source[key].trim())) throw new Error('每项来源需要 document_id、span_id 和 version_id')
    if (!Number.isSafeInteger(source.length) || source.length <= 0 || (source.offset != null && (!Number.isSafeInteger(source.offset) || source.offset < 0))) throw new Error('来源范围必须为有效整数')
    total += source.length
  }
  if (total > 20000) throw new Error('来源合计不能超过 20000 个字符')
  if (draft.page_id != null && (typeof draft.page_id !== 'string' || !draft.page_id || typeof draft.expected_revision_id !== 'string' || !draft.expected_revision_id)) throw new Error('修订已有主题时需提供 page_id 与 expected_revision_id')
  return draft as unknown as TopicDraftImport
}
