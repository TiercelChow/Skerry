<template>
  <div v-if="items.length" class="workbench-interactions" aria-label="等待你的回应">
    <section v-for="item in items" :key="item.id" class="workbench-interaction knowledge-surface" data-glass="card" :aria-labelledby="headingId(item.id)">
      <header class="workbench-interaction-heading"><el-icon><Lock v-if="item.kind === 'approval'" /><ChatDotRound v-else /></el-icon><h2 :id="headingId(item.id)">{{ item.title || (item.kind === 'approval' ? '需要你的授权' : '需要补充信息') }}</h2><span v-if="item.responding" class="workbench-interaction-state" role="status">正在提交回应…</span></header>
      <template v-if="item.kind === 'approval'">
        <p v-if="item.description" class="workbench-interaction-description">{{ item.description }}</p>
        <details v-if="item.details != null" class="workbench-interaction-details"><summary>查看请求详情</summary><pre>{{ detailText(item.details) }}</pre></details>
        <div class="workbench-interaction-actions"><el-button v-for="(option, index) in item.options" :key="option.id" :type="index === 0 ? 'primary' : 'default'" :title="option.description" :loading="item.responding && responses[item.id] === option.id" :disabled="item.responding" @click="approve(item.id, option.id)">{{ option.label }}</el-button></div>
        <p v-if="!item.options.length" class="workbench-inline-error" role="alert">请求尚未提供可用的回应选项，请检查执行服务连接。</p>
      </template>
      <form v-else @submit.prevent="answer(item)">
        <fieldset v-for="question in item.questions" :key="question.id" class="workbench-question" :disabled="item.responding">
          <legend>{{ question.title }}</legend>
          <p v-if="question.description" class="workbench-interaction-description">{{ question.description }}</p>
          <el-checkbox-group v-if="question.multiple && question.options.length" :model-value="selections[questionAnswerKey(item.id, question.id)] || []" class="workbench-question-options" @update:model-value="setSelections(questionAnswerKey(item.id, question.id), $event)"><el-checkbox v-for="option in question.options" :key="option.id" :value="option.id"><span>{{ option.label }}<small v-if="option.description">{{ option.description }}</small></span></el-checkbox></el-checkbox-group>
          <el-radio-group v-else-if="question.options.length" :model-value="selections[questionAnswerKey(item.id, question.id)]?.[0] || ''" class="workbench-question-options" @update:model-value="setSelections(questionAnswerKey(item.id, question.id), [$event])"><el-radio v-for="option in question.options" :key="option.id" :value="option.id"><span>{{ option.label }}<small v-if="option.description">{{ option.description }}</small></span></el-radio></el-radio-group>
          <el-input v-if="question.allowText" v-model="texts[questionAnswerKey(item.id, question.id)]" type="textarea" :rows="2" resize="vertical" :aria-label="`${question.title}，补充回答`" :placeholder="question.options.length ? '也可以补充你的回答' : '请输入你的回答'" />
        </fieldset>
        <div class="workbench-interaction-actions"><el-button native-type="submit" type="primary" :loading="item.responding" :disabled="item.responding || !answersFor(item)">提交回答</el-button><span v-if="!answersFor(item)" class="workbench-field-caption">请完成全部问题后提交</span></div>
      </form>
      <p v-if="item.error" class="workbench-inline-error" role="alert">{{ item.error }}</p>
    </section>
  </div>
</template>

<script setup lang="ts">
import { reactive } from 'vue'
import { ElCheckbox, ElCheckboxGroup, ElRadio, ElRadioGroup } from 'element-plus'
import { ChatDotRound, Lock } from '@element-plus/icons-vue'
import type { QuestionAnswer, QuestionInteraction, WorkbenchInteraction } from '@/services/dsh/types'
import { completeQuestionAnswers, questionAnswerKey } from './inputPolicy'

defineProps<{ items: WorkbenchInteraction[] }>()
const emit = defineEmits<{ approval: [id: string, optionId: string]; questions: [id: string, answers: QuestionAnswer[]] }>()
const selections = reactive<Record<string, string[]>>({})
const texts = reactive<Record<string, string>>({})
const responses = reactive<Record<string, string>>({})
function headingId(id: string) { return `workbench-interaction-${encodeURIComponent(id)}` }
function detailText(value: unknown) {
  if (typeof value === 'string') return value
  try { return JSON.stringify(value, null, 2) } catch { return '无法显示请求详情' }
}
function setSelections(questionId: string, values: unknown) {
  selections[questionId] = Array.isArray(values) ? values.filter((value): value is string => typeof value === 'string') : []
}
function answersFor(item: QuestionInteraction) {
  const selected = Object.fromEntries(item.questions.map(question => [question.id, selections[questionAnswerKey(item.id, question.id)] ?? []]))
  const written = Object.fromEntries(item.questions.map(question => [question.id, texts[questionAnswerKey(item.id, question.id)] ?? '']))
  return completeQuestionAnswers(item.questions, selected, written)
}
function approve(id: string, optionId: string) {
  responses[id] = optionId
  emit('approval', id, optionId)
}
function answer(item: QuestionInteraction) {
  const answers = answersFor(item)
  if (!answers || item.responding) return
  emit('questions', item.id, answers)
}
</script>
