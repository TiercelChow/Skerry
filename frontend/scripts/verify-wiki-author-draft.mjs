/**
 * Read-only browser acceptance against an existing local app. All API traffic
 * is fulfilled with fictional fixtures; no task or model endpoint is reached.
 * Usage: WIKI_DRAFT_UI_ORIGIN=http://127.0.0.1:19876 PLAYWRIGHT_MODULE=/path/to/playwright/index.mjs node scripts/verify-wiki-author-draft.mjs
 */
import assert from 'node:assert/strict'
import { chmod, mkdtemp, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const origin = new URL(process.env.WIKI_DRAFT_UI_ORIGIN || 'http://127.0.0.1:19876').origin
assert.equal(new URL(origin).hostname, '127.0.0.1', 'this acceptance only opens a local isolation service')
const screenshots = await mkdtemp(join(process.env.WIKI_DRAFT_UI_OUTPUT_ROOT || tmpdir(), 'wiki-author-draft-ui-'))
await chmod(screenshots, 0o700)

const timestamp = '2026-11-21T00:00:00Z'
const base = {
  id: 'fictional-author-draft-base', book_id: 'fictional-author-draft-book',
  book_name: '北辰调度札记（虚构验收资料）', book_kind: 'folder', lifecycle: 'active',
  source_available: true, source_count: 2, entry_count: 2,
}
const task = {
  id: 'fictional-author-draft-task', knowledge_base_id: base.id, book_name: base.book_name,
  title: '解释准备与执行之间的优化思路', description: '按动机、机制与收益边界说明。',
  task_type: 'research', deliverable_type: 'presentation', status: 'failed',
  artifact_state: 'failed', knowledge_change_state: 'none',
  result_summary: '全文编辑中断，已写章节保留。', external_research_enabled: false,
  external_domains: [], created_at: timestamp, updated_at: timestamp,
  brief: { confirmed: true, audience: 'specialist', purpose: 'understand', tone: 'technical', depth: 'deep', presentation_theme: 'editorial', presentation_format: 'narrative', presentation_pagination: { mode: 'auto' }, emphasis: '讲清数据依赖和优化边界' },
}
const chapterRuns = [
  { run_id: 'fictional-chapter-cache-20261121', title: '减少重复准备' },
  { run_id: 'fictional-chapter-overlap-20261121', title: '在数据独立时重叠准备与执行' },
]
const stages = [
  { stage_key: 'plan', kind: 'plan', title: '研究规划', status: 'completed' },
  { stage_key: 'section:repetition', kind: 'section', title: '准备工作重复在哪里', status: 'completed', content_characters: 800 },
  { stage_key: 'section:overlap', kind: 'section', title: '哪些数据依赖限制重叠', status: 'completed', content_characters: 900 },
  { stage_key: 'synthesis', kind: 'synthesis', title: '报告成稿与全文编辑', status: 'failed', error: '全文编辑连接中断；章节快照尚未审定。', run_id: 'fictional-failed-editor-run' },
  { stage_key: 'report', kind: 'report', title: '完整报告', status: 'pending' },
  { stage_key: 'validation', kind: 'validation', title: '事实审校', status: 'pending' },
  { stage_key: 'presentation', kind: 'presentation', title: '演示交付', status: 'pending' },
].map((stage, ordinal) => ({ revision: 4, content_characters: 0, finding_count: 0, summary: '', updated_at: timestamp, ordinal, ...stage }))
const authorDraft = {
  run_id: 'fictional-failed-editor-run', kind: 'author_draft', stop_reason: null,
  author_chapters: chapterRuns,
  text: [
    '# 未审定的章节快照', '',
    '以下章节分别保存了写作时的引用，尚未成为已审定报告。', '',
    '## 减少重复准备', '',
    '**原有成本**来自稳定输入被反复准备，而不是设备执行本身。[S1]', '',
    '- 动机：避免对稳定状态重复计算。',
    '- 机制：复用已经校验的 `cache_key`，输入改变时重新准备。', '',
    '| 状态 | 准备动作 |', '| --- | --- |', '| 输入稳定 | 复用已保存结果 |', '| 输入改变 | 重新检查依赖 |', '',
    `章内证据 [S1] 仅属于来源运行 ${chapterRuns[0].run_id}。`, '',
    '## 在数据独立时重叠准备与执行', '',
    '提前准备后续请求，能够减少关键路径中暴露的等待。[S1]', '',
    '> 如果准备依赖当前执行的输出，就需要保留这条依赖。', '',
    '- 先区分可以提前准备的数据。',
    '- 再检查新的同步开销是否抵消收益。', '',
    `章内证据 [S1] 仅属于来源运行 ${chapterRuns[1].run_id}。`,
  ].join('\n'),
}

function inspection(runId) {
  const chapter = chapterRuns.find(chapter => chapter.run_id === runId)
  assert.ok(chapter, 'only a fictional chapter inspector may be requested')
  const prompt = `虚构验收：撰写“${chapter.title}”，保留原文引用。`
  return {
    run: { id: runId, knowledge_base_id: base.id, runtime: 'deepseek_harness', task_type: 'knowledge_task_research_report_chapter', status: 'completed', input: {}, output: { answer: '虚构章节输出' }, created_at: timestamp },
    snapshot: { run_id: runId, prompt_text: prompt, prompt_hash: `fictional-${runId}`, prompt_characters: prompt.length, skill_snapshots: [], config_snapshots: [], tool_names: [], evidence_refs: {}, created_at: timestamp },
    events: [{ run_id: runId, sequence: 1, event_type: 'run.completed', phase: 'report_chapter', message: `虚构章节已保存：${chapter.title}`, payload: {}, created_at: timestamp }],
    evidence: [],
  }
}

const allResults = []
let browser
try {
  browser = await chromium.launch({ headless: true, channel: 'chromium' })
  for (const viewport of [{ width: 1440, height: 1000 }, { width: 390, height: 844 }]) {
    const context = await browser.newContext({ viewport, reducedMotion: 'reduce', serviceWorkers: 'block' })
    const page = await context.newPage()
    const calls = []
    const unsafe = []
    const failures = []
    const inspectorReads = []
    const pageErrors = []
    page.on('pageerror', error => pageErrors.push(error.message))
    await context.route('**/*', async route => {
      const request = route.request()
      const url = new URL(request.url())
      if (url.origin !== origin) {
        unsafe.push({ type: 'external', method: request.method(), url: request.url() })
        return route.abort('blockedbyclient')
      }
      const send = async (value, status = 200) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(value) })
      if (url.pathname === '/v1/health' && request.method() === 'GET') {
        calls.push({ endpoint: 'health' })
        return send({ status: 'healthy', components: {}, tools_count: 0, vault: {} })
      }
      if (url.pathname === '/v1/tools/call' && request.method() === 'POST') {
        const { tool, arguments: args = {} } = request.postDataJSON()
        calls.push({ tool, arguments: args })
        const success = result => send({ tool, status: 'success', result })
        switch (tool) {
          case 'list_book_knowledge_bases': return success({ items: [{ book: { id: base.book_id, kind: 'folder', name: base.book_name }, knowledge_base: base }] })
          case 'list_knowledge_tasks': return success({ tasks: [task] })
          case 'get_knowledge_research_workspace':
            assert.equal(args.task_id, task.id)
            return success({ task_id: task.id, knowledge_base_id: base.id, original_request: { title: task.title }, plan: null, stages, baselines: [], created_at: timestamp, updated_at: timestamp })
          case 'get_knowledge_research_stage': {
            assert.equal(args.task_id, task.id)
            const stage = stages.find(stage => stage.stage_key === args.stage_key)
            assert.ok(stage)
            return success({ stage, content_run_id: null, content_md: '', findings: [], evidence: [] })
          }
          case 'get_knowledge_research_unpublished_output':
            assert.deepEqual(args, { task_id: task.id, stage_key: 'synthesis', run_id: authorDraft.run_id, revision: 4 })
            return success(authorDraft)
          case 'get_agent_run_inspection':
            inspectorReads.push(args.run_id)
            return success(inspection(args.run_id))
          case 'get_reader_books': return success({ books: [] })
          case 'get_reader_history': return success({ history: [] })
          case 'list_tasks': return success({ tasks: [], next_cursor: null })
          case 'get_task_calendar': return success([])
          default:
            // This includes execute/cancel, model calls and unplanned reads.
            unsafe.push({ type: 'unapproved-tool', tool, arguments: args })
            return send({ tool, status: 'error', error: { message: 'Read-only fictional fixture blocked this tool.' } }, 403)
        }
      }
      if (url.pathname.startsWith('/v1/') || !['GET', 'HEAD'].includes(request.method())) {
        unsafe.push({ type: 'unapproved-endpoint', method: request.method(), path: url.pathname })
        return route.abort('blockedbyclient')
      }
      // Only the local app's static files and HTML reach the isolation service.
      return route.continue()
    })

    async function noHorizontalOverflow(label) {
      const dimensions = await page.evaluate(() => {
        const dialog = document.querySelector('[role="dialog"][aria-label="研究任务结果"]')
        const region = dialog?.querySelector('.task-result-scroll')
        const boundary = dialog?.getBoundingClientRect()
        return { width: innerWidth, documentWidth: document.documentElement.scrollWidth, dialogLeft: boundary?.left, dialogRight: boundary?.right, regionClient: region?.clientWidth, regionScroll: region?.scrollWidth }
      })
      assert.ok(dimensions.documentWidth <= dimensions.width + 1, `${label}: document overflow ${JSON.stringify(dimensions)}`)
      assert.ok(dimensions.dialogLeft >= -1 && dimensions.dialogRight <= dimensions.width + 1, `${label}: dialog escapes viewport ${JSON.stringify(dimensions)}`)
      assert.ok(dimensions.regionScroll <= dimensions.regionClient + 1, `${label}: modal content overflows horizontally ${JSON.stringify(dimensions)}`)
      return dimensions
    }

    async function settleResultView() {
      await page.waitForFunction(() => {
        const dialog = document.querySelector('[role="dialog"][aria-label="研究任务结果"]')
        return dialog && !dialog.querySelector('.content-flow-enter-active,.content-flow-leave-active')
      })
      await page.evaluate(() => document.fonts.ready)
    }

    try {
      const response = await page.goto(`${origin}/knowledge/tasks?task=${task.id}`, { waitUntil: 'domcontentloaded' })
      assert.equal(response.status(), 200, 'the actual local app must load')
      const modal = page.getByRole('dialog', { name: '研究任务结果', exact: true })
      await modal.getByText('已保存 2 / 2 个主题', { exact: true }).waitFor()
      await modal.getByText('全文编辑连接中断；章节快照尚未审定。', { exact: true }).waitFor()

      async function openDraft() {
        await modal.getByRole('button', { name: '研究阶段', exact: true }).click()
        await modal.getByRole('button', { name: '查看未保存输出', exact: true }).click()
        const draft = modal.getByRole('region', { name: '未保存的模型原始输出', exact: true })
        // The component uses a labelled section; verify the displayed state
        // through semantic headings rather than serialized HTML snapshots.
        await draft.getByRole('heading', { name: '未审定成稿（章节快照）', exact: true }).waitFor()
        await settleResultView()
        return draft
      }

      const draft = await openDraft()
      const markdown = draft.locator('.knowledge-answer-markdown')
      await markdown.getByRole('heading', { name: '减少重复准备', exact: true }).waitFor()
      await markdown.getByRole('heading', { name: '在数据独立时重叠准备与执行', exact: true }).waitFor()
      assert.equal(await draft.locator(':scope > pre').count(), 0, 'the manuscript is not a raw preformatted blob')
      assert.equal(await markdown.locator('strong').filter({ hasText: '原有成本' }).count(), 1)
      assert.equal(await markdown.locator('code').filter({ hasText: 'cache_key' }).count(), 1)
      assert.equal(await markdown.locator('table tbody tr').count(), 2)
      assert.equal(await markdown.locator('ul li').count(), 4)
      assert.equal(await markdown.locator('blockquote').count(), 1)
      const renderedText = await markdown.innerText()
      assert.ok(renderedText.includes('[S1]'), 'chapter-local source labels remain visible')
      assert.ok(!renderedText.includes('## 减少重复准备') && !renderedText.includes('| 状态 |'), 'markdown control tokens are rendered')
      assert.equal(await markdown.locator('.answer-citation,[data-source-index]').count(), 0, 'chapter-local citations cannot impersonate current report evidence')
      await markdown.getByText(`章内证据 [S1] 仅属于来源运行 ${chapterRuns[0].run_id}。`, { exact: true }).click()
      assert.ok(!calls.some(call => /citation.*preview|preview.*citation/.test(call.tool || '')), 'clicking a chapter-local label cannot fetch current evidence')
      await draft.evaluate(element => {
        const region = element.closest('.task-result-scroll')
        region.scrollTop += element.getBoundingClientRect().top - region.getBoundingClientRect().top - 8
      })
      await page.screenshot({ path: join(screenshots, `author-draft-${viewport.width}.png`), fullPage: true })
      const draftDimensions = await noHorizontalOverflow('author draft')
      await draft.getByRole('button', { name: `查看章节运行：${chapterRuns[1].title}`, exact: true }).scrollIntoViewIfNeeded()
      await page.screenshot({ path: join(screenshots, `chapter-links-${viewport.width}.png`), fullPage: true })

      for (const [index, chapter] of chapterRuns.entries()) {
        const currentDraft = index === 0 ? draft : await openDraft()
        await currentDraft.getByRole('button', { name: `查看章节运行：${chapter.title}`, exact: true }).click()
        const inspector = modal.getByRole('region', { name: '运行检查器', exact: true })
        await inspector.locator('.run-inspector-metrics code').filter({ hasText: chapter.run_id }).waitFor()
        await inspector.getByText(`虚构章节已保存：${chapter.title}`, { exact: true }).waitFor()
        await settleResultView()
        await page.screenshot({ path: join(screenshots, `chapter-${index + 1}-inspector-${viewport.width}.png`), fullPage: true })
        await noHorizontalOverflow(`chapter inspector ${index + 1}`)
      }
      assert.deepEqual(inspectorReads, chapterRuns.map(chapter => chapter.run_id), 'each chapter button opens the corresponding immutable run')
      assert.deepEqual(pageErrors, [], 'author draft and inspector do not crash')
      assert.deepEqual(unsafe, [], 'all API traffic stayed in the read-only fictional fixture')
      assert.ok(!calls.some(call => call.tool === 'get_knowledge_task_result'), 'viewing failed author drafts does not require a published report')
      allResults.push({ viewport, markdownRendered: true, chapterCitationsAreLocal: true, inspectorRunIds: inspectorReads, dimensions: draftDimensions, toolReads: calls.filter(call => call.tool).length })
    } catch (error) {
      failures.push({ message: error.message, stack: error.stack })
      await page.screenshot({ path: join(screenshots, `failure-${viewport.width}.png`), fullPage: true }).catch(() => {})
      await writeFile(join(screenshots, `failure-${viewport.width}.json`), JSON.stringify({ failures, unsafe, calls, pageErrors }, null, 2))
      throw error
    } finally {
      await context.close()
    }
  }
  const result = { passed: true, target: origin, realApiRequests: 0, realWriteRequests: 0, modelCalls: 0, viewports: allResults, screenshots }
  await writeFile(join(screenshots, 'result.json'), JSON.stringify(result, null, 2))
  console.log(JSON.stringify(result))
} finally {
  await browser?.close()
}
