import assert from 'node:assert/strict'
import { readFile, access } from 'node:fs/promises'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import test from 'node:test'
const root = new URL('../', import.meta.url)
const read = path => readFile(new URL(path, root), 'utf8')
const chapters = ['overview', 'sources', 'compile', 'review', 'workspace', 'qa', 'budgets', 'tasks', 'config', 'security', 'limits']
const section = (html, id) => { const match = html.match(new RegExp(`<section id="${id}"[^>]*>([\\s\\S]*?)</section>`)); assert.ok(match, id); return match[1] }

test('architecture preserves navigation and accurately separates native execution from knowledge storage', async () => {
  const html = await read('llm-wiki/index.html')
  for (const id of chapters) { assert.match(html, new RegExp(`id="${id}"`)); assert.match(html, new RegExp(`href="#${id}"`)) }
  const overview = section(html, 'overview')
  for (const phrase of ['dsh Web Host', '不再编排研究', '书籍知识库', '主题 Wiki', '工作台', '历史成果', '连接与 Skills']) assert.ok(overview.includes(phrase), phrase)
  assert.match(overview, /<td>工作台<\/td>/)
  assert.doesNotMatch(overview, /嵌入官方界面/)
  assert.match(section(html, 'sources'), /不发起模型请求/)
  assert.match(section(html, 'security'), /知识 MCP 限制的是知识访问范围/)
})

test('documented native route and locked package version match the implementation', async () => {
  const [html, routes, native] = await Promise.all([read('llm-wiki/index.html'), read('../frontend/src/router/index.ts'), read('../backend/src/core/native_dsh.rs')])
  const workspace = section(html, 'workspace')
  for (const path of ['/knowledge/agent', '/wiki/agent', '/knowledge/chat']) { assert.ok(workspace.includes(path), path); assert.ok(routes.includes(path), path) }
  const version = native.match(/DSH_VERSION: &str = "([^"]+)"/)[1]
  assert.ok(workspace.includes(version))
  assert.match(workspace, /不自动调用 session.create/)
  assert.match(workspace, /刷新不重放输入/)
  assert.match(workspace, /DSH_HOME/)
})

test('MCP tools and explicit source/version contracts match the independent service', async () => {
  const [html, service] = await Promise.all([read('llm-wiki/index.html'), read('../backend/src/core/knowledge_mcp.rs')])
  const tools = [...service.matchAll(/make\(\s*"(knowledge_[^"]+)"/g)].map(match => match[1])
  assert.ok(tools.length >= 6)
  for (const tool of tools) assert.ok(section(html, 'budgets').includes(tool), tool)
  assert.match(html, /Streamable HTTP/)
  assert.match(html, /不绑定 Agent Run/)
  assert.match(html, /搜索候选是定位预览，不是全文/)
  assert.match(html, /不伪装为空结果/)
  assert.doesNotMatch(html, /knowledge_get_run_budget|knowledge_report_evidence_coverage|knowledge_get_research_manifest|agent_run_capabilities|max_turn_requests/)
})

test('draft import example is parseable and preserves versioned evidence and explicit review', async () => {
  const html = await read('llm-wiki/index.html')
  const draft = JSON.parse(html.match(/<code id="compile-example">([\s\S]*?)<\/code>/)[1])
  assert.ok(draft.title && draft.markdown.includes('[S1]'))
  assert.ok(draft.sources.every(source => source.document_id && source.span_id && source.version_id && source.length > 0))
  assert.match(section(html, 'compile'), /expected_revision_id/)
  assert.match(section(html, 'compile'), /POST \/v1\/knowledge\/bases\/:base_id\/topics\/import/)
  assert.match(section(html, 'review'), /失败时保留现有正式知识/)
  assert.match(section(html, 'review'), /不等于事实正确/)
})

test('history and Skills guidance excludes retired workflows without promising model quality', async () => {
  const html = await read('llm-wiki/index.html')
  assert.match(section(html, 'tasks'), /只读保留旧研究任务/)
  assert.match(section(html, 'tasks'), /不再创建、重试或恢复旧研究队列/)
  const config = section(html, 'config')
  for (const phrase of ['scripts', 'references', 'assets', '完整文件包', '回滚', '导入不执行脚本', '默认根', '有效预设']) assert.ok(config.includes(phrase), phrase)
  assert.match(section(html, 'limits'), /不能代替真实模型与浏览器验收/)
  assert.match(section(html, 'limits'), /不存在普遍答案或 PPT 质量保证/)
  assert.match(section(html, 'security'), /SQLite 快照不包含 PPTX/)
  assert.doesNotMatch(html, /首字等待.*真实隔离验收|自动应答.*Cancelled|&lt;output_schema&gt;|semantic-contract-v5/)
})

test('diagrams have accessible names, captions, and self-contained theme-aware SVGs', async () => {
  const html = await read('llm-wiki/index.html')
  const figures = [...html.matchAll(/<figure class="diagram">([\s\S]*?)<\/figure>/g)]
  assert.equal(figures.length, 3)
  for (const [, figure] of figures) { assert.match(figure, /role="img" aria-label="[^"]+"/); assert.match(figure, /<figcaption>[^<]+<\/figcaption>/); assert.match(figure, /class="dg"/); assert.doesNotMatch(figure, /https?:|<image\b/) }
})

test('architecture links target real local anchors/assets and a current design document', async () => {
  const html = await read('llm-wiki/index.html')
  const ids = [...html.matchAll(/\bid="([^"]+)"/g)].map(match => match[1])
  assert.equal(new Set(ids).size, ids.length)
  for (const [, path] of html.matchAll(/\b(?:href|src)="([^"]+)"/g)) {
    if (/^(https?:|data:)/.test(path)) continue
    const [file, hash] = path.split('#')
    if (!file) { assert.ok(ids.includes(hash), path); continue }
    const target = new URL(file, new URL('llm-wiki/index.html', root))
    if (file.endsWith('/')) target.pathname += 'index.html'
    const pathname = fileURLToPath(target)
    // Public icons are copied by Vite from public/ at build time.
    if (/skerry-icon|site.webmanifest|favicon/.test(file)) await access(resolve(fileURLToPath(new URL('public/', root)), file.split('/').pop()))
    else { await access(pathname); if (hash) assert.match(await readFile(pathname, 'utf8'), new RegExp(`id="${hash}"`)) }
  }
  const design = html.match(/https:\/\/github.com\/TiercelChow\/Skerry\/blob\/main\/(docs\/development\/[^"<]+)/)[1]
  await access(new URL(`../${design}`, root))
  assert.doesNotMatch(html, /(?:fetch|axios)\s*\(/)
  assert.match(html, /src="\.\.\/src\/llm-wiki\.js"/)
})
