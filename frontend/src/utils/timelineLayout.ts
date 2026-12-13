interface DayPosition {
  side: 'left' | 'right'
  top: number
}

// Measurements are whole days in reverse chronological order. Leave room on the
// common axis for two consecutive date markers, even if both edges are level.
export function layoutTimelineDays(heights: readonly number[], monthHeaders: readonly number[] = []) {
  const gap = 20
  const markerSpacing = 36
  const edges = { left: 0, right: 0 }
  let nextMarker = 0
  const days = heights.map((height, index): DayPosition => {
    const header = monthHeaders[index]
    if (header) {
      // A month is a full-width break below both columns.
      nextMarker = Math.max(edges.left, edges.right) + header
      edges.left = edges.right = nextMarker
    }
    const side = edges.left <= edges.right ? 'left' : 'right'
    const top = Math.max(edges[side], nextMarker)
    edges[side] = top + height + gap
    nextMarker = top + markerSpacing
    return { side, top }
  })
  return { days, height: Math.max(0, edges.left - gap, edges.right - gap) }
}
