export function nativeFrameState(mounted: boolean, connected: boolean) {
  return { mounted: mounted || connected, disconnected: !connected }
}

export function redactNativeUrl(value: string | null | undefined): string {
  if (!value) return ''
  try {
    const url = new URL(value)
    if (!['http:', 'https:'].includes(url.protocol)) return ''
    url.username = ''
    url.password = ''
    url.search = ''
    url.hash = ''
    return url.toString()
  } catch { return '' }
}
