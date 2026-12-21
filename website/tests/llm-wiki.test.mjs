import assert from 'node:assert/strict'
import { readFile, access } from 'node:fs/promises'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import test from 'node:test'

const root = new URL('../', import.meta.url)
const read = path => readFile(new URL(path, root), 'utf8')
const chapters = ['philosophy', 'mcp', 'ingest', 'qa-lint', 'research', 'presentation', 'workbench', 'boundaries']
const section = (html, id) => {
  const match = html.match(new RegExp(`<section id="${id}"[^>]*>([\\s\\S]*?)</section>`))
  assert.ok(match, id)
  return match[1]
}

test('architecture preserves navigation and explains the three-layer compounding LLM Wiki design', async () => {
  const html = await read('llm-wiki/index.html')
  for (const id of chapters) {
    assert.match(html, new RegExp(`id="${id}"`))
    assert.match(html, new RegExp(`href="#${id}"`))
  }
  const philosophy = section(html, 'philosophy')
  for (const phrase of ['Karpathy', 'dsh Web Host', '书籍知识库', '主题 Wiki', '工作台', '历史成果', '连接与 Skills']) {
    assert.ok(philosophy.includes(phrase), phrase)
  }
  assert.doesNotMatch(philosophy, /嵌入官方界面/)
  assert.match(section(html, 'mcp'), /不发起任何模型请求/)
  assert.match(section(html, 'boundaries'), /知识 MCP 限制的是知识访问范围/)
})

test('documented native route and locked package version match the implementation', async () => {
  const [html, routes, native] = await Promise.all([
    read('llm-wiki/index.html'),
    read('../frontend/src/router/index.ts'),
    read('../backend/src/core/native_dsh.rs'),
  ])
  const workbench = section(html, 'workbench')
  for (const path of ['/knowledge/agent', '/wiki/agent', '/knowledge/chat']) {
    assert.ok(workbench.includes(path), path)
    assert.ok(routes.includes(path), path)
  }
  const version = native.match(/DSH_VERSION: &str = "([^"]+)"/)[1]
  assert.ok(workbench.includes(version), version)
  assert.match(workbench, /不自动调用 <code>session\.create<\/code>/)
  assert.match(workbench, /刷新不重放输入/)
  assert.match(workbench, /DSH_HOME/)
})

test('MCP tools and explicit source/version contracts match the independent service', async () => {
  const [html, service] = await Promise.all([
    read('llm-wiki/index.html'),
    read('../backend/src/core/knowledge_mcp.rs'),
  ])
  const tools = [...service.matchAll(/make\(\s*"(knowledge_[^"]+)"/g)].map(match => match[1])
  assert.ok(tools.length >= 6)
  const mcp = section(html, 'mcp')
  for (const tool of tools) assert.ok(mcp.includes(tool), tool)
  assert.match(mcp, /Streamable HTTP/)
  assert.match(mcp, /不绑定单次 Agent Run/)
  assert.match(mcp, /12,000/)
  assert.match(mcp, /include_outline=true/)
  assert.match(mcp, /绝不伪装为空结果/)
  assert.doesNotMatch(html, /knowledge_get_run_budget|knowledge_report_evidence_coverage|knowledge_get_research_manifest|agent_run_capabilities|max_turn_requests/)
})

test('compile, QA, lint, research, and PPTX workflows match all five built-in Skills and scripts', async () => {
  const html = await read('llm-wiki/index.html')
  const draft = JSON.parse(html.match(/<code id="compile-example">([\s\S]*?)<\/code>/)[1])
  assert.ok(draft.title && draft.markdown.includes('[S1]'))
  assert.ok(draft.sources.every(source => source.document_id && source.span_id && source.version_id && source.length > 0))

  const ingest = section(html, 'ingest')
  for (const phrase of ['Map-Reduce', 'check_coverage.py', 'pack_drafts.py', 'import-batch', 'publish-drafts', 'expected_revision_id', 'POST /v1/knowledge/bases/:base_id/topics/import', '保留现有正式知识', '不等于事实正确']) {
    assert.ok(ingest.includes(phrase), `ingest missing: ${phrase}`)
  }

  const qaLint = section(html, 'qa-lint')
  for (const phrase of ['skerry-knowledge', 'Index-First', 'Graph-Hop', 'Source-Verify', 'File-Back', 'skerry-lint', 'lint_wiki.py', 'lint-rubric.md']) {
    assert.ok(qaLint.includes(phrase), `qa-lint missing: ${phrase}`)
  }

  const research = section(html, 'research')
  for (const phrase of ['skerry-research', 'STORM', '00-brief.md', '02-matrix.md', 'audit_report.py', 'Critic', '只读保留旧研究任务', '不再创建、重试或恢复旧研究队列']) {
    assert.ok(research.includes(phrase), `research missing: ${phrase}`)
  }

  const presentation = section(html, 'presentation')
  for (const phrase of ['skerry-presentation', '01-storyboard.md', '02-deck-spec.json', 'build_deck.py', 'audit_deck.py', 'contact-sheet.png', 'editorial_light', 'executive_slate', 'studio_dark', 'warm_paper', '14 版式']) {
    assert.ok(presentation.includes(phrase), `presentation missing: ${phrase}`)
  }
})

test('workbench Skills guidance and boundaries exclude retired workflows without promising model quality', async () => {
  const html = await read('llm-wiki/index.html')
  const workbench = section(html, 'workbench')
  for (const phrase of ['skerry-ingest', 'skerry-knowledge', 'skerry-research', 'skerry-lint', 'skerry-presentation', 'scripts/', 'references/', 'assets/', '完整文件包', '回滚', '导入不执行脚本', '默认根', '有效预设']) {
    assert.ok(workbench.includes(phrase), phrase)
  }
  const boundaries = section(html, 'boundaries')
  assert.match(boundaries, /不能代替真实模型与浏览器环境下的端到端验收/)
  assert.match(boundaries, /不存在普遍的答案或 PPT 质量保证/)
  assert.match(boundaries, /SQLite 单文件快照不包含 PPTX/)
  assert.doesNotMatch(html, /首字等待.*真实隔离验收|自动应答.*Cancelled|&lt;output_schema&gt;|semantic-contract-v5/)
})

test('diagrams have accessible names, captions, and self-contained theme-aware SVGs', async () => {
  const html = await read('llm-wiki/index.html')
  const figures = [...html.matchAll(/<figure class="diagram">([\s\S]*?)<\/figure>/g)]
  assert.equal(figures.length, 4)
  for (const [, figure] of figures) {
    assert.match(figure, /role="img" aria-label="[^"]+"/)
    assert.match(figure, /<figcaption>[^<]+<\/figcaption>/)
    assert.match(figure, /class="dg"/)
    assert.doesNotMatch(figure, /https?:|<image\b/)
  }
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
    if (/skerry-icon|site.webmanifest|favicon/.test(file)) await access(resolve(fileURLToPath(new URL('public/', root)), file.split('/').pop()))
    else { await access(pathname); if (hash) assert.match(await readFile(pathname, 'utf8'), new RegExp(`id="${hash}"`)) }
  }
  const design = html.match(/https:\/\/github\.com\/TiercelChow\/Skerry\/blob\/main\/(docs\/development\/[^"<]+)/)[1]
  await access(new URL(`../${design}`, root))
  assert.doesNotMatch(html, /(?:fetch|axios)\s*\(/)
  assert.match(html, /src="\.\.\/src\/llm-wiki\.js"/)
})
