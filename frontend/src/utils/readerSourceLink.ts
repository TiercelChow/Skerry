/** Resolve current-book links only to files already listed for that book. */
export function resolveReaderSource(root: string, relative: string, files: string[]): string | null {
  const source = relative.replace(/\\/g, '/')
  if (!source || source.startsWith('/') || /^[a-z]:/i.test(source) || source.split('/').some(part => part === '..' || part === '.')) return null
  const target = `${root.replace(/\\/g, '/').replace(/\/+$/, '')}/${source}`
  return files.find(file => file.replace(/\\/g, '/') === target) ?? null
}
