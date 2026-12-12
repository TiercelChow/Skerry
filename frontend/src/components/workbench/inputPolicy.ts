import type { QuestionAnswer, QuestionItem } from '@/services/dsh/types'

/** Only an intentional, non-IME Enter submits the composer. */
export function isComposerSubmitKey(event: Pick<KeyboardEvent, 'key' | 'shiftKey' | 'isComposing' | 'keyCode'>): boolean {
  return event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229
}

/** Native question IDs may repeat across separate tool calls and Sessions. */
export function questionAnswerKey(requestId: string, questionId: string): string {
  return JSON.stringify([requestId, questionId])
}

export function completeQuestionAnswers(
  questions: readonly QuestionItem[],
  selections: Readonly<Record<string, readonly string[]>>,
  texts: Readonly<Record<string, string>>,
): QuestionAnswer[] | null {
  const answers: QuestionAnswer[] = []
  for (const question of questions) {
    const choices = [...new Set(Object.prototype.hasOwnProperty.call(selections, question.id) ? selections[question.id] : [])]
    const allowed = new Set(question.options.map(option => option.id))
    if (choices.some(choice => !allowed.has(choice)) || (!question.multiple && choices.length > 1)) return null
    const text = question.allowText && Object.prototype.hasOwnProperty.call(texts, question.id) ? texts[question.id].trim() : ''
    if (!choices.length && !text) return null
    answers.push({ questionId: question.id, selections: choices, text })
  }
  return answers.length ? answers : null
}
