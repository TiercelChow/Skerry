<template>
  <section class="workbench-pdf" aria-label="PDF 文件预览">
    <div v-if="loading" class="pdf-status" role="status"><el-icon class="is-loading"><Loading /></el-icon><span>正在读取 PDF…</span></div>
    <p v-else-if="error" class="pdf-status pdf-error" role="alert">{{ error }}</p>
    <template v-else>
      <div class="pdf-navigation"><el-button data-icon-only text circle :disabled="page <= 1 || rendering" aria-label="上一页" @click="page -= 1"><el-icon><ArrowLeft /></el-icon></el-button><span>第 {{ page }} / {{ pages }} 页</span><el-button data-icon-only text circle :disabled="page >= pages || rendering" aria-label="下一页" @click="page += 1"><el-icon><ArrowRight /></el-icon></el-button></div>
      <div ref="container" class="pdf-canvas-wrap"><canvas ref="canvas" role="img" :aria-label="`PDF 第 ${page} 页，共 ${pages} 页`"></canvas></div>
    </template>
  </section>
</template>
<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, ArrowRight, Loading } from '@element-plus/icons-vue'
import * as pdfjs from 'pdfjs-dist'
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url'

const props = defineProps<{ blob: Blob }>()
pdfjs.GlobalWorkerOptions.workerSrc = workerUrl
const canvas = ref<HTMLCanvasElement | null>(null)
const container = ref<HTMLElement | null>(null)
const page = ref(1)
const pages = ref(0)
const loading = ref(true)
const rendering = ref(false)
const error = ref('')
let document: pdfjs.PDFDocumentProxy | undefined
let loadingTask: pdfjs.PDFDocumentLoadingTask | undefined
let renderTask: pdfjs.RenderTask | undefined
let generation = 0
let renderGeneration = 0
let resize: ResizeObserver | undefined
let disposed = false

async function release() {
  renderGeneration += 1
  renderTask?.cancel()
  renderTask = undefined
  const previous = loadingTask
  loadingTask = undefined; document = undefined
  if (previous) { try { await previous.destroy() } catch { /* Release remains best effort after cancellation. */ } }
}
async function load() {
  const current = ++generation
  loading.value = true; error.value = ''; pages.value = 0; page.value = 1
  await release()
  try {
    const bytes = new Uint8Array(await props.blob.arrayBuffer())
    if (disposed || current !== generation) return
    const task = pdfjs.getDocument({ data: bytes, isEvalSupported: false, useWorkerFetch: false, disableAutoFetch: true })
    loadingTask = task
    const pdf = await task.promise
    if (disposed || current !== generation) { await task.destroy(); return }
    document = pdf; pages.value = pdf.numPages; loading.value = false
    await nextTick()
    if (disposed || current !== generation) return
    resize?.disconnect(); resize = new ResizeObserver(() => { void paint() })
    if (container.value) resize.observe(container.value)
    await paint()
  } catch (failure) { if (!disposed && current === generation) { loading.value = false; error.value = failure instanceof Error ? failure.message : 'PDF 读取失败' } }
}
async function paint() {
  const pdf = document
  if (!pdf || !canvas.value || disposed) return
  const current = ++renderGeneration
  const old = renderTask; old?.cancel()
  if (old) { try { await old.promise } catch { /* A replacement paint owns the canvas next. */ } }
  if (current !== renderGeneration || disposed) return
  rendering.value = true
  try {
    const source = await pdf.getPage(page.value)
    if (current !== renderGeneration || disposed || !canvas.value) return
    const viewport = source.getViewport({ scale: 1 })
    const width = Math.max(1, container.value?.clientWidth ?? 300)
    const ratio = Math.min(window.devicePixelRatio || 1, 2)
    const scaled = source.getViewport({ scale: width / viewport.width * ratio })
    const target = canvas.value
    target.width = Math.ceil(scaled.width); target.height = Math.ceil(scaled.height)
    target.style.width = `${Math.ceil(scaled.width / ratio)}px`; target.style.height = `${Math.ceil(scaled.height / ratio)}px`
    const context = target.getContext('2d')
    if (!context) throw new Error('当前设备无法显示 PDF 页面')
    const task = source.render({ canvasContext: context, viewport: scaled }); renderTask = task
    await task.promise
  } catch (failure) {
    if (current === renderGeneration && !disposed && !(failure instanceof Error && failure.name === 'RenderingCancelledException')) error.value = failure instanceof Error ? failure.message : 'PDF 页面显示失败'
  } finally { if (current === renderGeneration) rendering.value = false }
}
watch(() => props.blob, () => { void load() })
watch(page, () => { void paint() })
onMounted(() => { void load() })
onBeforeUnmount(() => { disposed = true; generation += 1; resize?.disconnect(); void release() })
</script>
<style scoped>
.workbench-pdf { min-width: 0; }.pdf-navigation { display: flex; justify-content: space-between; align-items: center; margin-bottom: 12px; color: var(--text-muted); font-size: 12px; }.pdf-canvas-wrap { min-width: 0; overflow: hidden; border-radius: 8px; }.pdf-canvas-wrap canvas { display: block; max-width: 100%; height: auto; }.pdf-status { display: flex; align-items: center; gap: 8px; color: var(--text-muted); font-size: 12px; line-height: 1.7; padding-block: 18px; overflow-wrap: anywhere; }.pdf-error { color: var(--glass-danger-label); }
</style>
