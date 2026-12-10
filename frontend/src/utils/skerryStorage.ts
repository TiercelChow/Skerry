import { mergeProgressStates, parseProgressMap, serializeProgressMap, type BookProgressState } from './readerProgress.ts'

export const READER_PROGRESS_KEY = 'skerry:reader-progress'
const CUTOVER_KEY = 'skerry:reader-storage-v1'
type ReaderStorage = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

/** One-time transfer; after success all reads and writes use Skerry keys only. */
export function loadSkerryReaderProgress(storage: ReaderStorage): Record<string, BookProgressState> {
  const current = parseProgressMap(storage.getItem(READER_PROGRESS_KEY))
  if (storage.getItem(CUTOVER_KEY) === 'done') return current
  const retiredKey = 'obsidian-brain:reader-progress'
  const merged = { ...current }
  try {
    const raw = storage.getItem(retiredKey)
    if (raw) {
      const old = JSON.parse(raw)
      if (!old || typeof old !== 'object' || Array.isArray(old)) throw new Error('阅读缓存格式无效')
      for (const [id, value] of Object.entries(old)) {
        const state = value as BookProgressState
        if (!state || typeof state.lastFile !== 'string' || !state.byFile || typeof state.byFile !== 'object' || Array.isArray(state.byFile)) throw new Error('阅读位置格式无效')
        merged[id] = mergeProgressStates(state, current[id] || null)!
      }
    }
    storage.setItem(READER_PROGRESS_KEY, serializeProgressMap(merged))
    const backup = storage.getItem(`${retiredKey}:legacy-backup`)
    if (backup && !storage.getItem(`${READER_PROGRESS_KEY}:recovery-backup`)) storage.setItem(`${READER_PROGRESS_KEY}:recovery-backup`, backup)
    storage.removeItem(retiredKey)
    storage.removeItem(`${retiredKey}:legacy-backup`)
    storage.setItem(CUTOVER_KEY, 'done')
  } catch (error) {
    // Keep the source until the new cache is durable; SQLite remains authoritative.
    console.warn('阅读缓存迁移未完成，已保留可恢复数据:', error)
  }
  return merged
}
