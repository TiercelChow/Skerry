import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import { attachGlassLens, detachGlassLens } from '../src/utils/glassOptics.ts'

test('optical runtime stays lightweight CSS-only without canvas, SVG displacement, or observers', async () => {
  const source = await readFile(new URL('../src/utils/glassOptics.ts', import.meta.url), 'utf8')
  assert.doesNotMatch(source, /feDisplacementMap|toDataURL|createImageData|ResizeObserver|IntersectionObserver|MutationObserver|requestAnimationFrame|setInterval|cloneNode/)
  assert.match(source, /pointer-events/)
  assert.match(source, /aria-hidden/)
})

test('optical layers keep foreground unfiltered and respect accessibility preferences', async () => {
  const css = await readFile(new URL('../src/styles/materials.css', import.meta.url), 'utf8')
  assert.match(css, /\[data-glass-lens\]\s*\{[^}]+backdrop-filter:\s*none\s*!important/)
  assert.match(css, /\.glass-optics\s*\{[^}]+z-index:\s*-1;[^}]+pointer-events:\s*none/)
  assert.match(css, /prefers-reduced-transparency[\s\S]+?\.glass-optics\s*\{\s*display:\s*none/)
  assert.match(css, /forced-colors[\s\S]+?\.glass-optics\s*\{\s*display:\s*none/)
  assert.match(css, /is-fs-transitioning\s+\.glass-optics\s*\{\s*display:\s*none/)
  assert.doesNotMatch(css, /(?:^|[;\n])\s*filter:\s*url/)
})

test('fullscreen title optics follow the active article and are released on leave and unmount', async () => {
  const reader = await readFile(new URL('../src/views/Reader.vue', import.meta.url), 'utf8')
  assert.match(reader, /watch\(isFullscreen,\s*\(\) => syncTitleLens\(\)/)
  assert.match(reader, /function syncTitleLens[\s\S]+?attachGlassLens\(heading, \{ mode: 'css' \}\)/)
  assert.match(reader, /onContentAfterLeave[\s\S]+?detachGlassLens\(heading\)/)
  assert.match(reader, /onBeforeUnmount\(\(\) => \{[^}]+titleLensCleanup\?\.\(\)/)
})

test('CSS optical layer attaches singularly and cleans up idempotently', () => {
  class Node {
    className = ''
    dataset: Record<string, string> = {}
    attrs = new Map<string, string>()
    properties = new Map<string, string>()
    children: Node[] = []
    parent?: Node
    ownerDocument: unknown
    style = { setProperty: (name: string, value: string) => this.properties.set(name, value) }
    setAttribute(name: string, value: string) { this.attrs.set(name, value) }
    prepend(node: Node) { node.parent = this; this.children.unshift(node) }
    remove() { if (this.parent) this.parent.children = this.parent.children.filter(node => node !== this) }
  }
  const doc = { createElement: () => new Node(), defaultView: {} }
  const host = new Node()
  host.ownerDocument = doc

  const cleanup1 = attachGlassLens(host as unknown as HTMLElement)
  assert.equal(host.dataset.glassLens, 'css')
  assert.equal(host.children.length, 1)
  assert.equal(host.children[0].className, 'glass-optics')

  // Re-attaching replaces cleanly without duplicating layers
  attachGlassLens(host as unknown as HTMLElement)
  assert.equal(host.children.length, 1)
  cleanup1()
  assert.equal(host.children.length, 1, 'stale disposer cannot remove replacement')

  detachGlassLens(host as unknown as HTMLElement)
  assert.equal(host.children.length, 0)
  assert.equal(host.dataset.glassLens, undefined)
})
