<template>
  <div ref="root" class="workbench-markdown" :class="{ 'is-streaming': streaming }" v-html="html" @click="handleClick"></div>
</template>

<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue'
import { renderMarkdownDocument } from '@/markdown/renderMarkdown'
import type { WorkbenchArtifact, WorkbenchCitation } from '@/services/dsh/types'
import { citationMarkerMap, resolveRecordedLink, safeWorkbenchHref } from './reading'

const props = withDefaults(defineProps<{
  content: string; streaming?: boolean; citations?: WorkbenchCitation[]; artifacts?: WorkbenchArtifact[]
}>(), { streaming: false, citations: () => [], artifacts: () => [] })
const emit = defineEmits<{ citation: [value: WorkbenchCitation]; artifact: [value: WorkbenchArtifact] }>()
const html = ref('')
const root = ref<HTMLElement | null>(null)
let timer: ReturnType<typeof setTimeout> | undefined

function render() {
  clearTimeout(timer); timer = undefined
  // The shared parser sanitizes HTML first. Keep the result inert until URLs have been checked.
  const template = document.createElement('template')
  template.innerHTML = renderMarkdownDocument(props.content || '').html
  for (const image of template.content.querySelectorAll('img')) {
    const source = safeWorkbenchHref(image.getAttribute('src') ?? '', window.location.origin)
    if (source?.startsWith('/dsh/api/')) { image.src = source; image.removeAttribute('srcset') }
    else {
      const label = document.createElement('span')
      label.className = 'workbench-image-label'
      label.textContent = image.alt || '图片'
      image.replaceWith(label)
    }
  }
  for (const link of template.content.querySelectorAll('a')) {
    const href = link.getAttribute('href') ?? ''
    const recorded = resolveRecordedLink(href, props.citations, props.artifacts)
    if (recorded) {
      const button = document.createElement('button')
      button.type = 'button'; button.className = 'workbench-recorded-link'
      button.dataset[recorded.kind === 'citation' ? 'citationId' : 'artifactId'] = recorded.value.id
      button.textContent = link.textContent || (recorded.kind === 'citation' ? recorded.value.label : recorded.value.title)
      link.replaceWith(button)
    } else {
      const safe = safeWorkbenchHref(href, window.location.origin)
      if (!safe) link.replaceWith(...link.childNodes)
      else { link.href = safe; link.target = '_blank'; link.rel = 'noopener noreferrer' }
    }
  }
  const markers = citationMarkerMap(props.citations)
  if (markers.size) {
    const walker = document.createTreeWalker(template.content, NodeFilter.SHOW_TEXT)
    const texts: Text[] = []
    let node: Node | null
    while ((node = walker.nextNode())) if (!node.parentElement?.closest('a, button, code, pre, .katex, .mermaid')) texts.push(node as Text)
    for (const text of texts) {
      const fragment = document.createDocumentFragment()
      let cursor = 0
      for (const match of text.data.matchAll(/\[(S[1-9]\d*)\]/g)) {
        const citation = markers.get(match[1])
        if (!citation) continue
        const offset = match.index ?? 0
        fragment.append(text.data.slice(cursor, offset))
        const button = document.createElement('button')
        button.type = 'button'; button.className = 'workbench-citation-link'; button.dataset.citationId = citation.id
        button.textContent = match[0]; button.setAttribute('aria-label', `查看来源 ${citation.label}`)
        fragment.append(button); cursor = offset + match[0].length
      }
      if (cursor) { fragment.append(text.data.slice(cursor)); text.replaceWith(fragment) }
    }
  }
  html.value = template.innerHTML
}
function schedule() {
  if (!props.streaming || !html.value) { render(); return }
  if (timer === undefined) timer = setTimeout(render, 72)
}
function handleClick(event: MouseEvent) {
  const target = (event.target as Element).closest<HTMLElement>('[data-citation-id], [data-artifact-id]')
  if (!target) return
  if (target.dataset.citationId) {
    const citation = props.citations.find(value => value.id === target.dataset.citationId)
    if (citation) emit('citation', citation)
  } else {
    const artifact = props.artifacts.find(value => value.id === target.dataset.artifactId)
    if (artifact) emit('artifact', artifact)
  }
}
// dsh reprojects the full history for each live event. Reparse only if
// the text or a link target used by this Markdown document changed.
watch([
  () => props.content,
  () => props.streaming,
  () => JSON.stringify(props.citations.map(c => [c.id, c.label, c.href])),
  () => JSON.stringify(props.artifacts.map(a => [a.id, a.title, a.path, a.url, a.downloadUrl])),
], schedule, { immediate: true })
onBeforeUnmount(() => { clearTimeout(timer) })
</script>

<style scoped>
.workbench-markdown { min-width: 0; color: var(--text-secondary); font-size: 14px; line-height: 1.7; overflow-wrap: anywhere; }
@media (min-width: 1680px) {
  .workbench-markdown { font-size: 15px; line-height: 1.75; }
}
.workbench-markdown :deep(p),.workbench-markdown :deep(ul),.workbench-markdown :deep(ol),.workbench-markdown :deep(blockquote),.workbench-markdown :deep(pre),.workbench-markdown :deep(.table-scroll) { margin: .55em 0; }
.workbench-markdown :deep(h1),.workbench-markdown :deep(h2),.workbench-markdown :deep(h3),.workbench-markdown :deep(h4) { margin: .9em 0 .4em; line-height: 1.45; color: var(--text-primary); }
.workbench-markdown :deep(h1) { font-size: 1.5em; }.workbench-markdown :deep(h2) { font-size: 1.35em; }.workbench-markdown :deep(h3) { font-size: 1.15em; }
.workbench-markdown :deep(ul),.workbench-markdown :deep(ol) { padding-left: 1.5em; }.workbench-markdown :deep(li + li) { margin-top: .2em; }
.workbench-markdown :deep(blockquote) { padding: .2em 1em; border-left: 3px solid var(--accent-border); color: var(--text-muted); }
.workbench-markdown :deep(code) { padding: .12em .35em; background: var(--code-bg); border-radius: 5px; font-family: var(--font-mono); font-size: .9em; }
.workbench-markdown :deep(pre) { max-width: 100%; overflow: auto; padding: 14px; border-radius: 12px; border: 1px solid var(--border-faint); background: var(--bg-glass-subtle); }
.workbench-markdown :deep(pre code) { padding: 0; background: none; }
.workbench-markdown :deep(.table-scroll),.workbench-markdown :deep(.katex-display) { max-width: 100%; overflow-x: auto; }
.workbench-markdown :deep(table) { border-collapse: collapse; min-width: max-content; }.workbench-markdown :deep(th),.workbench-markdown :deep(td) { padding: 8px 12px; border: 1px solid var(--border-faint); }
.workbench-markdown :deep(a),.workbench-markdown :deep(.workbench-recorded-link) { color: var(--accent); text-decoration: underline; text-underline-offset: 3px; }
.workbench-markdown :deep(.workbench-recorded-link),.workbench-markdown :deep(.workbench-citation-link) { font: inherit; border: 0; cursor: pointer; }
.workbench-markdown :deep(.workbench-recorded-link) { background: none; padding: 0; text-align: inherit; }
.workbench-markdown :deep(.workbench-citation-link) { display: inline-flex; align-items: center; padding: 1px 5px; margin-inline: 2px; border-radius: 6px; background: var(--accent-light); color: var(--accent); font-size: 11px; line-height: 1.6; }
.workbench-markdown :deep(.workbench-image-label) { color: var(--text-muted); font-size: .9em; }.workbench-markdown :deep(img) { max-width: 100%; height: auto; }
@media (prefers-reduced-motion: no-preference) {
  .workbench-markdown.is-streaming { animation: workbench-text-enter var(--motion-fast) var(--ease-out); }
}
@keyframes workbench-text-enter { from { opacity: .4; } }
.workbench-markdown :deep(> :first-child) { margin-top: 0; }
.workbench-markdown :deep(> :last-child) { margin-bottom: 0; }
</style>
