import type { NativeContext } from './native'
import { unwrap } from './native'
import type { WorkbenchInteraction, QuestionAnswer } from './types'
export function installInteractions(ctx: NativeContext, includes: (id: string) => boolean, publish: (items: WorkbenchInteraction[]) => void) {
  const cards = new Map<string, WorkbenchInteraction>()
  const answers = new Map<string, (value: unknown) => void>()
  const submittedContinued = new Set<string>()
  const update = () => publish([...cards.values()])
  const questionCard = (id: string, sessionId: string, questions: any[]) => ({ id, kind: 'question' as const, sessionId, title: '需要补充信息', questions: questions.map(q => ({ id: q.id, title: q.question, description: q.detail, multiple: q.multiSelect, allowText: true, options: (q.options || []).map((o: any) => ({ id: o.label, label: o.label, description: o.description })) })) })
  ctx.remote.$on('approval/request', function (this: NativeContext, request: any, next: () => Promise<unknown>) {
    const sessionId = ctx.sessions.scopeOf(this)
    if (!sessionId || !includes(sessionId)) return next()
    const id = `approval:${sessionId}:${request.callId || crypto.randomUUID()}`
    return new Promise((resolve, reject) => {
      const finish = (value: unknown) => { cleanup(); resolve(value) }
      const abort = () => { cleanup(); reject(request.signal?.reason || new Error('授权请求已结束')) }
      const cleanup = () => { request.signal?.removeEventListener('abort', abort); cards.delete(id); answers.delete(id); update() }
      cards.set(id, { id, kind: 'approval', sessionId, title: `允许 ${request.toolName} 执行？`, description: request.displayReason?.zh || request.reason || request.toolName, details: request.displayReason, options: [{ id: 'allowed-once', label: '允许本次' }, { id: 'rejected', label: '拒绝' }] })
      answers.set(id, finish); request.signal?.addEventListener('abort', abort, { once: true }); update()
      if (request.signal?.aborted) abort()
    })
  })
  ctx.remote.$on('user-questions/request', async function (this: NativeContext, request: any, next: () => Promise<unknown>) {
    const sessionId = ctx.sessions.scopeOf(this)
    if (!sessionId || !includes(sessionId)) return next()
    const callId = request.wait?.callId
    const id = `question:${sessionId}:${callId || crypto.randomUUID()}`
    const aborter = new AbortController()
    const signal = aborter.signal
    const forwardAbort = () => aborter.abort(request.signal?.reason)
    request.signal?.addEventListener('abort', forwardAbort, { once: true })
    if (request.signal?.aborted) forwardAbort()
    let claim: any; let ended: Promise<unknown> | undefined
    try {
      if (request.wait?.timed && callId) {
        claim = ctx.remote.userQuestions.attachWait(sessionId, callId, signal)
        const iterator = claim[Symbol.asyncIterator]()
        const opening = await iterator.next()
        if (opening.done) return next()
        const closure: Promise<unknown> = iterator.next().then(() => { throw new Error('问题已由其他界面处理或等待已结束') })
        ended = closure
        void closure.catch(() => {})
      }
      const result = new Promise((resolve, reject) => {
        cards.set(id, questionCard(id, sessionId, request.questions)); answers.set(id, resolve); update()
        const abort = () => reject(signal.reason || new Error('提问已结束'))
        signal.addEventListener('abort', abort, { once: true })
        if (signal.aborted) abort()
      })
      return await (ended ? Promise.race([result, ended]) : result)
    } finally {
      cards.delete(id); answers.delete(id); update()
      // Native Host owns timed-claim acceptance: don't abort before it receives the answer.
      const cleanup = () => { request.signal?.removeEventListener('abort', forwardAbort); aborter.abort(); claim?.dispose() }
      if (ended) void ended.catch(() => {}).finally(cleanup)
      else cleanup()
    }
  })
  return {
    async approval(id: string, option: string) {
      const card = cards.get(id)
      if (card?.kind !== 'approval' || !card.options.some(o => o.id === option) || !answers.has(id)) throw new Error('该授权请求已经结束')
      answers.get(id)!(option)
    },
    async questions(id: string, value: QuestionAnswer[]) {
      const card = cards.get(id)
      if (card?.kind !== 'question') throw new Error('该提问已经结束')
      if (value.length !== card.questions.length || new Set(value.map(v => v.questionId)).size !== value.length || card.questions.some(q => { const v = value.find(v => v.questionId === q.id); return !v || (!v.selections.length && !v.text.trim()) || (!q.multiple && v.selections.length > 1) || v.selections.some(s => !q.options.some(o => o.id === s)) })) throw new Error('请完整回答所有问题')
      const response = { answers: value.map(a => ({ id: a.questionId, selected: a.selections, ...(a.text.trim() ? { custom: a.text.trim() } : {}) })) }
      if (answers.has(id)) answers.get(id)!(response)
      else {
        if (card.responding) return
        card.responding = true; card.error = ''; update()
        try {
          const accepted = unwrap(await ctx.remote.userQuestions.answer(card.sessionId, id.split(':').slice(2).join(':'), response))
          if (accepted) submittedContinued.add(id)
          cards.delete(id); update()
          if (!accepted) throw new Error('该提问已由其他界面处理，请等待会话更新')
        } catch (error) { if (cards.has(id)) { card.responding = false; card.error = error instanceof Error ? error.message : '回答未能提交'; update() }; throw error }
      }
    },
    reconcile(sessionId: string, projection: any) {
      for (const id of submittedContinued) if (id.startsWith(`question:${sessionId}:`) && !(projection?.active || []).some((p: any) => id === `question:${sessionId}:${p.callId}`)) submittedContinued.delete(id)
      for (const pending of projection?.active || []) {
        const id = `question:${sessionId}:${pending.callId}`
        if (pending.state === 'continued' && !cards.has(id) && !submittedContinued.has(id)) cards.set(id, questionCard(id, sessionId, pending.questions))
      }
      for (const [id, card] of cards) if (card.kind === 'question' && card.sessionId === sessionId && !answers.has(id) && !(projection?.active || []).some((p: any) => id === `question:${sessionId}:${p.callId}`)) cards.delete(id)
      update()
    },
  }
}
