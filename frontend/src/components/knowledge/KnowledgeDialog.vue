<template>
  <MotionModal :model-value="open" size="wide" :aria-label="title" @update:model-value="!$event && emit('close')">
    <div class="knowledge-modal-card library-dialog">
      <header class="knowledge-modal-head">
        <h3>{{ title }}</h3>
        <slot name="actions" />
        <UiAction :icon="Close" :label="'关闭' + title" @click="emit('close')" />
      </header>
      <div class="knowledge-modal-body"><slot /></div>
    </div>
  </MotionModal>
</template>

<script setup lang="ts">
import { Close } from '@element-plus/icons-vue'
import MotionModal from '@/components/motion/MotionModal.vue'
import UiAction from '@/components/motion/UiAction'

defineProps<{ open: boolean; title: string }>()
const emit = defineEmits<{ close: [] }>()
</script>

<style scoped>
.library-dialog { height: min(84dvh, 900px); }
.library-dialog .knowledge-modal-head { display: flex; align-items: center; gap: 8px; }
.library-dialog h3 { margin: 0 auto 0 0; font-size: 18px; }
.library-dialog .knowledge-modal-body { flex: 1; display: block; }
@media (min-width: 769px) {
  :global(.motion-modal__panel.is-wide:has(> .library-dialog)) { width: min(1160px, calc(100vw - 64px)); }
}
</style>
