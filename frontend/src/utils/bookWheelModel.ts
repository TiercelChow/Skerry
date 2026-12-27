/**
 * Pure geometry, hardcover bookcloth palette, and natural sorting helpers
 * shared between the desktop 3D Book Wheel, Hardcover Grid, and FileTree.
 * Mirrors Skerry Mobile's ReaderBookWheelModel for cross-device visual unity.
 */

export interface BookCoverPalette {
  surface: string
  surfaceDeep: string
  spine: string
  title: string
  muted: string
  badgeBg: string
  badgeText: string
  rim: string
  rule: string
}

export interface DesktopWheelPose {
  x: number
  y: number
  rotateZ: number
  scale: number
  opacity: number
  zIndex: number
  visible: boolean
  focus: number
}

const DARK_PALETTES: BookCoverPalette[] = [
  { surface: '#222844', surfaceDeep: '#15192e', spine: '#4a5388', title: '#eef0fa', muted: '#a9b1d4', badgeBg: 'rgba(163,166,255,0.18)', badgeText: '#c8caff', rim: 'rgba(196,202,255,0.22)', rule: 'rgba(163,166,255,0.34)' },
  { surface: '#1b312f', surfaceDeep: '#112120', spine: '#3d726c', title: '#eaf5f3', muted: '#9bc4be', badgeBg: 'rgba(116,206,192,0.16)', badgeText: '#a5e5da', rim: 'rgba(155,220,210,0.20)', rule: 'rgba(116,206,192,0.32)' },
  { surface: '#352a20', surfaceDeep: '#221a13', spine: '#826444', title: '#f7efe6', muted: '#cbb8a1', badgeBg: 'rgba(232,190,136,0.16)', badgeText: '#f0cf9e', rim: 'rgba(240,210,170,0.20)', rule: 'rgba(232,190,136,0.32)' },
  { surface: '#2e2236', surfaceDeep: '#1d1424', spine: '#71538a', title: '#f3ecf8', muted: '#bda8cc', badgeBg: 'rgba(198,158,232,0.16)', badgeText: '#dfbdf9', rim: 'rgba(220,185,248,0.20)', rule: 'rgba(198,158,232,0.32)' },
  { surface: '#1e2c3a', surfaceDeep: '#131d28', spine: '#456a8d', title: '#eaf2fa', muted: '#9fb8d1', badgeBg: 'rgba(130,184,234,0.16)', badgeText: '#b5d8f8', rim: 'rgba(170,210,248,0.20)', rule: 'rgba(130,184,234,0.32)' },
  { surface: '#332229', surfaceDeep: '#21151a', spine: '#7f4d62', title: '#f8ecf1', muted: '#cca6b6', badgeBg: 'rgba(234,154,186,0.16)', badgeText: '#f4bdd3', rim: 'rgba(244,188,210,0.20)', rule: 'rgba(234,154,186,0.32)' },
]

const LIGHT_PALETTES: BookCoverPalette[] = [
  { surface: '#e6e9f8', surfaceDeep: '#d7dcf2', spine: '#7c84cc', title: '#1a1d35', muted: '#545a82', badgeBg: 'rgba(85,88,216,0.12)', badgeText: '#4447b8', rim: 'rgba(255,255,255,0.88)', rule: 'rgba(85,88,216,0.30)' },
  { surface: '#dfeeeb', surfaceDeep: '#cde3df', spine: '#5c9c92', title: '#142c29', muted: '#466c67', badgeBg: 'rgba(38,122,110,0.12)', badgeText: '#1f6b60', rim: 'rgba(255,255,255,0.86)', rule: 'rgba(38,122,110,0.28)' },
  { surface: '#f2e8dc', surfaceDeep: '#e7d9c7', spine: '#b08b63', title: '#2d2116', muted: '#6e5945', badgeBg: 'rgba(146,98,42,0.12)', badgeText: '#7c5120', rim: 'rgba(255,255,255,0.86)', rule: 'rgba(146,98,42,0.28)' },
  { surface: '#ece4f4', surfaceDeep: '#dfd3eb', spine: '#9373b0', title: '#261a32', muted: '#644f78', badgeBg: 'rgba(116,74,162,0.12)', badgeText: '#623a8f', rim: 'rgba(255,255,255,0.86)', rule: 'rgba(116,74,162,0.28)' },
  { surface: '#e1ecf6', surfaceDeep: '#d0e1f0', spine: '#6590b8', title: '#152536', muted: '#496684', badgeBg: 'rgba(46,102,158,0.12)', badgeText: '#24588c', rim: 'rgba(255,255,255,0.86)', rule: 'rgba(46,102,158,0.28)' },
  { surface: '#f3e3ea', surfaceDeep: '#e8d2dc', spine: '#b3758f', title: '#301a23', muted: '#744d5e', badgeBg: 'rgba(156,64,102,0.12)', badgeText: '#873356', rim: 'rgba(255,255,255,0.86)', rule: 'rgba(156,64,102,0.28)' },
]

const EYECARE_PALETTES: BookCoverPalette[] = [
  { surface: '#dde7d5', surfaceDeep: '#cfdcc5', spine: '#6f9468', title: '#1b3020', muted: '#4a624b', badgeBg: 'rgba(39,107,67,0.12)', badgeText: '#235e3b', rim: 'rgba(250,255,242,0.78)', rule: 'rgba(39,107,67,0.28)' },
  { surface: '#e4e7d2', surfaceDeep: '#d7dcc0', spine: '#8d9661', title: '#262f18', muted: '#586245', badgeBg: 'rgba(92,108,38,0.12)', badgeText: '#4c5c1d', rim: 'rgba(250,255,242,0.78)', rule: 'rgba(92,108,38,0.28)' },
  { surface: '#d8e6de', surfaceDeep: '#c8dbd0', spine: '#5d917c', title: '#162d26', muted: '#446359', badgeBg: 'rgba(36,108,86,0.12)', badgeText: '#1e5e4a', rim: 'rgba(250,255,242,0.78)', rule: 'rgba(36,108,86,0.28)' },
  { surface: '#e8e4d4', surfaceDeep: '#dcd6c2', spine: '#a29064', title: '#2c2618', muted: '#645a44', badgeBg: 'rgba(128,100,40,0.12)', badgeText: '#6f551e', rim: 'rgba(250,255,242,0.78)', rule: 'rgba(128,100,40,0.28)' },
  { surface: '#dae4e4', surfaceDeep: '#cad8d8', spine: '#658c92', title: '#182b2e', muted: '#476166', badgeBg: 'rgba(42,98,108,0.12)', badgeText: '#21545e', rim: 'rgba(250,255,242,0.78)', rule: 'rgba(42,98,108,0.28)' },
  { surface: '#e4e1d8', surfaceDeep: '#d8d3c6', spine: '#8f8472', title: '#29251f', muted: '#5d574d', badgeBg: 'rgba(104,90,68,0.12)', badgeText: '#584b36', rim: 'rgba(250,255,242,0.78)', rule: 'rgba(104,90,68,0.28)' },
]

export function coverPalette(seed: string, kind: string, theme: string): BookCoverPalette {
  let hash = 2166136261
  const text = `${seed}:${kind}`
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i)
    hash = Math.imul(hash, 16777619)
  }
  const idx = Math.abs(hash) % 6
  if (theme === 'dark') return DARK_PALETTES[idx]!
  if (theme === 'eye-care') return EYECARE_PALETTES[idx]!
  return LIGHT_PALETTES[idx]!
}

export function shouldWheelLoop(count: number): boolean {
  return count >= 5
}

export function signedWheelDelta(index: number, position: number, count: number): number {
  if (count <= 0) return 0
  if (!shouldWheelLoop(count)) return index - position
  const raw = (((index - position) % count) + count) % count
  return raw > count / 2 ? raw - count : raw
}

export function computeDesktopWheelPose(delta: number, stageWidth: number): DesktopWheelPose {
  const safeW = Math.max(480, stageWidth)
  const cardWidth = Math.max(172, Math.min(216, Math.round(safeW * 0.175)))
  const stepX = cardWidth * 0.90
  const stepDeg = 7.4
  const scaleStep = 0.115
  const maxVisible = 2.95
  const abs = Math.abs(delta)
  if (abs > maxVisible) {
    return { x: delta > 0 ? safeW : -safeW, y: 180, rotateZ: delta > 0 ? 32 : -32, scale: 0.62, opacity: 0, zIndex: 1, visible: false, focus: 0 }
  }
  const stepRad = (stepDeg * Math.PI) / 180
  const radius = stepX / Math.sin(stepRad)
  const angleDeg = Math.max(-36, Math.min(36, delta * stepDeg))
  const angleRad = (angleDeg * Math.PI) / 180
  const focus = Math.max(0, 1 - abs)
  const x = Math.sin(angleRad) * radius
  const y = (1 - Math.cos(angleRad)) * radius - focus * 10
  const scale = Math.max(0.66, 1 - abs * scaleStep)
  const edgeFade = abs <= 2.0 ? 1 : Math.max(0, 1 - (abs - 2.0) / (maxVisible - 2.0))
  const opacity = Math.max(0, Math.min(1, (1 - abs * 0.18) * edgeFade))
  const zIndex = Math.max(1, 50 - Math.round(abs * 10))
  return { x, y, rotateZ: angleDeg, scale, opacity, zIndex, visible: opacity > 0.02, focus }
}

const zhNumericCollator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })

function extractLeadingOrdinal(name: string): number | null {
  const m = name.match(/^\s*(?:第\s*(\d+)\s*(?:[讲章节回篇课卷册]|部分)?|(\d+)(?:[\s._\-:：]|$))/)
  if (!m) return null
  const num = Number(m[1] ?? m[2])
  return Number.isFinite(num) ? num : null
}

/** Natural sorting so "第 1 讲 .. 第 13 讲" align smoothly with "14_clm.md, 15.md". */
export function naturalCompareNames(a: string, b: string): number {
  const numA = extractLeadingOrdinal(a)
  const numB = extractLeadingOrdinal(b)
  if (numA !== null && numB !== null && numA !== numB) {
    return numA - numB
  }
  if (numA !== null && numB === null) return -1
  if (numA === null && numB !== null) return 1
  return zhNumericCollator.compare(a, b)
}

/** Hide browser temporary/partial downloads and system dot-files from the reader file tree. */
export function isHiddenOrTempReaderFile(name: string): boolean {
  if (!name || name.startsWith('.')) return true
  return /\.(crdownload|part|download|tmp|bak|swp)$/i.test(name)
}
