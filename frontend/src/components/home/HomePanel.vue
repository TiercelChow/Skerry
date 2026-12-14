<template>
  <section class="home-panel glass-surface" data-glass="card" :aria-busy="loading && !ready" :aria-label="title">
    <header><div><h2>{{ title }}</h2><p v-if="subtitle">{{ subtitle }}</p></div><RouterLink class="panel-link" :to="to" :aria-label="`查看全部${title}`" :title="`查看全部${title}`"><el-icon><ArrowRight /></el-icon></RouterLink></header>
    <div v-if="loading && !ready" class="home-skeleton" aria-label="加载中"><i v-for="n in 3" :key="n"></i></div>
    <div v-else-if="!ready && error" class="home-empty"><span>{{ error }}</span><button type="button" @click="$emit('retry')">重试</button></div>
    <template v-else>
      <p v-if="error" class="home-stale">更新失败，暂时显示上次结果 <button type="button" @click="$emit('retry')">重试</button></p>
      <slot v-if="ready" />
      <p v-else class="home-empty">暂时无法读取</p>
    </template>
  </section>
</template>
<script setup lang="ts">
import { ArrowRight } from '@element-plus/icons-vue'
import type { RouteLocationRaw } from 'vue-router'
defineProps<{title:string; subtitle?:string; to:RouteLocationRaw; loading:boolean; ready:boolean; error?:string|null}>()
defineEmits<{retry:[]}>()
</script>
<style scoped>
.home-panel { min-width:0; padding:20px 22px; border:1px solid var(--border-faint); border-radius:var(--radius-content); }
header { display:flex; justify-content:space-between; align-items:center; gap:12px; margin-bottom:12px; }
header > div { min-width:0; }
h2 { margin:0; font-size:16px; font-weight:660; letter-spacing:var(--tracking-tight); line-height:1.35; }
header p { margin:3px 0 0; color:var(--text-faint); font-size:12px; line-height:1.45; }
.panel-link { display:inline-flex; align-items:center; justify-content:center; width:34px; min-height:34px; flex:none; color:var(--text-faint); font-size:16px; text-decoration:none; border-radius:9px; transition:transform var(--motion-fast) var(--ease-spring-snappy),background-color var(--motion-fast) ease,color var(--motion-fast) ease; }
.panel-link:active { transform:scale(.94); background:var(--bg-active); }
.panel-link:hover { color:var(--text-primary); background:var(--bg-hover); }
.home-empty { display:grid; justify-items:start; gap:6px; margin:0; padding:20px 0; color:var(--text-muted); font-size:13.5px; line-height:1.6; }
button { min-height:38px; border:0; background:transparent; color:var(--accent); font-weight:580; cursor:pointer; padding:0 8px; font:inherit; }
.home-stale { color:var(--text-muted); font-size:12px; }
.home-skeleton { display:grid; gap:10px; padding:4px 0; }
.home-skeleton i { display:block; height:54px; border-radius:12px; background:var(--surface-subtle); }
@media(max-width:768px) { .home-panel { padding:16px; } .panel-link { width:44px; min-height:44px; } }
@media(prefers-reduced-motion:reduce) { .panel-link { transition:none; transform:none !important; } }
</style>
