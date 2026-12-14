import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import { attachGlassLens, detachGlassLens } from '../src/utils/glassOptics.ts'

const source = (path: string) => readFile(new URL(`../src/${path}`, import.meta.url), 'utf8')

test('top chrome uses an open scroll edge rather than a closed glass rim', async () => {
  const [app, reader, main] = await Promise.all([source('App.vue'), source('views/Reader.vue'), source('main.ts')])
  assert.match(app, /v-glass-lens="'css'"[^>]+class="mobile-global-header"[^>]+data-glass="scroll-edge"/)
  assert.match(reader, /v-glass-lens="'css'"[^>]+class="reader-topbar glass-surface"[^>]+data-glass="scroll-edge"/)
  assert.match(reader, /heading\.setAttribute\('data-glass', 'scroll-edge'\)/)
  assert.match(reader, /attachGlassLens\(heading, \{ mode: 'css' \}\)/)
  assert.match(reader, /heading\.removeAttribute\('data-glass'\)/)
  assert.doesNotMatch(reader.match(/function syncTitleLens[\s\S]+?watch\(isFullscreen/)?.[0] || '', /data-glass-rim/)
  assert.match(main, /binding\.value === 'css'/)
})

test('scroll edge fades only its extended background plane and has no divider', async () => {
  const css = await source('styles/materials.css')
  const host = css.match(/:root\[data-theme\] \[data-glass="scroll-edge"\]\s*\{([^}]+)\}/)?.[1] || ''
  for (const contract of [/background:\s*none\s*!important/, /border:\s*0\s*!important/, /box-shadow:\s*none\s*!important/, /backdrop-filter:\s*none\s*!important/, /overflow:\s*visible/]) assert.match(host, contract)
  const plane = css.match(/\[data-glass="scroll-edge"\] > \.glass-optics\s*\{([^}]+)\}/)?.[1] || ''
  assert.match(plane, /bottom:\s*calc\(var\(--glass-scroll-edge-fade\) \* -1\)/)
  assert.match(plane, /mask-image:\s*linear-gradient\(to bottom/)
  assert.match(plane, /transparent 100%/)
  assert.match(plane, /border-radius:\s*0/)
  assert.match(css, /\.reader-topbar\[data-glass="scroll-edge"\]\s*\{[^}]+z-index:\s*2/)
  assert.match(css, /prefers-reduced-transparency[\s\S]+?\[data-glass="scroll-edge"\][^}]+background:\s*var\(--glass-solid\)/)
  assert.match(css, /forced-colors[\s\S]+?\[data-glass="scroll-edge"\][^}]+background:\s*Canvas/)
})

test('CSS scroll chrome requires no geometry maps, observers or preference listeners', () => {
  class Layer {
    className = ''
    parent?: Layer
    children: Layer[] = []
    dataset: Record<string, string> = {}
    style = { setProperty() {} }
    setAttribute() {}
    prepend(child: Layer) { child.parent = this; this.children.unshift(child) }
    remove() { if (this.parent) this.parent.children = this.parent.children.filter(child => child !== this) }
    ownerDocument = { defaultView: {}, createElement: () => new Layer() }
  }
  const host = new Layer()
  const cleanup = attachGlassLens(host as unknown as HTMLElement, { mode: 'css' })
  assert.equal(host.dataset.glassLens, 'css')
  assert.equal(host.children.length, 1)
  assert.equal(host.children[0].className, 'glass-optics')
  attachGlassLens(host as unknown as HTMLElement, { mode: 'css' })
  assert.equal(host.children.length, 1, 'replacement stays singular')
  cleanup()
  assert.equal(host.children.length, 1, 'stale disposer cannot remove the replacement')
  detachGlassLens(host as unknown as HTMLElement)
  assert.equal(host.children.length, 0)
  assert.equal(host.dataset.glassLens, undefined)
})

test('bottom scroll chrome mirrors only the background fade and task headers share the home reveal', async () => {
  const css = await source('styles/materials.css')
  const plane = css.match(/\[data-glass="scroll-edge"\]\[data-glass-edge="bottom"\] > \.glass-optics\s*\{([^}]+)\}/)?.[1] || ''
  assert.match(plane, /top:\s*calc\(var\(--glass-scroll-edge-fade\) \* -1\)/)
  assert.match(plane, /bottom:\s*0/)
  assert.match(plane, /mask-image:\s*linear-gradient\(to top/)
  assert.match(css, /\.mobile-task-detail-nav\.header-scrolled\[data-glass="scroll-edge"\] > \.glass-optics\s*\{\s*opacity:\s*1/)
})
