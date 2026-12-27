<template>
  <section
    ref="wheelRootRef"
    class="book-wheel-shell"
    tabindex="0"
    aria-label="3D 精装书架转盘（支持滚轮、点击与方向键切换）"
    @wheel.prevent="onWheel"
    @keydown="onKeydown"
  >
    <!-- Arc-Fan Turntable Stage -->
    <div
      ref="stageRef"
      class="wheel-stage"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
    >
      <div
        v-for="(book, idx) in books"
        :key="book.id"
        class="wheel-card"
        :class="{ 'is-focused': idx === focusedIndex }"
        :style="cardStyle(book, idx)"
        :title="bookTooltip(book)"
        @click="onCardClick(book, idx)"
        @contextmenu.prevent="emit('context', book, $event)"
      >
        <span class="wc-spine" :style="{ background: spineGradient(book) }" aria-hidden="true"></span>
        <span class="wc-fore-edge" aria-hidden="true"></span>
        <span v-if="book.name.trim()" class="wc-monogram" aria-hidden="true">{{ book.name.trim().charAt(0).toUpperCase() }}</span>
        <span v-if="progressPercent(book) > 0 && progressPercent(book) < 100" class="wc-ribbon" aria-hidden="true"></span>

        <div class="wc-top">
          <span class="wc-badge" :style="badgeStyle(book)">{{ kindLabel(book.kind) }}</span>
          <span v-if="book.category" class="wc-cat">{{ book.category }}</span>
        </div>

        <div class="wc-center">
          <span class="wc-rule" :style="{ background: paletteOf(book).rule }"></span>
          <h3 class="wc-title">{{ book.name }}</h3>
        </div>

        <div class="wc-bottom">
          <div class="wc-progress-row">
            <span>{{ bookProgressLabel(book) }}</span>
            <span v-if="progressPercent(book) > 0">{{ progressPercent(book) }}%</span>
          </div>
          <div class="wc-track">
            <span class="wc-fill" :style="{ width: `${progressPercent(book)}%` }"></span>
          </div>
        </div>
      </div>
    </div>

    <!-- Tactile Dial Controls -->
    <div class="wheel-dial" aria-label="书轮切换">
      <button
        data-icon-only
        type="button"
        class="dial-arrow"
        :disabled="!canStepPrev"
        aria-label="上一本书"
        @click="step(-1)"
      >
        <el-icon><ArrowLeft /></el-icon>
      </button>
      <div class="dial-dots" role="tablist" aria-label="书籍位置">
        <button
          v-for="(book, idx) in books"
          :key="book.id"
          type="button"
          class="dial-dot"
          :class="{ active: idx === focusedIndex }"
          :aria-label="book.name"
          :aria-selected="idx === focusedIndex"
          @click="snapTo(idx)"
        />
      </div>
      <span class="dial-counter">{{ focusedIndex + 1 }} / {{ books.length }}</span>
      <button
        data-icon-only
        type="button"
        class="dial-arrow"
        :disabled="!canStepNext"
        aria-label="下一本书"
        @click="step(1)"
      >
        <el-icon><ArrowRight /></el-icon>
      </button>
    </div>

    <!-- Focused Book Spotlight Card -->
    <div v-if="focusedBook" class="wheel-spotlight glass-surface" data-glass="card">
      <div class="spotlight-copy">
        <div class="spotlight-head">
          <h3>{{ focusedBook.name }}</h3>
          <span class="spotlight-kind">{{ kindLabel(focusedBook.kind) }}</span>
          <span v-if="focusedBook.category" class="spotlight-cat">{{ focusedBook.category }}</span>
        </div>
        <p class="spotlight-desc" :title="focusedBook.description || focusedBook.path">
          {{ focusedBook.description || focusedBook.path }}
        </p>
        <div class="spotlight-progress-row">
          <span>{{ bookProgressLabel(focusedBook) }}</span>
          <div class="spotlight-track">
            <span class="spotlight-fill" :style="{ width: `${progressPercent(focusedBook)}%` }"></span>
          </div>
          <span class="spotlight-pct">{{ progressPercent(focusedBook) }}%</span>
        </div>
      </div>

      <div class="spotlight-actions">
        <el-button type="primary" class="spotlight-open-btn" @click="emit('open', focusedBook)">
          <el-icon><Reading /></el-icon>
          <span>{{ focusedBook.progress ? '继续阅读' : '开始阅读' }}</span>
        </el-button>
        <el-button class="spotlight-secondary-btn" @click="emit('edit', focusedBook)">
          <el-icon><EditPen /></el-icon>
          <span>编辑</span>
        </el-button>
        <button
          data-icon-only
          type="button"
          class="ui-icon-action is-danger"
          aria-label="移除书籍"
          title="移除书籍"
          @click="emit('remove', focusedBook)"
        >
          <el-icon><Delete /></el-icon>
        </button>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, ArrowRight, Delete, EditPen, Reading } from '@element-plus/icons-vue'
import type { ReaderBook } from '@/api/reader'
import { useAppStore } from '@/stores/app'
import { bookProgressLabel, bookProgressRatio } from '@/utils/readerBooks'
import {
  computeDesktopWheelPose,
  coverPalette,
  shouldWheelLoop,
  signedWheelDelta,
} from '@/utils/bookWheelModel'

const props = defineProps<{ books: ReaderBook[] }>()
const emit = defineEmits<{
  open: [book: ReaderBook]
  edit: [book: ReaderBook]
  remove: [book: ReaderBook]
  context: [book: ReaderBook, event: MouseEvent]
}>()

const appStore = useAppStore()
const wheelRootRef = ref<HTMLElement | null>(null)
const stageRef = ref<HTMLElement | null>(null)
const stageWidth = ref(960)

const position = ref(0)
const targetIndex = ref(0)
let velocity = 0
let rafId: number | null = null
let lastFrameTime = 0
let dragActive = false
let dragMoved = false
let dragStartX = 0
let dragStartPos = 0
let lastPointerX = 0
let lastPointerTime = 0
let wheelAccumulator = 0
let wheelResetTimer: number | null = null
let resizeObserver: ResizeObserver | null = null

function normalizeIndex(raw: number): number {
  const n = props.books.length
  if (n <= 0) return 0
  if (!shouldWheelLoop(n)) return Math.max(0, Math.min(n - 1, Math.round(raw)))
  return ((Math.round(raw) % n) + n) % n
}

const focusedIndex = computed(() => normalizeIndex(targetIndex.value))
const focusedBook = computed(() => props.books[focusedIndex.value] ?? props.books[0] ?? null)
const canStepPrev = computed(() => shouldWheelLoop(props.books.length) || focusedIndex.value > 0)
const canStepNext = computed(() => shouldWheelLoop(props.books.length) || focusedIndex.value < props.books.length - 1)

watch(() => props.books.length, len => {
  if (len <= 0) {
    position.value = 0
    targetIndex.value = 0
    return
  }
  if (targetIndex.value >= len) {
    targetIndex.value = 0
    position.value = 0
  }
})

function startSpring() {
  if (rafId !== null) return
  lastFrameTime = performance.now()
  const tick = (now: number) => {
    const dt = Math.min(0.032, Math.max(0.004, (now - lastFrameTime) / 1000))
    lastFrameTime = now
    const n = props.books.length
    if (n <= 0 || dragActive) {
      rafId = null
      return
    }
    const diff = signedWheelDelta(targetIndex.value, position.value, n)
    const stiffness = 175
    const damping = 24
    const accel = diff * stiffness - velocity * damping
    velocity += accel * dt
    position.value += velocity * dt

    if (shouldWheelLoop(n)) {
      position.value = ((position.value % n) + n) % n
    }

    if (Math.abs(diff) < 0.0015 && Math.abs(velocity) < 0.004) {
      position.value = focusedIndex.value
      velocity = 0
      rafId = null
      return
    }
    rafId = requestAnimationFrame(tick)
  }
  rafId = requestAnimationFrame(tick)
}

function snapTo(idx: number) {
  targetIndex.value = normalizeIndex(idx)
  startSpring()
}

function step(delta: number) {
  const n = props.books.length
  if (n <= 1) return
  if (shouldWheelLoop(n)) {
    targetIndex.value = normalizeIndex(focusedIndex.value + delta)
  } else {
    targetIndex.value = Math.max(0, Math.min(n - 1, focusedIndex.value + delta))
  }
  startSpring()
}

function onWheel(e: WheelEvent) {
  const primary = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY
  wheelAccumulator += primary
  if (wheelResetTimer !== null) window.clearTimeout(wheelResetTimer)
  wheelResetTimer = window.setTimeout(() => { wheelAccumulator = 0 }, 180)
  if (Math.abs(wheelAccumulator) >= 48) {
    step(wheelAccumulator > 0 ? 1 : -1)
    wheelAccumulator = 0
  }
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'ArrowLeft') {
    e.preventDefault()
    step(-1)
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    step(1)
  } else if (e.key === 'Enter' && focusedBook.value) {
    e.preventDefault()
    emit('open', focusedBook.value)
  }
}

function onPointerDown(e: PointerEvent) {
  if (e.button !== 0) return
  dragActive = true
  dragMoved = false
  dragStartX = e.clientX
  dragStartPos = position.value
  lastPointerX = e.clientX
  lastPointerTime = performance.now()
  velocity = 0
}

function onPointerMove(e: PointerEvent) {
  if (!dragActive) return
  const dx = e.clientX - dragStartX
  if (!dragMoved) {
    if (Math.abs(dx) <= 6) return
    dragMoved = true
    try { ;(e.currentTarget as HTMLElement)?.setPointerCapture(e.pointerId) } catch {}
  }
  const notchPx = Math.max(140, stageWidth.value * 0.16)
  const now = performance.now()
  const dt = Math.max(1, now - lastPointerTime)
  velocity = -((e.clientX - lastPointerX) / notchPx) / (dt / 1000)
  lastPointerX = e.clientX
  lastPointerTime = now

  let next = dragStartPos - dx / notchPx
  const n = props.books.length
  if (!shouldWheelLoop(n) && n > 0) {
    if (next < 0) next *= 0.35
    else if (next > n - 1) next = n - 1 + (next - (n - 1)) * 0.35
  }
  position.value = next
}

function onPointerUp(e: PointerEvent) {
  if (!dragActive) return
  dragActive = false
  try { ;(e.currentTarget as HTMLElement)?.releasePointerCapture(e.pointerId) } catch {}
  if (dragMoved) {
    const projected = position.value + velocity * 0.12
    targetIndex.value = normalizeIndex(projected)
    startSpring()
  }
}

function onCardClick(book: ReaderBook, idx: number) {
  if (dragMoved) {
    dragMoved = false
    return
  }
  if (idx === focusedIndex.value) {
    emit('open', book)
  } else {
    snapTo(idx)
  }
}

function paletteOf(book: ReaderBook) {
  return coverPalette(book.id || book.name, book.kind, appStore.theme)
}

function spineGradient(book: ReaderBook) {
  const p = paletteOf(book)
  return `linear-gradient(90deg, ${p.spine} 0%, rgba(0,0,0,0.08) 62%, rgba(255,255,255,0.22) 86%, transparent 100%)`
}

function badgeStyle(book: ReaderBook) {
  const p = paletteOf(book)
  return { background: p.badgeBg, color: p.badgeText }
}

function cardStyle(book: ReaderBook, idx: number) {
  const delta = signedWheelDelta(idx, position.value, props.books.length)
  const pose = computeDesktopWheelPose(delta, stageWidth.value)
  const p = paletteOf(book)
  const cardW = Math.max(166, Math.min(200, Math.round(stageWidth.value * 0.165)))
  const cardH = Math.round(cardW * 1.42)
  return {
    width: `${cardW}px`,
    height: `${cardH}px`,
    marginLeft: `${-cardW / 2}px`,
    background: `linear-gradient(148deg, ${p.surface} 0%, ${p.surfaceDeep} 100%)`,
    color: p.title,
    borderColor: p.rim,
    transform: `translate3d(${pose.x}px, ${pose.y}px, 0) rotate(${pose.rotateZ}deg) scale(${pose.scale})`,
    opacity: pose.opacity,
    zIndex: pose.zIndex,
    pointerEvents: pose.visible ? 'auto' as const : 'none' as const,
    visibility: pose.visible ? 'visible' as const : 'hidden' as const,
  }
}

function kindLabel(kind: string) {
  return kind === 'pdf' ? 'PDF' : kind === 'epub' ? 'EPUB' : '文集'
}

function progressPercent(book: ReaderBook) {
  return Math.round(bookProgressRatio(book) * 100)
}

function bookTooltip(book: ReaderBook) {
  return `${book.name}${book.description ? `\n${book.description}` : ''}\n${book.path}`
}

onMounted(() => {
  if (stageRef.value) {
    stageWidth.value = stageRef.value.clientWidth || 960
    resizeObserver = new ResizeObserver(entries => {
      const w = entries[0]?.contentRect.width
      if (w && w > 0) stageWidth.value = w
    })
    resizeObserver.observe(stageRef.value)
  }
})

onBeforeUnmount(() => {
  if (rafId !== null) cancelAnimationFrame(rafId)
  if (wheelResetTimer !== null) window.clearTimeout(wheelResetTimer)
  resizeObserver?.disconnect()
})
</script>

<style scoped>
.book-wheel-shell {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
  outline: none;
  padding: 2px 0 4px;
  user-select: none;
}

.wheel-stage {
  position: relative;
  width: 100%;
  height: clamp(276px, 34vh, 326px);
  overflow: hidden;
  cursor: grab;
  touch-action: pan-y;
}
.wheel-stage:active { cursor: grabbing; }

.wheel-card {
  position: absolute;
  top: 14px;
  left: 50%;
  border-radius: 6px 16px 16px 6px;
  border: 1px solid transparent;
  padding: 16px 16px 16px 24px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  overflow: hidden;
  cursor: pointer;
  box-shadow: 0 18px 36px -14px rgba(0, 0, 0, 0.34), 0 4px 12px -4px rgba(0, 0, 0, 0.16);
  will-change: transform, opacity;
  transition: box-shadow var(--motion-fast) var(--ease-emphasized);
}
.wheel-card.is-focused {
  box-shadow: 0 26px 52px -14px rgba(0, 0, 0, 0.44), 0 6px 18px -4px rgba(0, 0, 0, 0.22);
}

.wc-spine {
  position: absolute;
  inset: 0 auto 0 0;
  width: 12px;
  pointer-events: none;
}
.wc-fore-edge {
  position: absolute;
  top: 3%;
  right: 1px;
  width: 3px;
  height: 94%;
  border-radius: 0 2px 2px 0;
  background: rgba(255, 255, 255, 0.16);
  pointer-events: none;
}
.wc-monogram {
  position: absolute;
  right: 10px;
  bottom: 24px;
  font-family: var(--font-display);
  font-size: 74px;
  font-weight: 800;
  line-height: 1;
  opacity: 0.05;
  pointer-events: none;
}
.wc-ribbon {
  position: absolute;
  top: 0;
  right: 18px;
  width: 8px;
  height: 22px;
  border-radius: 0 0 3px 3px;
  background: var(--accent);
  opacity: 0.92;
  pointer-events: none;
}

.wc-top {
  display: flex;
  align-items: center;
  gap: 6px;
  position: relative;
  z-index: 1;
}
.wc-badge {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: 0.03em;
}
.wc-cat {
  font-size: 11px;
  opacity: 0.72;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wc-center {
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  gap: 10px;
  margin-top: -12px;
}
.wc-rule {
  width: 24px;
  height: 2px;
  border-radius: 2px;
}
.wc-title {
  margin: 0;
  font-family: var(--font-display);
  font-size: 17.5px;
  font-weight: 700;
  line-height: 1.35;
  letter-spacing: -0.02em;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
  overflow: hidden;
}

.wc-bottom {
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.wc-progress-row {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
  opacity: 0.82;
  font-variant-numeric: tabular-nums;
}
.wc-track {
  height: 3.5px;
  border-radius: 999px;
  background: rgba(128, 128, 140, 0.25);
  overflow: hidden;
}
.wc-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
}

/* Dial controls */
.wheel-dial {
  display: inline-flex;
  align-items: center;
  gap: 12px;
}
.dial-arrow {
  width: 30px;
  height: 30px;
  border-radius: 999px;
  border: 1px solid var(--border-subtle);
  background: var(--glass-control-fill);
  color: var(--text-secondary);
  display: grid;
  place-items: center;
  cursor: pointer;
  transition: background-color var(--motion-fast) ease, color var(--motion-fast) ease;
}
.dial-arrow:hover:not(:disabled) {
  background: var(--glass-selection-fill);
  color: var(--text-primary);
}
.dial-dots {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.dial-dot {
  width: 6px;
  height: 6px;
  border-radius: 999px;
  border: 0;
  padding: 0;
  background: var(--border-strong);
  cursor: pointer;
  transition: width 220ms var(--ease-spring-snappy), background-color 180ms ease;
}
.dial-dot.active {
  width: 20px;
  background: var(--accent);
}
.dial-counter {
  font-size: 12px;
  color: var(--text-faint);
  font-variant-numeric: tabular-nums;
}

/* Spotlight Bar */
.wheel-spotlight {
  width: min(760px, 100%);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
  padding: 18px 22px;
  border-radius: var(--radius-content);
  border: 1px solid var(--border-faint);
}
.spotlight-copy {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.spotlight-head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.spotlight-head h3 {
  margin: 0;
  font-family: var(--font-display);
  font-size: 18px;
  font-weight: 700;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.spotlight-kind,
.spotlight-cat {
  flex: none;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  background: var(--accent-light);
  color: var(--accent);
}
.spotlight-cat {
  background: var(--surface-subtle);
  color: var(--text-muted);
}
.spotlight-desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.spotlight-progress-row {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 2px;
  font-size: 12px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}
.spotlight-track {
  flex: 1;
  max-width: 240px;
  height: 4px;
  border-radius: 999px;
  background: var(--surface-subtle);
  overflow: hidden;
}
.spotlight-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
}
.spotlight-pct {
  color: var(--accent);
  font-weight: 620;
}
.spotlight-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}
.spotlight-open-btn {
  border-radius: var(--radius-pill) !important;
  padding: 0 18px !important;
}
.spotlight-secondary-btn {
  border-radius: var(--radius-pill) !important;
}

@media (max-width: 768px) {
  .wheel-spotlight {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
    padding: 14px 16px;
  }
  .spotlight-actions {
    justify-content: flex-end;
  }
}
</style>
