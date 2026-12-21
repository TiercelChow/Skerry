import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

const root = new URL('../', import.meta.url)
const read = path => readFile(new URL(path, root), 'utf8')

test('interactive demo sandbox is a standalone Pages entry with all eight app views and zero API calls', async () => {
  const [config, html, app, home] = await Promise.all([
    read('vite.config.js'),
    read('demo/index.html'),
    read('src/demoApp.js'),
    read('index.html'),
  ])

  assert.match(config, /demo\/index\.html/)
  assert.match(home, /href="\.\/demo\/"/)
  for (const route of ['home', 'reader', 'timeline', 'tasks', 'code-repo', 'knowledge', 'agent', 'settings']) {
    assert.match(html, new RegExp(`data-route="${route}"`), `missing sidebar route: ${route}`)
    assert.match(app, new RegExp(`['"]?${route}['"]?:`), `missing route map: ${route}`)
  }

  assert.doesNotMatch(html, /(?:src|href)=["']\//)
  assert.doesNotMatch(app, /(?:fetch|axios)\s*\(/)
})

test('demo dataset constructs realistic books, memos, tasks, wiki drafts, lint findings, PPTX slides and five skills', async () => {
  const { createInitialDemoState } = await import('../src/demoData.mjs')
  const state = createInitialDemoState()

  const kinds = new Set(state.books.map(b => b.kind))
  assert.ok(kinds.has('md') && kinds.has('pdf') && kinds.has('epub'))
  assert.ok(state.bookmarks.length >= 2)
  assert.ok(state.memos.length >= 3)
  assert.ok(state.tasks.some(t => t.kind === 'long' && t.subtasks.length >= 3))
  assert.ok(state.tasks.some(t => t.kind === 'short'))
  assert.ok(state.repos.length >= 2)
  assert.ok(state.wiki.topics.some(t => t.status === 'published'))
  assert.ok(state.wiki.topics.some(t => t.status === 'draft'))
  assert.ok(state.wiki.lintFindings.length >= 1)
  assert.ok(state.workbench.pptxDeck.slides.length >= 4)
  assert.equal(state.skills.length, 5)
  for (const slug of ['skerry-ingest', 'skerry-knowledge', 'skerry-research', 'skerry-lint', 'skerry-presentation']) {
    assert.ok(state.skills.some(s => s.slug === slug), `missing skill ${slug}`)
  }
})
