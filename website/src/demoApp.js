import './demoApp.css'
import { createInitialDemoState } from './demoData.mjs'

const routes = {
  home: '首页',
  reader: '阅境轩',
  timeline: '时光机',
  tasks: '任务中枢',
  'code-repo': '代码仓',
  knowledge: '书籍知识库',
  agent: '原生工作台',
  settings: 'Wiki 配置',
}

const themes = ['light', 'dark', 'eye-care']
const themeNames = { light: '浅色', dark: '深色', 'eye-care': '护眼' }

let state = createInitialDemoState()
const ui = {
  route: 'home',
  readerMode: 'read', // 'shelf' | 'read'
  activeBookId: 'book-cache',
  activeFileId: '02-eviction-policies.md',
  memoQuery: '',
  memoTag: '',
  taskMode: 'list', // 'list' | 'calendar'
  activeTaskId: 'task-cache-study',
  selectedDay: '2026-12-21',
  wikiTab: 'topics', // 'topics' | 'lint'
  activeTopicId: 'topic-guardrails',
  agentTab: 'chat', // 'chat' | 'pptx'
  slideIndex: 0,
  activeSkillSlug: 'skerry-ingest',
}

const root = document.documentElement
const shell = document.getElementById('demo-shell')
const main = document.getElementById('demo-main')
const titleEl = document.getElementById('view-title')
const draftBadge = document.getElementById('nav-draft-badge')
const drawer = document.getElementById('evidence-drawer')
const toastEl = document.getElementById('demo-toast')
let toastTimer = null

function esc(value) {
  return String(value ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}

function showToast(msg) {
  toastEl.textContent = msg
  toastEl.hidden = false
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => { toastEl.hidden = true }, 2600)
}

function setTheme(theme) {
  root.dataset.theme = theme
  root.style.colorScheme = theme === 'dark' ? 'dark' : 'light'
  try { localStorage.setItem('ob-website-theme', theme) } catch { /* ignore */ }
  document.querySelectorAll('[data-demo-theme-label]').forEach(el => {
    el.textContent = `外观 · ${themeNames[theme]}`
  })
}

function initTheme() {
  let theme = 'light'
  try {
    const stored = localStorage.getItem('ob-website-theme')
    if (stored && themes.includes(stored)) theme = stored
    else if (window.matchMedia('(prefers-color-scheme: dark)').matches) theme = 'dark'
  } catch { /* ignore */ }
  setTheme(theme)
}

function taskPercent(task) {
  if (task.status === 'done') return 100
  if (!task.subtasks.length) return 0
  const done = task.subtasks.filter(s => s.status === 'done').length
  return Math.round((done / task.subtasks.length) * 100)
}

function renderInlineCitations(text, citations = []) {
  let html = esc(text).replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>').replace(/`([^`]+)`/g, '<code>$1</code>')
  html = html.replace(/\[(S\d+)\]/g, (_, tag) => {
    const idx = citations.findIndex(c => c.tag === tag)
    if (idx === -1) return `[${tag}]`
    return `<button type="button" class="cite-btn" data-open-cite="${esc(tag)}">[${tag}]</button>`
  })
  return html
}

let activeCitations = []

function openEvidence(tag) {
  const item = activeCitations.find(c => c.tag === tag)
  if (!item) return
  document.getElementById('ev-tag').textContent = `[${item.tag}] · 原文来源定位`
  document.getElementById('ev-path').textContent = item.path
  document.getElementById('ev-meta').textContent = `${item.lines}${item.version ? ` · 版本 ${item.version}` : ''}`
  document.getElementById('ev-quote').textContent = item.excerpt
  const openBtn = document.getElementById('ev-open-reader')
  const matchedBook = state.books.find(b => b.files.some(f => f.id === item.path))
  openBtn.hidden = !matchedBook
  openBtn.onclick = () => {
    if (!matchedBook) return
    ui.activeBookId = matchedBook.id
    ui.activeFileId = item.path
    ui.readerMode = 'read'
    drawer.hidden = true
    navigate('reader')
  }
  drawer.hidden = false
}

function updateDraftBadge() {
  const drafts = state.wiki.topics.filter(t => t.status === 'draft').length
  draftBadge.textContent = String(drafts)
  draftBadge.hidden = drafts === 0
}

/* ── View Renderers ── */
function renderHome() {
  const published = state.wiki.topics.filter(t => t.status === 'published').length
  const drafts = state.wiki.topics.filter(t => t.status === 'draft').length
  const activeTasks = state.tasks.filter(t => t.status !== 'done')

  return `<div class="view-stack">
    <div class="stat-row">
      <button type="button" class="stat-card" data-jump="reader">
        <span>本地书架</span><strong>${state.books.length}</strong><small>MD / EPUB / PDF · ${state.bookmarks.length} 条书签 →</small>
      </button>
      <button type="button" class="stat-card" data-jump="timeline">
        <span>时光机小记</span><strong>${state.memos.length}</strong><small>SQLite + 本地原图 →</small>
      </button>
      <button type="button" class="stat-card" data-jump="tasks">
        <span>进行中任务</span><strong>${activeTasks.length}</strong><small>含多级子任务与日历 →</small>
      </button>
      <button type="button" class="stat-card" data-jump="knowledge">
        <span>书籍 Wiki</span><strong>${published}</strong><small>${drafts ? `${drafts} 条待审核草稿 →` : '全部已发布 · 可体检 →'}</small>
      </button>
    </div>

    <div class="home-grid">
      <section class="panel-card">
        <div class="panel-head"><h2>任务聚焦</h2><button type="button" class="sb-btn" data-jump="tasks">进入任务中枢 →</button></div>
        <div class="list-rows">
          ${state.tasks.map(t => `<button type="button" class="row-item" data-open-task="${t.id}">
            <div class="row-item-main">
              <strong>${esc(t.title)}</strong>
              <small>${t.kind === 'long' ? '长期任务' : '短期待办'} · ${esc(t.startDate)} — ${esc(t.endDate)}</small>
            </div>
            <span class="tag-pill ${taskPercent(t) === 100 ? 'success' : ''}">${taskPercent(t)}%</span>
          </button>`).join('')}
        </div>
      </section>

      <section class="panel-card">
        <div class="panel-head"><h2>最近阅读</h2><button type="button" class="sb-btn" data-jump="reader">打开阅境轩 →</button></div>
        <div class="list-rows">
          ${state.books.map(b => `<button type="button" class="row-item" data-open-book="${b.id}">
            <div class="row-item-main">
              <strong>${esc(b.title)}</strong>
              <small>${b.kind.toUpperCase()} · ${esc(b.category)} · ${b.progress}%</small>
            </div>
            <span class="tag-pill neutral">继续阅读</span>
          </button>`).join('')}
        </div>
      </section>

      <section class="panel-card">
        <div class="panel-head"><h2>最新时光机</h2><button type="button" class="sb-btn" data-jump="timeline">写一条小记 →</button></div>
        <div class="list-rows">
          ${state.memos.slice(0, 2).map(m => `<button type="button" class="row-item" data-jump="timeline">
            <div class="row-item-main">
              <strong>${esc(m.date)} ${esc(m.time)} · ${m.tags.map(t => `#${esc(t)}`).join(' ')}</strong>
              <small>${esc(m.content.replace(/\*\*/g, '').slice(0, 76))}…</small>
            </div>
          </button>`).join('')}
        </div>
      </section>

      <section class="panel-card">
        <div class="panel-head"><h2>书籍 Wiki 与原生工作台</h2><button type="button" class="sb-btn sb-btn-primary" data-jump="agent">进入工作台 →</button></div>
        <div class="list-rows">
          <button type="button" class="row-item" data-jump="knowledge">
            <div class="row-item-main">
              <strong>${esc(state.wiki.bookTitle)} · 知识库</strong>
              <small>已发布 ${published} 页 · 待审核草稿 ${drafts} 页 · 原文只读已同步</small>
            </div>
            <span class="tag-pill ${drafts ? 'warning' : 'success'}">${drafts ? '去审核' : '健康'}</span>
          </button>
          <button type="button" class="row-item" data-jump-pptx="1">
            <div class="row-item-main">
              <strong>${esc(state.workbench.pptxDeck.title)}</strong>
              <small>${esc(state.workbench.pptxDeck.auditSummary)}</small>
            </div>
            <span class="tag-pill">预览 PPTX</span>
          </button>
        </div>
      </section>
    </div>
  </div>`
}

function renderReader() {
  const book = state.books.find(b => b.id === ui.activeBookId) || state.books[0]
  const file = book.files.find(f => f.id === ui.activeFileId) || book.files[0]
  const bookBookmarks = state.bookmarks.filter(bm => bm.bookId === book.id)

  const header = `<div class="panel-head" style="margin-bottom:0">
    <div>
      <h2>${ui.readerMode === 'shelf' ? '我的本地书架' : esc(book.title)}</h2>
      <span class="panel-sub">${ui.readerMode === 'shelf' ? '支持本地 Markdown 文件夹、EPUB 与 PDF，不迁移改写原文' : `${book.kind.toUpperCase()} · ${esc(book.path)} · 进度 ${book.progress}%`}</span>
    </div>
    <div style="display:flex;gap:8px;align-items:center">
      ${book.hasWiki && ui.readerMode === 'read' ? `<button type="button" class="sb-btn" data-jump="knowledge">查看本书 Wiki →</button>` : ''}
      <div class="seg-control">
        <button type="button" class="${ui.readerMode === 'shelf' ? 'active' : ''}" data-reader-mode="shelf">书架</button>
        <button type="button" class="${ui.readerMode === 'read' ? 'active' : ''}" data-reader-mode="read">阅读</button>
      </div>
    </div>
  </div>`

  if (ui.readerMode === 'shelf') {
    return `<div class="view-stack">
      <div class="panel-card">${header}</div>
      <div class="shelf-grid">
        ${state.books.map(b => `<button type="button" class="book-card" data-open-book="${b.id}">
          <div class="book-spine ${esc(b.accent)}">
            <span>${b.kind.toUpperCase()} · ${esc(b.category)}</span>
            <strong>${esc(b.title)}</strong>
            <span>${b.progress}% 已读${b.hasWiki ? ' · 已建 Wiki' : ''}</span>
          </div>
          <p>${esc(b.description)}</p>
          <div class="meter"><i style="width:${b.progress}%"></i></div>
        </button>`).join('')}
      </div>
    </div>`
  }

  const bodyHtml = file.content.map(block => {
    if (block.type === 'h2') return `<h2 id="sec-${esc(block.id)}">${esc(block.text)}</h2>`
    if (block.type === 'p') return `<p>${esc(block.text)}</p>`
    if (block.type === 'callout') return `<div class="reader-callout"><strong>${esc(block.title)}</strong><span>${esc(block.text)}</span></div>`
    if (block.type === 'code') return `<pre class="reader-code"><code>${esc(block.text)}</code></pre>`
    if (block.type === 'table') {
      return `<table class="reader-table"><thead><tr>${block.headers.map(h => `<th>${esc(h)}</th>`).join('')}</tr></thead><tbody>${block.rows.map(r => `<tr>${r.map(c => `<td>${esc(c)}</td>`).join('')}</tr>`).join('')}</tbody></table>`
    }
    return ''
  }).join('')

  return `<div class="view-stack">
    <div class="panel-card">${header}</div>
    <div class="reader-shell">
      <aside class="reader-col">
        <div class="panel-head"><h3>文件列表</h3><span class="panel-sub">${book.files.length} 项</span></div>
        ${book.files.map(f => `<button type="button" class="file-btn ${f.id === file.id ? 'active' : ''}" data-open-file="${esc(f.id)}">${esc(f.title)}</button>`).join('')}
      </aside>

      <article class="reader-col reader-article">${bodyHtml}</article>

      <aside class="reader-col">
        <div class="panel-head"><h3>章节目录</h3></div>
        <div style="display:grid;gap:4px;margin-bottom:16px">
          ${file.headings.map(h => `<button type="button" class="file-btn" data-scroll-heading="sec-${esc(h)}">· ${esc(h)}</button>`).join('')}
        </div>
        <div class="panel-head"><h3>本书书签 (${bookBookmarks.length})</h3></div>
        ${bookBookmarks.map(bm => `<div class="bm-item">
          <strong>${esc(bm.heading)}</strong>
          <small>${esc(bm.note)}</small>
          <small style="color:var(--accent)">${esc(bm.createdAt)}</small>
        </div>`).join('') || '<p class="panel-sub">暂无书签，可在下方添加示例书签。</p>'}
        <form id="add-bookmark-form" style="display:grid;gap:6px;margin-top:10px">
          <input class="input-box" name="note" placeholder="为当前章节记一条书签笔记…" />
          <button type="submit" class="sb-btn sb-btn-primary">＋ 添加书签</button>
        </form>
      </aside>
    </div>
  </div>`
}

function renderTimeline() {
  const allTags = [...new Set(state.memos.flatMap(m => m.tags))]
  const q = ui.memoQuery.trim().toLowerCase()
  const filtered = state.memos.filter(m => {
    const matchTag = !ui.memoTag || m.tags.includes(ui.memoTag)
    const matchQ = !q || m.content.toLowerCase().includes(q) || m.tags.some(t => t.toLowerCase().includes(q))
    return matchTag && matchQ
  })

  return `<div class="view-stack">
    <form id="memo-compose-form" class="panel-card" style="display:grid;gap:10px">
      <div class="panel-head" style="margin-bottom:0"><h2>记录新小记</h2><span class="panel-sub">Markdown 正文 + 标签（示例数据实时保存在当前会话）</span></div>
      <textarea class="textarea-box" name="content" placeholder="随手记下阅读摘录、想法或架构灵感…"></textarea>
      <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
        <input class="input-box" style="max-width:260px" name="tags" placeholder="标签，如：缓存, 思考" />
        <button type="submit" class="sb-btn sb-btn-primary">发布小记</button>
      </div>
    </form>

    <div class="panel-card timeline-toolbar">
      <input class="input-box" id="memo-search" value="${esc(ui.memoQuery)}" placeholder="搜索小记正文或标签…" />
      <button type="button" class="sb-btn ${!ui.memoTag ? 'sb-btn-primary' : ''}" data-memo-tag="">全部</button>
      ${allTags.map(t => `<button type="button" class="sb-btn ${ui.memoTag === t ? 'sb-btn-primary' : ''}" data-memo-tag="${esc(t)}">#${esc(t)}</button>`).join('')}
    </div>

    ${filtered.map(m => `<article class="memo-card">
      <div class="memo-head">
        <span><strong>${esc(m.date)}</strong> · ${esc(m.time)}</span>
        <div style="display:flex;gap:6px;align-items:center">
          ${m.tags.map(t => `<span class="tag-pill">#${esc(t)}</span>`).join('')}
          <button type="button" class="sb-btn" data-delete-memo="${m.id}">删除</button>
        </div>
      </div>
      <p class="memo-body">${renderInlineCitations(m.content)}</p>
      ${m.sketch ? `<div class="memo-sketch">${m.sketch.map((s, i) => `<span>${esc(s)}</span>${i < m.sketch.length - 1 ? '<i>→</i>' : ''}`).join('')}</div>` : ''}
    </article>`).join('') || '<div class="panel-card"><p class="panel-sub">没有匹配的小记。</p></div>'}
  </div>`
}

function renderTasks() {
  const task = state.tasks.find(t => t.id === ui.activeTaskId) || state.tasks[0]
  const header = `<div class="panel-card"><div class="panel-head" style="margin-bottom:0">
    <div><h2>任务中枢</h2><span class="panel-sub">短期待办 + 多级长期任务 · 进展记录、附件与月历视图</span></div>
    <div class="seg-control">
      <button type="button" class="${ui.taskMode === 'list' ? 'active' : ''}" data-task-mode="list">任务视图</button>
      <button type="button" class="${ui.taskMode === 'calendar' ? 'active' : ''}" data-task-mode="calendar">日历视图</button>
    </div>
  </div></div>`

  if (ui.taskMode === 'calendar') {
    const days = Array.from({ length: 14 }, (_, i) => `2026-12-${String(14 + i).padStart(2, '0')}`)
    const dayTasks = state.tasks.filter(t => ui.selectedDay >= t.startDate && ui.selectedDay <= t.endDate)
    return `<div class="view-stack">
      ${header}
      <div class="panel-card">
        <div class="panel-head"><h3>2026 年 12 月 · 双周日程预览</h3><span class="panel-sub">点击日期展开当日顶层任务与有效子任务</span></div>
        <div class="calendar-grid">
          ${['周一', '周二', '周三', '周四', '周五', '周六', '周日'].map(d => `<div class="cal-head">${d}</div>`).join('')}
          ${days.map(d => {
            const matched = state.tasks.filter(t => d >= t.startDate && d <= t.endDate)
            return `<button type="button" class="cal-day ${d === ui.selectedDay ? 'selected' : ''}" data-select-day="${d}">
              <b>${d.slice(-2)}</b>
              ${matched.slice(0, 2).map(m => `<span class="cal-dot">${esc(m.title)}</span>`).join('')}
            </button>`
          }).join('')}
        </div>
      </div>
      <div class="panel-card">
        <div class="panel-head"><h3>${esc(ui.selectedDay)} · 当日任务明细 (${dayTasks.length})</h3></div>
        <div class="list-rows">
          ${dayTasks.map(t => `<button type="button" class="row-item" data-open-task="${t.id}">
            <div class="row-item-main">
              <strong>${esc(t.title)}</strong>
              <small>${t.subtasks.length ? `包含 ${t.subtasks.length} 个子任务（已完成 ${t.subtasks.filter(s => s.status === 'done').length}）` : '短期待办'} · ${esc(t.startDate)} — ${esc(t.endDate)}</small>
            </div>
            <span class="tag-pill">${taskPercent(t)}%</span>
          </button>`).join('') || '<p class="panel-sub">当日无排期任务。</p>'}
        </div>
      </div>
    </div>`
  }

  const pct = taskPercent(task)
  return `<div class="view-stack">
    ${header}
    <div class="tasks-split">
      <div class="panel-card">
        <div class="panel-head"><h3>全部任务 (${state.tasks.length})</h3></div>
        <div class="list-rows">
          ${state.tasks.map(t => `<button type="button" class="row-item" style="${t.id === task.id ? 'border-color:var(--accent);background:var(--accent-light)' : ''}" data-open-task="${t.id}">
            <div class="row-item-main">
              <strong>${esc(t.title)}</strong>
              <small>${t.kind === 'long' ? '长期任务' : '短期待办'} · ${esc(t.endDate)} 截止</small>
            </div>
            <span class="tag-pill">${taskPercent(t)}%</span>
          </button>`).join('')}
        </div>
      </div>

      <div class="panel-card" style="display:grid;gap:14px">
        <div class="panel-head" style="margin-bottom:0">
          <div>
            <div style="display:flex;gap:6px;margin-bottom:6px">
              <span class="tag-pill">${task.kind === 'long' ? '长期任务' : '短期待办'}</span>
              <span class="tag-pill ${task.priority === 'high' ? 'warning' : 'neutral'}">${task.priority === 'high' ? '高优先' : '常规'}</span>
              <span class="tag-pill neutral">${esc(task.startDate)} — ${esc(task.endDate)}</span>
            </div>
            <h2>${esc(task.title)}</h2>
          </div>
          <strong style="font-size:1.45rem;color:var(--accent)">${pct}%</strong>
        </div>
        <div class="meter"><i style="width:${pct}%"></i></div>
        <p style="margin:0;color:var(--text-secondary)">${esc(task.description)}</p>

        ${task.attachments.length ? `<div><strong style="font-size:.82rem;display:block;margin-bottom:6px">任务附件</strong><div style="display:flex;gap:8px;flex-wrap:wrap">${task.attachments.map(a => `<span class="tag-pill neutral">📎 ${esc(a.name)} · ${esc(a.size)}</span>`).join('')}</div></div>` : ''}

        ${task.kind === 'long' ? `<div>
          <strong style="font-size:.86rem;display:block;margin-bottom:8px">多级子任务（点击勾选实时更新完成度）</strong>
          <div style="display:grid;gap:8px">
            ${task.subtasks.map(st => `<div class="subtask-row">
              <button type="button" class="subtask-check ${st.status === 'done' ? 'done' : ''}" data-toggle-subtask="${st.id}" aria-label="切换子任务完成状态">${st.status === 'done' ? '✓' : ''}</button>
              <div><strong style="${st.status === 'done' ? 'text-decoration:line-through;opacity:.65' : ''}">${esc(st.title)}</strong><div class="panel-sub">${esc(st.note)}</div></div>
            </div>`).join('')}
          </div>
        </div>` : `<button type="button" class="sb-btn sb-btn-primary" style="width:fit-content" data-toggle-short-task="${task.id}">${task.status === 'done' ? '标记为待处理' : '✓ 标记为已完成'}</button>`}

        <div>
          <strong style="font-size:.86rem;display:block;margin-bottom:8px">进展记录 (${task.progressLogs.length})</strong>
          <div style="display:grid;gap:8px;margin-bottom:10px">
            ${task.progressLogs.map(log => `<div class="bm-item"><strong>${esc(log.time)} · 进度 ${log.percent}%</strong><small>${esc(log.text)}</small></div>`).join('') || '<p class="panel-sub">尚无进展记录。</p>'}
          </div>
          <form id="add-progress-form" style="display:flex;gap:8px">
            <input class="input-box" name="text" placeholder="追加一条进展说明…" />
            <button type="submit" class="sb-btn sb-btn-primary">记录进展</button>
          </form>
        </div>
      </div>
    </div>
  </div>`
}

function renderRepos() {
  return `<div class="view-stack">
    <div class="panel-card"><div class="panel-head" style="margin-bottom:0"><div><h2>本地代码仓</h2><span class="panel-sub">桌面端查看 Git 分支、工作区状态、语言占比与最近提交</span></div></div></div>
    <div class="repo-grid">
      ${state.repos.map(r => `<article class="panel-card">
        <div class="panel-head">
          <div><h3>${esc(r.name)}</h3><span class="panel-sub">${esc(r.path)}</span></div>
          <span class="tag-pill ${r.clean ? 'success' : 'warning'}">${r.clean ? '工作区干净' : `${r.uncommitted} 项未提交`}</span>
        </div>
        <div style="display:flex;gap:8px;align-items:center;margin-bottom:8px">
          <span class="tag-pill">branch: ${esc(r.branch)}</span>
          ${r.ahead ? `<span class="tag-pill neutral">领先远程 ${r.ahead} 提交</span>` : ''}
        </div>
        <p style="margin:0;font-size:.86rem;color:var(--text-secondary)">最近提交：<code>${esc(r.lastCommit)}</code>（${esc(r.lastCommitTime)}）</p>
        <div class="lang-bar">${r.languages.map(l => `<i style="width:${l.pct}%;background:${l.color}"></i>`).join('')}</div>
        <div class="lang-legend">${r.languages.map(l => `<span><i style="background:${l.color}"></i>${esc(l.name)} ${l.pct}%</span>`).join('')}</div>
      </article>`).join('')}
    </div>
  </div>`
}

function renderKnowledge() {
  const topic = state.wiki.topics.find(t => t.id === ui.activeTopicId) || state.wiki.topics[0]
  activeCitations = topic.sources || []
  const draftsCount = state.wiki.topics.filter(t => t.status === 'draft').length

  const header = `<div class="panel-card">
    <div class="panel-head" style="margin-bottom:8px">
      <div>
        <h2>${esc(state.wiki.bookTitle)} · 独立知识库</h2>
        <span class="panel-sub">来源 ${state.wiki.sourceCount} 篇 Markdown（${state.wiki.totalChars.toLocaleString()} 字）· 原文只读 · 上次同步 ${esc(state.wiki.lastSyncedAt)}</span>
      </div>
      <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap">
        <button type="button" class="sb-btn" data-jump="agent">在工作台提问 →</button>
        <div class="seg-control">
          <button type="button" class="${ui.wikiTab === 'topics' ? 'active' : ''}" data-wiki-tab="topics">主题 Wiki</button>
          <button type="button" class="${ui.wikiTab === 'lint' ? 'active' : ''}" data-wiki-tab="lint">健康体检 (Lint)</button>
        </div>
      </div>
    </div>
    <p style="margin:0;color:var(--text-tertiary);font-size:.86rem"><strong>全书概览（overview.md）：</strong>${esc(state.wiki.overview)}</p>
  </div>`

  if (ui.wikiTab === 'lint') {
    return `<div class="view-stack">
      ${header}
      <div class="panel-card">
        <div class="panel-head"><h3>skerry-lint 健康体检报告</h3><span class="tag-pill success">scripts/lint_wiki.py · 0 断链 · 0 陈旧版本</span></div>
        <div class="list-rows">
          ${state.wiki.lintFindings.map(f => `<div class="bm-item">
            <div style="display:flex;gap:8px;align-items:center">
              <span class="tag-pill ${f.level === 'medium' ? 'warning' : 'neutral'}">${f.level === 'medium' ? '中风险' : '低风险'}</span>
              <strong>${esc(f.type)} · ${esc(f.target)}</strong>
            </div>
            <small>${esc(f.detail)}</small>
          </div>`).join('')}
        </div>
      </div>
    </div>`
  }

  return `<div class="view-stack">
    ${header}
    <div class="wiki-split">
      <aside class="panel-card">
        <div class="panel-head"><h3>主题目录 (${state.wiki.topics.length})</h3>${draftsCount ? `<span class="tag-pill warning">${draftsCount} 待审</span>` : '<span class="tag-pill success">全部已发布</span>'}</div>
        <div class="list-rows">
          ${state.wiki.topics.map(t => `<button type="button" class="row-item" style="${t.id === topic.id ? 'border-color:var(--accent);background:var(--accent-light)' : ''}" data-open-topic="${t.id}">
            <div class="row-item-main">
              <strong>${esc(t.title)}</strong>
              <small>Rev.${t.revision} · ${t.sources.length} 条来源 · ${t.links.length} 条关联</small>
            </div>
            <span class="tag-pill ${t.status === 'draft' ? 'warning' : 'success'}">${t.status === 'draft' ? '待审核' : '已发布'}</span>
          </button>`).join('')}
        </div>
      </aside>

      <article class="panel-card">
        ${topic.status === 'draft' ? `<div class="draft-banner">
          <div><strong>待审核草稿（未发布至正式 Wiki）</strong><div class="panel-sub">已通过服务端摘录锚定与来源版本校验，请核对正文与 [S1] 引用后发布。</div></div>
          <button type="button" class="sb-btn sb-btn-primary" data-publish-topic="${topic.id}">✓ 审核通过并发布</button>
        </div>` : ''}
        <div class="panel-head">
          <div>
            <h2>${esc(topic.title)}</h2>
            <span class="panel-sub">修订版 Rev.${topic.revision} · 更新于 ${esc(topic.updatedAt)} · 点击行内 [S1] 查看毛玻璃原文溯源</span>
          </div>
          <span class="tag-pill ${topic.status === 'draft' ? 'warning' : 'success'}">${topic.status === 'draft' ? '草稿' : '正式知识'}</span>
        </div>
        <div style="display:grid;gap:10px;line-height:1.85;color:var(--text-secondary);font-size:.94rem">
          ${topic.markdown.map(p => `<p style="margin:0">${renderInlineCitations(p, topic.sources)}</p>`).join('')}
        </div>
        ${topic.links.length ? `<div style="margin-top:18px;padding-top:14px;border-top:1px solid var(--border-faint)">
          <strong style="font-size:.82rem;display:block;margin-bottom:8px">双向关联主题（点击跳转）</strong>
          <div style="display:flex;gap:8px;flex-wrap:wrap">
            ${topic.links.map(id => {
              const linked = state.wiki.topics.find(x => x.id === id)
              return linked ? `<button type="button" class="sb-btn" data-open-topic="${linked.id}">↗ ${esc(linked.title)}</button>` : ''
            }).join('')}
          </div>
        </div>` : ''}
      </article>
    </div>
  </div>`
}

function renderAgent() {
  const deck = state.workbench.pptxDeck
  const slide = deck.slides[ui.slideIndex] || deck.slides[0]
  activeCitations = state.workbench.messages.flatMap(m => m.citations || [])

  const header = `<div class="panel-card"><div class="panel-head" style="margin-bottom:0">
    <div>
      <h2>原生 dsh 工作台（示例模拟）</h2>
      <span class="panel-sub">挂载只读知识 MCP · 范围：${esc(state.wiki.bookTitle)} · 体验问答溯源、一键沉淀与 PPTX 预览</span>
    </div>
    <div class="seg-control">
      <button type="button" class="${ui.agentTab === 'chat' ? 'active' : ''}" data-agent-tab="chat">原生会话</button>
      <button type="button" class="${ui.agentTab === 'pptx' ? 'active' : ''}" data-agent-tab="pptx">PPTX 演示预览</button>
    </div>
  </div></div>`

  if (ui.agentTab === 'pptx') {
    let slideBody = ''
    if (slide.layout === 'cover') {
      slideBody = `<div style="margin:auto 0"><span class="pptx-kicker">${esc(slide.kicker)}</span><h3 style="font-size:2rem;margin:10px 0">${esc(slide.title)}</h3><p style="margin:0;color:#475569;font-size:1rem">${esc(slide.subtitle)}</p></div>`
    } else if (slide.layout === 'metric') {
      slideBody = `<div><span class="pptx-kicker">${esc(slide.kicker)}</span><h3>${esc(slide.title)}</h3></div>
        <div class="pptx-metrics">${slide.metrics.map(m => `<div><strong>${esc(m.value)}</strong><span>${esc(m.label)}</span></div>`).join('')}</div>`
    } else if (slide.layout === 'table') {
      slideBody = `<div><span class="pptx-kicker">${esc(slide.kicker)}</span><h3>${esc(slide.title)}</h3></div>
        <table class="pptx-table"><thead><tr>${slide.headers.map(h => `<th>${esc(h)}</th>`).join('')}</tr></thead><tbody>${slide.rows.map(r => `<tr>${r.map(c => `<td>${esc(c)}</td>`).join('')}</tr>`).join('')}</tbody></table>`
    } else {
      slideBody = `<div><span class="pptx-kicker">${esc(slide.kicker)}</span><h3>${esc(slide.title)}</h3></div>
        <ul style="margin:0;padding-left:20px;display:grid;gap:10px;font-size:.95rem;color:#1e293b">${slide.bullets.map(b => `<li>${esc(b)}</li>`).join('')}</ul>`
    }

    return `<div class="view-stack">
      ${header}
      <div class="panel-card" style="display:grid;gap:14px">
        <div class="panel-head" style="margin-bottom:0">
          <div><h3>${esc(deck.title)}</h3><span class="panel-sub">主题：<code>${esc(deck.theme)}</code> · ${esc(deck.auditSummary)}</span></div>
          <div style="display:flex;gap:8px;align-items:center">
            <button type="button" class="sb-btn" data-slide-step="-1" ${ui.slideIndex === 0 ? 'disabled' : ''}>← 上一页</button>
            <span class="tag-pill">${ui.slideIndex + 1} / ${deck.slides.length} · ${esc(slide.layout)}</span>
            <button type="button" class="sb-btn" data-slide-step="1" ${ui.slideIndex === deck.slides.length - 1 ? 'disabled' : ''}>下一页 →</button>
          </div>
        </div>
        <div class="pptx-stage">
          ${slideBody}
          <div class="pptx-foot"><span>${esc(slide.footnote || 'Skerry Native OOXML Compiler · <a:ea>/<a:latin>')}</span><span>Slide ${ui.slideIndex + 1} / ${deck.slides.length}</span></div>
        </div>
        <div class="bm-item" style="margin:0"><strong>演讲者备注（speaker_notes）</strong><small>${esc(slide.notes)}</small></div>
      </div>
    </div>`
  }

  return `<div class="view-stack">
    ${header}
    <div class="chat-stream">
      ${state.workbench.messages.map(m => {
        if (m.role === 'user') return `<div class="chat-msg user">${esc(m.text)}</div>`
        return `<div class="chat-msg">
          <div class="panel-head" style="margin-bottom:8px">
            <span class="tag-pill">${esc(m.skill)} · 只读知识 MCP</span>
            <button type="button" class="sb-btn ${m.filedBack ? '' : 'sb-btn-primary'}" data-file-back="${m.id}" ${m.filedBack ? 'disabled' : ''}>${m.filedBack ? '✓ 已沉淀至 Wiki 待审队列' : '＋ 一键沉淀回 Wiki 草稿 (File-Back)'}</button>
          </div>
          <div class="trace-box">${m.trace.map(t => `<span>▸ ${esc(t)}</span>`).join('')}</div>
          <h3 style="margin:0 0 8px;font-size:1rem">${esc(m.title)}</h3>
          <div style="display:grid;gap:8px;color:var(--text-secondary);line-height:1.78">${m.body.map(p => `<p style="margin:0">${renderInlineCitations(p, m.citations)}</p>`).join('')}</div>
        </div>`
      }).join('')}
    </div>

    <div class="panel-card" style="display:grid;gap:10px">
      <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
        <span class="panel-sub">快捷示例提问：</span>
        ${state.workbench.quickPrompts.map((qp, idx) => `<button type="button" class="sb-btn" data-quick-prompt="${idx}">${esc(qp.label)}</button>`).join('')}
      </div>
      <form id="agent-ask-form" style="display:flex;gap:8px">
        <input class="input-box" name="question" placeholder="输入示例问题体验知识 MCP 检索轨迹与引用核验…" />
        <button type="submit" class="sb-btn sb-btn-primary">发送示例问题</button>
      </form>
    </div>
  </div>`
}

function renderSettings() {
  const skill = state.skills.find(s => s.slug === ui.activeSkillSlug) || state.skills[0]
  return `<div class="view-stack">
    <div class="panel-card">
      <div class="panel-head"><h2>原生 dsh 实例与只读知识 MCP</h2><span class="tag-pill success">dsh 0.2.2-rc.5 · 已连接（示例）</span></div>
      <p class="panel-sub" style="margin:0 0 10px">模型供应商与本地文件凭据统一在 dsh 原生设置中管理；Skerry 仅提供独立只读 Streamable HTTP 知识服务与受管文件式 Skills 目录。</p>
      <pre class="reader-code" style="margin:0"><code>{
  "mcpServers": {
    "skerry-knowledge": {
      "transport": "streamable-http",
      "url": "http://127.0.0.1:9876/v1/mcp/knowledge"
    }
  }
}</code></pre>
    </div>

    <div class="skills-split">
      <aside class="panel-card">
        <div class="panel-head"><h3>5 大内置 Skills</h3></div>
        <div class="list-rows">
          ${state.skills.map(s => `<button type="button" class="row-item" style="${s.slug === skill.slug ? 'border-color:var(--accent);background:var(--accent-light)' : ''}" data-open-skill="${s.slug}">
            <div class="row-item-main"><strong>${esc(s.slug)}</strong><small>${esc(s.role)}</small></div>
            <span class="tag-pill neutral">文件包</span>
          </button>`).join('')}
        </div>
      </aside>

      <section class="panel-card" style="display:grid;gap:12px">
        <div class="panel-head" style="margin-bottom:0">
          <div><h3>~/.skerry/skills/${esc(skill.slug)}/</h3><span class="panel-sub">${esc(skill.summary)}</span></div>
          <span class="tag-pill success">${esc(skill.version)}</span>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          ${skill.files.map(f => `<span class="tag-pill neutral">${esc(f)}</span>`).join('')}
        </div>
        <pre class="reader-code" style="margin:0"><code>${esc(skill.preview)}</code></pre>
      </section>
    </div>
  </div>`
}

function render() {
  updateDraftBadge()
  titleEl.textContent = routes[ui.route] || '首页'
  document.querySelectorAll('[data-route]').forEach(el => {
    const active = el.dataset.route === ui.route || (el.dataset.route === 'knowledge' && ['agent', 'settings'].includes(ui.route) && el.closest('.mobile-dock'))
    el.classList.toggle('active', active)
    if (active) el.setAttribute('aria-current', 'page')
    else el.removeAttribute('aria-current')
  })

  if (ui.route === 'home') main.innerHTML = renderHome()
  else if (ui.route === 'reader') main.innerHTML = renderReader()
  else if (ui.route === 'timeline') main.innerHTML = renderTimeline()
  else if (ui.route === 'tasks') main.innerHTML = renderTasks()
  else if (ui.route === 'code-repo') main.innerHTML = renderRepos()
  else if (ui.route === 'knowledge') main.innerHTML = renderKnowledge()
  else if (ui.route === 'agent') main.innerHTML = renderAgent()
  else if (ui.route === 'settings') main.innerHTML = renderSettings()

  bindViewEvents()
}

function navigate(route) {
  if (!Object.hasOwn(routes, route)) route = 'home'
  ui.route = route
  if (location.hash !== `#${route}`) history.replaceState(null, '', `#${route}`)
  drawer.hidden = true
  render()
  main.scrollTop = 0
}

function bindViewEvents() {
  main.querySelectorAll('[data-jump]').forEach(el => el.addEventListener('click', () => navigate(el.dataset.jump)))
  main.querySelectorAll('[data-jump-pptx]').forEach(el => el.addEventListener('click', () => { ui.agentTab = 'pptx'; navigate('agent') }))
  main.querySelectorAll('[data-open-book]').forEach(el => el.addEventListener('click', () => {
    const book = state.books.find(b => b.id === el.dataset.openBook)
    if (!book) return
    ui.activeBookId = book.id
    ui.activeFileId = book.lastReadFile || book.files[0].id
    ui.readerMode = 'read'
    navigate('reader')
  }))
  main.querySelectorAll('[data-reader-mode]').forEach(el => el.addEventListener('click', () => { ui.readerMode = el.dataset.readerMode; render() }))
  main.querySelectorAll('[data-open-file]').forEach(el => el.addEventListener('click', () => {
    ui.activeFileId = el.dataset.openFile
    const book = state.books.find(b => b.id === ui.activeBookId)
    if (book) book.lastReadFile = ui.activeFileId
    render()
  }))
  main.querySelectorAll('[data-scroll-heading]').forEach(el => el.addEventListener('click', () => {
    document.getElementById(el.dataset.scrollHeading)?.scrollIntoView({ behavior: 'smooth', block: 'start' })
  }))
  document.getElementById('add-bookmark-form')?.addEventListener('submit', e => {
    e.preventDefault()
    const note = new FormData(e.target).get('note')?.toString().trim()
    if (!note) return
    const book = state.books.find(b => b.id === ui.activeBookId)
    const file = book?.files.find(f => f.id === ui.activeFileId)
    state.bookmarks.unshift({
      id: `bm-${Date.now()}`,
      bookId: book.id,
      fileId: file.id,
      heading: file.headings[0] || file.title,
      excerpt: file.title,
      note,
      createdAt: '刚刚',
    })
    showToast('已添加书签笔记（示例会话）')
    render()
  })

  // Timeline
  document.getElementById('memo-compose-form')?.addEventListener('submit', e => {
    e.preventDefault()
    const fd = new FormData(e.target)
    const content = fd.get('content')?.toString().trim()
    if (!content) return
    const tags = (fd.get('tags')?.toString() || '随记').split(/[,，]/).map(s => s.trim()).filter(Boolean)
    state.memos.unshift({
      id: `memo-${Date.now()}`,
      date: '2026-12-21',
      time: '刚刚',
      tags: tags.length ? tags : ['随记'],
      content,
      sketch: null,
    })
    showToast('小记已发布到时光机')
    render()
  })
  document.getElementById('memo-search')?.addEventListener('input', e => {
    ui.memoQuery = e.target.value
    render()
    const el = document.getElementById('memo-search')
    if (el) { el.focus(); el.setSelectionRange(el.value.length, el.value.length) }
  })
  main.querySelectorAll('[data-memo-tag]').forEach(el => el.addEventListener('click', () => { ui.memoTag = el.dataset.memoTag; render() }))
  main.querySelectorAll('[data-delete-memo]').forEach(el => el.addEventListener('click', () => {
    state.memos = state.memos.filter(m => m.id !== el.dataset.deleteMemo)
    showToast('已删除示例小记')
    render()
  }))

  // Tasks
  main.querySelectorAll('[data-task-mode]').forEach(el => el.addEventListener('click', () => { ui.taskMode = el.dataset.taskMode; render() }))
  main.querySelectorAll('[data-open-task]').forEach(el => el.addEventListener('click', () => { ui.activeTaskId = el.dataset.openTask; ui.taskMode = 'list'; navigate('tasks') }))
  main.querySelectorAll('[data-select-day]').forEach(el => el.addEventListener('click', () => { ui.selectedDay = el.dataset.selectDay; render() }))
  main.querySelectorAll('[data-toggle-subtask]').forEach(el => el.addEventListener('click', () => {
    const task = state.tasks.find(t => t.id === ui.activeTaskId)
    const st = task?.subtasks.find(s => s.id === el.dataset.toggleSubtask)
    if (!st) return
    st.status = st.status === 'done' ? 'todo' : 'done'
    showToast(`子任务已${st.status === 'done' ? '完成' : '恢复进行中'} · 当前进度 ${taskPercent(task)}%`)
    render()
  }))
  main.querySelectorAll('[data-toggle-short-task]').forEach(el => el.addEventListener('click', () => {
    const task = state.tasks.find(t => t.id === el.dataset.toggleShortTask)
    if (!task) return
    task.status = task.status === 'done' ? 'todo' : 'done'
    render()
  }))
  document.getElementById('add-progress-form')?.addEventListener('submit', e => {
    e.preventDefault()
    const text = new FormData(e.target).get('text')?.toString().trim()
    if (!text) return
    const task = state.tasks.find(t => t.id === ui.activeTaskId)
    task.progressLogs.unshift({ time: '刚刚', percent: taskPercent(task), text })
    showToast('已追加任务进展记录')
    render()
  })

  // Wiki
  main.querySelectorAll('[data-wiki-tab]').forEach(el => el.addEventListener('click', () => { ui.wikiTab = el.dataset.wikiTab; render() }))
  main.querySelectorAll('[data-open-topic]').forEach(el => el.addEventListener('click', () => { ui.activeTopicId = el.dataset.openTopic; ui.wikiTab = 'topics'; render() }))
  main.querySelectorAll('[data-publish-topic]').forEach(el => el.addEventListener('click', () => {
    const t = state.wiki.topics.find(x => x.id === el.dataset.publishTopic)
    if (!t) return
    t.status = 'published'
    t.revision += 1
    t.updatedAt = '刚刚'
    state.wiki.lintFindings = state.wiki.lintFindings.filter(f => !f.target.includes(t.title))
    showToast(`《${t.title}》已审核通过并发布为正式 Wiki`)
    render()
  }))

  // Agent & PPTX
  main.querySelectorAll('[data-agent-tab]').forEach(el => el.addEventListener('click', () => { ui.agentTab = el.dataset.agentTab; render() }))
  main.querySelectorAll('[data-slide-step]').forEach(el => el.addEventListener('click', () => {
    const max = state.workbench.pptxDeck.slides.length - 1
    ui.slideIndex = Math.max(0, Math.min(max, ui.slideIndex + Number(el.dataset.slideStep)))
    render()
  }))
  main.querySelectorAll('[data-file-back]').forEach(el => el.addEventListener('click', () => {
    const msg = state.workbench.messages.find(m => m.id === el.dataset.fileBack)
    if (!msg || msg.filedBack) return
    msg.filedBack = true
    const newId = `topic-fb-${Date.now()}`
    state.wiki.topics.unshift({
      id: newId,
      title: msg.title.slice(0, 26),
      status: 'draft',
      revision: 1,
      updatedAt: '刚刚（工作台沉淀）',
      summary: '从原生工作台高价值问答一键沉淀（File-Back）的待审核草稿。',
      links: ['topic-eviction'],
      markdown: msg.body,
      sources: msg.citations,
    })
    ui.activeTopicId = newId
    showToast('已沉淀回「书籍知识库」待审核草稿，可前往审核发布')
    render()
  }))
  main.querySelectorAll('[data-quick-prompt]').forEach(el => el.addEventListener('click', () => {
    const qp = state.workbench.quickPrompts[Number(el.dataset.quickPrompt)]
    if (!qp) return
    state.workbench.messages.push(
      { id: `u-${Date.now()}`, role: 'user', text: qp.label },
      { id: `a-${Date.now() + 1}`, role: 'assistant', skill: qp.skill, trace: qp.trace, title: qp.title, body: qp.body, citations: qp.citations, filedBack: false },
    )
    render()
    main.scrollTop = main.scrollHeight
  }))
  document.getElementById('agent-ask-form')?.addEventListener('submit', e => {
    e.preventDefault()
    const q = new FormData(e.target).get('question')?.toString().trim()
    if (!q) return
    state.workbench.messages.push(
      { id: `u-${Date.now()}`, role: 'user', text: q },
      {
        id: `a-${Date.now() + 1}`,
        role: 'assistant',
        skill: 'skerry-knowledge',
        trace: [
          `knowledge_search(base_id="kb-cache", query="${q.slice(0, 18)}") → 定位相关主题与原文`,
          'knowledge_read_source(file="01-fundamentals.md", lines="14-26") → 示例沙盒返回预置证据',
        ],
        title: `关于「${q.slice(0, 24)}」的示例检索结果`,
        body: [
          '静态沙盒不会真正调用大语言模型；在实际本地 Skerry 中，原生 dsh 会按「目录优先 → 关系跳转 → 原文核验」漏斗检索你本机的书籍知识库并返回可点击的版本化引用 [S1]。',
        ],
        citations: [state.wiki.topics[0].sources[0]],
        filedBack: false,
      },
    )
    render()
    main.scrollTop = main.scrollHeight
  })

  // Settings / Skills
  main.querySelectorAll('[data-open-skill]').forEach(el => el.addEventListener('click', () => { ui.activeSkillSlug = el.dataset.openSkill; render() }))

  // Global Citation Buttons inside active view
  main.querySelectorAll('[data-open-cite]').forEach(el => el.addEventListener('click', () => openEvidence(el.dataset.openCite)))
}

// Chrome Controls
document.querySelectorAll('[data-demo-theme]').forEach(btn => btn.addEventListener('click', () => {
  const next = themes[(themes.indexOf(root.dataset.theme) + 1) % themes.length]
  setTheme(next)
}))
document.querySelector('[data-demo-collapse]')?.addEventListener('click', () => shell.classList.toggle('collapsed'))
document.querySelector('[data-demo-reset]')?.addEventListener('click', () => {
  state = createInitialDemoState()
  ui.activeTopicId = 'topic-guardrails'
  ui.slideIndex = 0
  showToast('已重置全部示例数据')
  render()
})
document.getElementById('ev-close')?.addEventListener('click', () => { drawer.hidden = true })
document.addEventListener('keydown', e => { if (e.key === 'Escape') drawer.hidden = true })

function syncFromHash() {
  const raw = location.hash.replace(/^#/, '')
  const target = Object.hasOwn(routes, raw) ? raw : 'home'
  ui.route = target
  render()
}
window.addEventListener('hashchange', syncFromHash)

initTheme()
syncFromHash()
