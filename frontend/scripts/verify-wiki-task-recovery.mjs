/** Isolated acceptance for a ten-section research that failed before saving its report. */
import assert from 'node:assert/strict'
import { mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createServer, loadConfigFromFile } from 'vite'

const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright')
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const screenshots = await mkdtemp(join(tmpdir(), 'wiki-task-recovery-ui-'))
const timestamp = '2026-11-19T00:00:00Z'
const base = { id: 'recovery-base', book_id: 'recovery-book', book_name: '失败恢复验收书', book_kind: 'folder', lifecycle: 'active', source_available: true, source_count: 10, entry_count: 0 }
const originalTask = { id: 'failed-research', knowledge_base_id: base.id, book_name: base.book_name, title: '十章取证后的成稿恢复', description: '', task_type: 'research', deliverable_type: 'presentation', artifact_state: 'failed', knowledge_change_state: 'none', status: 'failed', result_summary: '成稿未保存，十章取证保留', external_research_enabled: false, external_domains: [], created_at: timestamp, updated_at: timestamp }
const stages = [
  { stage_key: 'plan', kind: 'plan', title: '研究规划', status: 'completed' },
  ...Array.from({ length: 10 }, (_, i) => ({ stage_key: `section:topic-${i + 1}`, kind: 'section', title: `已保存的主题 ${i + 1}`, status: 'completed', content_characters: 1000 })),
  { stage_key: 'synthesis', kind: 'synthesis', title: '成稿与交叉核验', status: 'failed', error: '成稿合同未通过，尚未发布报告', run_id: 'synthesis-run' },
  { stage_key: 'report', kind: 'report', title: '完整报告', status: 'pending' },
  { stage_key: 'validation', kind: 'validation', title: '引用与结构校验', status: 'pending' },
  { stage_key: 'presentation', kind: 'presentation', title: '演示交付', status: 'pending' },
].map((stage, ordinal) => ({ revision: 3, content_characters: 0, finding_count: 0, summary: '', updated_at: timestamp, ordinal, ...stage }))
let task = { ...originalTask }
let executions = []
let resultReads = 0
let unsupported = []
let failResumedTask = false
let queuedPolls = 0
const api = {
  name: 'isolated-task-recovery-api',
  configureServer(server) {
    server.middlewares.use(async (request, response, next) => {
      if (!request.url?.startsWith('/v1')) return next()
      const send = value => { response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify(value)) }
      if (request.url === '/v1/health') return send({ status: 'healthy', components: {}, tools_count: 0, vault: {} })
      if (request.url !== '/v1/tools/call') { unsupported.push(request.url); response.statusCode = 501; return send({ status: 'error' }) }
      let body = ''
      for await (const chunk of request) body += chunk
      const { tool, arguments: args = {} } = JSON.parse(body)
      const success = result => send({ tool, status: 'success', result })
      switch (tool) {
        case 'list_book_knowledge_bases': return success({ items: [{ book: { id: base.book_id, kind: 'folder', name: base.book_name }, knowledge_base: base }] })
        case 'list_knowledge_tasks':
          if (failResumedTask && task.status === 'queued' && ++queuedPolls >= 3) task = { ...task, status: 'failed', result_summary: '> [!warning] 后续交付未完成\n> 原因：演示文件写入失败\n\n# 保留的完整报告\n\n' + '正文不应塞进错误通知。'.repeat(10000) }
          return success({ tasks: [task] })
        case 'get_knowledge_research_workspace': return success({ task_id: task.id, knowledge_base_id: base.id, original_request: {}, plan: null, stages, baselines: [], created_at: timestamp, updated_at: timestamp })
        case 'get_knowledge_research_stage': {
          const stage = stages.find(stage => stage.stage_key === args.stage_key)
          assert.ok(stage)
          return success({ stage, content_run_id: stage.kind === 'section' ? 'saved-note-run' : null, content_md: stage.kind === 'section' ? `## ${stage.title}\n\n完整取证正文与尾部条件均保留。` : '', findings: [], evidence: [] })
        }
        case 'get_knowledge_research_unpublished_output': return success({ run_id: 'synthesis-run', kind: 'rejected', text: '{"summary":"失败后仍能查看原始成稿输出"}', stop_reason: null })
        case 'get_knowledge_task_result': resultReads++; return send({ tool, status: 'error', error: { code: 'KNOWLEDGE_VALIDATION', message: '该任务尚未保存完整报告' } })
        case 'get_knowledge_task_activity': return success({ run: { id: 'synthesis-run', status: 'completed' }, events: [] })
        case 'get_agent_run_inspection': return success({ run: { id: args.run_id, status: 'completed', input: {}, output: {}, created_at: timestamp }, snapshot: null, events: [], evidence: [] })
        case 'execute_knowledge_task': executions.push(args); queuedPolls = 0; task = { ...task, status: 'queued' }; return success(task)
        case 'cancel_knowledge_task': task = { ...task, status: 'cancelled' }; return success(task)
        case 'get_reader_books': return success({ books: [] })
        case 'get_reader_history': return success({ history: [] })
        case 'list_tasks': return success({ tasks: [], next_cursor: null })
        case 'get_task_calendar': return success([])
        default: unsupported.push(tool); response.statusCode = 501; return send({ tool, status: 'error', error: { message: `Unimplemented mock tool: ${tool}` } })
      }
    })
  },
}
const loaded = await loadConfigFromFile({ command: 'serve', mode: 'development' }, join(root, 'vite.config.ts'))
const server = await createServer({ ...loaded.config, root, configFile: false, logLevel: 'error', plugins: [api, ...loaded.config.plugins], server: { host: '127.0.0.1', port: 0, proxy: {} } })
let browser
try {
  await server.listen()
  const origin = `http://127.0.0.1:${server.httpServer.address().port}`
  browser = await chromium.launch({ headless: true, channel: 'chromium' })
  for (const viewport of [{ width: 1440, height: 1000 }, { width: 390, height: 844 }]) {
    task = { ...originalTask }; executions = []; resultReads = 0; unsupported = []; failResumedTask = false
    const page = await browser.newPage({ viewport, reducedMotion: 'reduce' })
    const pageErrors = []
    page.on('pageerror', error => pageErrors.push(error.message))
    await page.goto(`${origin}/knowledge/tasks?task=${task.id}`)
    const modal = page.getByRole('dialog', { name: '研究任务结果', exact: true })
    await modal.getByText('已保存 10 / 10 个主题', { exact: true }).waitFor()
    await modal.getByText('成稿合同未通过，尚未发布报告', { exact: true }).waitFor()
    assert.equal(resultReads, 0, 'failed deep links must not require a report')
    await modal.getByRole('button', { name: '查看未保存输出', exact: true }).click()
    await modal.getByText('{"summary":"失败后仍能查看原始成稿输出"}', { exact: true }).waitFor()
    await modal.getByRole('button', { name: '研究报告', exact: true }).click()
    await modal.getByRole('alert').filter({ hasText: '该任务尚未保存完整报告' }).waitFor()
    assert.equal(await modal.getByRole('button', { name: '恢复未完成阶段', exact: true }).isVisible(), true)
    const directory = modal.locator('.research-stage-directory')
    if (await directory.getAttribute('open') === null) await directory.locator('summary').click()
    await modal.locator('.research-stages button').filter({ hasText: '已保存的主题 10' }).click()
    await modal.getByText('完整取证正文与尾部条件均保留。', { exact: true }).waitFor()
    await page.waitForTimeout(650)
    const action = await modal.getByRole('button', { name: '恢复未完成阶段', exact: true }).boundingBox()
    assert.ok(action && action.y > 0 && action.y + action.height <= viewport.height, 'recovery stays visible beneath the saved content')
    await page.screenshot({ path: join(screenshots, `saved-note-${viewport.width}.png`), fullPage: true })
    await modal.getByRole('button', { name: '恢复未完成阶段', exact: true }).click()
    await modal.locator('.knowledge-status.is-queued').waitFor()
    assert.deepEqual(executions, [{ task_id: task.id }], 'recovery reuses this task, never creates a replacement')
    await modal.getByRole('button', { name: '完成', exact: true }).click()
    await modal.waitFor({ state: 'hidden' })
    await page.locator('.task-action').getByText('取消', { exact: true }).click()
    await page.getByRole('button', { name: '恢复', exact: true }).waitFor()
    failResumedTask = true
    await page.getByRole('button', { name: '恢复', exact: true }).click()
    await modal.locator('.knowledge-status.is-failed').waitFor()
    const failureNotice = page.locator('.el-message--error').filter({ hasText: '演示文件写入失败' })
    await failureNotice.waitFor()
    const notice = await failureNotice.innerText()
    assert.ok(notice.length < 400, 'the full saved report must not enter a failure toast')
    assert.ok(!notice.includes('正文不应塞进错误通知'), 'failure notifications cannot duplicate the report')
    assert.equal(await modal.getByRole('button', { name: '恢复未完成阶段', exact: true }).isVisible(), true)
    assert.deepEqual(pageErrors, [], 'failure viewing and recovery must not crash the page')
    assert.deepEqual(unsupported, [], 'all traffic stays inside the fixture')
    await page.close()
  }
  console.log(JSON.stringify({ passed: true, viewports: [1440, 390], savedSections: 10, failureDetails: true, missingReportFallback: true, sameTaskResume: true, boundedFailureNotice: true, screenshots }))
} finally {
  await browser?.close()
  await server.close()
}
