<template>
  <section class="outline-preview" aria-label="演示分页预览">
    <p>
      <template v-if="preview.paging.requested.mode === 'auto'">自动页数将在故事板编排后确定，按讲解顺序与内容需要拆分、合并页面。</template>
      <template v-else-if="preview.paging.min_total === preview.paging.max_total">按 {{ preview.paging.preferred_total }} 页规划。</template>
      <template v-else>按指定时长编排；逐页讲述时间与封面时间一并计算。</template>
      页数含封面与所选附录。以下为报告材料，实际讲述分组将在编排时重组。
    </p>
    <details v-for="(section, index) in preview.sections" :key="`${index}-${section.title}`" :open="index === 0">
      <summary>{{ section.title }}</summary>
      <ol>
        <li v-for="(point, pointIndex) in preview.findings.slice(section.finding_start, section.finding_end)" :key="pointIndex">
          <span>{{ point.finding }}</span>
          <small v-if="point.limitations.length">{{ point.limitations.join(' · ') }}</small>
          <button v-for="ordinal in point.citation_indices" :key="ordinal" type="button" :title="sourceTitle(ordinal)" @click="emit('citation', ordinal - 1)">S{{ ordinal }}</button>
        </li>
      </ol>
    </details>
  </section>
</template>

<script setup lang="ts">
import type { PresentationOutlinePreview } from '@/api/wikiPresentation'

const props = defineProps<{ preview: PresentationOutlinePreview }>()
const emit = defineEmits<{ citation: [index: number] }>()

function sourceTitle(ordinal: number) {
  return props.preview.sources.find(source => source.index === ordinal)?.title || `来源 S${ordinal}`
}
</script>

<style scoped>
.outline-preview { display: grid; gap: 6px; padding: 10px 12px; border: 1px solid var(--accent-border); border-radius: 10px; }
.outline-preview p, .outline-preview ol { margin: 0; }
.outline-preview p, .outline-preview li, .outline-preview summary { color: var(--text-secondary); font-size: 12px; line-height: 1.6; overflow-wrap: anywhere; }
.outline-preview summary { font-weight: 650; cursor: pointer; }
.outline-preview li { margin: 5px 0; }
.outline-preview li small { display: block; color: var(--text-muted); }
.outline-preview li button {
  min-height: 28px; margin: 3px 5px 0 0; padding: 2px 6px;
  border: 1px solid var(--accent-border); border-radius: 7px; background: var(--accent-light);
  color: var(--accent); font: inherit; cursor: pointer;
}
</style>
