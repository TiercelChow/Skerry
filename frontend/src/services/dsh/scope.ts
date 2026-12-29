export interface NativeWorkspace { workspaceId: string; path: string; sessionIds: string[] }
type WorkspaceFrame =
  | { type: 'baseline' | 'replace'; value: { items: NativeWorkspace[]; archivedSessionIds: string[] } }
  | { type: 'upsert'; workspace: NativeWorkspace }
  | { type: 'remove'; workspaceId: string }
  | { type: 'archived'; archivedSessionIds: string[] }
  | { type: 'pinned' | 'order' }

export function newSessionId() { return 'skerry-' + crypto.randomUUID() }
const ownedId = /^skerry-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/

/**
 * Normalize workspace paths across OSes: strips Windows `\\?\` verbatim prefixes
 * (and accidental leading `/C:/`), normalizes slashes, and standardizes Windows drive letters.
 */
export function normalizeWorkspacePath(input: string): string {
  let value = input.trim()
  if (/^\\\\\?\\UNC\\/i.test(value)) {
    value = '\\\\' + value.slice(8)
  } else if (/^\\\\\?\\[a-z]:/i.test(value)) {
    value = value.slice(4)
  } else if (/^\/[a-z]:[\\/]/i.test(value)) {
    value = value.slice(1)
  }
  if (/^[a-z]:/i.test(value)) {
    const normalized = value.replace(/\//g, '\\').replace(/\\+$/, '')
    const drive = normalized.slice(0, 2).toUpperCase()
    const rest = normalized.slice(2)
    return rest ? drive + rest : drive + '\\'
  }
  if (value.startsWith('\\\\')) {
    return value.replace(/\//g, '\\').replace(/\\+$/, '')
  }
  return value.length > 1 ? value.replace(/\/+$/, '') : value
}

export function sameWorkspacePath(a: string, b: string): boolean {
  const left = normalizeWorkspacePath(a)
  const right = normalizeWorkspacePath(b)
  if (/^[a-z]:\\/i.test(left) && /^[a-z]:\\/i.test(right)) {
    return left.toLowerCase() === right.toLowerCase()
  }
  return left === right
}

// dsh groups ordinary sessions by canonical cwd too. Membership alone would
// include sessions created directly in dsh, even in our dedicated directory.
export class WorkbenchScope {
  readonly path: string
  workspaceId: string | null = null
  private members = new Set<string>()
  private archived = new Set<string>()
  constructor(path: string) { this.path = normalizeWorkspacePath(path) }

  private replace(workspace?: NativeWorkspace) {
    this.workspaceId = workspace?.workspaceId ?? null
    this.members = new Set(workspace?.sessionIds.filter(id => ownedId.test(id)))
  }

  accept(frame: WorkspaceFrame) {
    switch (frame.type) {
      case 'baseline':
      case 'replace':
        this.archived = new Set(frame.value.archivedSessionIds)
        this.replace(frame.value.items.find(w => sameWorkspacePath(w.path, this.path)))
        break
      case 'upsert':
        if (sameWorkspacePath(frame.workspace.path, this.path)) this.replace(frame.workspace)
        break
      case 'remove':
        if (frame.workspaceId === this.workspaceId) this.replace()
        break
      case 'archived':
        this.archived = new Set(frame.archivedSessionIds)
    }
  }

  owns(id: string) { return this.members.has(id) && !this.archived.has(id) }

  // Child sessions can supply questions and approvals, never standalone history.
  includes(id: string, catalog: Record<string, { parentId?: string; origin?: string }>) {
    const seen = new Set<string>()
    while (catalog[id]?.origin === 'subagent') {
      const parent = catalog[id].parentId
      if (!parent || seen.has(id) || this.archived.has(id)) return false
      seen.add(id)
      id = parent
    }
    return this.owns(id)
  }
}
