/**
 * Lightweight CSS-only optical backdrop layer for floating & scroll-edge chrome.
 * Uses a single pointer-transparent span with zero runtime rasterization or
 * DOM observer overhead.
 */
const mounted = new WeakMap<HTMLElement, () => void>()

export function attachGlassLens(host: HTMLElement, _options: { mode?: 'auto' | 'css' } = {}) {
  mounted.get(host)?.()
  const doc = host.ownerDocument
  if (!doc?.defaultView) return () => {}

  const layer = doc.createElement('span')
  layer.className = 'glass-optics'
  layer.setAttribute('aria-hidden', 'true')
  layer.style.setProperty('pointer-events', 'none')
  host.prepend(layer)
  host.dataset.glassLens = 'css'

  let disposed = false
  const cleanup = () => {
    if (disposed) return
    disposed = true
    layer.remove()
    delete host.dataset.glassLens
    if (mounted.get(host) === cleanup) mounted.delete(host)
  }
  mounted.set(host, cleanup)
  return cleanup
}

export function detachGlassLens(host: HTMLElement) {
  mounted.get(host)?.()
}
