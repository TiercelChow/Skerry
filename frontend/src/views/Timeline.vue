<template>
  <div class="timeline-page">

    <header class="page-header">
      <div class="timeline-title-row">
        <h1 class="page-title">时光机</h1>
        <div v-if="!isMobile" class="timeline-view-switch" data-glass="inset" role="tablist" aria-label="时光机视图">
          <button type="button" :class="{ active: timelineView === 'stream' }" :aria-selected="timelineView === 'stream'" @click="timelineView = 'stream'">时间流</button>
          <button type="button" :class="{ active: timelineView === 'photos' }" :aria-selected="timelineView === 'photos'" @click="timelineView = 'photos'">照片墙</button>
          <button type="button" :class="{ active: timelineView === 'insights' }" :aria-selected="timelineView === 'insights'" @click="timelineView = 'insights'">足迹与标签</button>
        </div>
      </div>
      <div v-if="!isMobile" class="header-actions">
        <el-button data-icon-only class="desktop-sync-action ui-icon-action" aria-label="图片存储" title="图片存储" @click="storageOpen = true">
          <el-icon><FolderOpened /></el-icon>
        </el-button>
        <el-button type="primary" aria-label="写小记" title="写小记" @click="openCreateDialog">
          <el-icon><Plus /></el-icon><span>写小记</span>
        </el-button>
      </div>
    </header>

    <MobilePageAction v-if="isMobile" :icon="Plus" label="写小记" @click="openCreateDialog" />

      <!-- Toolbar -->
      <div class="toolbar">
        <div class="toolbar-row">
        <div class="search-box glass-surface" data-glass="search" data-glass-rim>
          <el-icon class="search-icon"><Search /></el-icon>
          <input
            v-model="searchQuery"
            placeholder="搜索小记..."
            class="glass-input"
            @input="onSearchInput"
          />
          <button data-icon-only v-if="searchQuery" type="button" class="clear-btn" aria-label="清除搜索" @click="clearSearch"><el-icon class="ui-action-icon" :size="16" aria-hidden="true"><Close /></el-icon></button>
        </div>

        <button data-icon-only
          v-if="isMobile"
          type="button"
          class="mobile-filter-summary glass-surface"
          :class="{ active: hasActiveFilter || mobileFiltersOpen }"
          :aria-label="`时间范围：${rangeFilterLabel}`"
          :title="rangeFilterLabel"
          :aria-expanded="mobileFiltersOpen"
          aria-controls="timeline-mobile-filters"
          @click="mobileFiltersOpen = !mobileFiltersOpen"
        >
          <el-icon><MoreFilled /></el-icon>
        </button>

        <div v-if="!isMobile" class="filter-right">
          <div class="preset-chips">
            <div class="chip-track">
              <div
                v-for="preset in timePresets"
                :key="preset.label"
                class="chip"
                data-glass-choice
                :class="{ active: activePreset === preset.label }"
                role="button"
                tabindex="0"
                @click="applyPreset(preset)"
                @keydown.enter.prevent="applyPreset(preset)"
                @keydown.space.prevent="applyPreset(preset)"
              >
                {{ preset.label }}
              </div>
            </div>
          </div>

          <div class="date-range-picker">
            <AppDatePicker
              v-model="customDateRange"
              type="daterange"
              range-separator="→"
              start-placeholder="起始"
              end-placeholder="结束"
              size="default"
              popper-class="glass-picker"
              @change="onCustomDateChange"
              :clearable="true"
            />
            <button data-icon-only
              v-if="hasActiveFilter"
              class="glass-icon-btn clear-filter"
              @click="clearFilter"
              title="清除筛选"
              aria-label="清除筛选"
            >
              <el-icon class="ui-action-icon" aria-hidden="true"><Close /></el-icon>
            </button>
          </div>
        </div>
      </div>

      <!-- Quick Archive Type & Tag Filter Bar -->
      <div v-if="!isMobile && timelineView !== 'insights'" class="timeline-tag-bar" aria-label="快捷归档筛选">
        <div class="timeline-type-filters" role="group" aria-label="内容类型筛选">
          <button
            v-for="opt in contentFilterOptions"
            :key="opt.key"
            type="button"
            class="timeline-tag-pill is-type"
            :class="{ active: contentFilter === opt.key }"
            @click="contentFilter = opt.key"
          >
            {{ opt.label }}<span v-if="opt.count > 0">{{ opt.count }}</span>
          </button>
        </div>
        <span v-if="allTimelineTags.length" class="timeline-filter-sep" aria-hidden="true"></span>
        <button
          v-for="t in allTimelineTags.slice(0, 12)"
          :key="t.tag"
          type="button"
          class="timeline-tag-pill"
          :class="{ active: searchQuery === `#${t.tag}` || searchQuery === t.tag }"
          @click="searchByTag(t.tag)"
        >
          #{{ t.tag }}<span>{{ t.count }}</span>
        </button>
      </div>
    </div>

    <MotionModal v-model="mobileFiltersOpen" aria-label="时间筛选">
      <section id="timeline-mobile-filters" class="timeline-filter-sheet glass-surface-heavy">
        <header class="filter-sheet-header">
          <h3>时间范围</h3>
          <button data-icon-only type="button" class="glass-icon-btn" aria-label="图片存储" title="图片存储" @click="mobileFiltersOpen = false; storageOpen = true"><el-icon><FolderOpened /></el-icon></button>
          <button data-icon-only type="button" class="glass-icon-btn" aria-label="关闭时间筛选" @click="mobileFiltersOpen = false"><el-icon class="ui-action-icon" aria-hidden="true"><Close /></el-icon></button>
        </header>
        <div class="filter-sheet-presets">
          <button type="button" class="chip" data-glass-choice :class="{ active: !hasActiveFilter }" :aria-pressed="!hasActiveFilter" @click="clearFilter">全部</button>
          <button v-for="preset in timePresets" :key="preset.label" type="button" class="chip" data-glass-choice :class="{ active: activePreset === preset.label }" :aria-pressed="activePreset === preset.label" @click="applyPreset(preset)">{{ preset.label }}</button>
        </div>
        <div class="filter-sheet-dates">
          <label><span>开始</span><AppDatePicker v-model="mobileStartDate" type="date" aria-label="开始日期" placeholder="选择日期" popper-class="glass-picker" @change="onMobileDateChange" :clearable="true" /></label>
          <label><span>结束</span><AppDatePicker v-model="mobileEndDate" type="date" aria-label="结束日期" placeholder="选择日期" popper-class="glass-picker" @change="onMobileDateChange" :clearable="true" /></label>
        </div>
        <button type="button" class="glass-btn filter-sheet-done" @click="mobileFiltersOpen = false">完成</button>
      </section>
    </MotionModal>

    <!-- Photo Gallery View (Date-Grouped) -->
    <section v-if="!isMobile && timelineView === 'photos'" class="timeline-photo-wall" aria-label="时光机照片墙">
      <div v-if="photoGroupsByDay.length" class="photo-wall-groups">
        <div v-for="group in photoGroupsByDay" :key="group.date" class="photo-wall-day">
          <header class="photo-wall-day-head">
            <strong>{{ formatGroupDate(group.date) }}</strong>
            <span>{{ group.items.length }} 张</span>
          </header>
          <div class="photo-wall-grid">
            <button
              v-for="item in group.items"
              :key="item.key"
              type="button"
              class="photo-wall-tile"
              :title="item.excerpt"
              @click="openImageViewer(item.images, item.index)"
            >
              <img :src="thumbnailUrl(item.img)" loading="lazy" decoding="async" :alt="item.excerpt || '时光照片'" />
              <span class="photo-wall-caption">
                <strong>{{ item.excerpt || '影像记忆' }}</strong>
              </span>
            </button>
          </div>
        </div>
      </div>
      <div v-else class="empty-state">
        <div class="empty-icon"><el-icon aria-hidden="true"><Picture /></el-icon></div>
        <div class="empty-title">当前范围内还没有照片</div>
      </div>
    </section>

    <!-- Insights & Heatmap View -->
    <section v-else-if="!isMobile && timelineView === 'insights'" class="timeline-insights" aria-label="记录足迹与标签">
      <div class="insights-card glass-surface" data-glass="card">
        <div class="insights-head">
          <div>
            <h3>近 20 周记录足迹</h3>
            <p>
              已加载 {{ filteredMemos.length }} 条小记 · 覆盖 {{ timelineMonths.reduce((acc, m) => acc + m.days.length, 0) }} 个记录日
              <span v-if="hoveredHeatmapCell" class="heatmap-hover-tip"> · {{ hoveredHeatmapCell.date }}（{{ hoveredHeatmapCell.count }} 条）</span>
            </p>
          </div>
          <div class="heatmap-legend">
            <span>少</span>
            <i class="lv-0"></i><i class="lv-1"></i><i class="lv-2"></i><i class="lv-3"></i>
            <span>多</span>
          </div>
        </div>
        <div class="heatmap-wrap">
          <div class="heatmap-weekdays" aria-hidden="true">
            <span></span><span>一</span><span></span><span>三</span><span></span><span>五</span><span></span>
          </div>
          <div class="heatmap-main">
            <div class="heatmap-months" aria-hidden="true">
              <span
                v-for="m in heatmapMonthLabels"
                :key="m.col"
                :style="{ gridColumnStart: m.col + 1 }"
              >{{ m.label }}</span>
            </div>
            <div class="heatmap-grid">
              <button
                v-for="cell in heatmapCells"
                :key="cell.date"
                type="button"
                class="heatmap-cell"
                :class="[`lv-${cell.level}`, { 'is-today': cell.isToday }]"
                :title="`${cell.date} · ${cell.count} 条小记`"
                @mouseenter="hoveredHeatmapCell = cell"
                @mouseleave="hoveredHeatmapCell = null"
                @click="jumpFromHeatmap(cell.date, cell.count)"
              />
            </div>
          </div>
        </div>
      </div>
      <div v-if="allTimelineTags.length" class="insights-card glass-surface" data-glass="card">
        <h3>标签云（{{ allTimelineTags.length }}）</h3>
        <div class="insights-tag-cloud">
          <button
            v-for="t in allTimelineTags"
            :key="t.tag"
            type="button"
            class="timeline-tag-pill"
            @click="timelineView = 'stream'; searchByTag(t.tag)"
          >
            #{{ t.tag }}<span>{{ t.count }}</span>
          </button>
        </div>
      </div>
    </section>

    <!-- Main Content (Stream View) -->
    <div v-else class="main-content">
      <Transition name="published-notice">
        <button v-if="showPublishedNotice" type="button" class="published-notice" @click="viewLatestMemo">
          <span>小记已发布</span>
          <strong>查看最新</strong>
        </button>
      </Transition>
      <!-- Left Timeline Nav -->
      <aside class="time-nav" data-glass="structural" v-if="timelineMonths.length > 0">
        <div class="time-nav-inner">
          <div v-for="month in timelineMonths" :key="month.key" class="month-group">
            <div class="month-label">{{ month.label }}</div>
            <div class="month-days">
              <div
                v-for="day in month.days"
                :key="day.date"
                class="day-link"
                :class="{ active: selectedDate === day.date }"
                :data-date="day.date"
                @click="scrollToDate(day.date)"
              >
                <span class="day-dot"></span>
                <span class="day-line"></span>
                <span class="day-text">{{ day.label }}</span>
                <span class="day-count">{{ day.count }}</span>
              </div>
            </div>
          </div>
        </div>
      </aside>

      <!-- Right Memo List -->
      <div class="memo-scroll" ref="memoScrollRef" @scroll="onMemoScroll">
        <!-- Desktop Inline Quick Composer -->
        <form
          v-if="!isMobile"
          class="inline-memo-composer glass-surface"
          data-glass="card"
          @submit.prevent="submitInlineMemo"
        >
          <textarea
            v-model="inlineDraft"
            rows="1"
            class="inline-memo-input"
            placeholder="记下此刻想法…（⌘+Enter 立即发布，支持 Markdown）"
            :disabled="inlineSaving"
            @keydown.meta.enter.prevent="submitInlineMemo"
            @keydown.ctrl.enter.prevent="submitInlineMemo"
          />
          <div class="inline-memo-actions">
            <button type="button" class="inline-memo-expand" @click="openCreateDialog">添加图片 / 标签</button>
            <el-button type="primary" size="small" :loading="inlineSaving" :disabled="!inlineDraft.trim()" @click="submitInlineMemo">发布</el-button>
          </div>
        </form>

        <!-- Filter hint -->
        <Transition name="hint">
          <div v-if="hasActiveFilter && !loading && filteredMemos.length > 0" class="filter-hint glass-surface">
            <span>当前筛选：{{ filteredMemos.length }} 条结果</span>
            <button @click="clearFilter">清除</button>
          </div>
        </Transition>

        <div v-if="locatedMemo" class="filter-hint glass-surface"><span>来自首页的小记</span><button type="button" @click="clearMemoLocation">查看全部小记</button></div>
        <TransitionGroup
          v-if="filteredMemos.length > 0"
          name="memo-anim"
          tag="div"
          class="memo-list"
        >
          <div v-for="group in groupedMemos" :key="group.date" class="memo-day-group">
            <h2 v-if="monthStarts.has(group.date)" class="axis-month"><span>{{ monthStarts.get(group.date) }}</span></h2>
            <div class="day-group-header" :id="'date-' + group.date">
              <div class="day-header-left">
                <span class="day-header-date">{{ formatGroupDate(group.date) }}</span>
                <span class="day-header-weekday">{{ formatWeekday(group.date) }}</span>
              </div>
              <span class="day-header-count glass-chip">{{ group.memos.length }}</span>
            </div>

            <TransitionGroup name="collection-flow" tag="div" class="day-group-memos" @before-leave="freezeCollectionLeave" @before-enter="resetCollectionEnter">
              <div v-for="memo in group.memos" :key="memo.id" class="memo-card">
                <div class="memo-card-left">
                  <div class="memo-time-dot"></div>
                  <div class="memo-time-line"></div>
                </div>
                <div class="memo-card-body glass-surface" data-glass="card">
                  <div class="memo-time">{{ formatTime(memo.timestamp) }}</div>
                  <div class="memo-actions">
                    <button data-icon-only v-if="!isMobile" type="button" class="memo-action-btn" aria-label="编辑小记" title="编辑小记" @click="openEditDialog(memo)"><el-icon><Edit /></el-icon></button>
                    <button data-icon-only v-if="!isMobile" type="button" class="memo-action-btn danger" aria-label="删除小记" title="删除小记" @click="deleteTarget = memo"><el-icon><Delete /></el-icon></button>
                    <button data-icon-only v-else type="button" class="memo-action-btn" aria-label="小记操作" @click="actionMemo = memo"><el-icon><MoreFilled /></el-icon></button>
                  </div>
                  <div class="memo-card-main" :class="{ 'has-images': memo.images.length > 0 }">
                    <div class="memo-card-text">
                      <div class="memo-content" v-html="renderContent(memo.content, searchQuery)"></div>
                    </div>
                    <div v-if="memo.images.length > 0" class="memo-images-wrap" :class="{ 'is-single': memo.images.length === 1, 'is-multi': memo.images.length > 1 }">
                      <div class="memo-images" :class="'memo-images-' + imageGridClass(memo.images.length)">
                        <img
                          v-for="(img, i) in memo.images"
                          :key="i"
                          :src="thumbnailUrl(img)"
                          class="memo-image"
                          loading="lazy"
                          decoding="async"
                          :alt="`小记图片 ${i + 1}`"
                          @click="openImageViewer(memo.images, i)"
                        />
                      </div>
                    </div>
                  </div>
                  <div v-if="memo.tags.length > 0" class="memo-tags">
                    <span
                      v-for="tag in memo.tags"
                      :key="tag"
                      class="memo-tag glass-chip"
                      @click.stop="searchByTag(tag)"
                    >
                      #{{ tag }}
                    </span>
                  </div>
                </div>
              </div>
            </TransitionGroup>
          </div>
        </TransitionGroup>
        <div class="load-more-area" v-if="hasMore && filteredMemos.length > 0">
          <button class="glass-btn" @click="loadMore" :disabled="loadingMore" :aria-busy="loadingMore || undefined" :aria-label="loadingMore ? '加载更多小记' : undefined">
            <el-icon v-if="loadingMore" class="is-loading" aria-hidden="true"><Loading /></el-icon>
            <span v-else>加载更多</span>
          </button>
        </div>
        <div class="all-loaded" v-else-if="filteredMemos.length > 0">
          <span class="all-loaded-line"></span>
          <span>已显示全部小记</span>
          <span class="all-loaded-line"></span>
        </div>

        <!-- Empty States -->
        <div v-if="filteredMemos.length === 0 && !loading" class="empty-state">
          <div class="empty-icon"><el-icon aria-hidden="true"><Edit /></el-icon></div>
          <div class="empty-title" v-if="searchQuery">没有找到匹配的小记</div>
          <div class="empty-title" v-else-if="hasActiveFilter">该时间范围内没有小记</div>
          <div class="empty-title" v-else>还没有小记</div>
        </div>

        <div v-if="loading" class="loading-state">
          <div class="loading-dots">
            <span></span><span></span><span></span>
          </div>
        </div>
      </div>
    </div>

    <!-- Create Dialog: centered on desktop, velocity-aware bottom sheet on mobile. -->
    <MotionModal v-model="composerOpen" :aria-label="editedMemo ? '编辑小记' : '写小记'">
      <div class="dialog-content glass-surface-heavy">
          <div class="dialog-header">
            <h3>{{ editedMemo ? '编辑小记' : '写小记' }}</h3>
            <button data-icon-only type="button" class="glass-icon-btn" aria-label="关闭小记面板" :disabled="creating" @click="closeDraft"><el-icon class="ui-action-icon" aria-hidden="true"><Close /></el-icon></button>
          </div>
          <div class="create-form">
            <textarea
              v-model="newMemo.content"
              :disabled="creating"
              :rows="7"
              placeholder="写下你此刻的想法...（支持 Markdown：**加粗**、- 列表）"
              class="glass-textarea"
              @paste="onPaste"
            ></textarea>

            <!-- 图片预览区 -->
            <div class="image-preview-grid" v-if="pendingImages.length > 0">
              <div
                v-for="(img, idx) in pendingImages"
                :key="idx"
                class="image-preview-item"
              >
                <img :src="img.preview" class="image-preview-img" />
                <button data-icon-only type="button" class="image-remove-btn" :aria-label="`移除第 ${idx + 1} 张图片`" :disabled="creating" @click="removePendingImage(idx)"><el-icon class="ui-action-icon" :size="16" aria-hidden="true"><Close /></el-icon></button>
                <div v-if="img.uploading" class="image-upload-overlay">
                  <el-icon class="is-loading"><Loading /></el-icon>
                </div>
              </div>
              <button data-icon-only
                v-if="pendingImages.length < 9"
                type="button"
                class="image-add-btn"
                aria-label="继续添加图片"
                :disabled="creating"
                @click="triggerFileInput"
              >
                <el-icon :size="24"><Plus /></el-icon>
              </button>
            </div>

            <div class="form-row">
              <div class="glass-surface tag-input-wrap">
                <el-icon class="tag-icon"><PriceTag /></el-icon>
                <input
                  v-model="tagsInput"
                  :disabled="creating"
                  placeholder="标签，逗号分隔（如：灵感,想法）"
                  class="glass-input inline"
                />
              </div>
              <button type="button" class="glass-btn image-btn" :disabled="creating" @click="triggerFileInput" v-if="pendingImages.length === 0">
                <el-icon><Picture /></el-icon>
                <span>图片</span>
              </button>
            </div>
            <input
              ref="fileInputRef"
              type="file"
              accept="image/*"
              multiple
              style="display: none"
              @change="onFileSelect"
            />
          </div>
          <div class="dialog-footer">
            <span class="char-count" v-if="newMemo.content.length > 0">
              {{ newMemo.content.length }} 字
            </span>
            <div class="dialog-btns">
              <button type="button" class="glass-btn" @click="closeDraft" :disabled="creating">取消</button>
              <button
                type="button"
                class="glass-btn primary"
                @click="submitMemo"
                :disabled="(!newMemo.content.trim() && pendingImages.length === 0) || creating"
              >
                <el-icon v-if="creating" class="is-loading"><Loading /></el-icon>
                <span>{{ creating ? '正在保存…' : editedMemo ? '保存修改' : '发布小记' }}</span>
              </button>
            </div>
          </div>
      </div>
    </MotionModal>

    <MotionModal v-model="actionSheetOpen" aria-label="小记操作">
      <div class="dialog-content glass-surface-heavy memo-action-sheet compact-dialog">
        <div class="dialog-header"><h3>小记操作</h3><button data-icon-only type="button" class="glass-icon-btn" aria-label="关闭操作" @click="actionMemo = null"><el-icon class="ui-action-icon" aria-hidden="true"><Close /></el-icon></button></div>
        <button type="button" class="glass-btn" @click="editFromSheet"><el-icon><Edit /></el-icon>编辑</button>
        <button type="button" class="glass-btn danger" @click="deleteFromSheet"><el-icon><Delete /></el-icon>删除小记</button>
      </div>
    </MotionModal>

    <MotionModal v-model="deleteOpen" aria-label="删除小记">
      <div class="dialog-content glass-surface-heavy compact-dialog">
        <div class="dialog-header"><h3>删除这条小记？</h3></div>
        <p class="memo-delete-hint">删除后无法恢复。这条小记不再使用的原图和缩略图也会清理；其他小记仍在使用的图片会保留。</p>
        <p class="memo-delete-preview">{{ deleteTarget?.content.slice(0, 160) || '图片小记' }}</p>
        <div class="dialog-footer"><div class="dialog-btns">
          <button type="button" class="glass-btn" :disabled="deleting" @click="deleteTarget = null">保留</button>
          <button type="button" class="glass-btn danger" :disabled="deleting" @click="confirmDelete">{{ deleting ? '正在删除…' : '删除小记及独占图片' }}</button>
        </div></div>
      </div>
    </MotionModal>

    <MotionModal v-model="storageOpen" aria-label="时光机图片存储">
      <div class="dialog-content glass-surface-heavy">
        <div class="dialog-header"><h3>图片存储</h3><button data-icon-only type="button" class="glass-icon-btn" aria-label="关闭图片存储" @click="storageOpen = false"><el-icon class="ui-action-icon" aria-hidden="true"><Close /></el-icon></button></div>
        <div class="create-form"><TimelineStoragePanel @migrated="loadMemos()" /></div>
      </div>
    </MotionModal>

    <!-- Image Viewer Modal — teleported to body so .app-main.mobile-full's
         transform no longer reparents the fixed overlay away from the viewport. -->
    <Teleport to="body">
      <Transition name="viewer">
        <div v-if="imageViewer.show" ref="viewerOverlayRef" class="image-viewer-overlay" role="dialog" aria-modal="true" aria-label="小记图片" tabindex="-1" @click.self="closeImageViewer">
          <div v-glass-lens="'css'" class="viewer-tool-surface viewer-close-surface" data-glass="floating" data-glass-tone="media">
            <button data-icon-only class="viewer-close" aria-label="关闭图片" @click="closeImageViewer"><el-icon class="ui-action-icon" :size="22" aria-hidden="true"><Close /></el-icon></button>
          </div>
          <div
            v-if="imageViewer.images.length > 1"
            v-glass-lens="'css'"
            class="viewer-tool-surface viewer-nav-surface viewer-prev"
            data-glass="floating"
            data-glass-tone="media"
          >
          <button data-icon-only
            data-direction-button
            class="viewer-nav"
            aria-label="上一张图片"
            @click="viewerPrev"
          ><el-icon :size="22"><ArrowLeft /></el-icon></button>
          </div>
          <div
            class="viewer-image-wrap" ref="viewerStageRef"
            :class="{ 'is-zoomed': viewerFrame.scale > 1.01, 'is-dragging': viewerFrame.dragging }"
            @pointerdown="onViewerPointerDown" @pointermove="onViewerPointerMove"
            @pointerup="onViewerPointerUp" @pointercancel="viewerMotion.cancel()"
            @lostpointercapture="onViewerPointerLost"
            @wheel.prevent="onViewerWheel" @dblclick.prevent="onViewerDoubleClick"
            @click.capture="onViewerClick"
          >
            <template v-if="imageViewer.images.length > 1">
              <div v-for="offset in [-1, 1]" :key="offset" class="viewer-slide" :style="viewerSlideStyle(offset)" aria-hidden="true">
                <img :key="thumbnailUrl(viewerNeighbor(offset))" :src="thumbnailUrl(viewerNeighbor(offset))" class="viewer-preview" alt="" draggable="false" @load="onViewerPreviewLoad" @error="onViewerPreviewError" />
              </div>
            </template>
            <div class="viewer-slide" :style="viewerSlideStyle(0)">
              <!-- A changed src can retain the old decoded bitmap until loading finishes. -->
              <img :key="thumbnailUrl(imageViewer.images[imageViewer.index])" :src="thumbnailUrl(imageViewer.images[imageViewer.index])" class="viewer-preview" alt="" draggable="false" @load="onViewerPreviewLoad" @error="onViewerPreviewError" />
              <img
                ref="viewerImgRef"
                :key="`${imageViewer.images[imageViewer.index]}:${viewerRetry}`"
                :src="memoImageUrl(imageViewer.images[imageViewer.index])"
                class="viewer-image"
                :style="viewerPhotoStyle"
                :class="{ 'viewer-image-pending': viewerStatus !== 'ready', 'viewer-image-ready': viewerStatus === 'ready' }"
                alt="小记原图"
                draggable="false"
                @load="onViewerLoad"
                @error="onViewerError"
                @click.stop
              />
            </div>
            <div v-if="viewerStatus === 'loading'" class="viewer-spinner" role="status" aria-label="加载原图"><el-icon class="is-loading"><Loading /></el-icon></div>
            <div v-if="viewerStatus === 'error'" class="viewer-status" role="alert">
              <p>原图暂时无法读取。旧图片可在「图片存储」中重新迁移。</p>
              <button class="glass-btn" @click.stop="retryViewerImage">重试</button>
            </div>
          </div>
          <footer class="viewer-footer">
            <div v-if="imageViewer.images.length > 1" class="viewer-counter" aria-live="polite">
              {{ imageViewer.index + 1 }} / {{ imageViewer.images.length }}
            </div>
            <div v-glass-lens class="viewer-controls" data-glass="floating" data-glass-tone="media">
              <button data-icon-only class="viewer-zoom-btn" aria-label="缩小" title="缩小" :disabled="viewerStatus !== 'ready' || viewerFrame.scale <= 1.001" @click.stop="viewerZoom(0.8)"><el-icon :size="20"><Minus /></el-icon></button>
              <button data-icon-only class="viewer-zoom-btn" aria-label="放大" title="放大" :disabled="viewerStatus !== 'ready' || viewerFrame.scale >= 7.999" @click.stop="viewerZoom(1.25)"><el-icon :size="20"><Plus /></el-icon></button>
              <button data-icon-only class="viewer-zoom-btn" aria-label="重置" title="重置" :disabled="viewerStatus !== 'ready'" @click.stop="viewerReset"><el-icon :size="20"><Refresh /></el-icon></button>
            </div>
          </footer>
          <div
            v-if="imageViewer.images.length > 1"
            v-glass-lens="'css'"
            class="viewer-tool-surface viewer-nav-surface viewer-next"
            data-glass="floating"
            data-glass-tone="media"
          >
          <button data-icon-only
            data-direction-button
            class="viewer-nav"
            aria-label="下一张图片"
            @click="viewerNext"
          ><el-icon :size="22"><ArrowRight /></el-icon></button>
          </div>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, watch, nextTick, onMounted, onUnmounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { getMemo } from '@/api'
import { parseLocalDate } from '@/utils/taskDates'
import { ElMessage } from 'element-plus'
import { Plus, Minus, Close, Search, PriceTag, Loading, Picture, Refresh, ArrowLeft, ArrowRight, MoreFilled, Edit, Delete, FolderOpened } from '@element-plus/icons-vue'
import type { HLJSApi } from 'highlight.js'
let hljsApi: HLJSApi | null = null
let hljsPromise: Promise<void> | null = null
const hljsReady = ref(0)
function ensureHljs() {
  if (hljsApi || hljsPromise) return
  hljsPromise = import('highlight.js/lib/common').then((mod) => {
    hljsApi = mod.default
    hljsReady.value += 1
  }).catch(() => { hljsPromise = null })
}
import { createImageViewerMotion, type PhotoFrame } from '@/utils/imageViewerMotion'
import { createMemo, browseTimeline, searchMemos, uploadImages, updateMemo, deleteMemo, discardMemoImages } from '@/api'
import { memoImageUrl, memoImageSource, memoLocalDate, memoToolResult, type TimelineMemo } from '@/utils/timelineMemo'
import TimelineStoragePanel from '@/components/timeline/TimelineStoragePanel.vue'
import MotionModal from '@/components/motion/MotionModal.vue'
import MobilePageAction from '@/components/MobilePageAction.vue'
import AppDatePicker from '@/components/controls/AppDatePicker.vue'
import { freezeCollectionLeave, resetCollectionEnter } from '@/utils/collectionMotion'
import { layoutTimelineDays } from '@/utils/timelineLayout'
import { pickActiveDate, type SpyHeader } from '@/utils/timelineSpy'
import { useModalEnvironment } from '@/composables/useModalEnvironment'

// ── Types ──
type Memo = TimelineMemo
interface MemoDayGroup {
  date: string
  memos: Memo[]
}
interface TimelineMonth {
  key: string
  label: string
  days: { date: string; label: string; count: number }[]
}
interface TimePreset {
  label: string
  getRange: () => [string, string]
}

// ── State ──
const loading = ref(false)
const timelineView = ref<'stream' | 'photos' | 'insights'>('stream')
type ContentFilterKey = 'all' | 'photos' | 'quotes' | 'links'
const contentFilter = ref<ContentFilterKey>('all')
const inlineDraft = ref('')
const inlineSaving = ref(false)

function matchesContentFilter(m: Memo, filter: ContentFilterKey): boolean {
  if (filter === 'all') return true
  if (filter === 'photos') return (m.images?.length || 0) > 0
  if (filter === 'quotes') return /(^|\n)\s*>|摘自《/.test(m.content)
  if (filter === 'links') return /https?:\/\//i.test(m.content)
  return true
}

const contentFilterOptions = computed<Array<{ key: ContentFilterKey; label: string; count: number }>>(() => [
  { key: 'all', label: '全部', count: memos.value.length },
  { key: 'photos', label: '含图', count: memos.value.filter(m => matchesContentFilter(m, 'photos')).length },
  { key: 'quotes', label: '摘录', count: memos.value.filter(m => matchesContentFilter(m, 'quotes')).length },
  { key: 'links', label: '链接', count: memos.value.filter(m => matchesContentFilter(m, 'links')).length },
])

async function submitInlineMemo() {
  const text = inlineDraft.value.trim()
  if (!text || inlineSaving.value) return
  inlineSaving.value = true
  try {
    await createMemo(text)
    inlineDraft.value = ''
    ElMessage.success('小记已发布')
    await loadMemos(true)
  } catch {
    ElMessage.error('发布失败，请检查本地服务')
  } finally {
    inlineSaving.value = false
  }
}

const allTimelineTags = computed(() => {
  const counts = new Map<string, number>()
  for (const m of memos.value) {
    for (const tag of m.tags || []) {
      counts.set(tag, (counts.get(tag) || 0) + 1)
    }
  }
  return [...counts.entries()]
    .map(([tag, count]) => ({ tag, count }))
    .sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag, 'zh-CN'))
})

const allPhotos = computed(() => {
  const out: Array<{ key: string; img: string; images: string[]; index: number; dateLabel: string; excerpt: string }> = []
  for (const m of filteredMemos.value) {
    if (!m.images?.length) continue
    const dateLabel = memoLocalDate(m)
    const excerpt = m.content.replace(/[#>*`_~[\]()]/g, '').replace(/\s+/g, ' ').trim().slice(0, 40)
    m.images.forEach((img, index) => {
      out.push({ key: `${m.id}-${index}`, img, images: m.images, index, dateLabel, excerpt })
    })
  }
  return out
})

const photoGroupsByDay = computed(() => {
  const map = new Map<string, typeof allPhotos.value>()
  for (const item of allPhotos.value) {
    const list = map.get(item.dateLabel) || []
    list.push(item)
    map.set(item.dateLabel, list)
  }
  return Array.from(map.entries())
    .sort((a, b) => b[0].localeCompare(a[0]))
    .map(([date, items]) => ({ date, items }))
})

const hoveredHeatmapCell = ref<{ date: string; count: number; level: number; isToday: boolean } | null>(null)

const heatmapCells = computed(() => {
  const counts = new Map<string, number>()
  for (const m of memos.value) {
    const d = memoLocalDate(m)
    counts.set(d, (counts.get(d) || 0) + 1)
  }
  const today = new Date()
  today.setHours(12, 0, 0, 0)
  const todayIso = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}-${String(today.getDate()).padStart(2, '0')}`
  // Align columns to Monday-Sunday weeks so weekday left axis matches every row accurately.
  const endDow = (today.getDay() + 6) % 7 // Mon=0 .. Sun=6
  const totalDays = 19 * 7 + endDow + 1
  const cells: Array<{ date: string; count: number; level: number; isToday: boolean; month: number }> = []
  for (let offset = totalDays - 1; offset >= 0; offset--) {
    const dt = new Date(today.getTime() - offset * 86400000)
    const yyyy = dt.getFullYear()
    const mm = String(dt.getMonth() + 1).padStart(2, '0')
    const dd = String(dt.getDate()).padStart(2, '0')
    const date = `${yyyy}-${mm}-${dd}`
    const count = counts.get(date) || 0
    const level = count === 0 ? 0 : count === 1 ? 1 : count <= 3 ? 2 : 3
    cells.push({ date, count, level, isToday: date === todayIso, month: dt.getMonth() + 1 })
  }
  return cells
})

const heatmapMonthLabels = computed(() => {
  const labels: Array<{ col: number; label: string }> = []
  let lastMonth = -1
  const cells = heatmapCells.value
  const cols = Math.ceil(cells.length / 7)
  for (let col = 0; col < cols; col++) {
    const topCell = cells[col * 7]
    if (!topCell) continue
    if (topCell.month !== lastMonth) {
      labels.push({ col, label: `${topCell.month}月` })
      lastMonth = topCell.month
    }
  }
  return labels
})

function jumpFromHeatmap(date: string, count: number) {
  if (count <= 0) return
  timelineView.value = 'stream'
  void nextTick(() => scrollToDate(date))
}
const route = useRoute()
const router = useRouter()
const locatedMemo = computed(() => typeof route.query.memo === 'string' ? route.query.memo : '')
const loadingMore = ref(false)
const creating = ref(false)
const memos = ref<Memo[]>([])
const searchQuery = ref('')
const activePreset = ref('')
const customDateRange = ref<[Date, Date] | null>(null)
const mobileStartDate = ref<Date | null>(null)
const mobileEndDate = ref<Date | null>(null)
const mobileFiltersOpen = ref(false)
const showPublishedNotice = ref(false)
let wasReviewingHistory = false

// Mobile detection
const windowWidth = ref(window.innerWidth)
const isMobile = computed(() => windowWidth.value <= 768)
function onResize() { windowWidth.value = window.innerWidth }
const selectedDate = ref('')
const memoScrollRef = ref<HTMLElement | null>(null)
// Scroll-spy: left-nav highlight follows the day group at the top of the memo list.
let spyThreshold = 90
let clampedDate = ''
let lastScrollTop = 0
let spyRafId: number | null = null
let memoResizeObserver: ResizeObserver | undefined
const hasMore = ref(true)
const showCreateDialog = ref(false)
const tagsInput = ref('')
const totalCount = ref(0)

const newMemo = ref({
  content: '',
  images: [] as string[],
  tags: [] as string[],
})

// ── Image Upload State ──
interface PendingImage {
  file?: File
  preview: string
  uploading: boolean
  path?: string
}
const pendingImages = ref<PendingImage[]>([])
const fileInputRef = ref<HTMLInputElement | null>(null)

// ── Image Viewer State ──
const imageViewer = ref({
  show: false,
  images: [] as string[],
  index: 0,
})
const viewerStageRef = ref<HTMLDivElement | null>(null)
const viewerOverlayRef = ref<HTMLElement | null>(null)
const viewerImgRef = ref<HTMLImageElement | null>(null)
const viewerStatus = ref<'loading' | 'ready' | 'error'>('loading')
const viewerRetry = ref(0)
const viewerFrame = ref<PhotoFrame>({ width: 0, height: 0, stageWidth: 0, stageHeight: 0, x: 0, y: 0, scale: 1, slide: 0, dragging: false })
const viewerMotion = createImageViewerMotion({
  count: () => imageViewer.value.images.length,
  change: frame => { viewerFrame.value = frame },
  navigate: direction => {
    const v = imageViewer.value
    if (!v.show) return
    viewerStatus.value = 'loading'
    v.index = (v.index + direction + v.images.length) % v.images.length
  },
  clock: {
    now: () => performance.now(), request: callback => requestAnimationFrame(callback),
    cancel: id => cancelAnimationFrame(id), reduced: () => window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  },
})
const viewerPhotoStyle = computed(() => {
  const f = viewerFrame.value
  return { width: `${f.width}px`, height: `${f.height}px`, transform: `translate3d(${(f.stageWidth - f.width) / 2 + f.x}px, ${(f.stageHeight - f.height) / 2 + f.y}px, 0) scale(${f.scale})` }
})
let viewerResizeObserver: ResizeObserver | null = null
useModalEnvironment(() => imageViewer.value.show, viewerOverlayRef, closeImageViewer)

function onViewerLoad(event: Event) {
  const img = viewerImgRef.value
  if (!imageViewer.value.show || !img || event.target !== viewerImgRef.value) return
  viewerMotion.load(img.naturalWidth, img.naturalHeight)
  viewerStatus.value = 'ready'
}
function onViewerPreviewLoad(event: Event) { (event.target as HTMLImageElement).style.visibility = '' }
function onViewerPreviewError(event: Event) { (event.target as HTMLImageElement).style.visibility = 'hidden' }
function onViewerError(event: Event) {
  if (imageViewer.value.show && event.target === viewerImgRef.value) viewerStatus.value = 'error'
}
function retryViewerImage() {
  viewerStatus.value = 'loading'
  viewerRetry.value++
}

function fitViewerPhoto() {
  const img = viewerImgRef.value, stage = viewerStageRef.value
  if (!imageViewer.value.show || !stage) return
  viewerMotion.fit(img?.naturalWidth || 0, img?.naturalHeight || 0, stage.clientWidth, stage.clientHeight)
}
function viewerZoom(factor: number) {
  if (viewerStatus.value === 'ready') viewerMotion.zoom(factor)
}
function viewerReset() { viewerMotion.reset() }
function viewerNeighbor(offset: number) {
  const v = imageViewer.value
  return v.images[(v.index + offset + v.images.length) % v.images.length]
}
function viewerSlideStyle(offset: number) {
  return { transform: `translate3d(${offset * (viewerFrame.value.stageWidth + 16) + viewerFrame.value.slide}px, 0, 0)` }
}
function viewerPointer(event: PointerEvent) {
  const rect = viewerStageRef.value?.getBoundingClientRect()
  return { id: event.pointerId, x: event.clientX - (rect?.left || 0), y: event.clientY - (rect?.top || 0), time: event.timeStamp }
}
function onViewerPointerDown(event: PointerEvent) {
  if (event.target instanceof Element && event.target.closest('button')) return
  if (event.button !== 0) return
  if (viewerMotion.down(viewerPointer(event))) viewerStageRef.value?.setPointerCapture(event.pointerId)
}
function onViewerPointerMove(event: PointerEvent) { viewerMotion.move(viewerPointer(event)) }
function onViewerPointerUp(event: PointerEvent) { viewerMotion.up(viewerPointer(event)) }
function onViewerPointerLost(event: PointerEvent) {
  // An ordinary pointerup already released this contact; only cancel live loss.
  viewerMotion.cancel(event.pointerId)
}
function onViewerClick(event: MouseEvent) {
  if (event.target instanceof Element && event.target.closest('button')) return
  if (viewerMotion.consumeClick()) { event.preventDefault(); event.stopPropagation() }
}
function viewerAnchor(event: MouseEvent) {
  const rect = viewerStageRef.value!.getBoundingClientRect()
  return { x: event.clientX - rect.left - rect.width / 2, y: event.clientY - rect.top - rect.height / 2 }
}
function onViewerWheel(event: WheelEvent) {
  if (viewerStatus.value !== 'ready') return
  viewerMotion.zoom(Math.exp(-Math.max(-100, Math.min(100, event.deltaY)) * .0025), viewerAnchor(event))
}
function onViewerDoubleClick(event: MouseEvent) {
  if (viewerStatus.value !== 'ready') return
  if (viewerFrame.value.scale > 1.01) viewerReset()
  else viewerMotion.zoom(2.5, viewerAnchor(event))
}
function openImageViewer(images: string[], index: number) {
  if (!images.length) return
  const stage = viewerStageRef.value
  viewerMotion.fit(0, 0, stage?.clientWidth || 0, stage?.clientHeight || 0)
  // A reopen can interrupt the outgoing transition with the same image URL.
  viewerRetry.value++
  viewerStatus.value = 'loading'
  imageViewer.value = { show: true, images, index }
  document.addEventListener('keydown', onViewerKeydown)
}
function closeImageViewer() {
  imageViewer.value.show = false
  document.removeEventListener('keydown', onViewerKeydown)
  viewerMotion.dispose()
}
function viewerPrev() {
  viewerMotion.navigate(-1)
}
function viewerNext() {
  viewerMotion.navigate(1)
}
function onViewerKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') closeImageViewer()
  if (e.key === 'ArrowLeft') { e.preventDefault(); viewerPrev() }
  if (e.key === 'ArrowRight') { e.preventDefault(); viewerNext() }
}
watch(viewerStageRef, stage => {
  viewerResizeObserver?.disconnect()
  if (!stage) return
  fitViewerPhoto()
  viewerResizeObserver = new ResizeObserver(fitViewerPhoto)
  viewerResizeObserver.observe(stage)
}, { flush: 'post' })

onMounted(() => {
  window.addEventListener('resize', onResize)
  memoResizeObserver = new ResizeObserver(positionDays)
  observeDays()
})
onUnmounted(() => {
  document.removeEventListener('keydown', onViewerKeydown)
  window.removeEventListener('resize', onResize)
  memoResizeObserver?.disconnect()
  if (spyRafId !== null) cancelAnimationFrame(spyRafId)
  if (searchTimer) clearTimeout(searchTimer)
  void releaseDraftImages()
  pendingImages.value.forEach((image) => { if (image.file) URL.revokeObjectURL(image.preview) })
  viewerMotion.dispose()
  viewerResizeObserver?.disconnect()
})

function triggerFileInput() {
  fileInputRef.value?.click()
}

function onFileSelect(e: Event) {
  const input = e.target as HTMLInputElement
  if (input.files) addImageFiles(Array.from(input.files))
  input.value = '' // reset so same file can be re-selected
}

function onPaste(e: ClipboardEvent) {
  const items = e.clipboardData?.items
  if (!items) return
  const files: File[] = []
  for (const item of items) {
    if (item.type.startsWith('image/')) {
      const file = item.getAsFile()
      if (file) files.push(file)
    }
  }
  if (files.length > 0) addImageFiles(files)
}

function addImageFiles(files: File[]) {
  if (creating.value) return
  const remaining = 9 - pendingImages.value.length
  const toAdd = files.slice(0, remaining)
  for (const file of toAdd) {
    if (!['image/png', 'image/jpeg', 'image/gif', 'image/webp'].includes(file.type) || file.size > 20 * 1024 * 1024) { ElMessage.warning('仅支持 20 MB 以内的 PNG、JPEG、GIF、WebP 图片'); continue }
    const preview = URL.createObjectURL(file)
    pendingImages.value.push({ file, preview, uploading: false })
  }
}

function removePendingImage(idx: number) {
  const img = pendingImages.value[idx]
  if (creating.value) return
  if (img?.file) URL.revokeObjectURL(img.preview)
  if (img?.file && img.path) void discardMemoImages([img.path]).catch(() => ElMessage.warning('暂存图片清理将由系统自动重试'))
  pendingImages.value.splice(idx, 1)
}

const PAGE_SIZE = 20

// ── Date Range ──
const activeDateRange = computed((): [string, string] | null => {
  if (activePreset.value) {
    const preset = timePresets.find(p => p.label === activePreset.value)
    if (preset) return preset.getRange()
  }
  if (customDateRange.value) {
    return [formatDateStr(customDateRange.value[0]), formatDateStr(customDateRange.value[1])]
  }
  return null
})
const hasActiveFilter = computed(() => !!activeDateRange.value || contentFilter.value !== 'all')
const rangeFilterLabel = computed(() => {
  if (activePreset.value) return activePreset.value === '7天' || activePreset.value === '30天'
    ? `最近 ${activePreset.value}`
    : activePreset.value
  if (customDateRange.value) {
    const [start, end] = customDateRange.value
    return `${start.getMonth() + 1}/${start.getDate()} – ${end.getMonth() + 1}/${end.getDate()}`
  }
  return '全部时间'
})

function formatDateStr(d: Date): string {
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${y}-${m}-${day}`
}

const timePresets: TimePreset[] = [
  { label: '今天', getRange: () => { const t = formatDateStr(new Date()); return [t, t] } },
  { label: '7天', getRange: () => {
    const e = new Date(), s = new Date(Date.now() - 6 * 864e5)
    return [formatDateStr(s), formatDateStr(e)]
  }},
  { label: '30天', getRange: () => {
    const e = new Date(), s = new Date(Date.now() - 29 * 864e5)
    return [formatDateStr(s), formatDateStr(e)]
  }},
  { label: '本月', getRange: () => {
    const n = new Date(), s = new Date(n.getFullYear(), n.getMonth(), 1)
    return [formatDateStr(s), formatDateStr(n)]
  }},
  { label: '上月', getRange: () => {
    const n = new Date()
    const s = new Date(n.getFullYear(), n.getMonth() - 1, 1)
    const e = new Date(n.getFullYear(), n.getMonth(), 0)
    return [formatDateStr(s), formatDateStr(e)]
  }},
]

// ── Computed ──
const filteredMemos = computed(() => {
  if (contentFilter.value === 'all') return memos.value
  return memos.value.filter(m => matchesContentFilter(m, contentFilter.value))
})

const groupedMemos = computed((): MemoDayGroup[] => {
  const groups = new Map<string, Memo[]>()
  for (const memo of filteredMemos.value) {
    const date = memoLocalDate(memo)
    if (!groups.has(date)) groups.set(date, [])
    groups.get(date)!.push(memo)
  }
  return Array.from(groups.entries())
    .sort((a, b) => b[0].localeCompare(a[0]))
    .map(([date, memos]) => ({ date, memos }))
})

const timelineMonths = computed((): TimelineMonth[] => {
  const monthMap = new Map<string, Map<string, number>>()
  for (const memo of filteredMemos.value) {
    const date = memoLocalDate(memo)
    const [year, month] = date.split('-')
    const monthKey = `${year}-${month}`
    if (!monthMap.has(monthKey)) monthMap.set(monthKey, new Map())
    const dayMap = monthMap.get(monthKey)!
    dayMap.set(date, (dayMap.get(date) || 0) + 1)
  }
  return Array.from(monthMap.entries())
    .sort((a, b) => b[0].localeCompare(a[0]))
    .map(([key, dayMap]) => {
      const [year, month] = key.split('-')
      return {
        key,
        label: `${year}年${parseInt(month)}月`,
        days: Array.from(dayMap.entries())
          .sort((a, b) => b[0].localeCompare(a[0]))
          .map(([date, count]) => ({ date, label: `${parseInt(date.split('-')[2])}日`, count })),
      }
    })
})

const monthStarts = computed(() => new Map(timelineMonths.value.map(month => [month.days[0].date, month.label])))

// ── Data Loading ──
let loadSequence = 0
async function loadMemos(reset = true) {
  const sequence = ++loadSequence
  if (reset) { loading.value = true; hasMore.value = true }
  const range = activeDateRange.value
  const startDate = range?.[0], endDate = range?.[1]
  try {
    if (locatedMemo.value) {
      if (reset) memos.value = []
      const memo = await getMemo(locatedMemo.value)
      if (sequence !== loadSequence) return
      memos.value = [memo]; hasMore.value = false; totalCount.value = 1
      return
    }
    let res: unknown
    if (searchQuery.value) {
      res = await searchMemos(searchQuery.value, startDate, endDate, undefined, PAGE_SIZE, reset ? 0 : memos.value.length)
    } else {
      res = await browseTimeline(startDate, endDate, PAGE_SIZE, reset ? 0 : memos.value.length)
    }
    const result = memoToolResult<{ memos: Memo[]; has_more?: boolean; total?: number }>(res)
    if (sequence !== loadSequence) return
    const newMemos = result?.memos || []
    if (reset) { memos.value = newMemos } else { memos.value = [...memos.value, ...newMemos] }
    hasMore.value = newMemos.length >= PAGE_SIZE
    totalCount.value = result?.total ?? memos.value.length
  } catch (e) {
    console.error('加载小记失败:', e)
    ElMessage.error('加载小记失败')
  } finally {
    if (sequence === loadSequence) { loading.value = false; loadingMore.value = false }
  }
}

async function loadMore() {
  if (loadingMore.value || !hasMore.value) return
  loadingMore.value = true
  await loadMemos(false)
}

// ── Search ──
let searchTimer: ReturnType<typeof setTimeout> | null = null
function onSearchInput() {
  if (searchTimer) clearTimeout(searchTimer)
  searchTimer = setTimeout(() => void loadFilteredMemos(), 300)
}
async function loadFilteredMemos() {
  if (locatedMemo.value || route.query.start || route.query.end) {
    const query = {...route.query}; delete query.memo; delete query.start; delete query.end
    await router.replace({query})
  }
  await loadMemos()
}
function clearSearch() { searchQuery.value = ''; void loadFilteredMemos() }
function searchByTag(tag: string) {
  timelineView.value = 'stream'
  searchQuery.value = tag
  void loadFilteredMemos()
  void nextTick(() => {
    memoScrollRef.value?.scrollTo({ top: 0, behavior: 'smooth' })
  })
}

// ── Filter ──
function applyPreset(preset: TimePreset) {
  if (activePreset.value === preset.label) { clearFilter(); return }
  activePreset.value = preset.label
  customDateRange.value = null
  mobileStartDate.value = null
  mobileEndDate.value = null
  void loadFilteredMemos()
}
function onCustomDateChange(_val: [Date, Date] | null) {
  activePreset.value = ''
  mobileStartDate.value = customDateRange.value?.[0] ?? null
  mobileEndDate.value = customDateRange.value?.[1] ?? null
  void loadFilteredMemos()
}
function onMobileDateChange() {
  activePreset.value = ''
  if (mobileStartDate.value && mobileEndDate.value) {
    const [start, end] = [mobileStartDate.value, mobileEndDate.value].sort((a, b) => a.getTime() - b.getTime())
    customDateRange.value = [start, end]
    mobileStartDate.value = start
    mobileEndDate.value = end
  } else {
    customDateRange.value = null
  }
  void loadFilteredMemos()
}
function clearFilter() {
  activePreset.value = ''
  customDateRange.value = null
  mobileStartDate.value = null
  mobileEndDate.value = null
  contentFilter.value = 'all'
  void loadFilteredMemos()
}

// ── Memo lifecycle ──
const editedMemo = ref<Memo | null>(null)
const actionMemo = ref<Memo | null>(null)
const deleteTarget = ref<Memo | null>(null)
const deleting = ref(false)
const storageOpen = ref(false)
const composerOpen = computed({ get: () => showCreateDialog.value, set: (value: boolean) => { if (!value) closeDraft() } })
const actionSheetOpen = computed({ get: () => !!actionMemo.value, set: (value: boolean) => { if (!value) actionMemo.value = null } })
const deleteOpen = computed({ get: () => !!deleteTarget.value, set: (value: boolean) => { if (!value && !deleting.value) deleteTarget.value = null } })

function resetDraft() {
  pendingImages.value.forEach(img => { if (img.file) URL.revokeObjectURL(img.preview) })
  pendingImages.value = []
  newMemo.value = { content: '', images: [], tags: [] }
  tagsInput.value = ''
  editedMemo.value = null
}
async function releaseDraftImages() {
  const paths = pendingImages.value.filter(img => img.file && img.path).map(img => img.path!)
  if (paths.length) {
    try { await discardMemoImages(paths) }
    catch { ElMessage.warning('暂存图片清理将由系统自动重试') }
  }
}
function closeDraft() {
  if (creating.value) return
  void releaseDraftImages()
  resetDraft()
  showCreateDialog.value = false
}
function openCreateDialog() {
  resetDraft()
  const timelineTop = memoScrollRef.value?.getBoundingClientRect().top ?? 0
  wasReviewingHistory = isMobile.value && timelineTop < -180
  showCreateDialog.value = true
}
function openEditDialog(memo: Memo) {
  resetDraft()
  editedMemo.value = memo
  newMemo.value.content = memo.content
  tagsInput.value = memo.tags.join(', ')
  pendingImages.value = memo.images.map(path => ({ preview: memoImageUrl(path, true), path, uploading: false }))
  showCreateDialog.value = true
}
function editFromSheet() { const memo = actionMemo.value; actionMemo.value = null; if (memo) openEditDialog(memo) }
function deleteFromSheet() { deleteTarget.value = actionMemo.value; actionMemo.value = null }
async function confirmDelete() {
  if (!deleteTarget.value || deleting.value) return
  deleting.value = true
  try {
    const memo = deleteTarget.value
    const result = await deleteMemo(memo.id, memo.revision)
    memos.value = memos.value.filter(item => item.id !== memo.id)
    totalCount.value = Math.max(0, totalCount.value - 1)
    if (imageViewer.value.show) closeImageViewer()
    deleteTarget.value = null
    if (result.pending_cleanup) ElMessage.warning('小记已删除；部分图片清理待重试，可在图片存储中查看')
    else ElMessage.success('小记及不再使用的图片已删除')
  } catch (e) { ElMessage.error(e instanceof Error ? e.message : '删除失败，未移除小记') }
  finally { deleting.value = false }
}

async function viewLatestMemo() {
  showPublishedNotice.value = false
  searchQuery.value = ''
  activePreset.value = ''
  customDateRange.value = null
  mobileStartDate.value = null
  mobileEndDate.value = null
  await loadMemos()
  await nextTick()
  document.querySelector('.app-main')?.scrollTo({ top: 0, behavior: 'smooth' })
}

async function submitMemo() {
  if (creating.value || (!newMemo.value.content.trim() && !pendingImages.value.length)) return
  creating.value = true
  try {
    const tags = tagsInput.value ? tagsInput.value.split(/[,，]/).map(t => t.trim()).filter(Boolean) : []
    const toUpload = pendingImages.value.filter(img => img.file && !img.path)
    for (const img of toUpload) {
      // Upload separately: nine 20 MB originals should not exceed one HTTP body's limit.
      // Successful paths stay in the draft if a later upload fails.
      img.uploading = true
      const result = await uploadImages([img.file!])
      if (result.paths.length !== 1) throw new Error('图片上传未完成，请重试')
      img.path = result.paths[0]
      img.uploading = false
    }
    const imagePaths = pendingImages.value.map(img => img.path!)
    if (editedMemo.value) {
      const memo = await updateMemo(editedMemo.value.id, editedMemo.value.revision, newMemo.value.content, imagePaths, tags)
      memos.value = memos.value.map(item => item.id === memo.id ? memo : item)
      ElMessage.success('小记已更新')
    } else {
      const result = memoToolResult<{ id: string; timestamp: string; date: string; revision: number }>(await createMemo(newMemo.value.content, imagePaths, tags))
      const memo: Memo = { ...result, content: newMemo.value.content, images: imagePaths, tags }
      const keepHistoryPosition = wasReviewingHistory || hasActiveFilter.value || !!searchQuery.value
      if (keepHistoryPosition) showPublishedNotice.value = true
      else memos.value = [memo, ...memos.value]
      totalCount.value++
      ElMessage.success('小记已发布')
    }
    resetDraft()
    showCreateDialog.value = false
  } catch (e) { ElMessage.error(e instanceof Error ? e.message : '保存失败，草稿已保留') }
  finally {
    pendingImages.value.forEach(img => { img.uploading = false })
    creating.value = false
  }
}

// ── Formatting ──
function thumbnailUrl(path: string): string { return memoImageUrl(path, true) }
function imageGridClass(count: number): string {
  if (count <= 1) return '1'
  if (count <= 3) return String(count)
  if (count === 4) return '4'
  if (count <= 6) return '5'
  return '7' // 7-9: 3×3 grid
}
function formatTime(ts: string) {
  return new Date(ts).toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}
function formatGroupDate(date: string) {
  return new Date(date + 'T00:00:00').toLocaleDateString('zh-CN', { month: 'long', day: 'numeric' })
}
function formatWeekday(date: string) {
  return new Date(date + 'T00:00:00').toLocaleDateString('zh-CN', { weekday: 'short' })
}
function renderContent(content: string, query: string): string {
  // Phase 1: extract code blocks to protect them from later transforms
  void hljsReady.value
  const codeBlocks: string[] = []
  let html = content.replace(/```(\w*)\n?([\s\S]*?)```/g, (_m, lang, code) => {
    const i = codeBlocks.length
    const trimmed = code.trim()
    // Syntax highlight if language is specified
    let highlighted: string
    if (lang) {
      if (hljsApi && hljsApi.getLanguage(lang)) {
        highlighted = hljsApi.highlight(trimmed, { language: lang }).value
      } else {
        if (!hljsApi) ensureHljs()
        highlighted = trimmed.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      }
    } else {
      highlighted = trimmed.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
    }
    codeBlocks.push(`<pre class="memo-code"><code class="hljs language-${lang || 'plaintext'}">${highlighted}</code></pre>`)
    return `\x00CB${i}\x00`
  })

  // Phase 2: escape HTML in remaining text
  html = html.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

  // Phase 3: inline elements
  html = html.replace(/`([^`\n]+)`/g, '<code class="memo-inline-code">$1</code>')
  html = html.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, (_match, alt, path) => {
    const src = memoImageSource(path).replace(/&/g, '&amp;').replace(/"/g, '&quot;')
    return `<img class="memo-inline-img" src="${src}" alt="${alt}" loading="lazy" />`
  })
  html = html.replace(/!\[\[([^\]]+)\]\]/g, (_match, path) => `<img class="memo-inline-img" src="${memoImageSource(path)}" alt="小记图片" loading="lazy" />`)
  html = html.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_match, label, href) => {
    if (!/^(?:https?:\/\/|mailto:|#|\/)/i.test(href)) return label
    return `<a class="memo-link" href="${href}" target="_blank" rel="noopener">${label}</a>`
  })
  html = html.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
  html = html.replace(/(?<!\*)\*([^*\n]+)\*(?!\*)/g, '<em>$1</em>')
  html = html.replace(/~~(.+?)~~/g, '<del>$1</del>')
  html = html.replace(/^######\s+(.+)$/gm, '<h6>$1</h6>')
  html = html.replace(/^#####\s+(.+)$/gm, '<h5>$1</h5>')
  html = html.replace(/^####\s+(.+)$/gm, '<h4>$1</h4>')
  html = html.replace(/^###\s+(.+)$/gm, '<h3>$1</h3>')
  html = html.replace(/^##\s+(.+)$/gm, '<h2>$1</h2>')
  html = html.replace(/^#\s+(.+)$/gm, '<h1>$1</h1>')
  html = html.replace(/^&gt;\s+(.+)$/gm, '<blockquote>$1</blockquote>')
  html = html.replace(/^(?:---|\*\*\*|___)$/gm, '<hr class="memo-hr" />')

  // Phase 4: lists
  // Checkboxes: - [ ] or - [x] (must process before regular list items)
  html = html.replace(/^[*-]\s+\[ \]\s+(.+)$/gm, '<li class="memo-checkbox"><span class="memo-check-box"></span>$1</li>')
  html = html.replace(/^[*-]\s+\[x\]\s+(.+)$/gim, '<li class="memo-checkbox memo-checkbox-checked"><span class="memo-check-box memo-check-checked"></span>$1</li>')
  // Unordered: - item or * item (skip already-processed checkboxes)
  html = html.replace(/^[*-]\s+(?!\[)(.+)$/gm, '<li>$1</li>')
  html = html.replace(/((?:<li[^>]*>.*<\/li>\n?)+)/g, '<ul>$1</ul>')
  // Ordered: 1. item
  html = html.replace(/^\d+\.\s+(.+)$/gm, '<oli>$1</oli>')
  html = html.replace(/((?:<oli>.*<\/oli>\n?)+)/g, (_m, items) => {
    return `<ol>${items.replace(/<\/?oli>/g, (t: string) => t.replace('oli', 'li'))}</ol>`
  })

  // Phase 5: merge consecutive blockquotes
  html = html.replace(/(<blockquote>.*<\/blockquote>\n?)+/g, m => {
    const inner = m.replace(/<\/?blockquote>\n?/g, '').trim()
    return `<blockquote>${inner}</blockquote>`
  })

  // Phase 6: paragraph splitting — split by double newlines, wrap text in <p>
  const blocks = html.split(/\n{2,}/)
  html = blocks.map(block => {
    block = block.trim()
    if (!block) return ''
    // Already a block-level element — don't wrap
    if (/^\s*<(h[1-6]|ul|ol|blockquote|pre|hr|div|table)/.test(block)) {
      return block
    }
    // Code block placeholder — don't wrap
    if (/^\x00CB\d+\x00$/.test(block)) {
      return block
    }
    // Text block — wrap in <p>, convert single newlines to <br>
    return `<p>${block.replace(/\n/g, '<br>')}</p>`
  }).filter(Boolean).join('\n')

  // Phase 7: restore code blocks
  html = html.replace(/\x00CB(\d+)\x00/g, (_m, i) => codeBlocks[parseInt(i)])

  // Phase 8: search highlight (only in text nodes, not tags)
  if (query) {
    const esc = query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    const re = new RegExp(`(${esc})`, 'gi')
    html = html.replace(/>([^<]+)</g, (_m, t) => `>${t.replace(re, '<mark>$1</mark>')}<`)
  }

  return html
}
function dateAnchor(date: string) {
  const header = document.getElementById('date-' + date)
  const month = header?.previousElementSibling
  return month instanceof HTMLElement && month.classList.contains('axis-month') && month.offsetHeight ? month : header
}

function scrollToDate(date: string) {
  const scroller = memoScrollRef.value
  const header = dateAnchor(date)
  if (!scroller || !header) return
  selectedDate.value = date
  // Several short days can share the last viewport. Keep the clicked date
  // selected when the scroll ends before its heading can reach the top.
  const distance = header.getBoundingClientRect().top - scroller.getBoundingClientRect().top
  const remaining = scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop
  clampedDate = distance > remaining ? date : ''
  header.scrollIntoView({ behavior: 'smooth', block: 'start' })
}

function updateActiveFromScroll() {
  spyRafId = null
  const container = memoScrollRef.value
  if (!container || isMobile.value) return
  if (clampedDate && container.scrollTop + container.clientHeight >= container.scrollHeight - 1) {
    selectedDate.value = clampedDate
    return
  }
  const baseTop = container.getBoundingClientRect().top
  const headers: SpyHeader[] = []
  for (const group of groupedMemos.value) {
    const el = dateAnchor(group.date)
    if (!el) continue
    const top = el.getBoundingClientRect().top - baseTop
    headers.push({ date: group.date, top })
    if (top > spyThreshold) break
  }
  const next = pickActiveDate(headers, spyThreshold)
  if (next === null) {
    selectedDate.value = ''
    return
  }
  if (next !== selectedDate.value) {
    selectedDate.value = next
    document.querySelector(`.day-link[data-date="${next}"]`)?.scrollIntoView({ block: 'nearest' })
  }
}

function requestSpyUpdate() {
  if (spyRafId !== null) return
  spyRafId = requestAnimationFrame(updateActiveFromScroll)
}

// Keep DOM order and the existing date anchors. Only the wide layout uses
// measured positions, so loading images and rewrapping text can rebalance it.
let renderedDays: HTMLElement[] = []
function observeDays() {
  const scroller = memoScrollRef.value
  if (!scroller || !memoResizeObserver) return
  clampedDate = ''
  memoResizeObserver.disconnect()
  memoResizeObserver.observe(scroller)
  renderedDays = Array.from(scroller.querySelectorAll<HTMLElement>('.memo-day-group:not(.memo-anim-leave-active)'))
  for (const day of renderedDays) memoResizeObserver.observe(day)
  positionDays()
}
function positionDays() {
  const list = renderedDays[0]?.parentElement
  const wide = list && getComputedStyle(list).getPropertyValue('--day-columns').trim() === '2'
  // The next marker may be only 36px below the current date on the central axis.
  spyThreshold = wide ? 16 : 90
  if (list && wide) {
    const layout = layoutTimelineDays(
      renderedDays.map(day => day.offsetHeight),
      renderedDays.map(day => day.querySelector<HTMLElement>('.axis-month')?.offsetHeight ?? 0),
    )
    for (const [i, day] of renderedDays.entries()) {
      day.dataset.side = layout.days[i].side
      day.style.setProperty('--day-top', layout.days[i].top + 'px')
    }
    list.style.setProperty('--feed-height', layout.height + 'px')
  }
  requestSpyUpdate()
}
watch([groupedMemos, timelineView, isMobile], ([, view]) => {
  if (view === 'stream') {
    observeDays()
    requestAnimationFrame(() => positionDays())
  }
}, { flush: 'post' })

function onMemoScroll(e: Event) {
  const el = e.target as HTMLElement
  if (el.scrollTop < lastScrollTop) clampedDate = ''
  lastScrollTop = el.scrollTop
  if (el.scrollTop + el.clientHeight >= el.scrollHeight - 100) loadMore()
  requestSpyUpdate()
}

function applyHomepageContext() {
  const start = String(route.query.start || ''), end = String(route.query.end || '')
  const valid = (value:string) => { try { parseLocalDate(value); return true } catch { return false } }
  if (valid(start) && valid(end) && start <= end) {
    activePreset.value = ''; customDateRange.value = [new Date(`${start}T12:00:00`),new Date(`${end}T12:00:00`)]
    mobileStartDate.value = customDateRange.value[0]; mobileEndDate.value = customDateRange.value[1]
  }
  void loadMemos()
}
function clearMemoLocation() {
  const query = {...route.query}; delete query.memo
  void router.replace({query})
}
watch(() => [route.query.memo,route.query.start,route.query.end], applyHomepageContext)
onMounted(() => { applyHomepageContext(); if (route.query.storage === '1') storageOpen.value = true })
</script>

<style scoped>
/* ── Page Root ── */
.timeline-page {
  height: calc(100dvh - 64px);
  min-height: 0;
  display: flex;
  flex-direction: column;
  position: relative;
  width: 100%;
  max-width: var(--page-workspace-max-width);
  margin: 0 auto;
  overflow: hidden;
}
.timeline-page > .page-header,
.timeline-page > .toolbar { flex: none; }

/* ── Glass Surfaces ── */
.glass-surface {
  background: var(--bg-glass);
  backdrop-filter: var(--glass-content-filter);
  -webkit-backdrop-filter: var(--glass-content-filter);
  border: 1px solid var(--border-glass);
  box-shadow:
    var(--shadow-sm),
    var(--shadow-md),
    inset 0 1px 0 rgba(255, 255, 255, 0.03);
}
.glass-surface-heavy {
  background: var(--bg-glass-strong);
  backdrop-filter: var(--glass-panel-filter);
  -webkit-backdrop-filter: var(--glass-panel-filter);
  border: 1px solid var(--border-glass);
  box-shadow:
    var(--shadow-lg),
    var(--shadow-sm),
    inset 0 1px 0 rgba(255, 255, 255, 0.03);
}
.glass-chip {
  background: var(--bg-glass-subtle);
  backdrop-filter: var(--glass-control-filter);
  -webkit-backdrop-filter: var(--glass-control-filter);
  border: 1px solid var(--border-subtle);
}

/* ── Glass Buttons ── */
.glass-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 9px 20px;
  border-radius: 14px;
  border: 1px solid var(--border-subtle);
  background: var(--bg-hover);
  backdrop-filter: var(--glass-control-filter);
  -webkit-backdrop-filter: var(--glass-control-filter);
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: transform var(--motion-instant) var(--ease-emphasized),
              color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized);
  box-shadow: var(--shadow-sm);
}
.glass-btn:hover {
  background: var(--bg-glass-strong);
  box-shadow: var(--shadow-md);
  transform: translateY(-1px);
}
.glass-btn:active {
  transform: translateY(0) scale(0.97);
  box-shadow: var(--shadow-sm);
}
.glass-btn:disabled {
  opacity: 0.5;
  pointer-events: none;
}
.glass-icon-btn {
  width: 32px; height: 32px;
  border-radius: 10px;
  border: 1px solid var(--border-subtle);
  background: var(--bg-glass-subtle);
  backdrop-filter: var(--glass-control-filter);
  -webkit-backdrop-filter: var(--glass-control-filter);
  color: var(--text-muted);
  font-size: 12px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: transform var(--motion-instant) var(--ease-emphasized),
              color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized);
}
.glass-icon-btn:hover {
  background: var(--bg-glass);
  color: var(--text-primary);
}

/* ── Glass Input ── */
.glass-input {
  flex: 1;
  border: none;
  outline: none;
  background: transparent;
  font-size: 14px;
  color: var(--text-primary);
  font-family: inherit;
  padding: 0;
}
.glass-input::placeholder {
  color: var(--text-faint);
}

/* ── Glass Textarea ── */
.glass-textarea {
  width: 100%;
  border: 1px solid var(--border-subtle);
  border-radius: 14px;
  background: var(--bg-glass-subtle);
  backdrop-filter: var(--glass-control-filter);
  -webkit-backdrop-filter: var(--glass-control-filter);
  padding: 14px 16px;
  font-size: 14px;
  font-family: inherit;
  color: var(--text-primary);
  line-height: 1.6;
  resize: vertical;
  outline: none;
  transition: border-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized);
  box-shadow: inset var(--shadow-sm);
}
.glass-textarea::placeholder { color: var(--text-faint); }
.glass-textarea:focus {
  border-color: rgba(129, 140, 248, 0.4);
  box-shadow: inset var(--shadow-sm);
}

/* ── Toolbar ── */
.toolbar {
  margin-bottom: 16px;
  padding: 8px 0;
}
.toolbar-row {
  display: flex;
  align-items: center;
  gap: 12px;
}
.filter-right {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-left: auto;
}
@media (min-width: 769px) and (max-width: 1100px) {
  .toolbar-row { flex-wrap: wrap; }
  .toolbar-row .search-box { max-width: none; }
  .filter-right { margin-left: 0; flex: 1 1 100%; flex-wrap: wrap; min-width: 0; }
  .date-range-picker { flex: 0 1 340px; min-width: 0; }
  .date-range-picker :deep(.el-date-editor) { width: 100%; min-width: 0; }
}
.search-box {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  height: 40px;
  border-radius: var(--radius-control);
  flex: 1;
  max-width: 320px;
  transition: background-color var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized);
}
.search-box:focus-within {
  background: var(--surface-card);
  border-color: var(--accent-border);
  box-shadow: 0 0 0 3px var(--accent-light);
}
.search-icon {
  color: var(--text-faint);
  flex-shrink: 0;
  transition: color var(--duration-fast) var(--ease-out);
}
.search-box:focus-within .search-icon {
  color: var(--accent);
}
.clear-btn {
  width: 22px; height: 22px;
  border-radius: 50%;
  border: none;
  background: var(--border-faint);
  color: var(--text-muted);
  font-size: 10px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: var(--transition-interactive);
  flex-shrink: 0;
}
.clear-btn:hover {
  background: rgba(0, 0, 0, 0.1);
  color: var(--text-primary);
}

.preset-chips {
  padding: 3px;
  border-radius: 11px;
  background: var(--surface-subtle);
}
.chip-track {
  display: flex;
  gap: 2px;
}
.chip {
  padding: 6px 12px;
  border-radius: 8.5px;
  font-size: 12.5px;
  font-weight: 540;
  color: var(--text-muted);
  cursor: pointer;
  transition: transform var(--motion-instant) var(--ease-emphasized),
              color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized);
  position: relative;
  user-select: none;
}
.chip:hover {
  color: var(--text-primary);
}
.chip.active {
  color: var(--text-primary);
  background: var(--surface-card);
  font-weight: 600;
  box-shadow: var(--shadow-xs);
}

/* ── Date Picker (scoped) ── */
.date-range-picker {
  display: flex;
  align-items: center;
  gap: 6px;
}
.date-range-picker :deep(.el-range-editor) {
  border-radius: 14px !important;
  border: 1px solid var(--border-subtle) !important;
  background: var(--bg-glass-subtle) !important;
  backdrop-filter: var(--glass-control-filter);
  -webkit-backdrop-filter: var(--glass-control-filter);
  box-shadow: var(--shadow-sm), var(--inset-highlight) !important;
  height: 40px !important;
  padding: 0 12px !important;
  transition: background-color var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized) !important;
}
.date-range-picker :deep(.el-range-editor:hover) {
  border-color: var(--border-glass) !important;
  background: var(--bg-glass) !important;
}
.date-range-picker :deep(.el-range-editor.is-active) {
  border-color: rgba(129, 140, 248, 0.4) !important;
  box-shadow: var(--shadow-sm), var(--inset-highlight) !important;
}
.date-range-picker :deep(.el-range-input) {
  background: transparent !important;
  color: var(--text-primary) !important;
  font-size: 13px !important;
}
.date-range-picker :deep(.el-range-input::placeholder) {
  color: var(--text-faint) !important;
}
.date-range-picker :deep(.el-range-separator) {
  color: var(--text-faint) !important;
  font-size: 13px !important;
}
.date-range-picker :deep(.el-range__icon),
.date-range-picker :deep(.el-range__close-icon) {
  color: var(--text-faint) !important;
}
.clear-filter {
  width: 28px; height: 28px;
  font-size: 11px;
}

/* ── Main Content ── */
.main-content {
  flex: 1;
  min-height: 0;
  display: flex;
  gap: 20px;
  overflow: hidden;
}

/* ── Time Nav ── */
.time-nav {
  width: 160px;
  height: 100%;
  flex-shrink: 0;
  overflow-y: auto;
  max-height: none;
  border-radius: 20px;
  padding: 16px 8px 16px 4px;
}
.month-group { margin-bottom: 18px; }
.month-label {
  font-size: 11px;
  font-weight: 700;
  color: var(--text-faint);
  text-transform: uppercase;
  letter-spacing: 0.8px;
  margin-bottom: 6px;
  padding-left: 20px;
}
.month-days { position: relative; }
.day-link {
  --time-nav-axis: 10px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 8px 7px calc(var(--time-nav-axis) + 12px);
  border-radius: 10px;
  cursor: pointer;
  font-size: 13px;
  color: var(--text-muted);
  transition: transform var(--motion-instant) var(--ease-emphasized),
              color var(--motion-fast) var(--ease-emphasized),
              background-color var(--motion-fast) var(--ease-emphasized);
  position: relative;
}
.day-link:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}
.day-link.active {
  background: var(--accent-light);
  color: var(--accent);
  font-weight: 600;
}
.day-dot {
  position: absolute;
  left: var(--time-nav-axis);
  top: 50%;
  transform: translate(-50%, -50%);
  width: 8px; height: 8px;
  border-radius: 50%;
  border: 2px solid var(--border-strong);
  background: var(--surface-card);
  flex-shrink: 0;
  z-index: 1;
  transition: transform var(--motion-normal) var(--ease-spring-gentle),
              background-color var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized);
}
.day-link.active .day-dot {
  border-color: var(--accent);
  background: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-light);
  transform: translate(-50%, -50%) scale(1.15);
}
.day-line {
  position: absolute;
  left: var(--time-nav-axis);
  transform: translateX(-50%);
  top: -3px;
  bottom: -3px;
  width: 2px;
  background: var(--border-faint);
  z-index: 0;
}
.day-text { flex: 1; }
.day-count {
  font-size: 11px;
  color: var(--text-faint);
  min-width: 16px;
  text-align: center;
}

/* ── Memo Scroll ── */
.memo-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior-y: contain;
  -webkit-overflow-scrolling: touch;
  padding-right: 4px;
  contain: layout style;
}
.memo-list {
  position: relative;
}

/* ── Filter Hint ── */
.filter-hint {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 18px;
  border-radius: 14px;
  margin-bottom: 14px;
  font-size: 13px;
  color: var(--accent);
}
.filter-hint button {
  border: none;
  background: rgba(99, 102, 241, 0.1);
  color: var(--accent);
  font-size: 12px;
  font-weight: 500;
  padding: 3px 12px;
  border-radius: 8px;
  cursor: pointer;
  transition: var(--transition-interactive);
}
.filter-hint button:hover {
  background: rgba(99, 102, 241, 0.2);
}

/* ── Day Group ── */
.memo-day-group { margin-bottom: 28px; }
.day-group-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 14px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border-faint);
}
.day-header-left {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.day-header-date {
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  letter-spacing: var(--tracking-tight);
}
.day-header-weekday {
  font-size: 12px;
  color: var(--text-faint);
}
.day-header-count {
  font-size: 11px;
  padding: 2px 10px;
  border-radius: 10px;
  color: var(--accent);
  font-weight: 600;
}

/* ── Memo Card ── */
.day-group-memos {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.memo-card {
  display: flex;
  gap: 14px;
  padding: 3px 0;
}
.memo-card-left {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 8px;
  flex-shrink: 0;
  padding-top: 8px;
}
.memo-time-dot {
  width: 8px; height: 8px;
  border-radius: 50%;
  background: color-mix(in srgb, var(--accent) 36%, transparent);
  flex-shrink: 0;
  transition: transform var(--motion-normal) var(--ease-spring-gentle),
              background-color var(--motion-fast) var(--ease-emphasized),
              box-shadow var(--motion-fast) var(--ease-emphasized);
}
.memo-card:hover .memo-time-dot {
  background: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-light);
}
.memo-time-line {
  width: 2px;
  flex: 1;
  background: var(--border-faint);
  margin-top: 4px;
}
.memo-card-body {
  flex: 1;
  padding: 18px 20px;
  border: 1px solid var(--border-faint);
  border-radius: var(--radius-content);
  margin-bottom: 6px;
  transition: box-shadow var(--motion-fast) var(--ease-emphasized),
              border-color var(--motion-fast) var(--ease-emphasized);
  min-width: 0;
  overflow: hidden;
}
.memo-card-body:hover {
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-md);
}
.memo-time {
  font-size: 12px;
  color: var(--text-faint);
  margin-bottom: 8px;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.3px;
}
.memo-content {
  font-size: 14px;
  color: var(--text-secondary);
  line-height: 1.75;
  word-break: break-word;
  overflow-wrap: anywhere;
  min-width: 0;
}
.memo-content :deep(mark) {
  background: rgba(253, 224, 71, 0.4);
  padding: 1px 4px;
  border-radius: 4px;
  color: inherit;
}
.memo-content :deep(strong) {
  font-weight: 700;
  color: var(--text-primary);
}
.memo-content :deep(em) {
  font-style: italic;
  color: #3f3f46;
}
.memo-content :deep(del) {
  text-decoration: line-through;
  color: var(--text-faint);
}

/* Code surfaces share the Reader's light, dark and eye-care syntax palettes. */
.memo-content :deep(.memo-code) {
  background: var(--syntax-bg);
  padding: 14px 16px;
  border-radius: 10px;
  font-size: 13px;
  font-family: var(--font-mono);
  overflow-x: auto;
  width: 100%;
  box-sizing: border-box;
  margin: 10px 0;
  line-height: 1.6;
  border: 1px solid rgba(0, 0, 0, 0.1);
  -webkit-overflow-scrolling: touch;
  touch-action: pan-x pan-y;
}
.memo-content :deep(.memo-code code) {
  background: none;
  padding: 0;
  font-size: inherit;
  color: var(--syntax-text);
}
.memo-content :deep(.memo-code code.hljs) {
  background: none;
  padding: 0;
}
.memo-content :deep(blockquote) {
  border-left: 3px solid var(--accent-border);
  padding: 4px 12px;
  margin: 8px 0;
  color: var(--text-tertiary);
  overflow-wrap: break-word;
  word-break: break-word;
}
.memo-content :deep(.memo-inline-code) {
  background: rgba(24, 24, 27, 0.06);
  padding: 2px 7px;
  border-radius: 5px;
  font-size: 0.9em;
  font-family: var(--font-mono);
  color: #c026d3;
}

/* Lists — fix spacing when items contain code/links */
.memo-content :deep(ul) {
  padding-left: 20px;
  margin: 8px 0;
  list-style: disc;
}
.memo-content :deep(ol) {
  padding-left: 20px;
  margin: 8px 0;
  list-style: decimal;
}
.memo-content :deep(li) {
  margin-bottom: 4px;
  line-height: 1.75;
}
.memo-content :deep(li:last-child) {
  margin-bottom: 0;
}
.memo-content :deep(li::marker) {
  color: var(--text-faint);
}
/* Tighten spacing for inline elements inside list items */
.memo-content :deep(li code) {
  vertical-align: baseline;
}
.memo-content :deep(li a) {
  vertical-align: baseline;
}

/* Checkboxes */
.memo-content :deep(.memo-checkbox) {
  list-style: none;
  margin-left: -20px;
  padding-left: 0;
  position: relative;
  display: flex;
  align-items: flex-start;
  gap: 8px;
}
.memo-content :deep(.memo-checkbox::marker) {
  content: '';
}
.memo-content :deep(.memo-check-box) {
  width: 16px;
  height: 16px;
  border: 2px solid #d4d4d8;
  border-radius: 4px;
  flex-shrink: 0;
  margin-top: 2px;
  position: relative;
}
.memo-content :deep(.memo-check-checked) {
  background: var(--accent);
  border-color: var(--accent);
}
.memo-content :deep(.memo-check-checked::after) {
  content: '';
  position: absolute;
  top: 50%;
  left: 50%;
  width: 4px;
  height: 8px;
  border: solid var(--accent-contrast);
  border-width: 0 2px 2px 0;
  transform: translate(-50%, -60%) rotate(45deg);
}
.memo-content :deep(.memo-checkbox-checked) {
  color: var(--text-faint);
  text-decoration: line-through;
}

/* Headings */
.memo-content :deep(h1),
.memo-content :deep(h2),
.memo-content :deep(h3),
.memo-content :deep(h4),
.memo-content :deep(h5),
.memo-content :deep(h6) {
  color: var(--text-primary);
  font-weight: 700;
  margin: 14px 0 6px;
  line-height: 1.35;
}
.memo-content :deep(h1) { font-size: 1.35em; }
.memo-content :deep(h2) { font-size: 1.2em; }
.memo-content :deep(h3) { font-size: 1.1em; }
.memo-content :deep(h4) { font-size: 1.05em; }
.memo-content :deep(h5) { font-size: 1em; }
.memo-content :deep(h6) { font-size: 0.95em; color: var(--text-muted); }

/* Blockquote */
.memo-content :deep(blockquote) {
  border-left: 3px solid rgba(129, 140, 248, 0.5);
  padding: 8px 14px;
  margin: 10px 0;
  color: var(--text-tertiary);
  background: rgba(129, 140, 248, 0.05);
  border-radius: 0 8px 8px 0;
  font-style: italic;
}

/* Links */
.memo-content :deep(.memo-link) {
  color: var(--accent);
  text-decoration: none;
  border-bottom: 1px solid rgba(99, 102, 241, 0.3);
  transition: border-color var(--duration-fast) var(--ease-out);
}
.memo-content :deep(.memo-link:hover) {
  border-bottom-color: var(--accent);
}

/* Images */
.memo-content :deep(.memo-inline-img) {
  max-width: 100%;
  max-height: 200px;
  border-radius: 10px;
  margin: 8px 0;
  display: block;
}
.memo-content :deep(.memo-obsidian-img) {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 10px;
  background: rgba(24, 24, 27, 0.05);
  border-radius: 8px;
  font-size: 13px;
  color: var(--text-tertiary);
}

/* Horizontal rule */
.memo-content :deep(.memo-hr) {
  border: none;
  height: 1px;
  background: linear-gradient(to right, transparent, rgba(0,0,0,0.1), transparent);
  margin: 14px 0;
}

/* Paragraphs */
.memo-content :deep(p) {
  margin: 0;
}
.memo-content :deep(p + p) {
  margin-top: 8px;
}
.memo-content :deep(p + h1),
.memo-content :deep(p + h2),
.memo-content :deep(p + h3) {
  margin-top: 12px;
}

/* Mobile markdown adjustments */
@media (max-width: 768px) {
  .memo-content { font-size: 13px; line-height: 1.7; }
  .memo-content :deep(.memo-code) { padding: 10px 12px; font-size: 12px; }
  .memo-content :deep(ul), .memo-content :deep(ol) { padding-left: 16px; }
}

.memo-time {
  font-size: 12px;
  color: var(--text-faint);
  margin-bottom: 8px;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.3px;
}

/* ── Top-text / bottom-media clean editorial flow ── */
.memo-card-main {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.memo-card-main.has-images {
  align-items: stretch;
}
.memo-card-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
}
.memo-images-wrap {
  flex-shrink: 0;
  width: min(100%, 380px);
  border-radius: 12px;
  overflow: hidden;
}
.memo-images-wrap.is-single {
  width: min(100%, 360px);
  max-height: 280px;
}
.memo-images-wrap.is-multi {
  width: min(100%, 420px);
  aspect-ratio: 4 / 3;
}
.memo-images {
  display: grid;
  width: 100%;
  height: 100%;
  gap: 2px;
}
/* 1 image: fills entire container */
.memo-images-1 {
  grid-template-columns: 1fr;
  grid-template-rows: 1fr;
}
/* 2 images: 2 cols × 1 row */
.memo-images-2 {
  grid-template-columns: repeat(2, 1fr);
  grid-template-rows: 1fr;
}
/* 3 images: 3 cols × 1 row */
.memo-images-3 {
  grid-template-columns: repeat(3, 1fr);
  grid-template-rows: 1fr;
}
/* 4 images: 2 cols × 2 rows (equal squares) */
.memo-images-4 {
  grid-template-columns: 1fr 1fr;
  grid-template-rows: 1fr 1fr;
}
/* 5-6 images: 3 cols × 2 rows */
.memo-images-5 {
  grid-template-columns: repeat(3, 1fr);
  grid-template-rows: 1fr 1fr;
}
/* 7-9 images: 3 cols × 3 rows */
.memo-images-7 {
  grid-template-columns: repeat(3, 1fr);
  grid-template-rows: repeat(3, 1fr);
}

.memo-image {
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  object-fit: cover;
  cursor: pointer;
  display: block;
  transition: transform var(--duration-normal) var(--ease-standard);
}
.memo-image:hover {
  transform: scale(1.05);
}

.memo-tags {
  display: flex;
  gap: 6px;
  margin-top: 12px;
  flex-wrap: wrap;
}
.memo-tag {
  font-size: 12px;
  color: var(--accent);
  padding: 3px 12px;
  border-radius: 10px;
  cursor: pointer;
  transition: var(--transition-interactive);
  font-weight: 500;
}
.memo-tag:hover {
  background: rgba(99, 102, 241, 0.12);
  color: var(--accent);
  transform: translateY(-1px);
}

/* ── Load More ── */
.load-more-area {
  display: flex;
  justify-content: center;
  padding: 24px 0;
}
.all-loaded {
  display: flex;
  align-items: center;
  gap: 14px;
  justify-content: center;
  color: var(--text-faint);
  font-size: 12px;
  padding: 24px 0;
}
.all-loaded-line {
  display: block;
  width: 40px;
  height: 1px;
  background: var(--border-faint);
}

/* ── Empty & Loading ── */
.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 80px 20px;
  animation: fade-in 0.5s var(--ease-out);
}
.empty-icon {
  font-size: 56px;
  margin-bottom: 20px;
  transform: translateY(0);
}
.empty-title { font-size: 16px; color: var(--text-tertiary); font-weight: 600; }
.empty-hint { font-size: 13px; color: var(--text-faint); margin-top: 8px; }

.loading-state {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 40px;
}
.loading-dots {
  display: flex;
  gap: 6px;
}
.loading-dots span {
  width: 8px; height: 8px;
  border-radius: 50%;
  background: rgba(129, 140, 248, 0.5);
  animation: loadingBounce 1.2s ease-in-out infinite;
}
.loading-dots span:nth-child(2) { animation-delay: 0.15s; }
.loading-dots span:nth-child(3) { animation-delay: 0.3s; }

/* ── Dialog ── */
.dialog-content {
  width: 540px;
  max-width: 90vw;
  border-radius: 24px;
  padding: 28px;
  max-height: calc(100dvh - 48px);
  overflow: auto;
}
.dialog-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 20px;
}
.dialog-header h3 {
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
}
.create-form {
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.form-row { display: flex; gap: 8px; }
.tag-input-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 14px;
  height: 42px;
  border-radius: 14px;
  flex: 1;
}
.tag-icon { color: var(--text-faint); flex-shrink: 0; }
.glass-input.inline {
  height: 100%;
}

.dialog-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 20px;
}
.char-count { font-size: 12px; color: var(--text-faint); }
.dialog-btns { display: flex; gap: 10px; }
.image-btn { gap: 4px; height: 42px; padding: 0 14px; font-size: 13px; }

/* ── Image Upload UI ── */
.image-preview-grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 8px;
  margin-top: 8px;
}
.image-preview-item {
  position: relative;
  aspect-ratio: 1;
  border-radius: 10px;
  overflow: hidden;
  border: 1px solid var(--border-subtle);
}
.image-preview-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.image-remove-btn {
  position: absolute;
  top: 4px;
  right: 4px;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  border: none;
  background: rgba(0, 0, 0, 0.5);
  color: #fff;
  font-size: 10px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: background var(--duration-fast) var(--ease-out);
}
.image-remove-btn:hover {
  background: rgba(0, 0, 0, 0.7);
}
.image-upload-overlay {
  position: absolute;
  inset: 0;
  background: rgba(0, 0, 0, 0.3);
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  font-size: 20px;
}
.image-add-btn {
  aspect-ratio: 1;
  border-radius: 10px;
  border: 2px dashed rgba(0, 0, 0, 0.12);
  background: var(--bg-glass-subtle);
  color: var(--text-faint);
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: var(--transition-interactive);
}
.image-add-btn:hover {
  border-color: rgba(0, 0, 0, 0.2);
  background: var(--bg-hover);
  color: var(--text-muted);
}

/* ── Transitions ── */
.hint-enter-active { transition: opacity var(--motion-normal) var(--ease-emphasized), transform var(--motion-normal) var(--ease-spring-gentle); }
.hint-leave-active { transition: opacity var(--motion-fast) var(--ease-emphasized), transform var(--motion-fast) var(--ease-emphasized); }
.hint-enter-from, .hint-leave-to { opacity: 0; transform: translateY(-8px); }

/* ── Memo Animations ── */
.memo-card {
  animation: fade-in var(--motion-normal) var(--ease-emphasized) both;
  animation-delay: var(--delay, 0s);
  transition: opacity var(--motion-normal) var(--ease-emphasized),
              transform var(--motion-normal) var(--ease-spring-gentle);
}

/* TransitionGroup animations for add/remove */
.memo-anim-enter-active {
  transition: opacity var(--duration-slow) var(--ease-standard),
              transform var(--duration-slow) var(--ease-spring);
}
.memo-anim-leave-active {
  transition: opacity var(--duration-normal) var(--ease-out), transform var(--duration-normal) var(--ease-out);
}
.memo-anim-enter-from {
  opacity: 0;
  transform: translateY(12px) scale(0.98);
}
.memo-anim-leave-to {
  opacity: 0;
  transform: translateY(-8px) scale(0.985);
}
.memo-anim-move {
  transition: transform 0.4s var(--ease-standard);
}

/* ── Keyframes ── */
@keyframes slideDown {
  from { opacity: 0; transform: translateY(-16px); }
  to { opacity: 1; transform: translateY(0); }
}
@keyframes slideRight {
  from { opacity: 0; transform: translateX(-16px); }
  to { opacity: 1; transform: translateX(0); }
}
@keyframes dotPulse {
  0%, 100% { box-shadow: 0 0 4px rgba(129, 140, 248, 0.3); }
  50% { box-shadow: 0 0 12px rgba(129, 140, 248, 0.6); }
}
@keyframes loadingBounce {
  0%, 80%, 100% { transform: scale(0.6); opacity: 0.4; }
  40% { transform: scale(1); opacity: 1; }
}
@keyframes gentleBounce {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-6px); }
}

/* ── Image Viewer Modal ── */
.image-viewer-overlay {
  position: fixed;
  inset: 0;
  z-index: 2000;
  display: grid;
  grid-template-rows: minmax(0, 1fr) auto;
  justify-items: center;
  gap: 14px;
  padding: calc(var(--safe-top) + 68px) max(20px, var(--safe-right), var(--safe-left)) calc(var(--safe-bottom) + 20px);
  overflow: hidden;
  outline: none;
  background: rgba(0, 0, 0, 0.6);
  backdrop-filter: var(--glass-scrim-filter);
  -webkit-backdrop-filter: var(--glass-scrim-filter);
}
.viewer-tool-surface {
  position: absolute;
  border-radius: 50%;
  z-index: 10;
}
.viewer-close-surface {
  position: absolute;
  top: 20px;
  right: 24px;
}
.viewer-close {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  border: 1px solid rgba(255, 255, 255, 0.3);
  background: rgba(255, 255, 255, 0.15);
  color: #fff;
  font-size: 18px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: var(--transition-interactive);
  z-index: 10;
}
.viewer-close:hover {
  background: rgba(255, 255, 255, 0.25);
}
.viewer-nav-surface {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
}
.viewer-nav {
  width: 48px;
  height: 48px;
  border-radius: 50%;
  border: 1px solid rgba(255, 255, 255, 0.3);
  background: rgba(255, 255, 255, 0.15);
  color: #fff;
  font-size: 28px;
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: var(--transition-interactive);
  z-index: 10;
  line-height: 1;
}
.viewer-nav:hover {
  background: rgba(255, 255, 255, 0.25);
}
.viewer-prev { left: 20px; }
.viewer-next { right: 20px; }
.viewer-image-wrap {
  position: relative;
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  max-width: min(1600px, calc(100vw - 144px));
  touch-action: none;
  user-select: none;
  cursor: default;
}
.viewer-image-wrap.is-zoomed { cursor: grab; }
.viewer-image-wrap.is-dragging { cursor: grabbing; }
.viewer-slide { position: absolute; inset: 0; }
.viewer-preview { width: 100%; height: 100%; object-fit: contain; pointer-events: none; }
.viewer-image {
  position: absolute;
  top: 0;
  left: 0;
  max-width: none;
  max-height: none;
  object-fit: contain;
  transform-origin: center;
  border-radius: 12px;
  box-shadow: 0 8px 32px rgba(0, 0, 0, 0.3);
  pointer-events: none;
}
.viewer-image-pending { visibility: hidden; }
.viewer-image-ready { animation: photo-arrive 180ms var(--ease-emphasized); }
/* Only fade image decoding; the motion engine alone owns its transform. */
@keyframes photo-arrive { from { opacity: 0; } to { opacity: 1; } }
@media(prefers-reduced-motion: reduce) { .viewer-image-ready { animation: none; } }
.viewer-status { position: absolute; top: 50%; left: 50%; transform: translate(-50%, -50%); width: min(80%, 420px); padding: 16px; border-radius: 16px; background: rgba(0, 0, 0, .72); color: #fff; text-align: center; line-height: 1.6; }
.viewer-spinner { position: absolute; top: 50%; left: 50%; transform: translate(-50%, -50%); color: #fff; font-size: 30px; pointer-events: none; }
.viewer-footer { display: flex; flex-direction: column; align-items: center; gap: 12px; min-height: 44px; z-index: 10; }
.viewer-controls {
  position: relative;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 4px;
  border: 1px solid var(--glass-media-edge);
  border-radius: 999px;
  z-index: 10;
}
.viewer-zoom-btn {
  width: 44px; height: 44px; border-radius: 50%;
  border: 1px solid rgba(255, 255, 255, 0.2);
  background: rgba(255, 255, 255, 0.1);
  backdrop-filter: var(--glass-floating-filter);
  -webkit-backdrop-filter: var(--glass-floating-filter);
  color: rgba(255, 255, 255, 0.8);
  cursor: pointer;
  display: flex; align-items: center; justify-content: center;
  transition: var(--transition-interactive);
}
.viewer-zoom-btn:hover { background: rgba(255, 255, 255, 0.2); color: #fff; }
.viewer-zoom-btn:active { transform: scale(0.92); }
.viewer-zoom-btn:disabled { opacity: .4; pointer-events: none; }
.viewer-counter {
  color: rgba(255, 255, 255, 0.7);
  font-size: 14px;
  font-weight: 500;
  padding: 4px 14px;
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.1);
  backdrop-filter: var(--glass-floating-filter);
  -webkit-backdrop-filter: var(--glass-floating-filter);
}

/* Viewer transitions */
.viewer-enter-active { transition: opacity var(--duration-normal) var(--ease-out); }
.viewer-leave-active { transition: opacity var(--duration-fast) var(--ease-out); }
.viewer-enter-from { opacity: 0; }
.viewer-leave-to { opacity: 0; }

/* Mobile-only controls stay out of the desktop hierarchy. */
.mobile-filter-summary,
.published-notice { display: none; }
.timeline-filter-sheet { border-radius: 24px 24px 0 0; padding: 32px 20px max(18px, var(--safe-bottom)); max-height: inherit; overflow-y: auto; }
.filter-sheet-header { display: flex; align-items: center; gap: 8px; margin-bottom: 16px; }
.filter-sheet-header h3 { flex: 1; margin: 0; font-size: 19px; }
.filter-sheet-header .glass-icon-btn { width: 44px; height: 44px; font-size: 18px; }
.filter-sheet-presets { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
.filter-sheet-presets .chip { min-height: 44px; justify-content: center; font: inherit; font-size: 14px; border: 1px solid var(--border-subtle); background: var(--bg-glass-subtle); }
.filter-sheet-presets .chip.active { border-color: var(--border-glass); background: var(--glass-action-sheen), var(--glass-action-fill); }
.filter-sheet-dates { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; margin: 20px 0; }
.filter-sheet-dates label { display: flex; flex-direction: column; gap: 8px; min-width: 0; color: var(--text-secondary); font-size: 13px; }
.filter-sheet-dates :deep(.el-date-editor) { width: 100%; min-width: 0; }
.filter-sheet-dates :deep(.el-input__wrapper) { min-height: 44px; }
.filter-sheet-done { width: 100%; min-height: 46px; justify-content: center; }
.published-notice-enter-active,
.published-notice-leave-active {
  transition: opacity var(--motion-fast) var(--ease-emphasized),
              transform var(--motion-normal) var(--ease-spring-gentle);
}
.published-notice-enter-from,
.published-notice-leave-to { opacity: 0; transform: translate(-50%, -10px) scale(0.98); }

/* ── Responsive ── */
@media (max-width: 768px) {
  .glass-btn { min-height: var(--tap-target); }
  .time-nav { display: none; }
  .timeline-page {
    width: 100%;
    height: auto;
    min-height: 100%;
    display: block;
    overflow-x: hidden;
    overflow-y: visible;
    padding-bottom: var(--mobile-page-action-clearance);
  }
  .timeline-page > .page-header,
  .timeline-page > .toolbar { flex: initial; }
  .main-content { flex: none; min-height: 0; overflow-x: hidden; overflow-y: visible; }
  .memo-scroll { min-width: 0; overflow-x: hidden; overflow-y: visible; overscroll-behavior-y: auto; -webkit-overflow-scrolling: auto; }
  .toolbar-row {
    position: sticky;
    top: calc(var(--mobile-header-height) + var(--safe-top));
    z-index: 20;
    flex-wrap: wrap;
    padding: 8px;
    border-radius: 16px;
    background: var(--bg-glass-strong);
    backdrop-filter: var(--glass-floating-filter);
    -webkit-backdrop-filter: var(--glass-floating-filter);
    border: 1px solid var(--border-glass);
  }
  .search-box { max-width: 100%; min-width: 0; }
  .filter-right { flex-wrap: wrap; margin-left: 0; width: 100%; }
  .memo-card-main.has-images { flex-direction: column; }
  .memo-images-wrap { width: 100%; max-width: 280px; height: auto; aspect-ratio: 1; }
  /* Single image: no forced square — container fits the image naturally. */
  .memo-images-wrap:has(.memo-images-1) {
    aspect-ratio: auto;
    height: auto;
  }
  .memo-images-1 .memo-image { max-height: 280px; width: 100%; height: auto; object-fit: cover; }
  .memo-card-body { padding: 14px 16px; border-radius: 14px; }
  .dialog-content {
    width: 100%;
    max-width: none;
    max-height: min(88dvh, 760px);
    border-radius: 24px 24px 0 0;
    margin: 0;
    padding: 34px 20px calc(24px + var(--safe-bottom));
  }
  .preset-chips { overflow-x: auto; -webkit-overflow-scrolling: touch; }
  .chip-track { flex-wrap: nowrap; }
  .chip { flex-shrink: 0; padding: 6px 12px; font-size: 12px; }

  .image-preview-grid { grid-template-columns: repeat(3, 1fr); gap: 6px; }
  .dialog-btns { width: 100%; }
  .dialog-btns .glass-btn { flex: 1; min-height: var(--tap-target); }
  .dialog-footer { flex-wrap: wrap; gap: 10px; }
  .image-remove-btn { width: 32px; height: 32px; }
  .viewer-close-surface {
    top: calc(var(--safe-top) + 10px);
    right: max(10px, var(--safe-right));
  }
  .viewer-close {
    width: var(--tap-target);
    height: var(--tap-target);
  }
  .viewer-zoom-btn { width: var(--tap-target); height: var(--tap-target); }
  .viewer-prev { left: max(8px, var(--safe-left)); }
  .viewer-next { right: max(8px, var(--safe-right)); }
  .image-viewer-overlay { gap: 12px; padding-inline: 8px; padding-bottom: calc(var(--safe-bottom) + 12px); }
  .viewer-image-wrap { max-width: 100%; }

  /* Date picker responsive */
  .date-range-picker {
    width: 100%;
  }
  .date-range-picker :deep(.el-range-editor) {
    width: 100% !important;
  }

  /* Search and time range share the row; writing stays in thumb reach above Dock. */
  .timeline-page > .page-header { display: none; }
  .desktop-sync-action { display: none; }
  .toolbar { margin-bottom: 14px; padding-top: 0; }
  .toolbar-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--tap-target);
    align-items: start;
    gap: 10px;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
  .search-box { height: var(--tap-target); }
  .glass-input { font-size: 16px; }
  .clear-btn { width: 30px; height: 30px; }
  .mobile-filter-summary {
    grid-column: 2;
    grid-row: 1;
    width: var(--tap-target);
    height: var(--tap-target);
    display: grid;
    place-items: center;
    padding: 0;
    border-radius: 13px;
    color: var(--text-secondary);
    font: inherit;
    font-size: 22px;
  }
  .mobile-filter-summary.active { color: var(--accent); border-color: var(--accent-border); background: var(--accent-light); }
  .mobile-filter-summary:active { transform: scale(.94); }
  .preset-chips { width: 100%; }
  .chip { min-height: 40px; display: inline-flex; align-items: center; }
  .date-range-picker :deep(.el-date-editor) { min-height: var(--tap-target); }

  /* Reading density follows the app's body type instead of shrinking on phones. */
  .memo-card { gap: 10px; }
  .memo-card-left { width: 6px; }
  .memo-card-body {
    position: relative;
    padding: 18px 16px 16px;
    border-radius: 18px;
    background: var(--bg-glass-strong);
  }
  .memo-card-body:hover { transform: none; box-shadow: var(--shadow-sm), var(--shadow-md); }
  .memo-time { position: absolute; top: 14px; left: 16px; right: auto; margin: 0; font-size: 13px; }
  .memo-card-main { padding-top: 18px; }
  .memo-content { font-size: 16px; line-height: 1.75; }
  .memo-content :deep(.memo-code) { padding: 12px 14px; font-size: 13px; }
  .memo-content :deep(ul), .memo-content :deep(ol) { padding-left: 20px; }
  .memo-tags { margin-top: 12px; }
  .memo-tag { min-height: 32px; display: inline-flex; align-items: center; font-size: 13px; }
  .day-group-header { border-bottom: 0; padding: 0 2px; margin-bottom: 8px; }
  .day-header-date { font-size: 17px; }
  .day-header-weekday { font-size: 13px; }

  /* The editor owns one scroll region and keeps publishing above the keyboard. */
  .dialog-content {
    height: min(88dvh, 760px);
    max-height: min(88dvh, 760px);
    display: flex;
    flex-direction: column;
    padding: 34px 16px calc(12px + var(--safe-bottom));
    overflow: hidden;
  }
  .dialog-header { flex: none; margin-bottom: 14px; }
  .dialog-header h3 { font-size: 19px; }
  .dialog-header .glass-icon-btn { width: var(--tap-target); height: var(--tap-target); }
  .create-form {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 2px 1px 12px;
  }
  .glass-textarea { min-height: 150px; max-height: 42dvh; font-size: 16px; resize: none; }
  .tag-input-wrap, .image-btn { min-height: var(--tap-target); height: var(--tap-target); }
  .dialog-footer { flex: none; margin-top: 10px; }
  .image-remove-btn { width: 34px; height: 34px; }

  .published-notice {
    position: fixed;
    top: calc(var(--mobile-header-height, 52px) + var(--safe-top, 0px) + 10px);
    left: 50%;
    z-index: 80;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-height: var(--tap-target);
    padding: 0 16px;
    border: 1px solid var(--border-glass);
    border-radius: 999px;
    background: var(--bg-glass-strong);
    color: var(--text-secondary);
    box-shadow: var(--shadow-lg);
    backdrop-filter: var(--glass-floating-filter);
    -webkit-backdrop-filter: var(--glass-floating-filter);
    transform: translateX(-50%);
    white-space: nowrap;
  }
  .published-notice strong { color: var(--accent); font-weight: 650; }
}

@media (max-width: 360px) {
  .toolbar-row { grid-template-columns: minmax(0, 1fr) var(--tap-target); gap: 8px; }
  .memo-card-left { display: none; }
  .memo-card { display: block; }
}

@media (hover: none) and (pointer: coarse) {
  .memo-card-body:hover,
  .glass-btn:hover { transform: none; }
  .chip,
  .memo-image,
  .memo-tag,
  .mobile-filter-summary { -webkit-tap-highlight-color: transparent; }
}

.memo-actions { position: absolute; top: 8px; right: 10px; display: flex; gap: 4px; }
.memo-action-btn { width: 36px; height: 36px; display: grid; place-items: center; border: 0; border-radius: 12px; background: transparent; color: var(--text-muted); cursor: pointer; }
.memo-action-btn:hover { background: var(--bg-glass); color: var(--text-primary); }
.memo-action-btn:active { transform: scale(.96); }
.memo-action-btn .el-icon { font-size: 18px; }
.danger { color: var(--glass-danger-label); }
.memo-delete-hint { color: var(--text-secondary); font-size: 14px; line-height: 1.7; }
.memo-delete-preview { color: var(--text-muted); font-size: 13px; white-space: pre-wrap; overflow-wrap: anywhere; }
.memo-action-sheet { display: flex; flex-direction: column; gap: 12px; }
.memo-action-sheet > .glass-btn { justify-content: flex-start; min-height: 48px; }
.memo-card-body { padding-top: 50px; }
.memo-time { position: absolute; top: 20px; left: 20px; right: auto; margin: 0; }
.memo-card-main { padding-top: 0; }
.compact-dialog { height: auto; }
@media (max-width: 768px) {
  .compact-dialog { height: auto; overflow-y: auto; }
  .memo-actions { top: 4px; right: 8px; }
  .memo-action-btn { width: 44px; height: 44px; }
  .memo-card-body { padding-top: 54px; }
  .memo-time { top: 19px; left: 16px; }
  .memo-action-btn .el-icon { font-size: 20px; }
}

.axis-month { display: none; }

/* Measure the space left after both navigation rails, not the window. */
@media (min-width: 769px) {
  .memo-scroll { container: memo-feed / inline-size; min-width: 0; }
}
@media (min-width: 1680px) {
  .main-content { gap: 24px; }
  .time-nav { width: 184px; }
}
@container memo-feed (min-width: 780px) {
  .memo-list {
    --day-columns: 2;
    --axis-gap: clamp(22px, 2.4cqw, 34px);
    --axis-color: color-mix(in srgb, var(--accent) 24%, var(--border-subtle));
    height: var(--feed-height);
    max-width: 1360px;
    margin-inline: auto;
  }
  .memo-list::before {
    content: '';
    position: absolute;
    inset: 16px auto 0 50%;
    width: 2px;
    transform: translateX(-50%);
    background: var(--axis-color);
  }
  .memo-day-group {
    position: absolute;
    top: var(--day-top, 0);
    left: 6px;
    width: calc(50% - var(--axis-gap) - 6px);
    margin: 0;
  }
  .memo-day-group[data-side="right"] { left: calc(50% + var(--axis-gap)); }
  /* The first day of each month starts on the left at a fresh pair of edges. */
  .axis-month {
    position: absolute;
    bottom: 100%;
    left: calc(100% + var(--axis-gap));
    transform: translateX(-50%);
    display: grid;
    place-items: center;
    margin: 0;
    padding: 6px 0 12px;
    font-size: 15px;
    line-height: 30px;
    white-space: nowrap;
    color: var(--text-primary);
  }
  .axis-month span {
    padding: 0 15px;
    border-radius: 99px;
    background: var(--bg-base);
    box-shadow: inset 0 0 0 1px var(--axis-color), 0 0 0 4px var(--bg-base);
  }
  .day-group-header {
    position: relative;
    justify-content: flex-end;
    gap: 10px;
    min-height: 32px;
    margin: 0;
    padding: 0;
    border: none;
  }
  [data-side="right"] .day-group-header { justify-content: flex-start; }
  .day-group-header::before, .day-group-header::after {
    content: '';
    position: absolute;
    top: 50%;
    right: calc(-1 * var(--axis-gap));
    transform: translateY(-50%);
    background: var(--axis-color);
  }
  .day-group-header::before { width: calc(var(--axis-gap) - 6px); height: 1px; }
  .day-group-header::after {
    width: 10px;
    height: 10px;
    margin-right: -5px;
    border-radius: 50%;
    border: 2px solid var(--accent);
    background: var(--bg-base);
    box-shadow: 0 0 0 3px var(--bg-base);
  }
  [data-side="right"] .day-group-header::before,
  [data-side="right"] .day-group-header::after { right: auto; left: calc(-1 * var(--axis-gap)); }
  [data-side="right"] .day-group-header::after { margin: 0 0 0 -5px; }
  .day-group-memos { gap: 8px; }
  .memo-card { padding: 32px 0 0; }
  .memo-card-left { display: none; }
  .memo-card-body {
    position: relative;
    margin: 0;
    padding: 12px 72px 12px 16px;
    overflow: visible;
    border-radius: 14px;
  }
  .memo-time { top: -26px; left: 4px; line-height: 20px; color: var(--text-muted); }
  [data-side="left"] .memo-time { left: auto; right: 4px; }
  .memo-actions { top: 8px; right: 8px; gap: 0; }
  .memo-action-btn { width: 28px; height: 28px; }
  .memo-action-btn .el-icon { font-size: 15px; }
  @media (hover: hover) and (pointer: fine) {
    .memo-card-body:not(:hover, :focus-within) .memo-actions { opacity: 0; pointer-events: none; }
  }
  .memo-images-wrap { width: min(38%, 200px); height: auto; aspect-ratio: 1; }
  .memo-tags { margin-top: 8px; }
  .memo-tag { max-width: 100%; overflow-wrap: anywhere; }
}
@container memo-feed (min-width: 1320px) {
  .memo-list { max-width: 1440px; }
}

/* ── Desktop Timeline Enhancements: 3 views, inline composer, tag bar, hover actions ── */
.timeline-title-row {
  display: flex;
  align-items: center;
  gap: 16px;
}
.timeline-view-switch {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border-radius: 999px;
}
.timeline-view-switch button {
  height: 30px;
  padding: 0 13px;
  border-radius: 999px;
  border: 0;
  font-size: 12.5px;
  font-weight: 560;
  cursor: pointer;
}
.timeline-tag-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin-top: 10px;
}
.timeline-type-filters {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.timeline-filter-sep {
  width: 1px;
  height: 16px;
  background: var(--border-subtle);
  margin: 0 4px;
}
.timeline-tag-pill.is-type {
  font-weight: 560;
}
.timeline-tag-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 10px;
  border-radius: 999px;
  border: 1px solid var(--border-faint);
  background: var(--surface-subtle);
  color: var(--text-muted);
  font-size: 12px;
  cursor: pointer;
  transition: background-color var(--motion-fast) ease, color var(--motion-fast) ease, border-color var(--motion-fast) ease;
}
.timeline-tag-pill span {
  font-size: 10.5px;
  opacity: 0.65;
  font-variant-numeric: tabular-nums;
}
.timeline-tag-pill:hover,
.timeline-tag-pill.active {
  background: var(--accent-light);
  border-color: var(--accent-border);
  color: var(--accent);
}
.inline-memo-composer {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 14px;
  margin-bottom: 18px;
  border-radius: 16px;
  border: 1px solid var(--border-faint);
}
.inline-memo-input {
  flex: 1;
  min-width: 0;
  border: 0;
  resize: none;
  background: transparent;
  color: var(--text-primary);
  font: inherit;
  font-size: 14px;
  line-height: 1.5;
}
.inline-memo-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: none;
}
.inline-memo-expand {
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font-size: 12px;
  cursor: pointer;
}
.inline-memo-expand:hover { color: var(--accent); }

/* Hover-reveal card actions across ALL desktop widths (eliminates persistent red trash icons) */
@media (hover: hover) and (pointer: fine) {
  .memo-actions {
    transition: opacity var(--motion-fast) var(--ease-emphasized);
  }
  .memo-card-body:not(:hover, :focus-within) .memo-actions {
    opacity: 0;
    pointer-events: none;
  }
}

/* Photo Wall */
.timeline-photo-wall,
.timeline-insights {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding-bottom: 28px;
}
.photo-wall-groups {
  display: flex;
  flex-direction: column;
  gap: 22px;
}
.photo-wall-day {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.photo-wall-day-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.photo-wall-day-head strong {
  font-size: 14px;
  font-weight: 660;
  color: var(--text-primary);
}
.photo-wall-day-head span {
  font-size: 12px;
  color: var(--text-faint);
}
.photo-wall-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
  gap: 14px;
}
.photo-wall-tile {
  position: relative;
  aspect-ratio: 1;
  padding: 0;
  border: 1px solid var(--border-faint);
  border-radius: 16px;
  overflow: hidden;
  background: var(--surface-subtle);
  cursor: pointer;
  transition: transform var(--motion-fast) var(--ease-spring-snappy), box-shadow var(--motion-fast) ease;
}
.photo-wall-tile:hover {
  transform: translateY(-3px);
  box-shadow: var(--shadow-md);
}
.photo-wall-tile img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.photo-wall-caption {
  position: absolute;
  inset: auto 0 0 0;
  padding: 24px 12px 10px;
  background: linear-gradient(to top, rgba(0, 0, 0, 0.72), transparent);
  color: #f8f9fc;
  text-align: left;
  display: flex;
  flex-direction: column;
  gap: 2px;
  opacity: 0;
  transition: opacity var(--motion-fast) ease;
}
.photo-wall-tile:hover .photo-wall-caption { opacity: 1; }
.photo-wall-caption small { font-size: 10.5px; opacity: 0.8; }
.photo-wall-caption strong { font-size: 12px; font-weight: 560; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

/* Insights & Heatmap */
.timeline-insights {
  display: flex;
  flex-direction: column;
  gap: 18px;
}
.insights-card {
  padding: 20px 22px;
  border-radius: var(--radius-content);
  border: 1px solid var(--border-faint);
}
.insights-card h3 { margin: 0; font-size: 15px; font-weight: 660; }
.insights-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}
.insights-head p { margin: 4px 0 0; font-size: 12.5px; color: var(--text-muted); }
.heatmap-legend {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  color: var(--text-faint);
}
.heatmap-legend i { display: inline-block; width: 12px; height: 12px; border-radius: 3px; }
.heatmap-hover-tip {
  color: var(--accent);
  font-weight: 560;
}
.heatmap-wrap {
  display: flex;
  align-items: flex-end;
  gap: 8px;
  overflow-x: auto;
  padding-bottom: 4px;
}
.heatmap-weekdays {
  display: grid;
  grid-template-rows: repeat(7, 15px);
  gap: 5px;
  font-size: 10.5px;
  color: var(--text-faint);
  line-height: 15px;
  padding-bottom: 4px;
  flex: none;
}
.heatmap-main {
  flex: 1;
  min-width: 0;
}
.heatmap-months {
  display: grid;
  grid-template-columns: repeat(20, minmax(15px, 1fr));
  gap: 5px;
  margin-bottom: 6px;
  font-size: 11px;
  color: var(--text-faint);
}
.heatmap-grid {
  display: grid;
  grid-template-rows: repeat(7, 15px);
  grid-template-columns: repeat(20, minmax(15px, 1fr));
  grid-auto-flow: column;
  gap: 5px;
  padding-bottom: 4px;
}
.heatmap-cell {
  width: 100%;
  max-width: 24px;
  height: 15px;
  padding: 0;
  border: 0;
  border-radius: 4px;
  cursor: pointer;
  transition: transform var(--motion-instant) ease;
}
.heatmap-cell.is-today {
  box-shadow: inset 0 0 0 1.5px var(--accent);
}
.heatmap-cell:hover { transform: scale(1.2); }
.heatmap-cell.lv-0, .heatmap-legend .lv-0 { background: var(--surface-subtle); }
.heatmap-cell.lv-1, .heatmap-legend .lv-1 { background: color-mix(in srgb, var(--accent) 30%, transparent); }
.heatmap-cell.lv-2, .heatmap-legend .lv-2 { background: color-mix(in srgb, var(--accent) 60%, transparent); }
.heatmap-cell.lv-3, .heatmap-legend .lv-3 { background: var(--accent); }
.insights-tag-cloud {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 12px;
}
</style>
