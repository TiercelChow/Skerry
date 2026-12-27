<template>
  <div class="knowledge-page">
    <header class="page-header knowledge-heading">
      <div>
        <h1 class="page-title">{{ title }}</h1>
      </div>
      <div class="header-actions"><slot name="actions" /></div>
    </header>

    <section class="knowledge-content" aria-label="知识库内容"><slot /></section>
  </div>
</template>

<script setup lang="ts">
import { useRoute } from 'vue-router'
import { useMobileSubnav } from '@/composables/useMobileSubnav'

defineProps<{ title: string }>()

const tabs = [
  { path: '/knowledge', label: '知识库' },
  { path: '/knowledge/agent', label: '工作台' },
  { path: '/knowledge/settings', label: '配置' },
]

const route = useRoute()
useMobileSubnav(() => ({
  label: '书籍知识功能',
  items: tabs.map(item => ({ id: item.path, label: item.label, to: item.path, active: route.path === item.path })),
}))
</script>
