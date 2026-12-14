import { computed, nextTick, onMounted, onUnmounted, reactive, watch, type Ref } from 'vue'

/**
 * Tracks the active item inside a horizontal tab / segmented bar so a single
 * GPU-composited indicator can spring smoothly between tabs without layout thrash.
 */
export function useSlidingIndicator(
  containerRef: Ref<HTMLElement | null>,
  activeKey: () => string | number,
  activeSelector = '.active',
) {
  const rect = reactive({ left: 0, width: 0, visible: false })

  function measure() {
    nextTick(() => {
      const container = containerRef.value
      const active = container?.querySelector<HTMLElement>(activeSelector)
      if (!container || !active) {
        rect.visible = false
        return
      }
      const containerBox = container.getBoundingClientRect()
      const activeBox = active.getBoundingClientRect()
      rect.left = activeBox.left - containerBox.left + container.scrollLeft
      rect.width = activeBox.width
      rect.visible = activeBox.width > 0
    })
  }

  const style = computed(() => ({
    width: `${rect.width}px`,
    transform: `translate3d(${rect.left}px, 0, 0)`,
    opacity: rect.visible ? 1 : 0,
  }))

  let resizeObserver: ResizeObserver | undefined
  watch(activeKey, measure)
  onMounted(() => {
    measure()
    if (typeof ResizeObserver !== 'undefined' && containerRef.value) {
      resizeObserver = new ResizeObserver(measure)
      resizeObserver.observe(containerRef.value)
    }
    window.addEventListener('resize', measure)
  })
  onUnmounted(() => {
    resizeObserver?.disconnect()
    window.removeEventListener('resize', measure)
  })

  return { style, measure, visible: computed(() => rect.visible) }
}
