export type DisplayPlatform = 'windows' | 'macos' | 'linux' | 'other'

export interface DisplayPlatformNavigator {
  platform?: string
  userAgent?: string
  userAgentData?: {
    platform?: string
  }
}

export function detectDisplayPlatform(nav?: DisplayPlatformNavigator | null): DisplayPlatform {
  const source = nav ?? (typeof navigator !== 'undefined' ? (navigator as DisplayPlatformNavigator) : null)
  if (!source) return 'other'

  const hint = [
    source.userAgentData?.platform || '',
    source.platform || '',
    source.userAgent || '',
  ].join(' ')

  if (/\bwin(?:dows|32|64|ce)?\b/i.test(hint)) return 'windows'
  if (/\b(?:mac(?:os|intosh|intel|ppc|68k)?|darwin|iphone|ipad|ipod)\b/i.test(hint)) return 'macos'
  if (/\blinux\b/i.test(hint)) return 'linux'
  return 'other'
}

export function applyDisplayPlatform(
  doc: Pick<Document, 'documentElement'> | null = typeof document !== 'undefined' ? document : null,
  nav?: DisplayPlatformNavigator | null,
): DisplayPlatform {
  const platform = detectDisplayPlatform(nav)
  doc?.documentElement?.setAttribute('data-os', platform)
  return platform
}
