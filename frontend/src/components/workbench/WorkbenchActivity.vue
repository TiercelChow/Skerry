<template>
  <span class="workbench-activity" :data-phase="phase" role="status" aria-atomic="true">
    <span v-if="phase !== 'stopping'" class="activity-wave" aria-hidden="true">
      <i v-for="n in 5" :key="n" />
    </span>
    <span class="activity-label">{{ label }}</span>
  </span>
</template>

<script setup lang="ts">
import type { Activity } from './activity'
defineProps<{ phase: Activity['phase']; label: string }>()
</script>

<style scoped>
.workbench-activity {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-height: 22px;
  color: var(--text-muted);
  font: 400 13px/1.5 var(--font-sans);
}
.activity-wave {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  height: 16px;
  color: var(--accent);
}
.activity-wave i {
  width: 3px;
  height: 14px;
  border-radius: 3px;
  background: currentColor;
  transform: scaleY(.5);
}
.activity-wave i:first-child, .activity-wave i:last-child { height: 8px; }
.activity-wave i:nth-child(2), .activity-wave i:nth-child(4) { height: 12px; }
[data-phase="reply"] .activity-wave { color: var(--text-muted); transform: scaleY(.7); }
@media (prefers-reduced-motion: no-preference) {
  .activity-wave i { animation: tide 1.6s ease-in-out infinite; }
  /* Start mid-cycle so even a short tool call has a visible travelling crest. */
  .activity-wave i:nth-child(1) { animation-delay: -.68s; }
  .activity-wave i:nth-child(2) { animation-delay: -.54s; }
  .activity-wave i:nth-child(3) { animation-delay: -.4s; }
  .activity-wave i:nth-child(4) { animation-delay: -.26s; }
  .activity-wave i:nth-child(5) { animation-delay: -.12s; }
  [data-phase="thinking"] .activity-label { animation: breathe 3.2s ease-in-out infinite; }
  [data-phase="reply"] .activity-label { animation: appear var(--motion-normal) var(--ease-out); }
}
@keyframes tide {
  0%, 100% { transform: scaleY(.32); opacity: .45; }
  42% { transform: scaleY(1); opacity: 1; }
  80% { transform: scaleY(.4); opacity: .56; }
}
@keyframes breathe { 50% { color: var(--text-primary); } }
@keyframes appear { from { opacity: 0; } }
</style>
