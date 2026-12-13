import assert from 'node:assert/strict'
import test from 'node:test'
import { layoutTimelineDays } from '../src/utils/timelineLayout.ts'

test('a tall day stays together while several shorter days fill the other column', () => {
  const { days, height } = layoutTimelineDays([810, 130, 150, 130, 520, 90])
  assert.deepEqual(days.map(day => day.side), ['left', 'right', 'right', 'right', 'right', 'left'])
  assert.equal(height, Math.max(days[4].top + 520, days[5].top + 90))
})

test('place each date at the shorter edge, keep markers distinct and preserve earlier positions on append', () => {
  const heights = [220, 184, 200, 705, 183, 154, 610, 95, 96]
  const { days } = layoutTimelineDays(heights)
  const edges = { left: 0, right: 0 }
  for (const [index, day] of days.entries()) {
    assert.equal(edges[day.side], Math.min(edges.left, edges.right))
    assert.ok(day.top >= edges[day.side])
    if (index) assert.ok(day.top - days[index - 1].top >= 24)
    edges[day.side] = day.top + heights[index]
  }
  assert.deepEqual(layoutTimelineDays([...heights, 80]).days.slice(0, -1), days)
})

test('a height change rebalances later days, including a single long post', () => {
  assert.equal(layoutTimelineDays([100, 130, 150]).days[2].side, 'left')
  assert.equal(layoutTimelineDays([590, 130, 150]).days[2].side, 'right')
  assert.deepEqual(layoutTimelineDays([]), { days: [], height: 0 })
})

test('a new month clears the taller column and reserves its own centered heading', () => {
  const { days, height } = layoutTimelineDays([510, 90, 80, 120, 750, 95], [48, 0, 0, 48, 0, 52])
  assert.equal(days[0].top, 48)
  assert.deepEqual(days.map(day => day.side), ['left', 'right', 'right', 'left', 'right', 'left'])
  assert.equal(days[3].top, days[0].top + 510 + 20 + 48)
  assert.equal(days[5].top, days[4].top + 750 + 20 + 52)
  assert.equal(height, days[5].top + 95)
})
