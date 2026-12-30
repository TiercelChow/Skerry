import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

const source = (file: string) => readFile(new URL(`../src/${file}`, import.meta.url), 'utf8')

test('all search families share one material and geometry, with no separate Reader/Task lens', async () => {
  for (const [file, count] of [['views/Reader.vue', 3], ['views/Tasks.vue', 2], ['views/Timeline.vue', 1]] as const) {
    const template = (await source(file)).split('<script')[0]
    const searches = template.match(/<[^>]*data-glass="search"[^>]*>/g) || []
    assert.equal(searches.length, count, file)
    for (const search of searches) {
      assert.doesNotMatch(search, /v-glass-lens/)
    }
  }
  const controls = await source('styles/controls.css')
  assert.match(controls, /\[data-glass="search"\]\s*\{[^}]*height:\s*40px/)
  assert.match(controls, /\[data-glass="search"\]\s*\{[^}]*border-radius:\s*var\(--radius-control\)/)
})

test('main content cards use luminous satin liquid glass while page containers share unified desktop widths', async () => {
  const [css, home, repo, knowledge, settings] = await Promise.all([
    source('styles/materials.css'),
    source('views/Home.vue'),
    source('views/CodeRepo.vue'),
    source('styles/knowledge.css'),
    source('views/knowledge/WikiSettings.vue'),
  ])
  assert.match(css, /\[data-glass="card"\][\s\S]*?--material-fill:\s*var\(--glass-content-fill\)/)
  assert.match(css, /\[data-glass="card"\][\s\S]*?--material-filter:\s*var\(--glass-content-filter\)/)
  assert.match(home, /\.home-page\s*\{[^}]*max-width:\s*var\(--page-max-width\)/)
  assert.match(repo, /\.code-repo-page\s*\{[^}]*max-width:\s*var\(--page-wide-max-width\)/)
  assert.match(knowledge, /\.knowledge-page\s*\{[^}]*max-width:\s*var\(--page-wide-max-width\)/)
  assert.match(settings, /\.wiki-settings\s*\{[^}]*max-width:\s*var\(--page-max-width\)/)
})

test('each product page explicitly marks its principal content surfaces', async () => {
  for (const [file, classes] of [
    ['views/Home.vue', ['now-focus glass-surface', 'home-system glass-surface']],
    ['components/home/HomePanel.vue', ['home-panel glass-surface']],
    ['views/Reader.vue', ['pane pane-center']],
    ['views/Timeline.vue', ['memo-card-body glass-surface']],
    ['views/Tasks.vue', ['task-detail-zone glass-surface']],
    ['views/CodeRepo.vue', ['repo-card']],
    ['views/knowledge/KnowledgeBases.vue', ['overview-strip knowledge-surface', 'book-wiki-card knowledge-surface']],
    ['views/knowledge/WikiTopics.vue', ['topic-content knowledge-surface']],
    ['views/knowledge/KnowledgeTasks.vue', ['history-result knowledge-surface']],
  ] as const) {
    const template = (await source(file)).split('<script')[0]
    for (const cls of classes) assert.match(template, new RegExp(`class="${cls}"[^>]*data-glass="card"`), `${file}: ${cls}`)
  }
  const calendar = await source('components/tasks/TaskCalendar.vue')
  assert.match(calendar, /class="task-calendar glass-panel"[^>]*:data-glass="compact \? 'flat' : 'card'"/)
  assert.match(calendar, /class="agenda"[^>]*:data-glass="compact \? 'flat' : 'subcard'"/)
})

test('native configuration uses one content surface per section', async () => {
  const settings = await source('views/knowledge/WikiSettings.vue')
  assert.equal((settings.match(/class="settings-card knowledge-surface" data-glass="card"/g) || []).length, 3)
})

test('workbench messages avoid Reader page padding and the composer shares floating glass', async () => {
  const markdown = await source('components/workbench/WorkbenchMarkdown.vue')
  assert.doesNotMatch(markdown.split('<script')[0], /\bmarkdown-body\b/)
  const composer = await source('components/workbench/WorkbenchComposer.vue')
  assert.match(composer, /<form class="workbench-composer knowledge-surface"[^>]*data-glass="floating"/)
  const styles = await source('components/workbench/workbench.css')
  assert.doesNotMatch(styles, /\.workbench-composer\b[^{]*\{[^}]*--material-fill:/)
})
