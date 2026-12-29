import assert from 'node:assert/strict'
import test from 'node:test'
import { createDshClient } from '../src/api/dsh.ts'
import { nativeConnectionLabel, redactNativeUrl } from '../src/utils/nativeDsh.ts'

test('display URLs never retain native login credentials', () => {
  assert.equal(redactNativeUrl('http://localhost:3000/?token=secret#token=secret'), 'http://localhost:3000/')
  assert.equal(redactNativeUrl('javascript:alert(1)'), '')
})

test('connecting configures the host without creating a session or sending a prompt', async () => {
  const requests: Array<{ url: string; init?: RequestInit }> = []
  const client = createDshClient(async (url, init) => {
    requests.push({ url: String(url), init })
    return new Response(JSON.stringify({ configured: true, connected: true, iframe_url: '/dsh/' }))
  })
  await client.connect('http://localhost:3000/?token=private')
  await client.status()
  assert.deepEqual(requests.map(r => [r.url, r.init?.method ?? 'GET']), [['/v1/dsh', 'PUT'], ['/dsh/', 'GET'], ['/v1/dsh', 'GET'], ['/dsh/', 'GET']])
  assert.deepEqual(JSON.parse(String(requests[0].init?.body)), { url: 'http://localhost:3000/?token=private' })
})

test('native host error does not echo the submitted credential or raw response', async () => {
  const client = createDshClient(async () => new Response('http://host/?token=private', { status: 502 }))
  await assert.rejects(client.connect('http://host/?token=private'), error => {
    assert.equal((error as Error).message, '原生工作台请求未完成（502）')
    return true
  })
})

test('filesystem edits use optimistic revision and retain other bundle files', async () => {
  let sent: RequestInit | undefined
  const client = createDshClient(async (_url, init) => { sent = init; return new Response('{}') })
  await client.saveSkill('skerry-study', { expected_revision: 'old', files: [{ path: 'scripts/read.py', content_text: 'print(1)', executable: true }] })
  assert.deepEqual(JSON.parse(String(sent?.body)), { expected_revision: 'old', files: [{ path: 'scripts/read.py', content_text: 'print(1)', executable: true }] })
})

test('workbench keeps native session ownership outside route transitions without embedding the dsh UI', async () => {
  const { readFile, access } = await import('node:fs/promises')
  const source = (file: string) => readFile(new URL(`../src/${file}`, import.meta.url), 'utf8')
  const [app, native, routes, settings, tasks, topics, knowledge] = await Promise.all([
    source('App.vue'), source('views/knowledge/KnowledgeAgent.vue'), source('router/index.ts'),
    source('views/knowledge/WikiSettings.vue'), source('views/knowledge/KnowledgeTasks.vue'),
    source('views/knowledge/WikiTopics.vue'), source('api/knowledge.ts'),
  ])
  assert.match(app, /<KnowledgeAgent v-if="nativeVisited" v-show="isNativeAgent" :active="isNativeAgent"/)
  assert.match(app, /<router-view v-if="!isNativeAgent"/)
  assert.doesNotMatch(native, /<iframe|src="\/dsh\/"/)
  assert.match(native, /useWorkbench/)
  assert.doesNotMatch(native, /:key="route|session\.create|session\/create|postMessage|streamBookKnowledge/)
  assert.match(routes, /path: '\/knowledge\/chat', redirect:/)
  assert.match(routes, /alias: '\/wiki\/agent'/)
  assert.doesNotMatch([settings, tasks, topics, knowledge].join('\n'), /createKnowledgeTask|executeKnowledgeTask|startTopicBookBuild|compileTopicPage|runTopicReview|ask_book_knowledge|runtime_profile/)
  assert.doesNotMatch(settings.match(/onMounted\([\s\S]*?\n<\/script>/)?.[0] ?? '', /mcpConfig|showMcp/)
  await assert.rejects(access(new URL('../src/views/knowledge/KnowledgeChat.vue', import.meta.url)))
  await assert.rejects(access(new URL('../src/components/knowledge/KnowledgeRunInspector.vue', import.meta.url)))
})

test('server connection errors remain actionable while credentials and URLs are redacted', async () => {
  const client = createDshClient(async () => new Response(JSON.stringify({ error: { message: '未找到 Node.js；请检查 http://host/?token=private 和 token=private，重试启动' } }), { status: 400 }))
  await assert.rejects(client.connect('http://host/?token=private'), (error: Error) => {
    assert.match(error.message, /未找到 Node.js/)
    assert.doesNotMatch(error.message, /private|http:\/\/host/)
    return true
  })
})

test('MCP setup returns exact native plugins and is fetched only on an explicit setup call', async () => {
  const config = { plugin: { name: '@deepseek-ai/dsh-mcp-client', config: { headers: { Authorization: 'Bearer local' } } }, skills_plugin: { name: '@deepseek-ai/dsh-skill-filesystem', config: { customSkillDirs: ['/skills'] } }, skills_directory: '/skills' }
  const calls: string[] = []
  const client = createDshClient(async (url) => { calls.push(String(url)); return new Response(JSON.stringify(config)) })
  assert.deepEqual(calls, [])
  assert.deepEqual(await client.mcpConfig(), config)
  assert.deepEqual(calls, ['/v1/dsh/mcp-config'])
})


test('reachable 401 is consistently presented as requiring login, never connected', async () => {
  const calls: string[] = []
  const client = createDshClient(async (url) => {
    calls.push(String(url))
    return String(url) === '/dsh/' ? new Response('sign in', { status: 401 })
      : new Response(JSON.stringify({ configured: true, connected: true, reachable: true, connection_state: 'ready', message: null }))
  })
  const status = await client.status()
  assert.equal(status.connected, false)
  assert.equal(status.connection_state, 'auth_required')
  assert.match(status.message!, /401/)
  assert.equal(nativeConnectionLabel(status), '需要重新登录')
  assert.deepEqual(calls, ['/v1/dsh', '/dsh/'])
  const login = await client.login()
  assert.equal(login.message, status.message)
})

test('browser with a valid native cookie remains usable despite an old saved login link', async () => {
  const client = createDshClient(async (url) => String(url) === '/dsh/' ? new Response('native index')
    : new Response(JSON.stringify({ configured: true, connected: false, reachable: true, connection_state: 'auth_required', message: '401' })))
  const status = await client.status()
  assert.equal(status.connected, true)
  assert.equal(status.connection_state, 'ready')
  assert.equal(status.message, null)
  assert.equal(nativeConnectionLabel(status), '登录检查通过')
})

test('unreachable service does not attempt login or create any session', async () => {
  const calls: string[] = []
  const client = createDshClient(async (url) => { calls.push(String(url)); return new Response(JSON.stringify({ configured: true, connected: false, reachable: false, connection_state: 'unreachable' })) })
  assert.equal((await client.status()).connected, false)
  assert.deepEqual(calls, ['/v1/dsh'])
})

test('server-diagnosed unavailable state is preserved instead of overwritten by /dsh/ 200', async () => {
  const calls: string[] = []
  const client = createDshClient(async (url) => {
    calls.push(String(url))
    return String(url) === '/dsh/'
      ? new Response('native index', { status: 200 })
      : new Response(JSON.stringify({
          configured: true,
          connected: false,
          reachable: true,
          managed: true,
          connection_state: 'unavailable',
          message: '工作台核心服务未完整激活，请升级 Node.js >= 24.9.0',
        }))
  })
  const status = await client.status()
  assert.equal(status.connected, false)
  assert.equal(status.connection_state, 'unavailable')
  assert.match(status.message!, /24\.9\.0/)
  assert.deepEqual(calls, ['/v1/dsh'])
})

test('restart posts to /v1/dsh/restart and re-checks browser login', async () => {
  const calls: Array<[string, string]> = []
  const client = createDshClient(async (url, init) => {
    calls.push([String(url), init?.method ?? 'GET'])
    return String(url) === '/dsh/'
      ? new Response('ok', { status: 200 })
      : new Response(JSON.stringify({ configured: true, connected: true, reachable: true, managed: true, connection_state: 'ready', message: null }))
  })
  const status = await client.restart()
  assert.equal(status.connected, true)
  assert.deepEqual(calls, [['/v1/dsh/restart', 'POST'], ['/dsh/', 'GET']])
})
