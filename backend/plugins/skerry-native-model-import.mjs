// One-time configuration import through dsh's native Settings/Credentials services.
// This plugin never observes sessions, submits prompts, or selects a model for a user.
import { readFile, writeFile, rename, unlink } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'

export const name = 'skerry-native-model-import'
export const inject = ['settings', 'credentials', 'llm']

async function exists(path) {
  try { await readFile(path); return true } catch (error) { if (error.code === 'ENOENT') return false; throw error }
}

export async function importNativeModels(ctx, config) {
  if (await exists(config.completed)) return
  const input = JSON.parse(await readFile(config.source, 'utf8'))
  const imported = [], preserved = [], skipped = [...input.skipped], warnings = [...(input.warnings ?? [])]
  for (const item of input.providers) {
    const descriptor = ctx.settings.describe().find(entry => entry.ns === 'llm-pi-ai')
    if (!descriptor) throw new Error('Native llm-pi-ai settings are unavailable; no provider was replaced')
    if (descriptor.value?.providers?.[item.id]) { preserved.push(item.id); continue }
    if (item.secret) {
      const credential = await ctx.credentials.describe(item.profile.apiKeyEnv)
      if (!credential.configured) await ctx.credentials.set(item.profile.apiKeyEnv, item.secret)
    }
    await ctx.settings.mutate('llm-pi-ai', [{ op: 'set', path: ['providers', item.id], value: item.profile }], descriptor.revision)
    imported.push(item.id)
  }
  const temporary = `${config.completed}.${randomUUID()}.tmp`
  await writeFile(temporary, JSON.stringify({ imported, preserved, skipped, warnings, completed_at: new Date().toISOString() }), { mode: 0o600 })
  await rename(temporary, config.completed)
  await unlink(config.source)
}


// The native Settings implementation uses this same post-settlement hook for
// legacy settings import. Awaiting mutate from plugin apply blocks the Loader
// that configEditor.edit itself waits for, so initialization must finish first.
export function apply(ctx, config) {
  let disposed = false
  ctx.effect(() => () => { disposed = true })
  void ctx.root.loader.await().then(async () => {
    if (disposed) return
    await importNativeModels(ctx, config)
    try { await unlink(`${config.completed}.failed.json`) } catch (error) { if (error.code !== 'ENOENT') throw error }
  }).catch(async error => {
    if (disposed) return
    // Never log a validation error verbatim: malformed local input could make
    // its diagnostic quote part of the credential payload.
    ctx.logger.error('Skerry model import failed; the private input was retained. Review native settings and restart to retry.')
    const temporary = `${config.completed}.${randomUUID()}.failed.tmp`
    const code = error?.code === 'SETTINGS_CONFLICT' ? 'SETTINGS_CONFLICT' : 'NATIVE_MODEL_IMPORT_FAILED'
    try {
      await writeFile(temporary, JSON.stringify({ code, failed_at: new Date().toISOString() }), { mode: 0o600 })
      await rename(temporary, `${config.completed}.failed.json`)
    } catch {
      ctx.logger.error('Skerry could not save model import status; inspect local file permissions.')
    }
  })
}
