import { callTool } from '@/api'
import type { TopicBookBuildSummary, TopicPage } from '@/api/wikiTopics'
import type { ReaderBook, ToolEnvelope } from '@/api/reader'

export interface KnowledgeBaseSummary {
  id: string
  book_id: string
  book_name: string
  book_path: string
  book_kind: 'folder' | 'pdf'
  book_description: string
  book_category: string
  source_available: boolean
  lifecycle: 'uninitialized' | 'active' | 'paused' | 'archived'
  sync_state: 'clean' | 'outdated' | 'scanning' | 'extracting' | 'ingesting' | 'failed'
  compile_mode: 'chapter' | 'smart'
  compile_state: 'not_started' | 'outdated' | 'compiling' | 'ready' | 'failed'
  compile_phase: string
  compile_message: string | null
  compile_current_batch: number
  compile_total_batches: number
  compile_active_run_id: string | null
  compile_change_set_id: string | null
  compile_started_at: string | null
  compile_heartbeat_at: string | null
  compile_cancel_requested: boolean
  compile_error?: string | null
  health_state: 'healthy' | 'warning' | 'needs_review'
  last_error?: string | null
  last_synced_at?: string | null
  last_scanned_at?: string | null
  last_compiled_at?: string | null
  compile_processed_sources: number
  compile_total_sources: number
  pending_review_count: number
  source_count: number
  entry_count: number
  claim_count: number
  task_count: number
}

export interface BookKnowledgeCard {
  book: ReaderBook
  knowledge_base?: KnowledgeBaseSummary | null
  topic_build?: TopicBookBuildSummary
  topic_draft_count: number
}

export interface SyncKnowledgeBaseResult {
  knowledge_base: KnowledgeBaseSummary
  scanned_sources: number
  indexed_entries: number
  requires_harness: boolean
  message: string
}

export interface KnowledgeEntrySummary {
  id: string
  knowledge_base_id: string
  entry_type: string
  slug: string
  title: string
  summary: string
  status: string
  confidence?: number | null
  source_path?: string | null
  updated_at: string
}

export interface KnowledgeCitation {
  id: string
  source_path: string
  heading?: string | null
  line_start?: number | null
  line_end?: number | null
  quote_text?: string | null
}

export interface KnowledgeClaimSummary {
  id: string
  predicate: string
  object_text?: string | null
  claim_text: string
  confidence?: number | null
  verification_status: string
  citation_count: number
}

export interface KnowledgeRelationSummary {
  id: string
  direction: 'incoming' | 'outgoing'
  relation_type: string
  related_entry_id: string
  related_entry_title: string
  strength?: number | null
  evidence: string
}

export interface KnowledgeEntryVersionSummary {
  revision: number
  title: string
  summary: string
  status: string
  created_at: string
}

export interface KnowledgeEntryDetail extends KnowledgeEntrySummary {
  content_md: string
  aliases: string[]
  edit_policy: string
  revision: number
  citations: KnowledgeCitation[]
  claims: KnowledgeClaimSummary[]
  relations: KnowledgeRelationSummary[]
  versions: KnowledgeEntryVersionSummary[]
  source_impact_count?: number
  source_impacts?: KnowledgeSourceImpact[]
}

export interface KnowledgeSourceImpact {
  source_document_id: string
  source_path: string
  previous_version_id: string
  current_version_id: string | null
  reason: 'source_changed' | 'source_missing' | 'source_reindexed'
  affected_via_entry_id: string | null
  affected_via_entry_title: string | null
  detected_at: string
}

export interface KnowledgeEntryPage {
  entries: KnowledgeEntrySummary[]
  offset: number
  limit: number
  total: number
  has_more: boolean
}

export interface KnowledgeTaskExecution {
  task: KnowledgeTask
  run_id: string
  report_verified: boolean
  evidence: KnowledgeEntrySummary[]
  artifacts: KnowledgeArtifact[]
}

export interface KnowledgeArtifact {
  id: string
  knowledge_base_id: string
  knowledge_task_id?: string | null
  agent_run_id?: string | null
  skill_id?: string | null
  artifact_type: 'pptx' | 'pdf' | 'image' | 'report'
  title: string
  relative_path: string
  mime_type: string
  content_hash: string
  size_bytes: number
  validation_state: 'pending' | 'valid' | 'warning' | 'invalid'
  validation_message: string
  validation_details: Record<string, unknown>
  created_at: string
}

export interface HistoricalCitationPreview {
  run_id: string
  citation_index: number
  kind: 'entry' | 'source_span' | 'external'
  object_id: string
  version_id: string
  entry: KnowledgeEntrySummary
  content_md: string
  citations: KnowledgeCitation[]
  historical: boolean
  read_ranges: Array<{ offset_chars: number; returned_chars: number }>
}

export function listBookKnowledgeBases() {
  return callTool('list_book_knowledge_bases') as unknown as Promise<
    ToolEnvelope<{ items: BookKnowledgeCard[] }>
  >
}

export function initializeBookKnowledgeBase(bookId: string, sync = true) {
  return callTool('initialize_book_knowledge_base', {
    book_id: bookId,
    sync,
  }) as unknown as Promise<ToolEnvelope<SyncKnowledgeBaseResult>>
}

export function syncBookKnowledgeBase(knowledgeBaseId: string) {
  return callTool('sync_book_knowledge_base', {
    knowledge_base_id: knowledgeBaseId,
  }) as unknown as Promise<ToolEnvelope<SyncKnowledgeBaseResult>>
}

export function getBookKnowledgeBase(knowledgeBaseId: string) {
  return callTool('get_book_knowledge_base', {
    knowledge_base_id: knowledgeBaseId,
  }) as unknown as Promise<ToolEnvelope<KnowledgeBaseSummary>>
}

export function setBookKnowledgeBaseLifecycle(
  knowledgeBaseId: string,
  lifecycle: 'active' | 'paused' | 'archived',
) {
  return callTool('set_book_knowledge_base_lifecycle', {
    knowledge_base_id: knowledgeBaseId,
    lifecycle,
  }) as unknown as Promise<ToolEnvelope<KnowledgeBaseSummary>>
}

export function deleteBookKnowledgeBase(knowledgeBaseId: string, confirmation: string) {
  return callTool('delete_book_knowledge_base', {
    knowledge_base_id: knowledgeBaseId,
    confirmation,
  }) as unknown as Promise<ToolEnvelope<{ deleted: boolean }>>
}

export function listKnowledgeEntries(
  knowledgeBaseId: string,
  options: { query?: string; entryType?: string; offset?: number; limit?: number; includeStale?: boolean } = {},
) {
  return callTool('list_knowledge_entries', {
    knowledge_base_id: knowledgeBaseId,
    ...(options.query ? { query: options.query } : {}),
    ...(options.entryType ? { entry_type: options.entryType } : {}),
    offset: options.offset ?? 0,
    limit: options.limit ?? 60,
    ...(options.includeStale ? { include_stale: true } : {}),
  }) as unknown as Promise<ToolEnvelope<KnowledgeEntryPage>>
}

export function getKnowledgeEntry(entryId: string) {
  return callTool('get_knowledge_entry', { entry_id: entryId }) as unknown as Promise<
    ToolEnvelope<KnowledgeEntryDetail>
  >
}

export function proposeReaderSelection(input: {
  knowledgeBaseId: string
  sourcePath: string
  selection: string
  title?: string
}) {
  return callTool('propose_reader_selection', {
    knowledge_base_id: input.knowledgeBaseId,
    source_path: input.sourcePath,
    selection: input.selection,
    ...(input.title ? { title: input.title } : {}),
  }) as unknown as Promise<ToolEnvelope<TopicPage>>
}

export function listKnowledgeTasks(knowledgeBaseId?: string) {
  return callTool('list_knowledge_tasks', {
    ...(knowledgeBaseId ? { knowledge_base_id: knowledgeBaseId } : {}),
  }) as unknown as Promise<ToolEnvelope<{ tasks: KnowledgeTask[] }>>
}

export function getKnowledgeTaskResult(taskId: string) {
  return callTool('get_knowledge_task_result', {
    task_id: taskId,
  }) as unknown as Promise<ToolEnvelope<KnowledgeTaskExecution>>
}

export function knowledgeArtifactDownloadUrl(artifactId: string) {
  return `/v1/knowledge/artifacts/${encodeURIComponent(artifactId)}`
}

export function getHistoricalCitation(runId: string, sourceIndex: number) {
  return callTool('get_agent_run_citation', {
    run_id: runId,
    source_index: sourceIndex,
  }) as unknown as Promise<ToolEnvelope<HistoricalCitationPreview>>
}


export interface KnowledgeTask {
  id: string
  knowledge_base_id: string
  book_name: string
  title: string
  description: string
  status: string
  result_summary: string
  updated_at: string
}
