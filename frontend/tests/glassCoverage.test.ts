import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

const source = (file: string) => readFile(new URL(`../src/${file}`, import.meta.url), 'utf8')

test('home summary, information panels and system card use the solid card material', async () => {
  const home = await source('views/Home.vue')
  const panel = await source('components/home/HomePanel.vue')
  assert.match(home, /class="now-focus glass-surface"[^>]*data-glass="card"/)
  assert.match(home, /class="signal-pill glass-surface"[^>]*data-glass="card"/)
  assert.match(home, /class="home-system glass-surface"[^>]*data-glass="card"/)
  assert.match(panel, /class="home-panel glass-surface"[^>]*data-glass="card"/)
  assert.doesNotMatch(panel, /v-glass-lens/)
})

test('all Reader and Task searches use unified search surface styling', async () => {
  const reader = await source('views/Reader.vue')
  const tasks = await source('views/Tasks.vue')
  assert.equal((reader.match(/data-glass="search"/g) || []).length, 3)
  assert.equal((tasks.match(/class="task-search glass-surface"[^>]*data-glass="search"/g) || []).length, 2)
})

test('select triggers and teleported dropdowns share clean frosted overlay styling', async () => {
  const [materials, controls] = await Promise.all([source('styles/materials.css'), source('styles/controls.css')])
  assert.match(materials, /\.el-popper:has\(\.el-select-dropdown\)/)
  assert.match(controls, /\.el-popper:has\(\.el-select-dropdown\) \.el-select-dropdown__item\.is-selected/)
})

test('material fills become opaque under reduced transparency and forced colors without observers', async () => {
  const css = await source('styles/materials.css')
  for (const signal of ['@supports not', '@media (prefers-reduced-transparency: reduce)', '@media (forced-colors: active)']) {
    const block = css.slice(css.indexOf(signal))
    for (const token of ['glass-floating-fill', 'glass-panel-fill', 'glass-structural-fill']) {
      assert.match(block, new RegExp(`--${token}:\\s*(?:var\\(--glass-solid\\)|Canvas)`), signal)
    }
  }
  assert.doesNotMatch(await source('utils/glassOptics.ts'), /addEventListener\(['"]scroll|requestAnimationFrame|cloneNode|ResizeObserver/)
})

test('heavy workbench view and Element Plus CSS are split out of the initial boot path', async () => {
  const [app, main] = await Promise.all([source('App.vue'), source('main.ts')])
  assert.match(app, /defineAsyncComponent\(\(\) => import\('\.\/views\/knowledge\/KnowledgeAgent\.vue'\)\)/)
  assert.doesNotMatch(main, /element-plus\/dist\/index\.css/)
  assert.match(main, /styles\/element-base\.css/)
})
