<template>
  <div class="bookshelf" @click="closeContextMenu">
    <!-- Continue Reading Compact Strip -->
    <section v-if="recentBooks.length && !props.query?.trim()" class="recent-section" aria-label="继续阅读">
      <div class="section-heading">
        <h2>继续阅读</h2>
      </div>
      <div class="recent-strip">
        <button
          v-for="b in recentBooks"
          :key="b.id"
          type="button"
          class="recent-card glass-surface"
          data-glass="card"
          @click="emit('open', b)"
          @contextmenu.prevent="openContextMenu(b, $event)"
        >
          <div class="recent-top">
            <span class="recent-kind" :style="badgeStyleOf(b)">{{ kindLabel(b.kind) }}</span>
            <span class="recent-meta">{{ bookProgressLabel(b) }} · {{ recentTimeLabel(b) }}</span>
          </div>
          <strong class="recent-title">{{ b.name }}</strong>
          <div class="recent-track">
            <span class="recent-fill" :style="{ width: `${Math.round(bookProgressRatio(b) * 100)}%` }"></span>
          </div>
        </button>
      </div>
    </section>

    <!-- Bookshelf Controls: Format/Status Filters + Wheel/Grid Mode Toggle -->
    <div v-if="books.length" class="shelf-toolbar">
      <div class="shelf-heading-row">
        <h2>全部藏书 · {{ visibleBooks.length }} 本</h2>
        <div class="shelf-mode-switch" data-glass="inset" role="tablist" aria-label="书架展示模式">
          <button
            type="button"
            :class="{ active: shelfMode === 'wheel' }"
            :aria-selected="shelfMode === 'wheel'"
            @click="setShelfMode('wheel')"
          >
            转盘
          </button>
          <button
            type="button"
            :class="{ active: shelfMode === 'grid' }"
            :aria-selected="shelfMode === 'grid'"
            @click="setShelfMode('grid')"
          >
            网格
          </button>
        </div>
      </div>

      <div class="shelf-chips" role="tablist" aria-label="格式与类别筛选">
        <button
          v-for="f in filterChips"
          :key="f.id"
          type="button"
          class="shelf-chip"
          data-glass-choice
          :class="{ active: activeFilter === f.id }"
          :aria-pressed="activeFilter === f.id"
          @click="activeFilter = f.id"
        >
          {{ f.label }}
        </button>
      </div>
    </div>

    <div v-if="loadError" class="shelf-state error"><el-icon aria-hidden="true"><WarningFilled /></el-icon><span>{{ loadError }}</span></div>
    <div v-else-if="!books.length" class="shelf-state">
      <el-icon class="ss-icon"><Collection /></el-icon>
      <p>书架还是空的</p>
      <p class="ss-hint">添加本地 Markdown 文件夹、PDF 或 EPUB，开启沉浸精读</p>
      <el-button data-icon-only type="primary" class="shelf-empty-add ui-icon-action" aria-label="添加第一本书" title="添加书籍" @click="openAdd"><el-icon><Plus /></el-icon></el-button>
    </div>
    <div v-else-if="!visibleBooks.length" class="shelf-state">
      <p>没有匹配的书籍</p>
      <p class="ss-hint">换个筛选条件或关键词试试</p>
    </div>

    <!-- 3D Arc-Fan Book Wheel Mode -->
    <BookWheel
      v-else-if="shelfMode === 'wheel'"
      :books="visibleBooks"
      @open="emit('open', $event)"
      @edit="openEdit"
      @remove="confirmRemove"
      @context="openContextMenu"
    />

    <!-- Editorial Hardcover Grid Mode -->
    <TransitionGroup v-else name="collection-flow" tag="div" class="shelf-grid" @before-leave="freezeCollectionLeave" @before-enter="resetCollectionEnter">
      <div
        v-for="b in visibleBooks"
        :key="b.id"
        class="book-cover"
        :class="`tone-${coverTone(b.name)}`"
        :style="coverCardStyle(b)"
        :title="coverTooltip(b)"
        @click="emit('open', b)"
        @contextmenu.prevent="openContextMenu(b, $event)"
      >
        <span class="bc-spine" :style="{ background: spineGradientOf(b) }" aria-hidden="true"></span>
        <span class="bc-fore-edge" aria-hidden="true"></span>
        <span v-if="b.name.trim()" class="bc-monogram" aria-hidden="true">{{ b.name.trim().charAt(0).toUpperCase() }}</span>
        <span v-if="bookProgressRatio(b) > 0 && bookProgressRatio(b) < 1" class="bc-ribbon" aria-hidden="true"></span>

        <div class="bc-header">
          <span class="bc-kind-badge" :style="badgeStyleOf(b)">{{ kindLabel(b.kind) }}</span>
          <button data-icon-only type="button" class="bc-more" title="书籍操作" aria-label="书籍操作" @click.stop="openEdit(b)">
            <el-icon><MoreFilled /></el-icon>
          </button>
          <span class="bc-actions" data-glass-tone="media" @click.stop>
            <button data-icon-only type="button" title="编辑书籍" aria-label="编辑" @click="openEdit(b)">
              <el-icon><EditPen /></el-icon>
            </button>
            <button data-icon-only type="button" title="移除书籍" aria-label="删除" @click="confirmRemove(b)">
              <el-icon><Delete /></el-icon>
            </button>
          </span>
        </div>

        <div class="bc-body">
          <span class="bc-rule" :style="{ background: paletteOf(b).rule }"></span>
          <h3 class="bc-title">{{ b.name }}</h3>
        </div>

        <div class="bc-meta">
          <span v-if="b.category" class="bc-cat">{{ b.category }}</span>
          <span class="bc-track">
            <span class="bc-fill" :style="{ width: `${Math.round(bookProgressRatio(b) * 100)}%` }"></span>
          </span>
          <span class="bc-label" :class="{ dim: !b.progress }">{{ progressLabel(b) }}</span>
        </div>
      </div>
    </TransitionGroup>

    <!-- Desktop Right-Click Context Menu -->
    <Teleport to="body">
      <div
        v-if="contextMenu.book"
        class="book-context-menu"
        data-glass="panel"
        :style="{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }"
        role="menu"
        @click.stop
      >
        <button type="button" role="menuitem" @click="emit('open', contextMenu.book); closeContextMenu()">
          <el-icon><Reading /></el-icon><span>打开阅读</span>
        </button>
        <button type="button" role="menuitem" @click="openEdit(contextMenu.book); closeContextMenu()">
          <el-icon><EditPen /></el-icon><span>编辑书籍信息</span>
        </button>
        <button type="button" role="menuitem" class="is-danger" @click="confirmRemove(contextMenu.book); closeContextMenu()">
          <el-icon><Delete /></el-icon><span>从书架移除</span>
        </button>
      </div>
    </Teleport>

    <el-dialog
      v-model="formVisible"
      class="book-form-dialog"
      modal-class="book-form-overlay"
      :title="editingId ? '编辑书籍' : '添加书籍'"
      width="min(480px, 92vw)"
      :close-on-click-modal="false"
      :close-on-press-escape="true"
      append-to-body
    >
      <el-form label-position="top" @submit.prevent="submit">
        <el-form-item label="路径（文件夹、PDF 或 EPUB）" :error="formError || undefined">
          <div class="path-field">
            <el-input
              v-model="form.path"
              placeholder="输入路径，或点击右侧浏览"
              @input="pathTouched = true"
              @blur="onPathBlur"
            />
            <UiAction class="browse-btn" :icon="FolderOpened" label="浏览本地路径" @click="openPicker" />
          </div>
        </el-form-item>
        <el-form-item label="书名">
          <el-input v-model="form.name" placeholder="留空则使用文件名" />
        </el-form-item>
        <el-form-item label="描述">
          <el-input v-model="form.description" type="textarea" :rows="2" placeholder="这本书讲什么（可空）" />
        </el-form-item>
        <el-form-item label="类别">
          <el-input v-model="form.category" placeholder="如：技术 / 论文 / 小说（可空）" />
        </el-form-item>
      </el-form>
      <template #footer>
        <div class="form-footer">
          <UiAction v-if="editingId" :icon="Delete" danger label="删除书籍" @click="removeFromDialog" />
          <span v-else></span>
          <span class="form-footer-main">
            <el-button @click="formVisible = false">取消</el-button>
            <el-button type="primary" :loading="saving" @click="submit">保存</el-button>
          </span>
        </div>
      </template>
    </el-dialog>

    <PathPickerModal
      v-model="pickerVisible"
      :initial-path="pickerInitialPath"
      @select="onPickPath"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Collection, Delete, EditPen, FolderOpened, MoreFilled, Plus, Reading, WarningFilled } from '@element-plus/icons-vue'
import { statLocalPath, type PathStat, type ReaderBook } from '@/api/reader'
import { useAppStore } from '@/stores/app'
import { useBookshelf } from '@/composables/useBookshelf'
import BookWheel from './BookWheel.vue'
import PathPickerModal from './PathPickerModal.vue'
import UiAction from '@/components/motion/UiAction'
import { freezeCollectionLeave, resetCollectionEnter } from '@/utils/collectionMotion'
import { coverPalette } from '@/utils/bookWheelModel'
import {
  bookProgressLabel,
  bookProgressRatio,
  coverTone,
  defaultBookName,
  deriveKind,
  makeBookId,
  matchesBookQuery,
  sortBooks,
  validateBookForm,
} from '@/utils/readerBooks'
import { normalizePickerPath, parentPath } from '@/utils/pathPicker'

const emit = defineEmits<{ open: [book: ReaderBook] }>()
const props = defineProps<{ query?: string }>()

const appStore = useAppStore()
const shelf = useBookshelf()
const books = computed(() => sortBooks(shelf.books.value))
const loadError = computed(() => shelf.loadError.value)

const SHELF_MODE_KEY = 'skerry-reader-shelf-mode'
const savedMode = typeof localStorage !== 'undefined' ? localStorage.getItem(SHELF_MODE_KEY) : null
const shelfMode = ref<'wheel' | 'grid'>(savedMode === 'grid' ? 'grid' : 'wheel')
function setShelfMode(mode: 'wheel' | 'grid') {
  shelfMode.value = mode
  try { localStorage.setItem(SHELF_MODE_KEY, mode) } catch {}
}

const recentBooks = computed(() => books.value.filter(b => !!b.progress?.updatedAt).slice(0, 4))

const activeFilter = ref('all')
const filterChips = computed(() => {
  const chips: Array<{ id: string; label: string }> = [
    { id: 'all', label: '全部' },
    { id: 'reading', label: '在读' },
    { id: 'folder', label: '文集' },
    { id: 'pdf', label: 'PDF' },
    { id: 'epub', label: 'EPUB' },
  ]
  const customCategories = [...new Set(shelf.books.value.map(b => b.category).filter(Boolean))]
  for (const cat of customCategories) {
    chips.push({ id: `cat:${cat}`, label: cat })
  }
  return chips
})

const visibleBooks = computed(() =>
  books.value.filter(b => {
    const f = activeFilter.value
    const matchFilter =
      f === 'all'
        ? true
        : f === 'reading'
          ? bookProgressRatio(b) > 0 && bookProgressRatio(b) < 1
          : f === 'folder' || f === 'pdf' || f === 'epub'
            ? b.kind === f
            : f.startsWith('cat:')
              ? b.category === f.slice(4)
              : true
    return matchFilter && matchesBookQuery(b, props.query ?? '')
  }),
)

function kindLabel(kind: string) {
  return kind === 'pdf' ? 'PDF' : kind === 'epub' ? 'EPUB' : '文集'
}
function progressLabel(b: ReaderBook) {
  return bookProgressLabel(b)
}
function recentTimeLabel(b: ReaderBook) {
  const ts = b.progress?.updatedAt ?? b.addedAt
  const diffMin = Math.max(1, Math.round((Date.now() - ts) / 60000))
  if (diffMin < 60) return `${diffMin} 分钟前`
  const diffHour = Math.round(diffMin / 60)
  if (diffHour < 24) return `${diffHour} 小时前`
  const diffDay = Math.round(diffHour / 24)
  return `${diffDay} 天前`
}
function paletteOf(b: ReaderBook) {
  return coverPalette(b.id || b.name, b.kind, appStore.theme)
}
function coverCardStyle(b: ReaderBook) {
  const p = paletteOf(b)
  return {
    background: `linear-gradient(148deg, ${p.surface} 0%, ${p.surfaceDeep} 100%)`,
    color: p.title,
    borderColor: p.rim,
  }
}
function spineGradientOf(b: ReaderBook) {
  const p = paletteOf(b)
  return `linear-gradient(90deg, ${p.spine} 0%, rgba(0,0,0,0.08) 62%, rgba(255,255,255,0.22) 86%, transparent 100%)`
}
function badgeStyleOf(b: ReaderBook) {
  const p = paletteOf(b)
  return { background: p.badgeBg, color: p.badgeText }
}
function coverTooltip(b: ReaderBook) {
  return `${b.name}${b.description ? `\n${b.description}` : ''}\n${b.path}`
}

// ── context menu ─────────────────────────────────────────────────────
const contextMenu = reactive<{ book: ReaderBook | null; x: number; y: number }>({ book: null, x: 0, y: 0 })
function openContextMenu(book: ReaderBook, event: MouseEvent) {
  contextMenu.book = book
  contextMenu.x = Math.min(event.clientX, window.innerWidth - 180)
  contextMenu.y = Math.min(event.clientY, window.innerHeight - 150)
}
function closeContextMenu() {
  contextMenu.book = null
}
function onWindowKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape') return
  if (contextMenu.book) {
    closeContextMenu()
    return
  }
  if (formVisible.value && !pickerVisible.value && !saving.value) {
    formVisible.value = false
  }
}
onMounted(() => window.addEventListener('keydown', onWindowKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onWindowKeydown))

// ── add / edit dialog ────────────────────────────────────────────────
const formVisible = ref(false)
const saving = ref(false)
const pathTouched = ref(false)
const editingId = ref<string | null>(null)
const editingBook = ref<ReaderBook | null>(null)
const form = reactive({ path: '', name: '', description: '', category: '' })
const formError = ref('')
const pathStat = ref<PathStat | null>(null)

function resetForm() {
  editingId.value = null
  editingBook.value = null
  pathTouched.value = false
  form.path = ''
  form.name = ''
  form.description = ''
  form.category = ''
  formError.value = ''
  pathStat.value = null
}

function openAdd() {
  resetForm()
  formVisible.value = true
}

defineExpose({ openAdd })

function openEdit(b: ReaderBook) {
  resetForm()
  editingId.value = b.id
  editingBook.value = b
  form.path = b.path
  form.name = b.name
  form.description = b.description
  form.category = b.category
  pathTouched.value = true
  formVisible.value = true
  void refreshStat()
}

// ── path picker ───────────────────────────────────────────────────────
const pickerVisible = ref(false)
const pickerInitialPath = computed(() => {
  if (form.path.trim()) return form.path.trim()
  const first = books.value[0]
  if (first) return parentPath(first.path)
  return undefined
})

function openPicker() {
  pickerVisible.value = true
}
function onPickPath(path: string) {
  pathTouched.value = true
  form.path = path
  if (!editingId.value && !form.name.trim()) form.name = defaultBookName(path)
  void refreshStat()
}
function removeFromDialog() {
  const b = editingBook.value
  formVisible.value = false
  if (b) void confirmRemove(b)
}

async function refreshStat() {
  const input = form.path
  const path = normalizePickerPath(input)
  if (!path) return null
  let stat: PathStat | null = null
  try {
    const res = await statLocalPath(path)
    stat = res.status === 'success' && res.result ? res.result : null
  } catch {}
  if (form.path !== input) return null
  pathStat.value = stat
  validate()
  return stat
}

function onPathBlur() {
  if (!form.path.trim() && !pathTouched.value) return
  pathTouched.value = true
  if (!editingId.value && !form.name.trim()) form.name = defaultBookName(form.path.trim())
  void refreshStat()
}

function validate() {
  const path = normalizePickerPath(form.path)
  formError.value = !path && form.path.trim()
    ? '请输入完整的本地或共享路径'
    : validateBookForm(path ?? '', editingId.value, shelf.books.value, pathStat.value) ?? ''
}

watch(
  () => form.path,
  () => {
    pathStat.value = null
    if (formVisible.value && pathTouched.value) validate()
  },
)

async function submit() {
  pathTouched.value = true
  const input = form.path
  const path = normalizePickerPath(input)
  const stat = await refreshStat()
  if (form.path !== input) return
  validate()
  if (!path || formError.value) return
  if (!stat) {
    formError.value = '暂时无法验证路径，请重试'
    return
  }
  const base = {
    path: input === editingBook.value?.path ? input : path,
    kind: deriveKind(path, stat.is_dir),
    name: form.name.trim() || defaultBookName(path),
    description: form.description.trim(),
    category: form.category.trim(),
  }
  saving.value = true
  try {
    let ok: boolean
    if (editingId.value) {
      const current = shelf.books.value.find(b => b.id === editingId.value)
      if (!current) {
        ElMessage.error('书籍不存在，请刷新后重试')
        return
      }
      ok = await shelf.updateBook({ ...current, ...base })
    } else {
      ok = await shelf.addBook({ ...base, id: makeBookId(), addedAt: Date.now() })
    }
    if (!ok) {
      ElMessage.error(shelf.saveError.value || '保存失败，请刷新后重试')
      return
    }
    formVisible.value = false
  } finally {
    saving.value = false
  }
}

async function confirmRemove(b: ReaderBook) {
  try {
    await ElMessageBox.confirm(`从书架移除「${b.name}」？原文件和已下载的副本会保留。`, '移除书籍', {
      confirmButtonText: '移除',
      cancelButtonText: '取消',
      type: 'warning',
    })
  } catch {
    return
  }
  const ok = await shelf.removeBook(b.id)
  if (!ok) ElMessage.error(shelf.saveError.value || '移除失败，请刷新后重试')
}
</script>

<style scoped>
@media (max-width: 768px) {
  .shelf-empty-add { display: none; }
}
.bookshelf {
  min-height: 100%;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

/* Continue Reading Compact Strip */
.recent-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.section-heading h2,
.shelf-heading-row h2 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 660;
  color: var(--text-primary);
  letter-spacing: -0.01em;
}
.recent-strip {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
}
@media (max-width: 1024px) {
  .recent-strip {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 560px) {
  .recent-strip {
    grid-template-columns: 1fr;
  }
}
.recent-card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 11px 13px;
  border-radius: 16px;
  border: 1px solid var(--border-faint);
  text-align: left;
  color: var(--text-primary);
  cursor: pointer;
  transition: transform var(--motion-fast) var(--ease-spring-snappy), border-color var(--motion-fast) ease, box-shadow var(--motion-fast) ease;
}
.recent-card:hover {
  transform: translateY(-2px);
  border-color: var(--border-strong);
  box-shadow: var(--shadow-md);
}
.recent-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.recent-kind {
  padding: 2px 7px;
  border-radius: 999px;
  font-size: 10.5px;
  font-weight: 650;
}
.recent-meta {
  font-size: 11.5px;
  color: var(--text-faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.recent-title {
  font-size: 14px;
  font-weight: 640;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.recent-track {
  height: 3.5px;
  border-radius: 999px;
  background: var(--surface-subtle);
  overflow: hidden;
}
.recent-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
}

/* Toolbar & Mode Switch */
.shelf-toolbar {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.shelf-heading-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
.shelf-mode-switch {
  display: inline-flex;
  align-items: center;
  padding: 2px;
  border-radius: 999px;
  gap: 2px;
}
.shelf-mode-switch button {
  min-width: 56px;
  height: 28px;
  padding: 0 12px;
  border-radius: 999px;
  border: 0;
  font-size: 12.5px;
  font-weight: 560;
  cursor: pointer;
}

.shelf-chips {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}
.shelf-chip {
  min-height: 30px;
  padding: 0 13px;
  border-radius: 999px;
  border: 1px solid var(--border-faint);
  background: var(--surface-subtle);
  color: var(--text-muted);
  font-size: 12.5px;
  font-weight: 550;
  cursor: pointer;
}

/* Empty & Error States */
.shelf-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 64px 20px;
  color: var(--text-muted);
  text-align: center;
}
.shelf-state.error { color: var(--danger); }
.ss-icon { font-size: 36px; opacity: 0.45; }
.ss-hint { font-size: 13px; color: var(--text-faint); }

/* Hardcover Grid */
.shelf-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
  gap: 20px;
  padding-bottom: 24px;
}
@media (min-width: 1680px) {
  .recent-strip { gap: 14px; }
  .shelf-grid {
    grid-template-columns: repeat(auto-fill, minmax(196px, 1fr));
    gap: 24px;
  }
}
.book-cover {
  position: relative;
  width: 100%;
  min-width: 0;
  aspect-ratio: 177 / 230;
  border-radius: 6px 15px 15px 6px;
  border: 1px solid transparent;
  padding: 14px 14px 14px 22px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  overflow: hidden;
  cursor: pointer;
  box-shadow: 0 12px 24px -10px rgba(0, 0, 0, 0.24), 0 2px 6px rgba(0, 0, 0, 0.08);
  transition: transform var(--motion-fast) var(--ease-spring-snappy), box-shadow var(--motion-fast) ease;
}
@media (hover: hover) {
  .book-cover:hover {
    transform: translateY(-4px);
    box-shadow: 0 20px 36px -12px rgba(0, 0, 0, 0.34), 0 4px 10px rgba(0, 0, 0, 0.14);
  }
}
.bc-spine {
  position: absolute;
  inset: 0 auto 0 0;
  width: 10px;
  pointer-events: none;
}
.bc-fore-edge {
  position: absolute;
  top: 3%;
  right: 1px;
  width: 3px;
  height: 94%;
  border-radius: 0 2px 2px 0;
  background: rgba(255, 255, 255, 0.18);
  pointer-events: none;
}
.bc-monogram {
  position: absolute;
  right: 8px;
  bottom: 22px;
  font-family: var(--font-display);
  font-size: 62px;
  font-weight: 800;
  line-height: 1;
  opacity: 0.05;
  pointer-events: none;
}
.bc-ribbon {
  position: absolute;
  top: 0;
  right: 16px;
  width: 7px;
  height: 19px;
  border-radius: 0 0 3px 3px;
  background: var(--accent);
  opacity: 0.9;
  pointer-events: none;
}
.bc-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  position: relative;
  z-index: 2;
}
.bc-kind-badge {
  padding: 2px 7px;
  border-radius: 999px;
  font-size: 10px;
  font-weight: 660;
}
.bc-actions {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border-radius: 10px;
  opacity: 0;
  transition: opacity var(--motion-fast) ease;
}
.book-cover:hover .bc-actions,
.book-cover:focus-within .bc-actions {
  opacity: 1;
}
.bc-actions button {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  color: inherit;
  cursor: pointer;
}
.bc-more {
  display: none;
  color: inherit;
}
.bc-body {
  display: flex;
  flex-direction: column;
  gap: 8px;
  position: relative;
  z-index: 1;
}
.bc-rule {
  width: 22px;
  height: 2px;
  border-radius: 2px;
}
.bc-title {
  margin: 0;
  padding-right: 10px;
  font-family: var(--font-display);
  font-size: 15.5px;
  font-weight: 700;
  line-height: 1.35;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
  overflow: hidden;
}
.bc-meta {
  display: flex;
  flex-direction: column;
  gap: 5px;
  position: relative;
  z-index: 1;
}
.bc-cat {
  font-size: 10.5px;
  opacity: 0.72;
}
.bc-track {
  height: 3px;
  border-radius: 999px;
  background: rgba(128, 128, 140, 0.28);
  overflow: hidden;
}
.bc-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
}
.bc-label {
  font-size: 11px;
  opacity: 0.84;
  font-variant-numeric: tabular-nums;
}
.bc-label.dim { opacity: 0.58; }

/* Context Menu */
.book-context-menu {
  position: fixed;
  z-index: 2700;
  min-width: 168px;
  padding: 5px;
  border-radius: 14px;
  border: 1px solid var(--glass-panel-edge);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.book-context-menu button {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 8px 10px;
  border: 0;
  border-radius: 9px;
  background: transparent;
  color: var(--text-primary);
  font-size: 13px;
  text-align: left;
  cursor: pointer;
}
.book-context-menu button:hover { background: var(--bg-hover); }
.book-context-menu button.is-danger { color: var(--danger); }

.path-field { display: flex; gap: 8px; align-items: center; width: 100%; }
.form-footer { display: flex; align-items: center; justify-content: space-between; width: 100%; }
.form-footer-main { display: flex; gap: 8px; }

@media (max-width: 768px), (hover: none) {
  .shelf-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .bc-actions { display: none; }
  .bc-more {
    display: inline-flex;
    width: var(--tap-target);
    height: var(--tap-target);
    margin: -10px -10px 0 0;
  }
}
</style>
