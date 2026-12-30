import assert from 'node:assert/strict'
import { readFile, readdir } from 'node:fs/promises'
import test from 'node:test'
import { applyDisplayPlatform, detectDisplayPlatform } from '../src/utils/displayPlatform.ts'

const source = (path: string) => readFile(new URL(`../src/${path}`, import.meta.url), 'utf8')

test('detectDisplayPlatform distinguishes Windows, macOS, Linux, and unknown clients', () => {
  assert.equal(detectDisplayPlatform({ userAgentData: { platform: 'Windows' }, platform: 'Win32' }), 'windows')
  assert.equal(detectDisplayPlatform({ platform: 'Win32', userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' }), 'windows')
  assert.equal(detectDisplayPlatform({ userAgentData: { platform: 'macOS' }, platform: 'MacIntel' }), 'macos')
  assert.equal(detectDisplayPlatform({ platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' }), 'linux')
  assert.equal(detectDisplayPlatform({}), 'other')

  const attrs = new Map<string, string>()
  const platform = applyDisplayPlatform(
    { documentElement: { setAttribute: (k: string, v: string) => { attrs.set(k, v) } } as unknown as HTMLElement },
    { userAgentData: { platform: 'Windows' } },
  )
  assert.equal(platform, 'windows')
  assert.equal(attrs.get('data-os'), 'windows')
})

test('typography tokens provide proper Windows CJK/monospace stacks and large-screen scaling', async () => {
  const [tokens, app, main] = await Promise.all([
    source('styles/tokens.css'),
    source('App.vue'),
    source('main.ts'),
  ])
  assert.match(main, /applyDisplayPlatform\(document,\s*navigator\)/)
  assert.match(tokens, /--font-sans:[^;]*'Microsoft YaHei UI'/)
  assert.match(tokens, /--font-display:[^;]*'Microsoft YaHei UI'/)
  assert.match(tokens, /--font-mono:[^;]*'Cascadia Mono'[^;]*'Microsoft YaHei UI'/)
  assert.match(tokens, /:root\[data-os="windows"\][\s\S]*--font-ui:\s*14px/)
  assert.match(tokens, /@media \(min-width: 1680px\)[\s\S]*--sidebar-width:\s*248px[\s\S]*--page-wide-max-width:\s*1560px/)
  assert.match(tokens, /@media \(min-width: 2160px\)[\s\S]*--sidebar-width:\s*260px[\s\S]*--font-ui:\s*16px/)
  assert.match(app, /var\(--sidebar-width\)/)
  assert.match(app, /html\[data-os="windows"\][\s\S]*-webkit-font-smoothing:\s*auto/)
})

test('Windows and low-DPI materials preserve ClearType text sharpness and crisp 1px hairlines', async () => {
  const css = await source('styles/materials.css')
  assert.match(css, /--glass-hairline:\s*0\.5px/)
  assert.match(css, /@media \(max-resolution: 1\.49dppx\)[\s\S]*--glass-hairline:\s*1px[\s\S]*--glass-content-filter:\s*none/)
  assert.match(css, /:root\[data-os="windows"\]\[data-theme\][\s\S]*--glass-hairline:\s*1px[\s\S]*--glass-content-filter:\s*none/)
  for (const theme of ['light', 'dark', 'eye-care']) {
    assert.match(css, new RegExp(`:root\\[data-os="windows"\\]\\[data-theme="${theme}"\\]\\s*\\{`))
  }
})

test('views avoid scrollbar-width: thin which overrides sleek webkit scrollbars on Windows Chromium', async () => {
  const root = new URL('../src/', import.meta.url)
  for (const file of await readdir(root, { recursive: true })) {
    if (!/\.(vue|css)$/.test(file)) continue
    const text = await source(file)
    assert.doesNotMatch(text, /scrollbar-width:\s*thin/, `${file} must not override custom ::-webkit-scrollbar`)
  }
})

test('large-screen reading and workspace views bound prose measure and scale panels cleanly', async () => {
  const [wikiTopics, workbench, tasks, timeline, bookshelf, reader] = await Promise.all([
    source('views/knowledge/WikiTopics.vue'),
    source('components/workbench/workbench.css'),
    source('views/Tasks.vue'),
    source('views/Timeline.vue'),
    source('components/reader/BookshelfView.vue'),
    source('views/Reader.vue'),
  ])
  assert.match(wikiTopics, /\.topic-content > \*\s*\{[^}]*max-width:\s*900px/)
  assert.match(workbench, /@media \(min-width:1680px\)[\s\S]*max-width:920px/)
  assert.match(tasks, /\.tasks-page\s*\{[^}]*max-width:\s*var\(--page-workspace-max-width\)/)
  assert.match(timeline, /\.timeline-page\s*\{[^}]*max-width:\s*var\(--page-workspace-max-width\)/)
  assert.match(bookshelf, /@media \(min-width: 1680px\)[\s\S]*minmax\(196px, 1fr\)/)
  assert.match(reader, /\.reader-page:not\(\.is-read-view\):not\(\.is-desktop-immersive\)\s*\{[^}]*max-width:\s*var\(--page-wide-max-width\)/)
})

test('Windows desktop build embeds a PerMonitorV2 DPI awareness manifest', async () => {
  const buildRs = await readFile(new URL('../../backend/build.rs', import.meta.url), 'utf8')
  assert.match(buildRs, /<dpiAwareness[^>]*>PerMonitorV2<\/dpiAwareness>/)
  assert.match(buildRs, /<longPathAware[^>]*>true<\/longPathAware>/)
  assert.match(buildRs, /res\.set_manifest\(WINDOWS_MANIFEST\)/)
})
