import assert from 'node:assert/strict'
import { readFile, readdir } from 'node:fs/promises'
import test from 'node:test'

const source = (path: string) => readFile(new URL(`../src/${path}`, import.meta.url), 'utf8')

test('one material entry owns all three themes and restrained Apple-native surface weights', async () => {
  const [css, app] = await Promise.all([source('styles/materials.css'), source('App.vue')])
  assert.match(app, /<style src="\.\/styles\/materials\.css"><\/style>/)
  for (const theme of ['light', 'dark', 'eye-care']) {
    const block = css.match(new RegExp(`:root\\[data-theme="${theme}"\\]\\s*\\{([^}]+)\\}`))?.[1] || ''
    for (const token of ['floating-fill', 'panel-fill', 'content-fill', 'solid', 'rim-light', 'rim-shadow']) {
      assert.match(block, new RegExp(`--glass-${token}:`), `${theme}: ${token}`)
    }
  }
  assert.match(css, /--glass-floating-filter:\s*blur\(12px\)/)
  assert.match(css, /--glass-panel-filter:\s*blur\(20px\)/)
  assert.match(css, /--glass-content-filter:\s*blur\(10px\)/)
  assert.match(css, /--bg-primary:\s*var\(--glass-solid\)/)
  assert.doesNotMatch(css, /feDisplacementMap|@keyframes|will-change|transition:\s*all/)
})

test('content cards use luminous satin glass while nested elements never stack a second backdrop filter', async () => {
  const css = await source('styles/materials.css')
  for (const consumer of ['.dock-glass', '.reader-mobile-toolbar', '.fs-fab', '.chat-composer', '.sidebar', '.knowledge-modal-card', '.system-select-popper', '.el-dialog']) {
    assert.ok(css.includes(consumer), `${consumer} participates in shared materials`)
  }
  assert.match(css, /\[data-glass="card"\][\s\S]+?--material-filter:\s*var\(--glass-content-filter\)/)
  assert.match(css, /\[data-glass="floating"\][\s\S]+?backdrop-filter:\s*var\(--material-filter\)/)
  assert.match(css, /\[data-glass="panel"\][\s\S]+?backdrop-filter:\s*var\(--material-filter\)\s*!important/)
})

test('transparency, contrast, forced colors and unsupported filters have opaque fallbacks', async () => {
  const css = await source('styles/materials.css')
  assert.match(css, /@supports not \(\(backdrop-filter:/)
  assert.match(css, /@media \(prefers-reduced-transparency:\s*reduce\), \(prefers-contrast:\s*more\)/)
  assert.match(css, /--glass-floating-fill:\s*var\(--glass-solid\)/)
  assert.match(css, /--glass-floating-filter:\s*none/)
  assert.match(css, /@media \(forced-colors:\s*active\)/)
})

test('reader title shares scroll-edge optics and preserves its transition-time flattening', async () => {
  const reader = await source('views/Reader.vue')
  assert.match(reader, /heading\.setAttribute\('data-glass', 'scroll-edge'\)/)
  assert.match(reader, /attachGlassLens\(heading, \{ mode: 'css' \}\)/)
  assert.match(reader, /\.reader-page\.is-fs-transitioning[\s\S]+?backdrop-filter:\s*none\s*!important/)
})

test('app and fullscreen reading have a uniform backdrop without light pools or grain', async () => {
  for (const file of ['App.vue', 'views/Reader.vue']) {
    const text = await source(file)
    assert.doesNotMatch(text, /radial-gradient|ambient-bg|bg-grain|--orb-opacity/, `${file}: no independent ambient lighting`)
  }
})

test('every component filter consumes a semantic material token instead of a local blur recipe', async () => {
  const root = new URL('../src/', import.meta.url)
  for (const file of [...await readdir(root, { recursive: true }), '../index.html']) {
    if (!/\.(vue|css|html)$/.test(file) || file === 'styles/materials.css') continue
    const text = await source(file)
    for (const match of text.matchAll(/(?:-webkit-)?backdrop-filter:\s*([^;\n}]+)/g)) {
      assert.match(match[1], /^(?:none|var\(--glass-(?:floating|panel|structural|content|control|scrim)-filter\))(?:\s*!important)?$/, `${file}: ${match[0]}`)
    }
  }
})

test('primary actions use clear accent hierarchy without filtering every button', async () => {
  const css = await source('styles/materials.css')
  assert.match(css, /--glass-action-fill:\s*var\(--accent\)/)
  assert.match(css, /--glass-action-label:\s*var\(--accent-contrast\)/)
  for (const selector of ['.el-button--primary', 'button.primary', '.page-create', '.mobile-compose-action', '.mobile-create-task']) {
    assert.ok(css.includes(selector), `${selector}: primary action coverage`)
  }
  assert.match(css, /\.el-button--danger/)
})

test('media inspection keeps its canvas unfiltered and its controls legible in every theme', async () => {
  const [css, viewer] = await Promise.all([source('styles/materials.css'), source('components/reader/MermaidViewer.vue')])
  assert.match(viewer, /\.mermaid-viewer\s*\{[^}]+background:\s*var\(--bg-base\);[^}]+backdrop-filter:\s*var\(--glass-content-filter\)/)
  for (const selector of ['.viewer-close', '.viewer-nav', '.viewer-zoom-btn', '.viewer-counter']) assert.ok(css.includes(selector))
  assert.match(css, /--glass-media-fill:/)
  assert.match(css, /--glass-media-label:/)
})

test('native Skill file controls preserve state and fit their container', async () => {
  const settings = await source('views/knowledge/WikiSettings.vue')
  assert.match(settings, /:aria-pressed="detail\?\.skill.slug === skill.slug"/)
  assert.match(settings, /:disabled="skillBusy \|\| dirty"/)
  assert.match(settings, /minmax\(0, 1fr\)/)
})

test('file uploads expose styled triggers rather than unstyled native file buttons', async () => {
  const settings = await source('views/knowledge/WikiSettings.vue')
  for (const ref of ['importInput']) {
    const input = settings.match(new RegExp(`<input ref="${ref}"[^>]+>`))?.[0] || ''
    assert.match(input, /\s+hidden(?:\s|\/?>)/, `${ref}: native picker is hidden`)
    assert.match(settings, new RegExp(`<(?:el-button|UiAction)[^>]*@click="${ref}\\?\\.click\\(\\)"`), `${ref}: system styled trigger remains available`)
  }
})
