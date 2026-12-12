import type { WorkbenchState } from '../../services/dsh/types'

type ActivityState = Pick<WorkbenchState, 'connection' | 'running' | 'stopping' | 'interactions' | 'messages' | 'loadingHistory'>
export type Activity =
  | { phase: 'thinking' | 'stopping'; messageId?: never }
  | { phase: 'tool' | 'reply'; messageId: string }

// Show one live cue for the current turn. History can contain incomplete tools
// or partial text from older turns. Neither should drive the current animation.
export function currentActivity(state: ActivityState): Activity | null {
  if (state.connection !== 'ready' || !state.running || state.interactions.length) return null
  if (state.stopping) return { phase: 'stopping' }
  if (state.loadingHistory && !state.messages.length) return null
  for (let i = state.messages.length - 1; i >= 0; i--) {
    const row = state.messages[i]
    if (row.role === 'user') break
    if (row.error) return null
    if (row.role !== 'assistant') continue
    if (row.tools.some(tool => tool.status === 'running')) return { phase: 'tool', messageId: row.id }
    if (row.streaming && row.text) return { phase: 'reply', messageId: row.id }
    break
  }
  return { phase: 'thinking' }
}
